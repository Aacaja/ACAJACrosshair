//! ACAJA Studio 设置界面宿主（v2.0.0 内嵌 WebView2）。
//!
//! 特点：
//! - 与后台同属一个 `ACAJA.exe`，由后台按需以 `--ui` 拉起，关闭窗口即退出释放全部资源；
//! - WebView2 用户数据目录放在 `%APPDATA%/ACAJACrosshair/webview2`，绝不在 exe 旁边留垃圾文件夹；
//! - 窗口使用无边框透明宿主 + Win11/Win10 系统级 DWM Acrylic/Mica 材质 + 网页内玻璃层次；
//! - 所有前端资源（HTML/CSS/JS）通过 `include_bytes!` 嵌入二进制，经自定义协议 `acaja` 零延迟提供；
//! - 所见即所得：滑杆/颜色变动实时经 `WM_COPYDATA` 推送给桌面准星，防抖自动原子写盘。

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;
use log::{info, warn};
use serde::{Deserialize, Serialize};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::windows::WindowExtWindows;
use tao::window::{Icon, ResizeDirection, Window, WindowBuilder};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND};
use windows::Win32::System::Threading::CreateMutexW;
use wry::http::header::CONTENT_TYPE;
use wry::http::Response;
use wry::{WebContext, WebView, WebViewBuilder};

use crate::config::{AppConfig, GameBinding, GlassMode, Preset, PresetStore, validate_preset_name};
use crate::ipc::{
    find_backend, focus_ui_window, preset_payload, query_visible, send_command, send_json_timeout,
    IpcCommand, IPC_TAG_PRESET, UI_WINDOW_TITLE,
};
use crate::system::foreground::{running_window_exes, RunningApp};
use crate::system::monitor::{monitors, MonitorInfo};
use crate::system::windowfx;

// ===========================================================================
// 内嵌前端静态资产（零外部文件、零运行依赖）
// ===========================================================================

const ASSET_INDEX_HTML: &[u8] = include_bytes!("../../ui/index.html");
const ASSET_STYLES_CSS: &[u8] = include_bytes!("../../ui/styles.css");
const ASSET_I18N_JS: &[u8] = include_bytes!("../../ui/i18n.js");
const ASSET_PREVIEW_JS: &[u8] = include_bytes!("../../ui/preview.js");
const ASSET_APP_JS: &[u8] = include_bytes!("../../ui/app.js");
const ASSET_ICON_PNG: &[u8] = include_bytes!("../../assets/icons/ACAJA_64.png");

// ===========================================================================
// 事件与 IPC 协议
// ===========================================================================

#[derive(Debug)]
enum UserEvent {
    IpcMessage(String),
    BackendGone,
}

#[derive(Deserialize)]
struct JsRequest {
    #[serde(default)]
    id: u64,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    payload: serde_json::Value,
}

#[derive(Serialize)]
struct JsResponse {
    id: u64,
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Serialize)]
struct MonitorDto {
    index: i32,
    width: i32,
    height: i32,
    left: i32,
    top: i32,
    center_x: i32,
    center_y: i32,
    primary: bool,
}

impl MonitorDto {
    fn from_info(index: i32, m: &MonitorInfo) -> Self {
        let (cx, cy) = m.rect_center();
        Self {
            index,
            width: m.rect.2 - m.rect.0,
            height: m.rect.3 - m.rect.1,
            left: m.rect.0,
            top: m.rect.1,
            center_x: cx,
            center_y: cy,
            primary: m.primary,
        }
    }
}

#[derive(Serialize)]
struct InitSnapshot {
    version: &'static str,
    app: AppConfig,
    active_preset: String,
    presets: BTreeMap<String, Preset>,
    monitors: Vec<MonitorDto>,
    running_apps: Vec<RunningApp>,
    visible: bool,
    backend_connected: bool,
    glass_active: &'static str,
    custom_image_data_url: Option<String>,
}

// ===========================================================================
// 入口
// ===========================================================================

pub fn run(diag: bool, standalone: bool) {
    let _log = init_logging(diag);
    install_panic_hook();
    info!("ACAJA Studio 启动 (standalone={standalone})");

    // ---- 单实例：已打开时直接置顶聚焦已有设置窗口 ----
    let mutex: HANDLE =
        unsafe { CreateMutexW(None, false, w!("Local\\ACAJACrosshairSettings")) }
            .unwrap_or_default();
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        info!("设置工作室已打开，尝试置顶聚焦");
        let _ = focus_ui_window();
        if !mutex.is_invalid() {
            let _ = unsafe { windows::Win32::Foundation::CloseHandle(mutex) };
        }
        return;
    }
    let mut mutex_handle = Some(mutex);

    // ---- 检查 WebView2 运行时 ----
    if let Err(err) = wry::webview_version() {
        warn!("未检测到 Microsoft Edge WebView2 Runtime: {err}");
        prompt_missing_webview2();
        return;
    }

    let appdata = match crate::appdata_dir() {
        Ok(d) => d,
        Err(e) => {
            log::error!("无法定位 APPDATA: {e}");
            return;
        }
    };
    let mut store = match PresetStore::open(&appdata) {
        Ok(s) => s,
        Err(e) => {
            log::error!("打开配置目录失败: {e}");
            return;
        }
    };

    // ---- 创建无边框透明宿主窗口 ----
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    // 后台存活监控：主程序退出时设置工作室随之退出
    if !standalone {
        let proxy_watch = event_loop.create_proxy();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(2));
            if find_backend().is_none() {
                let _ = proxy_watch.send_event(UserEvent::BackendGone);
                break;
            }
        });
    }

    let mut builder = WindowBuilder::new()
        .with_title(UI_WINDOW_TITLE)
        .with_inner_size(LogicalSize::new(1160.0, 760.0))
        .with_min_inner_size(LogicalSize::new(920.0, 620.0))
        .with_decorations(false)
        .with_transparent(true)
        .with_visible(false);

    if let Some(icon) = load_window_icon() {
        builder = builder.with_window_icon(Some(icon));
    }

    let window = match builder.build(&event_loop) {
        Ok(w) => w,
        Err(e) => {
            log::error!("创建窗口失败: {e}");
            return;
        }
    };

    center_window_on_primary(&window);

    // 应用 Win10/Win11 DWM 圆角 + 深色模式 + 毛玻璃/Mica 材质
    let hwnd = HWND(window.hwnd() as *mut c_void);
    let _blur = windowfx::apply(hwnd, store.app.glass.mode);

    // ---- WebView2 用户数据目录放到 APPDATA，避免污染 exe 所在目录 ----
    let webview_dir = appdata.join("webview2");
    let _ = std::fs::create_dir_all(&webview_dir);
    let mut web_context = WebContext::new(Some(webview_dir));

    let ipc_proxy = proxy.clone();
    let webview = match WebViewBuilder::new_with_web_context(&mut web_context)
        .with_transparent(true)
        .with_background_color((0, 0, 0, 0))
        .with_devtools(cfg!(debug_assertions) || diag)
        .with_custom_protocol("acaja".into(), |_id, req| serve_asset(req.uri().path()))
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(UserEvent::IpcMessage(req.into_body()));
        })
        .with_url("http://acaja.localhost/")
        .build(&window)
    {
        Ok(wv) => wv,
        Err(e) => {
            log::error!("初始化 WebView2 失败: {e}");
            prompt_missing_webview2();
            return;
        }
    };

    // 页面开始加载后再显示窗口并显式前置聚焦
    window.set_visible(true);
    window.set_focus();
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
    }

    let mut last_live_push = std::time::Instant::now() - Duration::from_secs(1);

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        let mut trigger_exit = false;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                trigger_exit = true;
            }
            Event::UserEvent(UserEvent::BackendGone) => {
                info!("检测到后台进程已退出，设置工作室随之关闭");
                trigger_exit = true;
            }
            Event::UserEvent(UserEvent::IpcMessage(body)) => {
                if let Some(should_exit) = handle_ipc(
                    &body,
                    &mut store,
                    &window,
                    &webview,
                    &mut last_live_push,
                ) {
                    if should_exit {
                        trigger_exit = true;
                    }
                }
            }
            _ => {}
        }

        if trigger_exit {
            window.set_visible(false);
            if let Some(h) = mutex_handle.take() {
                if !h.is_invalid() {
                    let _ = unsafe { windows::Win32::Foundation::CloseHandle(h) };
                }
            }
            *control_flow = ControlFlow::Exit;
        }
    });
}

// ===========================================================================
// 自定义协议静态资源路由
// ===========================================================================

fn serve_asset(path: &str) -> Response<Cow<'static, [u8]>> {
    let (bytes, mime): (&'static [u8], &'static str) = match path {
        "" | "/" | "/index.html" => (ASSET_INDEX_HTML, "text/html; charset=utf-8"),
        "/styles.css" => (ASSET_STYLES_CSS, "text/css; charset=utf-8"),
        "/i18n.js" => (ASSET_I18N_JS, "application/javascript; charset=utf-8"),
        "/preview.js" => (ASSET_PREVIEW_JS, "application/javascript; charset=utf-8"),
        "/app.js" => (ASSET_APP_JS, "application/javascript; charset=utf-8"),
        "/icon.png" => (ASSET_ICON_PNG, "image/png"),
        _ => {
            return Response::builder()
                .status(404)
                .header(CONTENT_TYPE, "text/plain; charset=utf-8")
                .body(Cow::Borrowed(b"Not Found".as_slice()))
                .unwrap();
        }
    };
    Response::builder()
        .status(200)
        .header(CONTENT_TYPE, mime)
        .body(Cow::Borrowed(bytes))
        .unwrap()
}

// ===========================================================================
// JS ↔ Rust 命令分发
// ===========================================================================

/// 处理一条前端 IPC 请求；返回 `Some(true)` 表示应关闭设置窗口。
fn handle_ipc(
    raw: &str,
    store: &mut PresetStore,
    window: &Window,
    webview: &WebView,
    last_live_push: &mut std::time::Instant,
) -> Option<bool> {
    let req: JsRequest = match serde_json::from_str(raw) {
        Ok(r) => r,
        Err(e) => {
            warn!("无法解析前端 IPC JSON: {e}");
            return None;
        }
    };

    let mut should_exit = false;
    let resp: Result<serde_json::Value, String> = (|| match req.kind.as_str() {
        "init" => {
            let snap = build_snapshot(store);
            serde_json::to_value(snap).map_err(|e| e.to_string())
        }
        "update_preset" => {
            let name = req.payload["name"].as_str().unwrap_or("").to_string();
            let save = req.payload["save"].as_bool().unwrap_or(false);
            let preset: Preset = serde_json::from_value(req.payload["preset"].clone())
                .map_err(|e| format!("预设格式无效: {e}"))?;

            // 实时推送桌面准星（保存时立即推送，拖动时 35ms 节流保证顺滑）
            let now = std::time::Instant::now();
            if save || now.duration_since(*last_live_push) >= Duration::from_millis(35) {
                *last_live_push = now;
                if let Some(bhwnd) = find_backend() {
                    let body = preset_payload(&preset, None);
                    let _ = send_json_timeout(bhwnd, IPC_TAG_PRESET, &body, 80);
                }
            }

            if save && !name.is_empty() {
                store.save_preset(&name, &preset).map_err(|e| e.to_string())?;
                let _ = store.save_app();
            }
            Ok(serde_json::json!({ "saved": save }))
        }
        "activate_preset" => {
            let name = req.payload["name"].as_str().unwrap_or("").to_string();
            if !store.activate(&name) {
                Err("预设不存在".into())
            } else {
                let preset = store.get_active().clone();
                if let Some(bhwnd) = find_backend() {
                    let _ = send_command(bhwnd, &IpcCommand::ActivatePreset { name: name.clone() });
                }
                let img = load_image_data_url(&preset.image.path);
                Ok(serde_json::json!({
                    "active_preset": name,
                    "preset": preset,
                    "custom_image_data_url": img,
                }))
            }
        }
        "create_preset" => {
            let name = req.payload["name"].as_str().unwrap_or("").trim().to_string();
            validate_preset_name(&name).map_err(|e| e.to_string())?;
            if store.get(&name).is_some() {
                Err("预设名已存在".into())
            } else {
                let preset: Preset = serde_json::from_value(req.payload["preset"].clone())
                    .unwrap_or_else(|_| store.get_active().clone());
                store.save_preset(&name, &preset).map_err(|e| e.to_string())?;
                store.activate(&name);
                notify_backend_reload();
                Ok(presets_state_json(store))
            }
        }
        "duplicate_preset" => {
            let name = req.payload["name"].as_str().unwrap_or("");
            let new_name = store.duplicate_preset(name).map_err(|e| e.to_string())?;
            store.activate(&new_name);
            notify_backend_reload();
            Ok(presets_state_json(store))
        }
        "rename_preset" => {
            let from = req.payload["from"].as_str().unwrap_or("");
            let to = req.payload["to"].as_str().unwrap_or("");
            let ok = store.rename_preset(from, to).map_err(|e| e.to_string())?;
            if !ok {
                Err("无法重命名（默认预设不可改名或目标名已存在）".into())
            } else {
                notify_backend_reload();
                Ok(presets_state_json(store))
            }
        }
        "delete_preset" => {
            let name = req.payload["name"].as_str().unwrap_or("");
            let ok = store.delete_preset(name).map_err(|e| e.to_string())?;
            if !ok {
                Err("默认预设无法删除".into())
            } else {
                notify_backend_reload();
                Ok(presets_state_json(store))
            }
        }
        "import_preset" => {
            if let Some(path) = crate::system::filedialog::pick_preset_json() {
                let new_name = store.import_preset(&path, None).map_err(|e| e.to_string())?;
                store.activate(&new_name);
                notify_backend_reload();
                Ok(presets_state_json(store))
            } else {
                Ok(serde_json::json!({ "cancelled": true }))
            }
        }
        "export_preset" => {
            let name = req.payload["name"].as_str().unwrap_or("");
            if let Some(path) = crate::system::filedialog::save_preset_json(name) {
                store.export_preset(name, &path).map_err(|e| e.to_string())?;
                Ok(serde_json::json!({ "exported": path.display().to_string() }))
            } else {
                Ok(serde_json::json!({ "cancelled": true }))
            }
        }
        "pick_image" => {
            if let Some(path) = crate::system::filedialog::pick_image() {
                let path_str = path.to_string_lossy().into_owned();
                let data_url = load_image_data_url(&path_str);
                Ok(serde_json::json!({ "path": path_str, "data_url": data_url }))
            } else {
                Ok(serde_json::json!({ "cancelled": true }))
            }
        }
        "load_image_preview" => {
            let path = req.payload["path"].as_str().unwrap_or("");
            Ok(serde_json::json!({ "data_url": load_image_data_url(path) }))
        }
        "refresh_monitors" => {
            let list = collect_monitors();
            serde_json::to_value(list).map_err(|e| e.to_string())
        }
        "refresh_running_apps" => {
            let apps = running_window_exes();
            serde_json::to_value(apps).map_err(|e| e.to_string())
        }
        "set_game_bindings" => {
            let bindings: Vec<GameBinding> =
                serde_json::from_value(req.payload["bindings"].clone())
                    .map_err(|e| e.to_string())?;
            store.app.game_bindings = bindings;
            store.save_app().map_err(|e| e.to_string())?;
            notify_backend_reload();
            Ok(serde_json::json!({ "game_bindings": store.app.game_bindings }))
        }
        "set_language" => {
            let lang = req.payload["language"].as_str().unwrap_or("zh").to_string();
            store.app.language = lang;
            store.save_app().map_err(|e| e.to_string())?;
            notify_backend_reload();
            Ok(serde_json::json!({ "language": store.app.language }))
        }
        "set_autostart" => {
            let enabled = req.payload["enabled"].as_bool().unwrap_or(false);
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            crate::system::autostart::set_autostart(enabled, &exe)
                .map_err(|e| format!("写入开机自启失败: {e}"))?;
            store.app.autostart = enabled;
            store.save_app().map_err(|e| e.to_string())?;
            Ok(serde_json::json!({ "autostart": enabled }))
        }
        "set_glass" => {
            let mode: GlassMode = serde_json::from_value(req.payload["mode"].clone())
                .unwrap_or(store.app.glass.mode);
            let level = req.payload["level"]
                .as_f64()
                .map(|v| (v as f32).clamp(0.3, 1.0))
                .unwrap_or(store.app.glass.level_clamped());
            store.app.glass.mode = mode;
            store.app.glass.level = level;
            let _ = store.save_app();
            let active = windowfx::reapply(mode);
            Ok(serde_json::json!({
                "mode": mode,
                "level": level,
                "glass_active": active.as_str(),
            }))
        }
        "toggle_visible" => {
            let explicit = req.payload["visible"].as_bool();
            let mut next_vis = true;
            if let Some(bhwnd) = find_backend() {
                if let Some(v) = explicit {
                    let _ = send_command(bhwnd, &IpcCommand::SetVisible { visible: v });
                    next_vis = v;
                } else {
                    let _ = send_command(bhwnd, &IpcCommand::ToggleVisible);
                    next_vis = query_visible(bhwnd).unwrap_or(true);
                }
            }
            Ok(serde_json::json!({ "visible": next_vis }))
        }
        "fire_test" => {
            if let Some(bhwnd) = find_backend() {
                let _ = send_command(bhwnd, &IpcCommand::FireTest);
            }
            Ok(serde_json::json!({ "fired": true }))
        }
        "quit_app" => {
            if let Some(bhwnd) = find_backend() {
                let _ = send_command(bhwnd, &IpcCommand::Quit);
            }
            should_exit = true;
            Ok(serde_json::json!({ "quitting": true }))
        }
        "window_action" => {
            let action = req.payload["action"].as_str().unwrap_or("");
            match action {
                "drag" => {
                    let _ = window.drag_window();
                }
                "minimize" => window.set_minimized(true),
                "maximize" => window.set_maximized(!window.is_maximized()),
                "close" => should_exit = true,
                "resize" => {
                    if let Some(dir) = parse_resize_dir(req.payload["direction"].as_str().unwrap_or("")) {
                        let _ = window.drag_resize_window(dir);
                    }
                }
                _ => {}
            }
            Ok(serde_json::json!({ "maximized": window.is_maximized() }))
        }
        other => Err(format!("未知命令: {other}")),
    })();

    if req.id != 0 && !should_exit {
        let reply = match resp {
            Ok(data) => JsResponse { id: req.id, ok: true, data: Some(data), error: None },
            Err(err) => JsResponse { id: req.id, ok: false, data: None, error: Some(err) },
        };
        if let Ok(json) = serde_json::to_string(&reply) {
            let _ = webview.evaluate_script(&format!("window.__acajaReceive&&window.__acajaReceive({json})"));
        }
    }

    Some(should_exit)
}

fn notify_backend_reload() {
    if let Some(bhwnd) = find_backend() {
        let _ = send_command(bhwnd, &IpcCommand::ReloadStore);
    }
}

fn presets_state_json(store: &PresetStore) -> serde_json::Value {
    let mut all = BTreeMap::new();
    for name in store.preset_names() {
        if let Some(p) = store.get(&name) {
            all.insert(name, p.clone());
        }
    }
    let active = store.active_name();
    let img = store.get(&active).and_then(|p| load_image_data_url(&p.image.path));
    serde_json::json!({
        "active_preset": active,
        "presets": all,
        "game_bindings": store.app.game_bindings,
        "custom_image_data_url": img,
    })
}

fn build_snapshot(store: &PresetStore) -> InitSnapshot {
    let mut presets = BTreeMap::new();
    for name in store.preset_names() {
        if let Some(p) = store.get(&name) {
            presets.insert(name, p.clone());
        }
    }
    let active_preset = store.active_name();
    let backend = find_backend();
    let visible = backend.and_then(query_visible).unwrap_or(true);
    let custom_image_data_url = store
        .get(&active_preset)
        .and_then(|p| load_image_data_url(&p.image.path));

    InitSnapshot {
        version: crate::VERSION,
        app: store.app.clone(),
        active_preset,
        presets,
        monitors: collect_monitors(),
        running_apps: running_window_exes(),
        visible,
        backend_connected: backend.is_some(),
        glass_active: windowfx::current().as_str(),
        custom_image_data_url,
    }
}

fn collect_monitors() -> Vec<MonitorDto> {
    monitors()
        .iter()
        .enumerate()
        .map(|(i, m)| MonitorDto::from_info(i as i32, m))
        .collect()
}

/// 读取自定义图片为 data URL 供 WebView 实时预览（上限 8MB，避免超大文件卡顿）
fn load_image_data_url(path: &str) -> Option<String> {
    if path.trim().is_empty() {
        return None;
    }
    let p = Path::new(path);
    let meta = std::fs::metadata(p).ok()?;
    if !meta.is_file() || meta.len() > 8 * 1024 * 1024 {
        return None;
    }
    let bytes = std::fs::read(p).ok()?;
    let mime = match p
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("bmp") => "image/bmp",
        Some("svg") => "image/svg+xml",
        _ => "image/png",
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:{mime};base64,{b64}"))
}

fn parse_resize_dir(s: &str) -> Option<ResizeDirection> {
    match s {
        "n" => Some(ResizeDirection::North),
        "s" => Some(ResizeDirection::South),
        "e" => Some(ResizeDirection::East),
        "w" => Some(ResizeDirection::West),
        "ne" => Some(ResizeDirection::NorthEast),
        "nw" => Some(ResizeDirection::NorthWest),
        "se" => Some(ResizeDirection::SouthEast),
        "sw" => Some(ResizeDirection::SouthWest),
        _ => None,
    }
}

fn load_window_icon() -> Option<Icon> {
    let img = image::load_from_memory(ASSET_ICON_PNG).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Icon::from_rgba(img.into_raw(), w, h).ok()
}

fn center_window_on_primary(window: &Window) {
    if let Some(mon) = window.primary_monitor().or_else(|| window.current_monitor()) {
        let mpos = mon.position();
        let msize = mon.size();
        let wsize = window.outer_size();
        let x = mpos.x + ((msize.width as i32 - wsize.width as i32) / 2).max(0);
        let y = mpos.y + ((msize.height as i32 - wsize.height as i32) / 2).max(0);
        window.set_outer_position(tao::dpi::PhysicalPosition::new(x, y));
    }
}

/// 缺少 WebView2 Runtime 时的友好引导弹窗（提供一键打开微软官方下载页）
fn prompt_missing_webview2() {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONINFORMATION, MB_YESNO, SW_SHOWNORMAL};

    let title = w!("ACAJA - 需要 WebView2 运行时");
    let text = w!(
        "当前系统未检测到 Microsoft Edge WebView2 运行时（Windows 11 默认自带，Windows 10 精简版可能需要安装）。\n\n是否立即打开微软官方页面下载安装（仅约 1.7 MB）？\n\n注：桌面准星与托盘功能仍可正常运行。"
    );
    let choice = unsafe { MessageBoxW(None, text, title, MB_YESNO | MB_ICONINFORMATION) };
    if choice == IDYES {
        unsafe {
            let _ = ShellExecuteW(
                None,
                w!("open"),
                w!("https://developer.microsoft.com/en-us/microsoft-edge/webview2/"),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }
}

// ===========================================================================
// 日志 / 崩溃钩子
// ===========================================================================

fn init_logging(diag: bool) -> Option<PathBuf> {
    if !cfg!(debug_assertions) && !diag {
        return None;
    }
    let dir = crate::appdata_dir().ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(if diag { "acaja-ui-diag.log" } else { "acaja-ui.log" });
    let file = std::fs::OpenOptions::new().create(true).append(true).open(&path).ok()?;
    simplelog::WriteLogger::init(
        simplelog::LevelFilter::Info,
        simplelog::Config::default(),
        file,
    )
    .ok()?;
    info!("UI 日志文件：{}", path.display());
    Some(path)
}

fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        use std::io::Write;
        let Ok(dir) = crate::appdata_dir() else { return };
        let path = dir.join("acaja-crash.log");
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "[acaja-ui] {info}");
        }
    }));
}
