# AGENTS.md — ACAJA 项目导航（新会话/新 Agent 先读本文件）

> 最后更新：2026-12-09（v2.0.0）
> 配套文档：`WORKLOG.md` = 开发日志；`README.md` / `README_CN.md` = 用户文档。

---

## 0. 一句话

ACAJA = Windows 准星覆盖工具。**Rust**（`windows-rs 0.58` + Direct2D + `tao 0.38` + `wry 0.58` WebView2），
**单一可执行文件 `ACAJA.exe`**（透明双模式）：默认启动后台常驻进程（~15MB，不初始化 WebView2），
按需自拉起 `ACAJA.exe --ui` 打开设置工作室，关闭窗口即彻底释放 UI/GPU 内存。

## 1. 架构速查

| 组件 | 文件 | 说明 |
|---|---|---|
| 统一入口 | `src/main.rs` | 根据 `--ui` / `--silent` / `--diag` / `--standalone` 分发到后台模式或工作室模式 |
| 后台常驻模式 | `src/backend.rs` | 单实例互斥体（二次双击自动发 `OpenUi` 唤起设置窗）→ 隐藏消息窗（`WndProc` 直接收 `WM_COPYDATA`）→ 托盘/热键/RawInput/前台钩子/手柄 → 事件驱动主循环（零磁盘轮询） |
| 工作室宿主 | `src/ui/mod.rs` | `tao` 无边框透明窗 + `wry` WebView2（数据目录在 `%APPDATA%/ACAJACrosshair/webview2`）+ 自定义协议 `acaja` 提供内嵌 `ui/*` + 类型化 JS↔Rust IPC 桥 + 缺运行时引导弹窗 |
| 工作室前端 | `ui/{index.html,styles.css,app.js,preview.js,i18n.js}` | 零构建依赖 ES 模块：克制现代工作室风、5 大分区 + 常驻实时舞台（4 背景 + 试射动画 + 1×/2×/4×）、HSV 调色盘、所见即所得自动保存 + 撤销栈、浏览器 Mock 预览 |
| 进程间通信 | `src/ipc.rs` | 统一 `WM_COPYDATA`（`IPC_TAG_PRESET` / `IPC_TAG_COMMAND` / `IPC_TAG_QUERY_VISIBLE`），在 `main_wnd_proc` 内同步拷贝处理，不再使用 `cmd.json` 或文件轮询 |
| 覆盖层渲染 | `src/overlay/{mod,shapes}.rs` | Direct2D 小窗口 + `UpdateLayeredWindow`；独立渲染线程（空闲阻塞 ≈0% CPU）；22 形状纯几何可单测 |
| 配置 | `src/config.rs` | `PresetStore`（每预设一个 JSON，原子写）、`AppConfig`（`app.json`）、旧版 CrossHairLIN 迁移、热键解析 |
| 运行时逻辑 | `src/state.rs` | ADS 状态机、预设轮换、位置解析（几何中心语义，单测覆盖） |
| 输入 | `src/input/{gamepad,raw_mouse}.rs` | XInput 轮询（动态配置 `Arc<RwLock<RuntimeGamepadCfg>>`）、RawInput 全局鼠标 |
| 系统层 | `src/system/{tray,hotkey,foreground,monitor,autostart,filedialog,windowfx}.rs` | 托盘（含下一预设与分隔线）、热键、前台检测 + 运行中窗口枚举、多显示器、静默自启（`--silent`）、原生文件对话框、Win10/11 DWM 材质 |
| 托盘/核心文案 | `src/strings.rs` | 中英文案表（按 key 升序，`binary_search`，单测防漏译） |

数据目录：`%APPDATA%/ACAJACrosshair/`（`app.json`、`presets/<名>.json`、`webview2/`、`acaja-crash.log`）。

## 2. 环境与验证

1. **本地 Windows 交叉类型检查**（快，约 2 秒）：
   ```sh
   ACAJA_SKIP_WINRES=1 cargo check --target x86_64-pc-windows-msvc --all-targets --message-format short
   ```
2. **前端浏览器实时视觉验证**：
   `ui/` 内置了无原生 IPC 时的 Mock 后端，启动静态服务器 `python3 -m http.server 8765 --directory ui` 即可在浏览器中完整调试视觉、交互、布局与响应式。
3. **主构建与单测通道 = GitHub Actions**（`.github/workflows/build.yml`，`windows-latest`：`cargo test --release` + `cargo build --release --bin acaja`）。
   打 tag `vX.Y.Z` 自动发布 Release（资产：`ACAJA.exe`、`ACAJA-vX.Y.Z-x64.zip`、`README.md`、`README_CN.md`）。
4. 不要提交 `Cargo.lock`（已在 `.gitignore`）。

## 3. 设计铁律

1. **单可执行文件分发**：只发布一个 `ACAJA.exe`，禁止拆出需要同目录放置的第二个 exe。
2. **后台常驻极致轻量**：默认模式绝不初始化 WebView2/UI 框架、不引入磁盘轮询线程、不加系统级键盘钩子；关闭设置窗口必须退出 `--ui` 子进程以彻底归还内存。
3. **不 panic / 可诊断**：发行版无控制台，崩溃钩子恒定写入 `acaja-crash.log`；所有可失败 Win32 调用显式处理。
4. **配置向后兼容**：所有配置字段均 `#[serde(default)]`，老版本 JSON 必须无缝加载。

## 4. 关键技术注意点

- **WM_COPYDATA 必须在 `WndProc` 内消费**：跨进程 `SendMessageTimeoutW` 属于非队列消息，`PeekMessageW` 不会将其返回到 `MSG` 结构体，必须在 `main_wnd_proc` 内立刻拷贝 `COPYDATASTRUCT` 字节并转发到通道。
- **WebView2 用户数据目录**：必须通过 `WebContext::new(Some(appdata_dir.join("webview2")))` 指定到 `%APPDATA%`，避免在 `ACAJA.exe` 旁边生成 `ACAJA.exe.WebView2` 或在只读目录（如 `Program Files`）启动失败。
- **DWM 材质**：`SetWindowCompositionAttribute` 为 `user32.dll` 未公开导出，必须通过 `GetProcAddress` 运行时解析（否则 CI 报 `LNK2019`）；Win11 优先官方 `DWMWA_SYSTEMBACKDROP_TYPE` + `DwmExtendFrameIntoClientArea(-1)`。
- **位置语义**：居中 = 显示器几何中心 `rect_center()`（非工作区 `work_center()`，避免受任务栏偏移影响）。
