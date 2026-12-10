//! ACAJA 后台常驻模式（Direct2D 覆盖层 + 托盘 + 热键 + RawInput + XInput）。
//!
//! v2.0.0 单 exe 架构：
//! - 双击 `ACAJA.exe` 启动本后台模式，不初始化任何 WebView/UI 框架，常驻内存 ~15MB；
//! - 若已在运行，再次双击 `ACAJA.exe` 会通过 IPC 立即唤起/置顶设置工作室窗口；
//! - 开机自启传入 `--silent`：静默驻留托盘并显示准星，不弹出设置窗口；
//! - 打开设置时直接自拉起 `current_exe() --ui`，彻底消除双 exe 依赖与目录限制；
//! - `WM_COPYDATA` 在 `main_wnd_proc` 内同步收包转发到通道，实时零延迟，无需轮询文件。

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use crossbeam_channel::{unbounded, Receiver, Sender};
use log::{info, warn};
use parking_lot::{Mutex, RwLock};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetCursorPos, PeekMessageW,
    RegisterClassW, TranslateMessage, MSG, PM_REMOVE, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_CONTEXTMENU, WM_COPYDATA, WM_HOTKEY, WM_INPUT, WM_LBUTTONDBLCLK, WM_LBUTTONUP,
    WM_MBUTTONUP, WM_QUIT, WM_RBUTTONUP, WNDCLASSW, WNDCLASS_STYLES, WS_POPUP,
};

use crate::config::{migrate_legacy, Preset, PresetStore};
use crate::input::gamepad::{start_gamepad, GameEvent, RuntimeGamepadCfg};
use crate::input::raw_mouse::{handle_raw_input, register_raw_mouse, RawMouseEvent};
use crate::ipc::{
    allow_child_foreground, find_backend, focus_ui_window, send_command, CopyDataStruct,
    IpcCommand, IPC_TAG_COMMAND, IPC_TAG_PRESET, IPC_TAG_QUERY_VISIBLE,
};
use crate::overlay::OverlayHandle;
use crate::state::{apply_ads_event, next_preset, snap_position, AppState, SharedPreset};
use crate::strings::t;
use crate::system::foreground::{start_fg_watcher, FgEvent};
use crate::system::hotkey::{
    register as reg_hotkey, unregister as unreg_hotkey, HOTKEY_ID_NEXT_PRESET, HOTKEY_ID_TOGGLE,
};
use crate::system::tray::{
    self, Tray, CMD_NEXT_PRESET, CMD_QUIT, CMD_SETTINGS, CMD_TOGGLE, WM_TRAYICON,
};
use crate::{APP_NAME, VERSION};

const MAIN_CLASS: PCWSTR = w!("ACAJAMainWindow");

// ===========================================================================
// WndProc 共享通道（WM_COPYDATA 与 WM_TRAYICON 在 WndProc 直接捕获，避免非队列消息丢失）
// ===========================================================================

static IPC_TX: OnceLock<Sender<(usize, String)>> = OnceLock::new();
static TRAY_TX: OnceLock<Sender<u32>> = OnceLock::new();
static VISIBLE_ATOMIC: AtomicBool = AtomicBool::new(true);
static LAST_PANIC: Mutex<Option<String>> = Mutex::new(None);
static LAST_UI_SPAWN: Mutex<Option<std::time::Instant>> = Mutex::new(None);

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_COPYDATA {
        let pcds = lparam.0 as *const CopyDataStruct;
        if !pcds.is_null() {
            let cds = unsafe { &*pcds };
            if cds.dwData == IPC_TAG_QUERY_VISIBLE {
                return LRESULT(if VISIBLE_ATOMIC.load(Ordering::Relaxed) { 1 } else { 0 });
            }
            let text = if cds.cbData > 0 && !cds.lpData.is_null() {
                let bytes = unsafe {
                    std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize)
                };
                String::from_utf8_lossy(bytes).into_owned()
            } else {
                String::new()
            };
            if let Some(tx) = IPC_TX.get() {
                let _ = tx.send((cds.dwData, text));
            }
            return LRESULT(1);
        }
    }
    if msg == WM_TRAYICON {
        let what = (lparam.0 as u32) & 0xFFFF;
        if let Some(tx) = TRAY_TX.get() {
            let _ = tx.send(what);
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

// ===========================================================================
// 后台主状态
// ===========================================================================

struct MainState {
    store: Arc<Mutex<PresetStore>>,
    overlay: OverlayHandle,
    hwnd: HWND,
    tray: Option<Tray>,
    app: AppState,
    shared: Arc<RwLock<SharedPreset>>,
    gamepad_cfg: Arc<RwLock<RuntimeGamepadCfg>>,
    fg_exe: String,
    diag: bool,
}

impl MainState {
    fn preset(&self) -> Arc<Preset> {
        self.shared.read().preset.clone()
    }

    fn set_visible(&mut self, visible: bool) {
        self.app.visible = visible;
        VISIBLE_ATOMIC.store(visible, Ordering::Relaxed);
    }

    fn position_for_preset(&self) -> (i32, i32) {
        let p = self.preset();
        crate::state::resolve_position(&p)
    }

    fn full_update(&mut self) {
        let pos = self.position_for_preset();
        let preset = self.preset();
        self.overlay.update(preset, pos, self.app.visible);
    }

    /// 从磁盘重新加载 PresetStore（UI 创建/删除/重命名预设或修改游戏绑定/语言后调用）
    fn reload_store_from_disk(&mut self) {
        let Ok(appdata) = crate::appdata_dir() else {
            return;
        };
        match PresetStore::open(&appdata) {
            Ok(fresh) => {
                *self.store.lock() = fresh;
                self.reload_preset();
                info!("IPC: 已从磁盘重载配置仓库");
            }
            Err(e) => warn!("IPC: 重载配置仓库失败: {e}"),
        }
    }

    /// 重载当前激活预设，刷新共享状态、热键、手柄与覆盖层
    fn reload_preset(&mut self) {
        let preset: Arc<Preset> = {
            let store = self.store.lock();
            Arc::new(store.get_active().clone())
        };
        {
            let mut w = self.shared.write();
            w.preset = preset;
            w.version = w.version.wrapping_add(1);
        }
        self.apply_hotkeys();
        self.sync_gamepad_cfg();
        self.full_update();
    }

    /// 处理 UI 经 WM_COPYDATA 推送的实时预设修改
    fn apply_ipc_preset(&mut self, json: &str) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else {
            warn!("IPC: 预设 JSON 解析失败, len={}", json.len());
            return;
        };
        let Some(pv) = v.get("p") else { return };
        let Ok(preset) = serde_json::from_value::<Preset>(pv.clone()) else {
            return;
        };
        if let Some(vis) = v.get("v").and_then(|x| x.as_bool()) {
            self.set_visible(vis);
        }
        let preset = Arc::new(preset);
        {
            let mut w = self.shared.write();
            w.preset = preset;
            w.version = w.version.wrapping_add(1);
        }
        self.apply_hotkeys();
        self.sync_gamepad_cfg();
        self.full_update();
    }

    /// 处理结构化 IPC 命令；返回 true 表示请求退出后台
    fn apply_ipc_command(&mut self, json: &str) -> bool {
        let Ok(cmd) = serde_json::from_str::<IpcCommand>(json) else {
            warn!("IPC: 命令 JSON 解析失败: {json}");
            return false;
        };
        info!("IPC 命令: {cmd:?}");
        match cmd {
            IpcCommand::OpenUi => {
                spawn_or_focus_ui(self.diag);
                false
            }
            IpcCommand::ToggleVisible => {
                self.toggle_visible();
                false
            }
            IpcCommand::SetVisible { visible } => {
                if self.app.visible != visible {
                    self.set_visible(visible);
                    self.full_update();
                }
                false
            }
            IpcCommand::ReloadStore => {
                self.reload_store_from_disk();
                false
            }
            IpcCommand::ActivatePreset { name } => {
                self.reload_store_from_disk();
                if self.store.lock().activate(&name) {
                    self.reload_preset();
                }
                false
            }
            IpcCommand::FireTest => {
                let expand = self.preset().dynamic.fire_expand_px.max(8.0);
                let preset = self.preset();
                let pos = self.position_for_preset();
                self.overlay.update_with_expand(preset, pos, self.app.visible, expand);
                false
            }
            IpcCommand::Quit => true,
        }
    }

    fn sync_gamepad_cfg(&mut self) {
        let p = self.preset();
        *self.gamepad_cfg.write() = RuntimeGamepadCfg::from_preset(&p);
    }

    fn apply_hotkeys(&mut self) {
        unreg_hotkey(self.hwnd, HOTKEY_ID_TOGGLE);
        unreg_hotkey(self.hwnd, HOTKEY_ID_NEXT_PRESET);
        let p = self.preset();
        if !p.hotkey_toggle.is_empty() {
            reg_hotkey(self.hwnd, HOTKEY_ID_TOGGLE, p.hotkey_toggle.modifiers, p.hotkey_toggle.vk);
        }
        if !p.hotkey_next_profile.is_empty() {
            reg_hotkey(
                self.hwnd,
                HOTKEY_ID_NEXT_PRESET,
                p.hotkey_next_profile.modifiers,
                p.hotkey_next_profile.vk,
            );
        }
    }

    fn toggle_visible(&mut self) {
        let next = !self.app.visible;
        self.set_visible(next);
        self.full_update();
        info!("切换准星: visible={next}");
    }

    fn cycle_preset(&mut self) {
        let (names, current) = {
            let store = self.store.lock();
            (store.preset_names(), store.active_name())
        };
        let next = next_preset(&current, &names);
        if next != current && self.store.lock().activate(&next) {
            info!("切到预设: {next}");
            self.reload_preset();
        }
    }

    fn fire_started(&mut self, expand: f32) {
        if self.app.visible && expand > 0.0 {
            let preset = self.preset();
            self.overlay.update_with_expand(preset, self.position_for_preset(), true, expand);
        }
    }

    fn on_right_button(&mut self, down: bool) {
        let p = self.preset();
        if !p.right_click_toggle {
            return;
        }
        use crate::config::RightClickMode::*;
        let want = match (p.right_click_mode, down) {
            (Click, true) => Some(!self.app.visible),
            (Click, false) => None,
            (HoldShow, true) => Some(true),
            (HoldShow, false) => Some(false),
            (HoldHide, true) => Some(false),
            (HoldHide, false) => Some(true),
        };
        if let Some(show) = want {
            if show != self.app.visible {
                self.set_visible(show);
                self.full_update();
                info!("右键切换: visible={show}");
            }
        }
    }

    fn on_gamepad(&mut self, ev: GameEvent) {
        let p = self.preset();
        let expand = p.dynamic.fire_expand_px;
        match ev {
            GameEvent::Ads(ads) => {
                if apply_ads_event(&mut self.app, p.gamepad.ads_mode, ads) {
                    VISIBLE_ATOMIC.store(self.app.visible, Ordering::Relaxed);
                    self.full_update();
                    info!("手柄 ADS: ads={ads} -> visible={}", self.app.visible);
                }
            }
            GameEvent::Fire(fire) => {
                if fire && p.gamepad.fire_expand {
                    self.fire_started(expand);
                }
            }
        }
    }
}

// ===========================================================================
// Win32 基础设施 & 自拉起 UI 子进程
// ===========================================================================

fn hinstance() -> HINSTANCE {
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    unsafe { HINSTANCE(GetModuleHandleW(PCWSTR::null()).unwrap_or_default().0) }
}

fn create_message_window() -> HWND {
    unsafe {
        let wc = WNDCLASSW {
            style: WNDCLASS_STYLES(0),
            lpfnWndProc: Some(main_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance(),
            hIcon: windows::Win32::UI::WindowsAndMessaging::HICON(std::ptr::null_mut()),
            hCursor: windows::Win32::UI::WindowsAndMessaging::HCURSOR(std::ptr::null_mut()),
            hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(std::ptr::null_mut()),
            lpszMenuName: PCWSTR::null(),
            lpszClassName: MAIN_CLASS,
        };
        RegisterClassW(&wc);
        match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            MAIN_CLASS,
            w!("ACAJABackend"),
            WINDOW_STYLE(WS_POPUP.0),
            0,
            0,
            1,
            1,
            None,
            None,
            None,
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                warn!("消息窗口创建失败: {e}");
                HWND::default()
            }
        }
    }
}

/// 打开或聚焦设置工作室窗口（单 exe 自拉起 `current_exe() --ui`）。
fn spawn_or_focus_ui(diag: bool) {
    // 1) 若设置窗已打开且可见，直接还原并置顶
    if focus_ui_window() {
        info!("设置窗口已存在，已置顶激活");
        return;
    }
    // 2) 防抖：避免双击托盘在 1 秒内并发拉起两个 `--ui` 进程
    {
        let mut last = LAST_UI_SPAWN.lock();
        let now = std::time::Instant::now();
        if let Some(prev) = *last {
            if now.duration_since(prev) < std::time::Duration::from_millis(900) {
                return;
            }
        }
        *last = Some(now);
    }
    // 3) 自拉起本程序 `--ui`，并预先授予子进程前台焦点权限
    let Ok(exe) = std::env::current_exe() else {
        warn!("无法获取 current_exe 路径");
        return;
    };
    allow_child_foreground();
    let mut cmd = std::process::Command::new(&exe);
    cmd.arg("--ui");
    if diag {
        cmd.arg("--diag");
    }
    match cmd.spawn() {
        Ok(_) => info!("已自拉起设置工作室: {} --ui", exe.display()),
        Err(e) => {
            warn!("拉起设置工作室失败: {e}");
            show_message_box(
                "ACAJA",
                &format!("无法启动设置界面：{e}\n\n请尝试重新运行程序。"),
            );
        }
    }
}

/// 处理系统托盘图标点击/右键事件；返回 true 表示请求退出程序。
fn handle_tray_event(state: &mut MainState, what: u32) -> bool {
    if what == WM_LBUTTONUP || what == WM_LBUTTONDBLCLK {
        // 左键单击或双击托盘图标均打开/置顶设置工作室（符合 Windows 桌面软件直觉）
        spawn_or_focus_ui(state.diag);
        return false;
    }
    if what == WM_MBUTTONUP {
        // 中键快捷切换准星显隐
        state.toggle_visible();
        return false;
    }
    if what == WM_RBUTTONUP || what == WM_CONTEXTMENU {
        let lang = state.store.lock().app.lang();
        let labels = [
            t(lang, "tray_settings"),
            t(lang, "tray_toggle"),
            t(lang, "tray_next_preset"),
            t(lang, "tray_quit"),
        ];
        let mut pt = windows::Win32::Foundation::POINT::default();
        let _ = unsafe { GetCursorPos(&mut pt) };
        let cmd = state
            .tray
            .as_mut()
            .and_then(|tr| tr.popup_menu(pt.x, pt.y, state.hwnd, labels));
        match cmd {
            Some(CMD_SETTINGS) => spawn_or_focus_ui(state.diag),
            Some(CMD_TOGGLE) => state.toggle_visible(),
            Some(CMD_NEXT_PRESET) => state.cycle_preset(),
            Some(CMD_QUIT) => {
                info!("托盘退出");
                return true;
            }
            _ => {}
        }
    }
    false
}

fn handle_fg_event(state: &mut MainState, fg: FgEvent) {
    match fg {
        FgEvent::Changed { exe } => {
            state.fg_exe = exe.clone();
            let binding = {
                let store = state.store.lock();
                store
                    .app
                    .game_bindings
                    .iter()
                    .find(|b| b.exe.eq_ignore_ascii_case(&exe))
                    .map(|b| b.preset.clone())
            };
            if let Some(preset_name) = binding {
                let current = { state.store.lock().active_name() };
                if current != preset_name && state.store.lock().activate(&preset_name) {
                    info!("前台 {exe} -> 自动切换预设 {preset_name}");
                    state.reload_preset();
                }
            }
        }
        FgEvent::Moved { rect } => {
            let p = state.preset();
            if p.snap_to_window {
                let pos = snap_position(rect);
                state.overlay.move_to(pos);
            }
        }
    }
}

fn pump_message_batch(state: &mut MainState, quit: &Arc<AtomicBool>) -> bool {
    let mut exit_now = false;
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.message == WM_QUIT {
                info!("收到 WM_QUIT");
                quit.store(true, Ordering::SeqCst);
                exit_now = true;
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);

            match msg.message {
                WM_HOTKEY => {
                    let id = (msg.wParam.0 as u32) & 0xFFFF;
                    if id == HOTKEY_ID_TOGGLE {
                        state.toggle_visible();
                    } else if id == HOTKEY_ID_NEXT_PRESET {
                        state.cycle_preset();
                    }
                }
                WM_INPUT => {
                    if let Some(ev) = handle_raw_input(msg.lParam) {
                        match ev {
                            RawMouseEvent::LeftDown => {
                                let expand = state.preset().dynamic.fire_expand_px;
                                state.fire_started(expand);
                            }
                            RawMouseEvent::RightDown => state.on_right_button(true),
                            RawMouseEvent::RightUp => state.on_right_button(false),
                            RawMouseEvent::LeftUp => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }
    exit_now
}

// ===========================================================================
// 日志 / 崩溃保护
// ===========================================================================

fn init_logging(diag: bool) -> Option<PathBuf> {
    if !cfg!(debug_assertions) && !diag {
        return None;
    }
    let dir = crate::appdata_dir().ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    let log_path = dir.join(if diag { "acaja-diag.log" } else { "acaja.log" });
    let file = std::fs::OpenOptions::new().create(true).append(true).open(&log_path).ok()?;
    simplelog::WriteLogger::init(
        simplelog::LevelFilter::Info,
        simplelog::Config::default(),
        file,
    )
    .ok()?;
    info!("日志文件：{}", log_path.display());
    Some(log_path)
}

fn crash_log_path() -> Option<PathBuf> {
    let dir = crate::appdata_dir().ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("acaja-crash.log"))
}

fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("PANIC: {info}");
        log::error!("{msg}");
        if let Some(path) = crash_log_path() {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
                use std::io::Write;
                let _ = writeln!(f, "[{:?}] {msg}", std::time::SystemTime::now());
            }
        }
        *LAST_PANIC.lock() = Some(msg);
    }));
}

fn show_message_box(title: &str, text: &str) {
    let t16: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let m16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    std::thread::spawn(move || unsafe {
        windows::Win32::UI::WindowsAndMessaging::MessageBoxW(
            None,
            PCWSTR(m16.as_ptr()),
            PCWSTR(t16.as_ptr()),
            windows::Win32::UI::WindowsAndMessaging::MB_OK,
        );
    });
}

fn quit_flag() -> Arc<AtomicBool> {
    static Q: OnceLock<Arc<AtomicBool>> = OnceLock::new();
    Q.get_or_init(|| Arc::new(AtomicBool::new(false))).clone()
}

fn run_message_iteration(state: &mut MainState) -> (bool, bool) {
    let quit = quit_flag();
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pump_message_batch(state, &quit)
    })) {
        Ok(exit_now) => (exit_now, false),
        Err(_) => (false, true),
    }
}

fn report_caught_panic(count: u32) {
    warn!("消息循环捕获到内部错误（第 {count} 次），已记录到崩溃日志");
    if count > 1 {
        return;
    }
    let detail = LAST_PANIC.lock().clone().unwrap_or_default();
    let path = crash_log_path().map(|p| p.display().to_string()).unwrap_or_default();
    show_message_box(
        "ACAJA 内部错误（已自动恢复）",
        &format!(
            "检测到内部错误，准星已自动恢复运行。\n\n{detail}\n\n详细日志：\n{path}\n\n如反复出现，请把该日志反馈给开发者。"
        ),
    );
}

// ===========================================================================
// 公共入口
// ===========================================================================

pub fn run(silent: bool, diag: bool) {
    init_logging(diag);
    install_panic_hook();

    info!("{} v{} 后台常驻启动 (silent={})", APP_NAME, VERSION, silent);

    // ---- 单实例：已有实例时直接唤起设置工作室 ----
    let mutex: HANDLE =
        unsafe { CreateMutexW(None, false, w!("Local\\ACAJACrosshair_SingleInstance")) }
            .unwrap_or_default();
    let already_running = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if already_running {
        info!("检测到已有实例在运行");
        if !silent {
            if let Some(hwnd) = find_backend() {
                let _ = send_command(hwnd, &IpcCommand::OpenUi);
            } else {
                let _ = focus_ui_window();
            }
        }
        return;
    }
    let _mutex_guard = mutex;

    // 初始化 IPC 与托盘接收通道
    let (ipc_tx, ipc_rx): (Sender<(usize, String)>, Receiver<(usize, String)>) = unbounded();
    let _ = IPC_TX.set(ipc_tx);
    let (tray_tx, tray_rx): (Sender<u32>, Receiver<u32>) = unbounded();
    let _ = TRAY_TX.set(tray_tx);

    // ---- 配置迁移 + 仓库 ----
    let appdata = match crate::appdata_dir() {
        Ok(d) => d,
        Err(e) => {
            warn!("无法获取 APPDATA: {e}");
            return;
        }
    };
    let legacy_dir = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("CrosshairApp");
    match migrate_legacy(&legacy_dir, &appdata) {
        Ok(report) if report.presets > 0 => info!("旧版配置迁移完成：{} 个预设", report.presets),
        Ok(_) => {}
        Err(e) => warn!("旧版配置迁移失败: {e}"),
    }
    let store = match PresetStore::open(&appdata) {
        Ok(s) => s,
        Err(e) => {
            warn!("配置仓库打开失败: {e}");
            return;
        }
    };
    let store = Arc::new(Mutex::new(store));
    info!("当前预设：{}", store.lock().active_name());

    // ---- 覆盖层 ----
    let (overlay, overlay_thread) = crate::overlay::start();

    // ---- 共享状态 ----
    let initial_preset = Arc::new(store.lock().get_active().clone());
    let shared: Arc<RwLock<SharedPreset>> = Arc::new(RwLock::new(SharedPreset {
        version: 1,
        preset: initial_preset.clone(),
    }));
    let gamepad_cfg: Arc<RwLock<RuntimeGamepadCfg>> =
        Arc::new(RwLock::new(RuntimeGamepadCfg::from_preset(&initial_preset)));

    VISIBLE_ATOMIC.store(true, Ordering::Relaxed);
    let mut state = MainState {
        store,
        overlay: overlay.clone(),
        hwnd: create_message_window(),
        tray: None,
        app: AppState { visible: true, ..Default::default() },
        shared,
        gamepad_cfg,
        fg_exe: String::new(),
        diag,
    };

    // ---- 托盘 ----
    if state.hwnd.is_invalid() {
        warn!("消息窗口创建失败：托盘/热键/IPC 不可用");
        show_message_box(
            "ACAJA 启动异常",
            "消息窗口创建失败：托盘、热键与设置同步将不可用。\n\n请重启程序；若反复出现请反馈崩溃日志。",
        );
    }
    let icon_path = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("app.ico")))
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    match Tray::add(state.hwnd, tray::TRAY_ID, &icon_path, "ACAJA") {
        Ok(tr) => {
            info!("托盘图标已创建");
            state.tray = Some(tr);
        }
        Err(e) => warn!("托盘创建失败: {e}"),
    }

    state.apply_hotkeys();

    let (fg_tx, fg_rx): (Sender<FgEvent>, Receiver<FgEvent>) = unbounded();
    let fg_hook = start_fg_watcher(fg_tx);
    if fg_hook.is_some() {
        info!("前台检测已启动（自动切预设）");
    }

    if let Err(e) = register_raw_mouse(state.hwnd) {
        warn!("Raw Input 注册失败: {e}");
    }

    let _gamepad_watcher = start_gamepad(state.gamepad_cfg.clone(), Some(state.hwnd.0 as isize));
    let gamepad_rx = _gamepad_watcher.events.clone();

    // 初始显示准星；非静默启动时自动打开设置工作室
    state.full_update();
    if !silent {
        spawn_or_focus_ui(diag);
    }
    info!("后台常驻就绪");

    // ---- 事件驱动主循环（零磁盘轮询，空闲完全睡眠） ----
    let mut caught_panics: u32 = 0;
    loop {
        let (exit_now, panicked) = run_message_iteration(&mut state);
        if panicked {
            caught_panics = caught_panics.saturating_add(1);
            report_caught_panic(caught_panics);
        } else {
            caught_panics = 0;
        }
        if exit_now {
            break;
        }

        // 消费托盘事件（来自 main_wnd_proc 的 WM_TRAYICON）
        let mut quit_by_tray = false;
        while let Ok(what) = tray_rx.try_recv() {
            if handle_tray_event(&mut state, what) {
                quit_by_tray = true;
                break;
            }
        }
        if quit_by_tray {
            break;
        }

        // 消费 IPC 消息（来自 main_wnd_proc 的 WM_COPYDATA）
        let mut quit_by_ipc = false;
        while let Ok((tag, payload)) = ipc_rx.try_recv() {
            match tag {
                IPC_TAG_PRESET => state.apply_ipc_preset(&payload),
                IPC_TAG_COMMAND => {
                    if state.apply_ipc_command(&payload) {
                        quit_by_ipc = true;
                        break;
                    }
                }
                _ => {}
            }
        }
        if quit_by_ipc {
            break;
        }

        // 消费前台窗口事件
        while let Ok(fg) = fg_rx.try_recv() {
            handle_fg_event(&mut state, fg);
        }

        // 消费手柄事件
        while let Ok(ev) = gamepad_rx.try_recv() {
            state.on_gamepad(ev);
        }

        // 完全阻塞等待系统消息（WM_COPYDATA / 热键 / 托盘 / RawInput / 手柄 WAKE 均立即唤醒）
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::MsgWaitForMultipleObjectsEx(
                None,
                250,
                windows::Win32::UI::WindowsAndMessaging::QS_ALLINPUT,
                windows::Win32::UI::WindowsAndMessaging::MWMO_INPUTAVAILABLE,
            );
        }
    }

    // ---- 清理 ----
    if let Some(h) = fg_hook {
        crate::system::foreground::stop_fg_watcher(h);
    }
    if let Some(mut tr) = state.tray.take() {
        tr.remove();
    }
    overlay.close();
    if let Some(t) = overlay_thread {
        let _ = t.join();
    }
    info!("ACAJA 后台已退出");
}
