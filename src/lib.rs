//! ACAJA —— Windows 准星覆盖工具核心库（v2.0.0 单 exe 架构）
//!
//! - `backend`：后台常驻模式（Direct2D 覆盖层 + 托盘 + 热键 + RawInput + XInput），不初始化 UI 框架；
//! - `ui`：按需自拉起的内嵌 WebView2 工作室界面（`acaja.exe --ui`），关闭即释放全部内存；
//! - `ipc`：基于 `WM_COPYDATA`（WndProc 同步接收）的实时通信协议；
//! - `config`：预设 schema、原子 JSON 持久化、旧版迁移、热键解析；
//! - `overlay`：Direct2D 覆盖层渲染（22 形状纯几何在 `overlay::shapes`，可单测）；
//! - `input`：XInput 手柄 / RawInput 鼠标；
//! - `system`：前台检测、运行中应用枚举、托盘、全局热键、多显示器、开机静默自启、窗口材质、原生对话框；
//! - `state`：ADS 状态机、预设轮换、位置解析（纯逻辑、可单测）。

pub mod backend;
pub mod config;
pub mod i18n;
pub mod input;
pub mod ipc;
pub mod overlay;
pub mod state;
pub mod strings;
pub mod system;

#[cfg(windows)]
pub mod ui;

/// 品牌名（英文）
pub const APP_NAME: &str = "ACAJA";
/// 品牌名（中文展示）
pub const APP_NAME_CN: &str = "ACAJA 准星";
/// 版本号，与 Cargo.toml 保持一致
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 应用数据目录：`%APPDATA%/ACAJACrosshair`
pub fn appdata_dir() -> std::io::Result<std::path::PathBuf> {
    use std::path::PathBuf;
    let base = std::env::var("APPDATA")
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::NotFound, "APPDATA 未设置"))?;
    Ok(PathBuf::from(base).join("ACAJACrosshair"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brand_identity() {
        assert_eq!(APP_NAME, "ACAJA");
        assert!(!APP_NAME_CN.is_empty());
    }

    #[test]
    fn version_is_not_empty() {
        assert!(!VERSION.is_empty());
        assert_eq!(VERSION.split('.').count(), 3);
    }
}