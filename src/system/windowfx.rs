//! 窗口视觉材质（Win10/Win11 系统级毛玻璃 / Mica / 圆角 / 深色边框）。
//!
//! WebView2 开启透明背景（`with_transparent(true)` + `background_color(0,0,0,0)`）后，
//! 宿主窗口通过 DWM / `SetWindowCompositionAttribute` 提供系统桌面磨砂，
//! 网页透明处直接透出桌面磨砂，页内卡片再用 CSS `backdrop-filter` 做二级玻璃层次。

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, AtomicU8, Ordering};

use windows::Win32::Foundation::{BOOL, HWND};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWINDOWATTRIBUTE,
};
use windows::Win32::UI::Controls::MARGINS;

use crate::config::GlassMode;

// DWM 属性常量（windows-rs 0.58 未全部导出）
const DWMWA_USE_IMMERSIVE_DARK_MODE: i32 = 20;
const DWMWA_WINDOW_CORNER_PREFERENCE: i32 = 33;
const DWMWA_SYSTEMBACKDROP_TYPE: i32 = 38;

const DWMWCP_ROUND: i32 = 2;

const DWMSBT_NONE: i32 = 1;
const DWMSBT_MAINWINDOW: i32 = 2; // Mica
const DWMSBT_TRANSIENTWINDOW: i32 = 3; // Acrylic

// SetWindowCompositionAttribute（user32.dll 未公开导出，运行时 GetProcAddress 解析）
const WCA_ACCENT_POLICY: i32 = 19;
const ACCENT_DISABLED: i32 = 0;
const ACCENT_ENABLE_BLURBEHIND: i32 = 3;
const ACCENT_ENABLE_ACRYLICBLURBEHIND: i32 = 4;

#[repr(C)]
struct AccentPolicy {
    accent_state: i32,
    accent_flags: i32,
    gradient_color: u32, // AABBGGRR
    animation_id: i32,
}

#[repr(C)]
struct WindowCompositionAttributeData {
    attribute: i32,
    data: *mut c_void,
    size_of_data: usize,
}

type SetWca = unsafe extern "system" fn(HWND, *mut WindowCompositionAttributeData) -> BOOL;

fn resolve_set_wca() -> Option<SetWca> {
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    unsafe {
        let user32 = GetModuleHandleW(windows::core::w!("user32.dll")).ok()?;
        let proc = GetProcAddress(user32, windows::core::s!("SetWindowCompositionAttribute"))?;
        Some(std::mem::transmute(proc))
    }
}

/// 实际生效的系统材质
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlurKind {
    Acrylic,
    Mica,
    Aero,
    Transparent,
    None,
}

impl BlurKind {
    pub fn as_str(self) -> &'static str {
        match self {
            BlurKind::Acrylic => "acrylic",
            BlurKind::Mica => "mica",
            BlurKind::Aero => "aero",
            BlurKind::Transparent => "transparent",
            BlurKind::None => "none",
        }
    }
}

static HWND_CACHE: AtomicIsize = AtomicIsize::new(0);
static CURRENT_KIND: AtomicU8 = AtomicU8::new(0);

fn set_wca_accent(hwnd: HWND, state: i32, tint_abgr: u32) -> bool {
    let Some(set_wca) = resolve_set_wca() else {
        return false;
    };
    let mut policy = AccentPolicy {
        accent_state: state,
        accent_flags: if state != ACCENT_DISABLED { 2 } else { 0 },
        gradient_color: tint_abgr,
        animation_id: 0,
    };
    let mut data = WindowCompositionAttributeData {
        attribute: WCA_ACCENT_POLICY,
        data: &mut policy as *mut AccentPolicy as *mut c_void,
        size_of_data: std::mem::size_of::<AccentPolicy>(),
    };
    unsafe { set_wca(hwnd, &mut data).as_bool() }
}

fn set_dwm_chrome(hwnd: HWND) {
    unsafe {
        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(DWMWA_USE_IMMERSIVE_DARK_MODE),
            &dark as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let corner: i32 = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(DWMWA_WINDOW_CORNER_PREFERENCE),
            &corner as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

fn try_dwm_backdrop(hwnd: HWND, backdrop_type: i32) -> bool {
    unsafe {
        // 先关闭旧版 WCA 叠加，避免与 DWM 系统背板冲突
        let _ = set_wca_accent(hwnd, ACCENT_DISABLED, 0);
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(DWMWA_SYSTEMBACKDROP_TYPE),
            &backdrop_type as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        )
        .is_ok()
    }
}

fn clear_backdrop(hwnd: HWND) {
    unsafe {
        let _ = set_wca_accent(hwnd, ACCENT_DISABLED, 0);
        let none = DWMSBT_NONE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(DWMWA_SYSTEMBACKDROP_TYPE),
            &none as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

/// 应用窗口材质并返回实际生效结果（可在运行时反复切换）。
pub fn apply(hwnd: HWND, mode: GlassMode) -> BlurKind {
    HWND_CACHE.store(hwnd.0 as isize, Ordering::Relaxed);
    set_dwm_chrome(hwnd);

    let kind = match mode {
        GlassMode::Off => {
            clear_backdrop(hwnd);
            BlurKind::None
        }
        GlassMode::Transparent => {
            clear_backdrop(hwnd);
            BlurKind::Transparent
        }
        GlassMode::Mica => {
            if try_dwm_backdrop(hwnd, DWMSBT_MAINWINDOW) {
                BlurKind::Mica
            } else {
                BlurKind::None
            }
        }
        GlassMode::Backdrop => {
            if try_dwm_backdrop(hwnd, DWMSBT_TRANSIENTWINDOW) {
                BlurKind::Acrylic
            } else {
                BlurKind::None
            }
        }
        GlassMode::Acrylic => {
            // Win11 优先官方 DWM Acrylic 背板（不卡拖动）；Win10 回退 WCA Acrylic
            if try_dwm_backdrop(hwnd, DWMSBT_TRANSIENTWINDOW) {
                BlurKind::Acrylic
            } else if set_wca_accent(hwnd, ACCENT_ENABLE_ACRYLICBLURBEHIND, 0xCC_12_0D_0B) {
                BlurKind::Acrylic
            } else if set_wca_accent(hwnd, ACCENT_ENABLE_BLURBEHIND, 0) {
                BlurKind::Aero
            } else {
                BlurKind::None
            }
        }
        GlassMode::Auto => {
            // 自动：Win11 官方 Acrylic 背板 → Mica → Win10 WCA Acrylic → Aero
            if try_dwm_backdrop(hwnd, DWMSBT_TRANSIENTWINDOW) {
                BlurKind::Acrylic
            } else if try_dwm_backdrop(hwnd, DWMSBT_MAINWINDOW) {
                BlurKind::Mica
            } else if set_wca_accent(hwnd, ACCENT_ENABLE_ACRYLICBLURBEHIND, 0xCC_12_0D_0B) {
                BlurKind::Acrylic
            } else if set_wca_accent(hwnd, ACCENT_ENABLE_BLURBEHIND, 0) {
                BlurKind::Aero
            } else {
                BlurKind::None
            }
        }
    };

    let code = match kind {
        BlurKind::None => 0,
        BlurKind::Acrylic => 1,
        BlurKind::Mica => 2,
        BlurKind::Aero => 3,
        BlurKind::Transparent => 4,
    };
    CURRENT_KIND.store(code, Ordering::Relaxed);
    log::info!("窗口材质: mode={mode:?} -> active={kind:?}");
    kind
}

/// 运行时切换缓存窗口的材质
pub fn reapply(mode: GlassMode) -> BlurKind {
    let h = HWND_CACHE.load(Ordering::Relaxed);
    if h == 0 {
        return BlurKind::None;
    }
    apply(HWND(h as *mut c_void), mode)
}

pub fn current() -> BlurKind {
    match CURRENT_KIND.load(Ordering::Relaxed) {
        1 => BlurKind::Acrylic,
        2 => BlurKind::Mica,
        3 => BlurKind::Aero,
        4 => BlurKind::Transparent,
        _ => BlurKind::None,
    }
}
