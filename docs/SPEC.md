# Light Island — v2.1.0 Technical Specification

* **Target Platform:** Windows 11 x64 (`LightIsland.exe`), pure Rust (`edition = "2024"`, `windows 0.62`, `tiny-skia 0.12`, `serde_json`).
* **Design Reference:** [DESIGN_LOCK.md](DESIGN_LOCK.md) & [assets/icons/svg/](../assets/icons/svg/play.svg).
* **Rendering Architecture:** Direct-in-memory premultiplied BGRA `CreateDIBSection` surface (`UpdateLayeredWindowIndirect` with `prcDirty` + position-only `UpdateLayeredWindow`), zero D3D11/D2D/WebView2 runtime overhead, keeping `.exe` and private memory footprint `<= 10 MB`.

## Architecture & Modules

1. **`src/config.rs`**
   * Atomic `settings.json` persistence (`CONFIG_SCHEMA_VERSION = 3`, BOM-safe loader) in `%LOCALAPPDATA%\LightIsland\`.
   * Stores `DockPosition`, `monitor_device`, `drag_locked`, `idle_show_clock`, `idle_show_seconds`, `auto_hide_fullscreen`, `EqColorMode` (`Silver` default / `Adaptive` / `Rgb`), `FontPreset` (`SegoeVariable` default / `Inter` / `CascadiaMono`), `focus_minutes`, `shelf_paths`, and `QuickAppEntry` list.

2. **`src/services/`**
   * `arbiter.rs`: Crit-damped spring state machine (`expand_spring`, `geom_w`, `geom_h`, `geom_r`, `screen_x`, `screen_y`, `vol_expand_spring`, `vol_wave_springs`). Transitions between `Hidden`, `Idle`, `Compact`, `Split`, `VolumeHud`, `Notification`, and `Expanded`.
   * `calendar.rs`: Pure integer Gregorian math (`days_from_civil`, `build_calendar_snapshot`, static `day_label`) powering the Home date pill, 7-day Monday-first strip, and inline `7x6` month calendar grid.
   * `notes.rs`: BOM-safe persistent To-Do checklist (`NotesStore`) shared across Home inline rows and the Notes/Clipboard tab.
   * `timer.rs`, `shelf.rs`, `clipboard.rs`: Focus timer & stopwatch, drag-and-drop file shelf, and secret-format-filtered clipboard history.

3. **`src/sensors/`**
   * `media.rs`: WinRT SMTC controller with cover art LRU cache (`Arc<CoverArt>`).
   * `audio.rs`: Windows CoreAudio master volume/mute, per-app `IAudioSessionControl2` mixer, and real WASAPI Loopback 6-band spectrum analyzer (`set_loopback_active` gated to active/visible playback).
   * `battery.rs`, `notifications.rs`: Bluetooth/PnP/XInput battery telemetry and Windows notification database tail watcher.

4. **`src/ui/`**
   * `fonts.rs`: DirectWrite font loader & grayscale alpha rasterizer (`GlyphAlphaRenderer` with inline ellipsis `DrawInlineObject` support), supporting variable optical axes (`wght`, `opsz`), `-0.025em` display tracking, tabular numerals (`tnum`), and Cyrillic fallback.
   * `icons.rs` & `icons_data.rs`: 45 static SVG vector glyphs on a normalized `24x24` grid compiled via `scripts/gen_icons.py`.
   * `renderer.rs`: Single-pass analytic SDF graphite chassis + silver specular rim, `CornerStripCache`, monochrome surfaces, WCAG AA text contrast, and 7-tab expanded UI (`Home`, `NowPlaying`, `Devices`, `Focus`, `Shelf`, `Notes`, `Settings`).

5. **`src/platform/`**
   * `window.rs`: Frameless `WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE` Win32 message loop with high-resolution waitable timer synced to live display refresh (`144 / 240 / 360 Hz` QPC deadline scheduler), magnetic edge drag/snap, and `Ctrl+Alt+H` global hotkey.
   * `monitors.rs`, `apps.rs`, `screenshot.rs`, `autostart.rs`, `gamemode.rs`, `tray.rs`: Multi-monitor virtual desktop math, Win32 quick-app launching/icon extraction, interactive capture overlay, HKCU startup toggle, exclusive fullscreen auto-hide, and tray menu.
