//! 构建脚本：仅在 Windows 目标上嵌入资源（图标 / 版本信息 / Per-Monitor DPI manifest）。
//! 非 Windows 环境（如 Linux/macOS 交叉 cargo check）设 ACAJA_SKIP_WINRES=1 跳过。

fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    println!("cargo:rerun-if-env-changed=ACAJA_SKIP_WINRES");
    if std::env::var_os("ACAJA_SKIP_WINRES").is_some() {
        println!("cargo:warning=ACAJA_SKIP_WINRES: 跳过 winres 资源嵌入（仅类型检查）");
        return;
    }

    let mut res = winres::WindowsResource::new();
    res.set_icon("assets/icons/ACAJA.ico");

    let version = env!("CARGO_PKG_VERSION");
    let file_version = format!("{version}.0");
    res.set("FileDescription", "ACAJA - Windows crosshair overlay & studio");
    res.set("ProductName", "ACAJA");
    res.set("CompanyName", "ACAJA");
    res.set("LegalCopyright", "MIT License");
    res.set("OriginalFilename", "ACAJA.exe");
    res.set("FileVersion", &file_version);
    res.set("ProductVersion", &file_version);

    res.set_manifest(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <!-- Windows 10 / 11 -->
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
    </windowsSettings>
  </application>
</assembly>"#,
    );

    res.compile().expect("winres: embed icon/version/manifest failed");
}