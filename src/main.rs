//! ACAJA 唯一可执行文件入口（v2.0.0 单 exe 透明双模式架构）。
//!
//! 用户只需下载一个 `ACAJA.exe`：
//! - 直接运行（默认）：后台常驻模式（Direct2D 覆盖层 + 托盘 + 热键 + 输入，~15MB，不加载 WebView）；
//!   若未传 `--silent`，自动拉起设置工作室窗口；若已在运行，则直接置顶聚焦设置工作室窗口。
//! - `--silent` / `--minimized`：静默驻留托盘并显示准星（用于开机自启，不弹设置窗口）。
//! - `--ui`：内部自动拉起的设置工作室子进程（内嵌 WebView2，关闭窗口即彻底释放全部 UI/GPU 内存）。
//! - `--diag`：启用诊断日志（写入 `%APPDATA%/ACAJACrosshair/`）。
//! - `--standalone`：仅配合 `--ui`，开发调试时允许无后台单独打开界面。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let is_ui = args.iter().any(|a| a == "--ui");
    let silent = args.iter().any(|a| a == "--silent" || a == "--minimized");
    let diag = args.iter().any(|a| a == "--diag");
    let standalone = args.iter().any(|a| a == "--standalone");

    if is_ui {
        #[cfg(windows)]
        acaja::ui::run(diag, standalone);
        #[cfg(not(windows))]
        let _ = (diag, standalone);
    } else {
        acaja::backend::run(silent, diag);
    }
}
