# ACAJA — Crosshair Overlay for Windows

> [!NOTE]
> **Current version v2.0.0**: Single-executable architecture (download just **`ACAJA.exe`**) + redesigned embedded WebView2 Studio UI with WYSIWYG live sync and auto-save.

ACAJA is a lightweight Windows desktop crosshair overlay written in **Rust** (`windows-rs` + Direct2D + WebView2). Click-through, borderless-window friendly, and designed to stay out of your way while gaming.

> Maintainers: see [AGENTS.md](AGENTS.md) and [WORKLOG.md](WORKLOG.md).

## Highlights

| Area | ACAJA v2.0.0 |
|---|---|
| **Distribution** | **Single `ACAJA.exe`** — drop anywhere and double-click, no companion exe required |
| **Background Footprint** | ~15 MB resident Direct2D overlay + tray + input, ≈0% idle CPU |
| **Settings Studio** | Embedded WebView2 Studio UI; spawned on demand via `--ui` and fully released when closed |
| **Workflow** | **WYSIWYG**: every change syncs live to your desktop and auto-saves, with `Ctrl+Z` undo & quick reset |
| **Crosshairs** | **22 vector shapes**, 8 templates, full HSV color picker, 4-quadrant multicolor, outline, rotation, custom PNG/WebP images |
| **Integrations** | Dynamic fire spread, geometric multi-monitor centering, pixel D-pad nudge, hotkey recorder, XInput gamepad ADS, running-window game binding picker |

---

# 📖 User Guide

## 1. Download & Run
1. Download **`ACAJA.exe`** (or `ACAJA-v2.0.0-x64.zip`) from [Releases](https://github.com/Aacaja/ACAJACrosshair/releases).
2. Double-click `ACAJA.exe`: the desktop crosshair appears immediately along with the **ACAJA Studio** window and system tray icon.
3. Closing Studio keeps the crosshair running lightly in the tray. **Double-clicking `ACAJA.exe` again** (or right-clicking the tray icon) brings Studio straight back to the foreground.
4. Enabling **Start with Windows** launches silently with `--silent` (tray + crosshair active, no startup popup).

## 2. Studio Sections

A persistent **Live Stage** stays docked on the right (4 scene backgrounds: Dark Grid / Bright Snow / Tactical Sand / Checker, 1×/2×/4× zoom, click-to-test firing spread):

| Section | Features |
|---|---|
| **Design** | Vector / Custom Image switch, 22-shape gallery, HSV color picker + 4-quadrant colors, size/thickness/opacity/rotation/gap/center-dot/outline, 8 templates |
| **Motion & Pos** | Fire spread, recovery speed, recoil bar; multi-monitor selector, geometric centering, pixel nudge D-pad (Shift for ±10px), foreground window snap |
| **Controls** | Click-to-record global hotkeys (Toggle & Next Preset), right-click toggle modes, XInput gamepad ADS with interactive trigger/bumper diagram |
| **Profiles** | Live-thumbnail preset cards (create/clone/rename/delete/import/export) + running-window scanner for one-click per-game auto switching |
| **Preferences** | Silent Windows startup, Chinese/English toggle, live Windows DWM glass material (Auto / Acrylic / Mica / Transparent / Solid Obsidian) + translucency slider, Quit ACAJA |

## 3. Requirements & FAQ
- **OS**: Windows 10 / 11 (x64). WebView2 Runtime is built into Windows 11 and most Windows 10 systems (if missing on stripped installs, ACAJA prompts with the official Microsoft download link).
- **Hidden behind a game?** Switch the game to **Borderless Windowed** mode (exclusive fullscreen D3D cannot be overlaid by any external tool).
- **Diagnostics**: Run `ACAJA.exe --diag` to write logs under `%APPDATA%/ACAJACrosshair/`.

---

# Architecture (v2.0.0: Single-Exe Dual-Mode)

```text
ACAJA.exe (single binary)
├── default / --silent : Background host (~15 MB, never initializes WebView2)
│   ├── render thread  : Direct2D layered overlay (event-driven, ≈0% idle CPU)
│   ├── message thread : Win32 pump (WndProc WM_COPYDATA / tray / hotkeys / RawInput / foreground hook)
│   └── gamepad thread : XInput polling (auto low-power idle when unplugged)
└── --ui (self-spawned on demand) : ACAJA Studio (embedded WebView2 + DWM Acrylic/Mica, exited on close)
```
