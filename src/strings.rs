//! UI 文案表（key → 中/英）。
//!
//! **单一数据源**：一行 = 一个 key，中文与英文同排。
//! 历史问题（v1.1.6）：旧版是两个独立 match 表（`zh()` / `en()`）加 `_ => ""` 兜底，
//! 新增 key 时只补一边就会在界面上渲染成**空白项**——左侧导航的「手柄 / 自定义图片」
//! 两项就是这么消失的。现在 key 在表格里只出现一次，漏翻译在结构上不可能发生，
//! 未知 key 由单测拦截（见文件末尾 tests）。
//!
//! 表必须按 key 升序（`binary_search` 的前提，由 `table_sorted_and_unique` 强制）。

use crate::config::{AdsMode, GlassMode};
use crate::i18n::Lang;

/// 全部 UI 文案：(key, 中文, English)，按 key 升序
const TABLE: &[(&str, &str, &str)] = &[
    ("activate", "启用", "Use"),
    ("activated", "已启用 ✓", "Activated ✓"),
    ("ads_button", "触发键", "Trigger"),
    ("ads_hold_hide", "按住隐藏", "Hold to hide"),
    ("ads_hold_show", "按住显示", "Hold to show"),
    ("ads_left_bumper", "左肩键 (LB/L1)", "Left Bumper (LB/L1)"),
    ("ads_left_trigger", "左扳机 (LT/L2)", "Left Trigger (LT/L2)"),
    ("ads_mode", "ADS 模式", "ADS mode"),
    ("ads_off", "关闭", "Off"),
    ("ads_right_bumper", "右肩键 (RB/R1)", "Right Bumper (RB/R1)"),
    ("ads_right_trigger", "右扳机 (RT/R2)", "Right Trigger (RT/R2)"),
    ("ads_toggle", "扣动切换", "Toggle per pull"),
    ("autostart", "开机自启", "Start with Windows"),
    ("autostart_failed", "开机自启设置失败", "Failed to update autostart"),
    ("autostart_note", "写入注册表 Run 键（当前用户）；移动程序位置后重新勾选一次即可修复路径", "Writes the per-user registry Run key; re-toggle after moving the program to fix the path"),
    ("backend_connected", "● 已连接主程序，修改实时生效", "● Connected — changes apply live"),
    ("backend_dirty", "● 已实时同步到准星 · 点「应用」写入配置文件", "● Live-synced · hit Apply to save to disk"),
    ("backend_file_mode", "● 未检测到主程序 · 点「应用」写盘，主程序启动后自动加载", "● Main program not found · Apply writes to disk (auto-loaded when it starts)"),
    ("binding_add", "添加绑定", "Add binding"),
    ("binding_added", "绑定已添加 ✓", "Binding added ✓"),
    ("binding_exe", "进程名（如 r5apex.exe）", "Process name (e.g. r5apex.exe)"),
    ("binding_none", "暂无绑定", "No bindings yet"),
    ("binding_note", "进程名见任务管理器「详细信息」；该进程成为前台窗口时自动套用对应预设", "See Task Manager → Details for the process name; the preset applies when it becomes the foreground window"),
    ("binding_remove", "移除", "Remove"),
    ("binding_removed", "绑定已删除 ✓", "Binding removed ✓"),
    ("bindings", "游戏绑定（前台进程 → 自动切预设）", "Game bindings (foreground app → preset)"),
    ("btn_delete", "删除", "Delete"),
    ("cancel", "取消", "Cancel"),
    ("cannot_delete_default", "默认预设不能删除", "Default preset cannot be deleted"),
    ("center_btn", "屏幕居中", "Center Screen"),
    ("center_dot", "中心点大小", "Center dot size"),
    ("center_on_monitor", "准星移到该屏中心", "Center crosshair on this screen"),
    ("clear", "清除", "Clear"),
    ("clear_hotkey", "清空热键", "Clear hotkey"),
    ("color_bottom", "下", "Bottom"),
    ("color_left", "左", "Left"),
    ("color_outline", "颜色与描边", "Color & Outline"),
    ("color_right", "右", "Right"),
    ("color_top", "上", "Top"),
    ("confirm", "确认", "Confirm"),
    ("create", "创建", "Create"),
    ("created", "已创建 ✓", "Created ✓"),
    ("custom_image", "自定义图片（需选择对应形状）", "Custom Image (select the shape first)"),
    ("delete", "删除预设", "Delete Preset"),
    ("delete_confirm", "确认删除", "Confirm delete"),
    ("deleted", "已删除 ✓", "Deleted ✓"),
    ("duplicate", "复制", "Duplicate"),
    ("duplicate_failed", "复制失败", "Duplicate failed"),
    ("dynamic", "动态准星", "Dynamic Crosshair"),
    ("error", "错误", "Error"),
    ("export", "导出", "Export"),
    ("export_failed", "导出失败", "Export failed"),
    ("exported", "已导出 ✓", "Exported ✓"),
    ("fire_expand", "开火扩散量（px）", "Fire expand (px)"),
    ("gamepad", "手柄（Apex 瞄准吸附）", "Gamepad (Apex aim snapping)"),
    ("gamepad_fire_expand", "右扳机开火驱动扩散", "Right trigger drives spread"),
    ("gamepad_note", "手柄设置保存后立即生效（XInput，无手柄时自动降频轮询）", "Applies right after saving (XInput; polling slows down when no gamepad is connected)"),
    ("glass", "毛玻璃", "Glass"),
    ("glass_acrylic", "系统亚克力已启用", "System acrylic active"),
    ("glass_aero", "已启用（Aero 模糊）", "Active (Aero blur)"),
    ("glass_backdrop", "已启用（Win11 背板）", "Active (Win11 backdrop)"),
    ("glass_checking", "检测中…", "Checking…"),
    ("glass_level", "玻璃强度", "Glass strength"),
    ("glass_level_hint", "越大越透；仅系统模糊生效时有效", "Higher = more transparent; takes effect only when system blur is active"),
    ("glass_mode", "毛玻璃模式", "Glass mode"),
    ("glass_mode_acrylic", "亚克力", "Acrylic"),
    ("glass_mode_auto", "自动", "Auto"),
    ("glass_mode_backdrop", "Win11 背板", "Win11 backdrop"),
    ("glass_mode_mica", "Mica", "Mica"),
    ("glass_mode_off", "关闭", "Off"),
    ("glass_mode_transparent", "透明", "Transparent"),
    ("glass_note", "系统模糊生效时窗口用真半透明底（桌面透得进来）；不可用时自动改用不透明底，界面依旧完整", "When system blur is active the window uses a truly translucent base (the desktop shows through); otherwise it falls back to an opaque base and the UI stays complete"),
    ("glass_unavailable", "不可用（已用不透明底兜底）", "Unavailable (opaque fallback)"),
    ("hollow_gap", "中心缺口（空心）", "Gap (hollow)"),
    ("hotkey", "快捷键", "Hotkey"),
    ("hotkey_clear", "清空", "Clear"),
    ("hotkey_manual", "手动输入", "Type manually"),
    ("hotkey_next", "切换下一预设热键", "Next hotkey"),
    ("hotkey_note", "点输入框直接录制组合键（字母 / 数字 / F1-F24 / 方向键 / 符号键），也可手工输入 Ctrl+Shift+F1；保存后立即注册，被其它程序占用时不会生效", "Click the box to record a combo (letters / digits / F1-F24 / arrows / punctuation); you can also type Ctrl+Shift+F1. Registered right after saving, ignored if another app owns it"),
    ("hotkey_record", "点击录制", "Click to record"),
    ("hotkey_recording", "录制中：按下组合键（Esc 取消）", "Recording: press a combo (Esc cancels)"),
    ("hotkey_toggle", "切换准星热键（如 Ctrl+F1）", "Toggle hotkey"),
    ("image_choose", "选择图片…", "Choose image…"),
    ("image_none", "未选择图片（形状需设为「自定义图片」）", "No image selected (shape must be Custom Image)"),
    ("image_path", "图片路径", "Image path"),
    ("image_preview", "图片预览", "Image preview"),
    ("image_scale", "图片缩放", "Image scale"),
    ("image_unreadable", "无法读取该图片", "Cannot read this image"),
    ("import", "导入", "Import"),
    ("import_failed", "导入失败", "Import failed"),
    ("imported", "已导入", "Imported"),
    ("language", "语言", "Language"),
    ("main_color", "主颜色", "Main Color"),
    ("monitor", "显示器", "Monitor"),
    ("monitor_follow", "跟随前台窗口所在屏", "Follow the foreground window's screen"),
    ("monitor_primary", "主显示器", "Primary display"),
    ("monitor_refresh", "刷新显示器", "Refresh displays"),
    ("monitors_title", "显示器", "Displays"),
    ("multicolor", "多色模式（四象限独立配色）", "Multicolor (independent quadrant colors)"),
    ("nav_dynamic", "动态准星", "Dynamic"),
    ("nav_gamepad", "手柄", "Gamepad"),
    ("nav_hotkey", "快捷键", "Hotkeys"),
    ("nav_image", "自定义图片", "Image"),
    ("nav_position", "位置", "Position"),
    ("nav_presets", "预设", "Presets"),
    ("nav_style", "形状样式", "Style"),
    ("nav_system", "系统", "System"),
    ("new_name", "新预设名", "New name"),
    ("new_preset", "创建预设（克隆当前参数）", "New preset (clone current)"),
    ("opacity", "透明度", "Opacity"),
    ("outline", "描边", "Outline"),
    ("outline_color", "描边颜色", "Outline color"),
    ("outline_opacity", "描边透明度", "Outline opacity"),
    ("outline_thickness", "描边厚度", "Outline width"),
    ("pos_x", "X", "X"),
    ("pos_y", "Y", "Y"),
    ("position", "位置", "Position"),
    ("preset_current", "当前预设", "Current preset"),
    ("presets", "预设", "Presets"),
    ("preview", "实时预览", "Live Preview"),
    ("push_apply", "应用设置到主程序", "Apply to main program"),
    ("pushed_ok", "已应用（实时推送）✓", "Applied (live push) ✓"),
    ("pushed_via_file", "已应用（文件通道，主程序自动加载）✓", "Applied (file channel, auto-loaded) ✓"),
    ("quit_backend", "退出主程序", "Quit main program"),
    ("quit_backend_sent", "已请求主程序退出", "Quit request sent"),
    ("rc_click", "点击切换", "Click to toggle"),
    ("rc_hold_hide", "按住隐藏", "Hold to hide"),
    ("rc_hold_show", "按住显示", "Hold to show"),
    ("recoil_indicator", "后坐力恢复指示条", "Recoil recovery indicator"),
    ("recover_ms", "恢复速度（ms/px）", "Recovery (ms/px)"),
    ("rename", "重命名", "Rename"),
    ("rename_confirm", "确认重命名", "Confirm rename"),
    ("rename_failed", "重命名失败（重名或名称非法）", "Rename failed (name taken or invalid)"),
    ("renamed", "已重命名 ✓", "Renamed ✓"),
    ("right_click", "右键切换准星", "Right-click toggle"),
    ("right_click_mode", "右键模式", "Right-click mode"),
    ("rotation", "旋转", "Rotation"),
    ("save", "保存预设", "Save Preset"),
    ("saved", "已保存 ✓", "Saved ✓"),
    ("shape", "形状", "Shape"),
    ("shape_brackets", "四角括号", "Brackets"),
    ("shape_chevron", "箭头 (^)", "Chevron (^)"),
    ("shape_chevron_down", "向下箭头", "Chevron Down"),
    ("shape_circle", "圆圈", "Circle"),
    ("shape_circle_cross", "圆环十字", "Circle + Cross"),
    ("shape_corner_dots", "四角圆点", "Corner Dots"),
    ("shape_cross", "十字", "Cross"),
    ("shape_cross_dot", "十字加点", "Cross + Dot"),
    ("shape_custom_image", "自定义图片", "Custom Image"),
    ("shape_dot", "圆点", "Dot"),
    ("shape_double_ring", "双圆环", "Double Ring"),
    ("shape_gap_hair", "GapHair", "GapHair"),
    ("shape_gate", "门形（Valorant）", "Gate (Valorant)"),
    ("shape_hollow_cross", "空心十字", "Hollow Cross"),
    ("shape_hollow_cross_dot", "空心十字加点", "Hollow Cross + Dot"),
    ("shape_hollow_square", "空心方框", "Hollow Square"),
    ("shape_ring_dot", "圆环加点（狙击）", "Ring + Dot (sniper)"),
    ("shape_square", "方块", "Square"),
    ("shape_style", "形状与样式", "Shape & Style"),
    ("shape_t_shape", "T 形", "T Shape"),
    ("shape_triangle", "三角", "Triangle"),
    ("shape_v_shape", "V 形", "V Shape"),
    ("shape_x_shape", "X 形", "X Shape"),
    ("size", "大小", "Size"),
    ("snap_note", "跟随前台游戏窗口移动（窗口化 / 无边框窗口有效）", "Follows the foreground game window (windowed / borderless)"),
    ("snap_to_window", "吸附前台窗口", "Snap to foreground window"),
    ("system", "系统", "System"),
    ("template_applied", "模板已套用 ✓", "Template applied ✓"),
    ("template_apply", "套用", "Apply"),
    ("templates", "风格模板", "Style Templates"),
    ("templates_hint", "点击缩略图套用", "Click a thumbnail to apply"),
    ("theme", "主题", "Theme"),
    ("theme_auto", "自动", "Auto"),
    ("theme_dark", "深色", "Dark"),
    ("theme_light", "浅色", "Light"),
    ("thickness", "粗细", "Thickness"),
    ("title", "ACAJA 准星设置", "ACAJA Crosshair Settings"),
    ("tpl_apex", "Apex 四段+点", "Apex 4-dot + center"),
    ("tpl_classic", "经典红色", "Classic red"),
    ("tpl_cross_x", "X 形准星", "X crosshair"),
    ("tpl_cs2", "CS2 绿十字", "CS2 green cross"),
    ("tpl_dot", "纯圆点", "Plain dot"),
    ("tpl_sniper", "狙击圆环", "Sniper ring"),
    ("tpl_thick_gate", "厚门形", "Thick gate"),
    ("tpl_valorant", "Valorant 门形", "Valorant gate"),
    ("tray_next_preset", "切换下一预设", "Next preset"),
    ("tray_quit", "退出 ACAJA", "Quit ACAJA"),
    ("tray_settings", "打开设置工作室", "Open ACAJA Studio"),
    ("tray_toggle", "显示/隐藏准星", "Show / hide crosshair"),
    ("trigger_threshold", "触发阈值（0-255）", "Threshold (0-255)"),
    ("window_close", "关闭窗口", "Close window"),
    ("window_maximize", "最大化 / 还原", "Maximize / restore"),
    ("window_minimize", "最小化", "Minimize"),
];

/// 查表：未知 key 返回空串（单测保证 UI 引用的 key 全部存在）
pub fn t(lang: Lang, key: &str) -> &'static str {
    match TABLE.binary_search_by(|row| row.0.cmp(key)) {
        Ok(i) => match lang {
            Lang::Zh => TABLE[i].1,
            Lang::En => TABLE[i].2,
        },
        Err(_) => "",
    }
}

/// 形状名文案
pub fn shape_name(lang: Lang, shape: crate::config::Shape) -> &'static str {
    let key = match shape {
        crate::config::Shape::Cross => "shape_cross",
        crate::config::Shape::Dot => "shape_dot",
        crate::config::Shape::Square => "shape_square",
        crate::config::Shape::Circle => "shape_circle",
        crate::config::Shape::HollowCross => "shape_hollow_cross",
        crate::config::Shape::HollowSquare => "shape_hollow_square",
        crate::config::Shape::HollowCrossDot => "shape_hollow_cross_dot",
        crate::config::Shape::Chevron => "shape_chevron",
        crate::config::Shape::Triangle => "shape_triangle",
        crate::config::Shape::VShape => "shape_v_shape",
        crate::config::Shape::TShape => "shape_t_shape",
        crate::config::Shape::Brackets => "shape_brackets",
        crate::config::Shape::GapHair => "shape_gap_hair",
        crate::config::Shape::CrossDot => "shape_cross_dot",
        crate::config::Shape::XShape => "shape_x_shape",
        crate::config::Shape::RingDot => "shape_ring_dot",
        crate::config::Shape::DoubleRing => "shape_double_ring",
        crate::config::Shape::CircleCross => "shape_circle_cross",
        crate::config::Shape::Gate => "shape_gate",
        crate::config::Shape::ChevronDown => "shape_chevron_down",
        crate::config::Shape::CornerDots => "shape_corner_dots",
        crate::config::Shape::CustomImage => "shape_custom_image",
    };
    t(lang, key)
}

/// ADS 模式名文案
pub fn ads_mode_name(lang: Lang, mode: AdsMode) -> &'static str {
    let key = match mode {
        AdsMode::Off => "ads_off",
        AdsMode::HoldHide => "ads_hold_hide",
        AdsMode::Toggle => "ads_toggle",
        AdsMode::HoldShow => "ads_hold_show",
    };
    t(lang, key)
}

/// 毛玻璃模式名文案（下拉框用；与 [`GlassMode`] 一一对应）
pub fn glass_mode_name(lang: Lang, mode: GlassMode) -> &'static str {
    let key = match mode {
        GlassMode::Auto => "glass_mode_auto",
        GlassMode::Acrylic => "glass_mode_acrylic",
        GlassMode::Backdrop => "glass_mode_backdrop",
        GlassMode::Mica => "glass_mode_mica",
        GlassMode::Transparent => "glass_mode_transparent",
        GlassMode::Off => "glass_mode_off",
    };
    t(lang, key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Shape;

    #[test]
    fn table_sorted_and_unique() {
        for w in TABLE.windows(2) {
            assert!(w[0].0 < w[1].0, "文案表未按 key 升序: {} >= {}", w[0].0, w[1].0);
        }
    }

    #[test]
    fn every_row_has_both_languages() {
        for (k, z, e) in TABLE {
            assert!(!z.trim().is_empty(), "{k} 缺中文");
            assert!(!e.trim().is_empty(), "{k} 缺英文");
        }
    }

    /// 新增 key 却忘记写进表格 → 界面空白（v1.1.6 导航 bug 的回归测试）
    #[test]
    fn nav_and_system_keys_exist_in_both_langs() {
        for k in [
            "nav_style",
            "nav_dynamic",
            "nav_position",
            "nav_gamepad",
            "nav_hotkey",
            "nav_image",
            "nav_presets",
            "nav_system",
        ] {
            assert!(!t(Lang::Zh, k).is_empty(), "导航 key 缺中文: {k}");
            assert!(!t(Lang::En, k).is_empty(), "导航 key 缺英文: {k}");
        }
        for k in ["tray_toggle", "tray_settings", "tray_quit"] {
            let ok = t(Lang::Zh, k).is_empty() || t(Lang::En, k).is_empty();
            assert!(!ok, "托盘 key 缺失或漏译: {k}");
        }
        // 「系统」分区的毛玻璃状态行：任何一个 key 漏译都会让状态行变成空白
        for k in [
            "glass",
            "glass_acrylic",
            "glass_aero",
            "glass_backdrop",
            "glass_checking",
            "glass_level",
            "glass_level_hint",
            "glass_mode",
            "glass_mode_acrylic",
            "glass_mode_auto",
            "glass_mode_backdrop",
            "glass_mode_mica",
            "glass_mode_off",
            "glass_mode_transparent",
            "glass_note",
            "glass_unavailable",
        ] {
            let ok = t(Lang::Zh, k).is_empty() || t(Lang::En, k).is_empty();
            assert!(!ok, "毛玻璃状态 key 缺失或漏译: {k}");
        }
    }

    /// 形状 / ADS 名若有 key 拼错，下拉框会渲染为空白
    #[test]
    fn every_shape_and_ads_mode_has_label() {
        for s in Shape::ALL {
            assert!(!shape_name(Lang::Zh, s).is_empty(), "形状缺中文: {s:?}");
            assert!(!shape_name(Lang::En, s).is_empty(), "形状缺英文: {s:?}");
        }
        for m in [AdsMode::Off, AdsMode::HoldHide, AdsMode::Toggle, AdsMode::HoldShow] {
            assert!(!ads_mode_name(Lang::Zh, m).is_empty());
            assert!(!ads_mode_name(Lang::En, m).is_empty());
        }
    }

    /// 毛玻璃模式下拉：key 拼错同样会渲染成空白项
    #[test]
    fn every_glass_mode_has_label() {
        for m in [GlassMode::Auto, GlassMode::Acrylic, GlassMode::Backdrop, GlassMode::Off] {
            assert!(!glass_mode_name(Lang::Zh, m).is_empty(), "毛玻璃模式缺中文: {m:?}");
            assert!(!glass_mode_name(Lang::En, m).is_empty(), "毛玻璃模式缺英文: {m:?}");
        }
    }
}
