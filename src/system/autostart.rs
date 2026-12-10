//! 开机自启（注册表 HKCU\...\Run）。
//!
//! v2.0 单 exe 架构：自启命令指向本程序自身并附加 `--silent`，
//! 开机后静默驻留托盘并直接显示准星，不弹出设置窗口打扰用户。

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
};

/// 生成开机自启命令行（带 `--silent` 静默驻留托盘）
pub fn autostart_command(exe: &std::path::Path) -> String {
    format!("\"{}\" --silent", exe.display())
}

/// 写入自启项；enabled=false 时删除。
pub fn set_autostart(enabled: bool, exe: &std::path::Path) -> windows::core::Result<()> {
    let key = open_run_key()?;

    if enabled {
        let cmd = autostart_command(exe);
        // UTF-16LE 字节 + 结尾 \0
        let mut bytes: Vec<u8> = Vec::new();
        for u in cmd.encode_utf16().chain(std::iter::once(0)) {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        let err = unsafe {
            RegSetValueExW(
                key,
                windows::core::w!("ACAJACrosshair"),
                0,
                REG_SZ,
                Some(&bytes),
            )
        };
        let _ = unsafe { RegCloseKey(key) };
        if err == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(windows::core::Error::from(err))
        }
    } else {
        let err = unsafe { RegDeleteValueW(key, windows::core::w!("ACAJACrosshair")) };
        let _ = unsafe { RegCloseKey(key) };
        // 值不存在也视为成功（ERROR_FILE_NOT_FOUND = 2）
        if err == ERROR_SUCCESS || err.0 == 2 {
            Ok(())
        } else {
            Err(windows::core::Error::from(err))
        }
    }
}

fn open_run_key() -> windows::core::Result<HKEY> {
    let mut key: HKEY = HKEY(std::ptr::null_mut());
    let err = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            windows::core::w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
    };
    if err == ERROR_SUCCESS {
        Ok(key)
    } else {
        Err(windows::core::Error::from(err))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_command_format() {
        let exe = std::path::Path::new(r"C:\Program Files\ACAJA\ACAJA.exe");
        let cmd = autostart_command(exe);
        assert_eq!(cmd, "\"C:\\Program Files\\ACAJA\\ACAJA.exe\" --silent");
        // UTF-16 字节流必须以 0 结尾（REG_SZ 要求）
        let mut bytes: Vec<u8> = Vec::new();
        for u in cmd.encode_utf16().chain(std::iter::once(0)) {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(bytes.len() % 2, 0);
        assert_eq!(&bytes[bytes.len() - 2..], &[0, 0]);
    }
}