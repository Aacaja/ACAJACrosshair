//! 单 exe 双模式进程间通信（WM_COPYDATA）。
//!
//! 架构（v2.0.0 单二进制透明双模式）：
//! - `acaja.exe`（默认）= 后台常驻进程（Direct2D 覆盖层 + 托盘 + 热键 + 输入，~15MB）
//! - `acaja.exe --ui` = 按需拉起的内嵌 WebView2 工作室进程（关闭即彻底释放内存）
//!
//! 所有通信均通过 `WM_COPYDATA` 在后台消息窗口的 `WndProc` 中同步接收并拷贝出负载，
//! 彻底告别旧版 `cmd.json` 与文件 mtime 轮询。

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowW, IsIconic, IsWindowVisible, SendMessageTimeoutW,
    SetForegroundWindow, ShowWindow, ASFW_ANY, SMTO_ABORTIFHUNG, SMTO_BLOCK, SW_RESTORE, SW_SHOW,
    WM_COPYDATA,
};

/// 后台进程隐藏消息窗口标题（FindWindow 依据）
pub const BACKEND_WINDOW_TITLE: &str = "ACAJABackend";

/// 设置工作室窗口标题（FindWindow 聚焦已有窗口用）
pub const UI_WINDOW_TITLE: &str = "ACAJA Studio";

/// 数据标记：实时预设 + 可见性同步
pub const IPC_TAG_PRESET: usize = 0xACAA_0001;
/// 数据标记：结构化控制命令（JSON）
pub const IPC_TAG_COMMAND: usize = 0xACAA_0002;
/// 数据标记：查询当前准星显隐状态（返回 1 = 可见，0 = 隐藏）
pub const IPC_TAG_QUERY_VISIBLE: usize = 0xACAA_0003;

/// 控制命令协议（UI / 二次启动实例 → 后台进程）
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum IpcCommand {
    /// 打开或聚焦设置工作室窗口
    OpenUi,
    /// 切换准星显隐
    ToggleVisible,
    /// 显式设置准星显隐
    SetVisible { visible: bool },
    /// 重新加载磁盘配置（预设 / app.json / 语言 / 游戏绑定变更后）
    ReloadStore,
    /// 切换激活指定预设
    ActivatePreset { name: String },
    /// 触发一次桌面准星开火扩散演示脉冲
    FireTest,
    /// 彻底退出后台进程（以及所有子窗口）
    Quit,
}

/// WM_COPYDATA 数据结构（布局与 Win32 COPYDATASTRUCT 一致）
#[repr(C)]
#[allow(non_snake_case)]
pub struct CopyDataStruct {
    pub dwData: usize,
    pub cbData: u32,
    pub lpData: *const std::ffi::c_void,
}

/// 查找后台消息窗口
pub fn find_backend() -> Option<HWND> {
    find_window_by_title(BACKEND_WINDOW_TITLE)
}

/// 查找已打开且可见的本程序设置工作室窗口（排除隐藏/正在销毁或同名浏览器标签）
pub fn find_ui_window() -> Option<HWND> {
    let hwnd = find_window_by_title(UI_WINDOW_TITLE)?;
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return None;
    }
    // 校验该窗口属于本程序自身，避免误匹配同名浏览器或编辑器窗口
    if let (Ok(self_exe), Some(win_exe)) = (
        std::env::current_exe(),
        crate::system::foreground::window_process_path(hwnd),
    ) {
        let self_name = self_exe
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let win_name = std::path::Path::new(&win_exe)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !self_name.is_empty() && self_name != win_name {
            return None;
        }
    }
    Some(hwnd)
}

fn find_window_by_title(title: &str) -> Option<HWND> {
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { FindWindowW(None, windows::core::PCWSTR(wide.as_ptr())).ok() }
}

/// 允许任意子进程抢占前台焦点（供拉起 `--ui` 前调用）
pub fn allow_child_foreground() {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
}

/// 尝试将已打开的设置工作室窗口还原并置顶聚焦；若窗口存在返回 true。
pub fn focus_ui_window() -> bool {
    let Some(hwnd) = find_ui_window() else {
        return false;
    };
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = SetForegroundWindow(hwnd);
    }
    true
}

/// 带超时的 WM_COPYDATA 同步发送，返回 (是否送达, 对端 WndProc 返回值)
pub fn send_raw_timeout(hwnd: HWND, tag: usize, payload: &str, timeout_ms: u32) -> (bool, usize) {
    let bytes = payload.as_bytes();
    let cds = CopyDataStruct {
        dwData: tag,
        cbData: bytes.len() as u32,
        lpData: bytes.as_ptr() as *const std::ffi::c_void,
    };
    let mut out: usize = 0;
    let res = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&cds as *const CopyDataStruct as isize),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            timeout_ms,
            Some(&mut out),
        )
    };
    (res.0 != 0, out)
}

/// 带超时的 JSON 负载发送（实时滑杆预览用）
pub fn send_json_timeout(hwnd: HWND, tag: usize, json: &str, timeout_ms: u32) -> bool {
    send_raw_timeout(hwnd, tag, json, timeout_ms).0
}

/// 发送结构化控制命令到后台进程
pub fn send_command(hwnd: HWND, cmd: &IpcCommand) -> bool {
    let Ok(json) = serde_json::to_string(cmd) else {
        return false;
    };
    if matches!(cmd, IpcCommand::OpenUi) {
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
    }
    send_json_timeout(hwnd, IPC_TAG_COMMAND, &json, 300)
}

/// 查询后台当前准星是否可见（后台未连接时返回 None）
pub fn query_visible(hwnd: HWND) -> Option<bool> {
    let (ok, out) = send_raw_timeout(hwnd, IPC_TAG_QUERY_VISIBLE, "", 200);
    if ok {
        Some(out != 0)
    } else {
        None
    }
}

/// 组装「预设+可见性」负载 JSON
pub fn preset_payload(preset: &crate::config::Preset, visible: Option<bool>) -> String {
    let value = match visible {
        Some(v) => serde_json::json!({
            "v": v,
            "p": serde_json::to_value(preset).unwrap_or(serde_json::Value::Null),
        }),
        None => serde_json::json!({
            "p": serde_json::to_value(preset).unwrap_or(serde_json::Value::Null),
        }),
    };
    value.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_roundtrip() {
        let p = crate::config::Preset::default();
        let json = preset_payload(&p, Some(true));
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["v"], true);
        let back: crate::config::Preset = serde_json::from_value(v["p"].clone()).unwrap();
        assert_eq!(back, p);
    }

    #[test]
    fn command_roundtrip() {
        let cmds = [
            IpcCommand::OpenUi,
            IpcCommand::ToggleVisible,
            IpcCommand::SetVisible { visible: false },
            IpcCommand::ReloadStore,
            IpcCommand::ActivatePreset { name: "apex".into() },
            IpcCommand::FireTest,
            IpcCommand::Quit,
        ];
        for c in cmds {
            let s = serde_json::to_string(&c).unwrap();
            let back: IpcCommand = serde_json::from_str(&s).unwrap();
            assert_eq!(back, c);
        }
    }
}