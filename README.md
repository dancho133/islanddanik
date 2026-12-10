<p align="center">
  <img src="assets/logo/light-island-app.svg" width="112" height="112" alt="Light Island logo" />
</p>

<h1 align="center">Light Island</h1>

<p align="center">
  Featherweight pure-Rust <strong>Dynamic Island &amp; productivity overlay</strong> for Windows 11.<br/>
  <strong>1.7 MB</strong> single <code>.exe</code> &bull; <strong>~6.4 MB</strong> private RAM &bull; <strong>144 / 240 / 360 Hz</strong> QPC pacing &bull; <strong>Zero</strong> third-party DLLs.
</p>

<p align="center">
  <a href="https://github.com/dancho133/islanddanik/releases/tag/v2.3.0">
    <img src="https://img.shields.io/badge/Release-v2.3.0-F4F6FA?style=for-the-badge&labelColor=16181E" alt="Release v2.3.0" />
  </a>
  <a href="https://github.com/dancho133/islanddanik/actions/workflows/release.yml">
    <img src="https://img.shields.io/github/actions/workflow/status/dancho133/islanddanik/release.yml?branch=main&style=for-the-badge&label=CI%20Build&labelColor=16181E&color=D2D6DF" alt="GitHub Actions CI" />
  </a>
  <img src="https://img.shields.io/badge/Rust-%E2%89%A5%201.88-E8EAEE?style=for-the-badge&labelColor=16181E" alt="Rust >= 1.88" />
  <img src="https://img.shields.io/badge/Windows%2011-x64%20ULW-DCE0E8?style=for-the-badge&labelColor=16181E" alt="Windows 11 x64" />
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-MIT-B8C0CE?style=for-the-badge&labelColor=16181E" alt="MIT License" />
  </a>
</p>

<p align="center">
  <a href="https://github.com/dancho133/islanddanik/releases/tag/v2.3.0"><strong>Download LightIsland.exe (v2.3.0)</strong></a>
  &nbsp;&bull;&nbsp;
  <a href="https://light-island.vercel.app"><strong>Interactive Website</strong></a>
  &nbsp;&bull;&nbsp;
  <a href="#preview-gallery"><strong>Rendered Gallery</strong></a>
  &nbsp;&bull;&nbsp;
  <a href="#shortcuts--data-paths"><strong>Hotkeys</strong></a>
  &nbsp;&bull;&nbsp;
  <a href="#build--test"><strong>Build from Source</strong></a>
</p>

<br/>

<p align="center">
  <img src="assets/readme/hero-morph.svg" width="880" alt="Light Island v2.3.0 live animated morph across Idle Clock, Compact Equalizer, and 552x328 Expanded Home Hub" />
</p>

<p align="center">
  <img src="assets/readme/showcase-states.svg" width="880" alt="Light Island v2.3.0 animated metrics: 2.80 ms frame render, WASAPI equalizer & battery rings, and 6.5 MB idle footprint" />
</p>

---

## Preview Gallery

Real frames captured directly from the live v2.3.0 `tiny-skia` + DirectWrite compositor on both dark studio surfaces and pure `#FFFFFF` light backdrops:

<table>
  <tr>
    <td align="center" width="50%">
      <img src="assets/readme/preview-home.png" alt="Home Hub with 16:41 optical clock, To-Do checklist, and monochrome Quick Launch" width="100%" /><br/>
      <sub><strong>Expanded Home Hub (<code>552&times;328 DIP</code>)</strong> &mdash; Optical clock, To-Do checklist, Now Playing &amp; Quick Launch</sub>
    </td>
    <td align="center" width="50%">
      <img src="assets/readme/preview-calendar.png" alt="Inline 7x6 Month Calendar grid toggled from Monday, November 30 header" width="100%" /><br/>
      <sub><strong>Inline Month Calendar</strong> &mdash; Clickable <code>Monday, November 30</code> pill + Monday-first <code>7&times;6</code> grid</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="assets/readme/preview-settings.png" alt="Monochrome Settings tab with Dock edges, FontPreset, EqColorMode, and Autostart" width="100%" /><br/>
      <sub><strong>Monochrome Settings</strong> &mdash; Edge docking, <code>FontPreset</code>, <code>EqColorMode</code>, Fullscreen Hide &amp; Autostart</sub>
    </td>
    <td align="center" width="50%">
      <img src="assets/readme/preview-idle-white.png" alt="Idle optical clock pill composited over pure white background with uniform alpha and zero corner seam" width="100%" /><br/>
      <sub><strong>Pure <code>#FFFFFF</code> Light-Mode Audit</strong> &mdash; Uniform optical alpha (<code>241</code>) with zero corner seam or strip artifacts</sub>
    </td>
  </tr>
</table>

---

## Why Pure Rust + Direct `UpdateLayeredWindow`?

| Metric | Electron / WebView2 Overlays | Light Island v2.3.0 (Pure Rust) |
| :--- | :---: | :---: |
| **Executable size** | ~150–200+ MB + runtime helpers | **1.7 MB** CI (`1,298,944` bytes) / **1.26 MB** local MinGW |
| **Private RAM** | ~150–350+ MB | **6.50 MB** cold idle &bull; **8.79 MB** active warm (`PrivateMemorySize64`) |
| **Idle CPU** | 1–5% background renderer | **0.0%** when hidden or static Idle (`MsgWaitForMultipleObjectsEx`) |
| **Frame pacing** | Chromium vsync / IPC jitter | **2.83 ms** warm Expanded &bull; **3.30 ms** mid-transition (`< 6.94 ms` @ 144 Hz, `< 4.17 ms` @ 240 Hz) |
| **Dependencies** | Chromium / Node / GPU UMDs | Windows system DLLs only (**0** third-party DLLs) |
| **Focus safety** | Steals active game/editor focus | `WS_EX_NOACTIVATE` + `MA_NOACTIVATE` |

By rasterizing antialiased SDF geometry directly into a pre-allocated 32-bpp premultiplied DIB with `tiny-skia` and DirectWrite (`DrawInlineObject` ellipsis truncation + grayscale glyph cache) and committing frames via `UpdateLayeredWindow(ULW_ALPHA)`, Light Island delivers crisp squircles, Bayer-dithered monochrome graphite gradients, and seamless click-through transparency without mapping ~38 MB of GPU vendor user-mode drivers into memory.

---

## Highlights (v2.3.0)

* **Native 144 / 240 / 360 Hz Frame Pacing &amp; Zero-Shake Cross-Monitor Drag:** Non-starving QPC deadline scheduler synchronized to live refresh rate (`DwmGetCompositionTimingInfo` + `EnumDisplaySettingsW`), critically damped screen-space springs (`Arbiter::screen_x`, `Arbiter::screen_y`), DIP grab-anchor preservation across mixed-DPI monitors, and pure position commits via `UpdateLayeredWindow`.
* **Monochrome Smoked-Graphite Palette:** Layered Bayer-dithered graphite chassis (`#1E2025 -> #131418` at uniform ~94.5% alpha `241`), asymmetric top silver specular bevel, double silver-white snap reticle (`44 DIP` edge snap), and WCAG AA `>= 4.5:1` typography contrast.
* **Optical Typography &amp; Clean Truncation (`FontPreset`):** Defaults to `Segoe UI Variable` with display optical sizing, `-0.025em` tracking, tabular numerals, and native DirectWrite `DrawInlineObject` `...` truncation (no mid-string clipping), plus `Inter` (Latin+Cyrillic) and `Cascadia Mono` presets.
* **Home Hub, Calendar &amp; Inline To-Do (`552×328 DIP`):** Clean `16:41` Idle pill (optional `:ss`), clickable `"Monday, November 30"` header with Monday-first 7-day strip and expandable `7×6` Month Calendar (`<`, `Today`, `>`), interactive To-Do checklist (`NotesStore` persisted atomically in `%LOCALAPPDATA%\LightIsland\notes.json`), compact Now Playing preview card, and monochrome `2×4` Quick Launch keycaps (`Everything`, `Google`, `Gemini`, `ChatGPT`, `ZapFast` WhatsApp vector, `Spotifast` Spotify vector, `Task Mgr`, `Capture`).
* **Media, WASAPI Equalizer &amp; Audio Mixer:** Event-driven WinRT `GlobalSystemMediaTransportControls` (`SMTC`) prioritized across desktop media players &amp; browsers, lazy `WIC` LRU album-art cache, interactive seek bar, and real-time `WASAPI Loopback` 6-band equalizer supporting `Silver` (default), `Adaptive` cover-art gradient, and `Rgb` modes alongside per-app volume sliders and mouse-wheel `VolumeHud`.
* **Live Connected Bluetooth &amp; White Battery Rings, Focus Chronograph, Visual File Shelf v2 &amp; EN/RU Localization:** Filters paired devices down to actively connected hardware via `BluetoothFindFirstDevice` + `DEVPKEY_Device_IsConnected` with newest-`FILETIME` battery level selection and pure white monochrome rings; upgraded File Shelf with newest-first recency timestamps, `2×2` WIC image preview cards, inline Lightbox, and OLE `DoDragDrop`; sculpted 3D snow drifts with 6-branch dendritic snowflakes (`2.80 ms` warm render); `Timer` / `Stopwatch` Focus tab with `Split` dual-pill mode (`12 DIP` gap); live `EN / RU` switcher in Settings and tray menu; filtered `WM_CLIPBOARDUPDATE` history; Windows toast listener (`wpndatabase.db-wal`); drag-to-capture region screenshots (`Ctrl + Alt + X`); autostart (`HKCU\...\Run\LightIsland`); and fullscreen game auto-hide (`QUNS_RUNNING_D3D_FULL_SCREEN`).

---

## Shortcuts & Data Paths

| Trigger / Input | Behavior |
| :--- | :--- |
| **`Ctrl + Alt + H`** | Toggle / wake Light Island visibility |
| **`Ctrl + Alt + X`** | Start drag-to-capture screen region screenshot |
| **Click pill** | Expand smart tab (`Home` or `NowPlaying`) |
| **Drag pill body** | Move across monitors &amp; snap (`Top` / `Left` / `Right` / `Bottom`, halo within `44 DIP`) |
| **Double-click pill body** | Collapse &amp; reset position to primary `TopCenter` |
| **Scroll mouse wheel on pill** | Adjust master volume &amp; display `VolumeHud` |
| **Right-click pill / tray** | Open full context menu (Monitor, Dock edge, Autostart, Logs, Exit) |

All configuration and runtime files live cleanly under `%LOCALAPPDATA%\LightIsland\`:
`settings.json` &bull; `notes.json` &bull; `screenshots\` &bull; `logs\app.log`

---

## Build & Test

Requires Rust `>= 1.88` (and Python 3 if regenerating vector paths or `.ico` via `scripts/gen_icons.py`).

### MSVC (Windows 11 / GitHub Actions `windows-latest`)

```powershell
cargo test --locked
cargo test --release --locked
cargo build --release --locked --bin LightIsland
```

### MinGW (`x86_64-pc-windows-gnu` on Windows)

```powershell
cargo test --locked
cargo build --release --locked --bin LightIsland
```

> **Note for non-ASCII Windows user profiles:** If GNU `ld.exe` rejects UTF-8 library paths, link with `LLVM-MinGW` (`x86_64-w64-mingw32-clang`) and `--sysroot` / `-L native=<8.3 ShortPath>` pointing to your WinLibs `libgcc.a` and `x86_64-w64-mingw32\lib` directories.

Output binary: `target/release/LightIsland.exe`

---

## Architecture &amp; Brand Assets

* [docs/SPEC.md](docs/SPEC.md) &mdash; Subsystem architecture, Win32 APIs, and resource contracts
* [docs/DESIGN_LOCK.md](docs/DESIGN_LOCK.md) &mdash; Monochrome Smoked-Graphite palette tokens, DIP dimensions, and typography rules
* [assets/logo/light-island-app.svg](assets/logo/light-island-app.svg) &amp; [assets/logo/light-island-mark.svg](assets/logo/light-island-mark.svg) &mdash; Vector app icon and minimal brand mark
* [assets/readme/hero-morph.svg](assets/readme/hero-morph.svg) &amp; [assets/readme/showcase-states.svg](assets/readme/showcase-states.svg) &mdash; GitHub SMIL-animated README showcase scenes
* [scripts/gen_icons.py](scripts/gen_icons.py) &mdash; Icon generator producing `src/ui/icons_data.rs` and `assets/icons/icon.ico`

## License &amp; Credits

* Source code: [MIT License](LICENSE)
* Bundled fallback typography: `Inter` (`Regular`, `Medium`, `SemiBold` Latin+Cyrillic subsets) under [SIL Open Font License 1.1](assets/fonts/OFL-Inter.txt)
