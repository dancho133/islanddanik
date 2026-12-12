<p align="center">
  <img src="assets/logo/light-island-app.svg" width="112" height="112" alt="Light Island logo" />
</p>

<h1 align="center">Light Island</h1>

<p align="center">
  Featherweight pure-Rust <strong>Dynamic Island &amp; productivity overlay</strong> for Windows 11.<br/>
  <strong>&le; 2.2 MB</strong> single <code>.exe</code> &bull; <strong>&lt; 10 MB</strong> private RAM &bull; <strong>144 / 240 / 360 Hz</strong> QPC pacing &bull; <strong>Zero</strong> third-party DLLs.
</p>

<p align="center">
  <a href="https://github.com/dancho133/islanddanik/releases/tag/v2.4.1">
    <img src="https://img.shields.io/badge/Release-v2.4.1-F4F6FA?style=for-the-badge&labelColor=16181E" alt="Release v2.4.1" />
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
  <a href="https://github.com/dancho133/islanddanik/releases/latest"><strong>Download v2.4.1 (.exe / .msix)</strong></a>
  &nbsp;&bull;&nbsp;
  <a href="https://light-island.vercel.app"><strong>Interactive Website</strong></a>
  &nbsp;&bull;&nbsp;
  <a href="https://light-island.vercel.app/privacy"><strong>Privacy Policy</strong></a>
  &nbsp;&bull;&nbsp;
  <a href="README.ru.md"><strong>Русская версия</strong></a>
  &nbsp;&bull;&nbsp;
  <a href="#preview-gallery"><strong>Gallery</strong></a>
  &nbsp;&bull;&nbsp;
  <a href="#install"><strong>Install (Scoop / WinGet / MSIX)</strong></a>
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

Real frames captured directly from the live v2.3.0 `tiny-skia` + DirectWrite compositor on both dark studio surfaces and pure `#FFFFFF` light backdrops (animated GIF preview stitched from those static captures below; live 144 Hz screen recording will follow from Windows):

<p align="center">
  <img src="assets/readme/demo-preview.gif" width="880" alt="Light Island animated preview cycling through Home Hub, Month Calendar, Monochrome Settings, and Pure White light-mode idle pill" />
</p>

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
| **Executable size** | ~150–200+ MB + runtime helpers | **2.12 MB** (`2,223,104` bytes) CI in v2.4.1 (`opt-level = 3` for `tiny-skia`) |
| **Private RAM** | ~150–350+ MB | **6.50 MB** cold idle &bull; **8.79 MB** active warm (`PrivateMemorySize64`) |
| **Idle CPU** | 1–5% background renderer | **0.0%** when hidden or static Idle (`MsgWaitForMultipleObjectsEx`) |
| **Frame pacing** | Chromium vsync / IPC jitter | **2.83 ms** warm Expanded &bull; **3.30 ms** mid-transition (`< 6.94 ms` @ 144 Hz, `< 4.17 ms` @ 240 Hz) |
| **Dependencies** | Chromium / Node / GPU UMDs | Windows system DLLs only (**0** third-party DLLs) |
| **Focus safety** | Steals active game/editor focus | `WS_EX_NOACTIVATE` + `MA_NOACTIVATE` |

By rasterizing antialiased SDF geometry directly into a pre-allocated 32-bpp premultiplied DIB with `tiny-skia` and DirectWrite (`DrawInlineObject` ellipsis truncation + grayscale glyph cache) and committing frames via `UpdateLayeredWindow(ULW_ALPHA)`, Light Island delivers crisp squircles, Bayer-dithered monochrome graphite gradients, and seamless click-through transparency without mapping ~38 MB of GPU vendor user-mode drivers into memory.

---

## Highlights (v2.4.1)

* **v2.4.1 High-Hz Input &amp; Security Hardening:** Split frame scheduler into 3-state `PacingMode` (`Idle` / `Ambient60` / `HighRate`) with a 300 ms native-rate window on hover, click, and wheel events, fixed `DwmGetCompositionTimingInfo(HWND::default())` Hz detection, enabled `opt-level = 3` for `tiny-skia` (`2.12 MB` exe), and added UNC/SMB toast avatar blocking, `CancelIoEx` overlapped drain, zero-copy screenshot DIB transfer, and byte-level notification WAL scanning.
* **Collapsed Track &harr; Clock Alternation:** Automatically alternates between the active song title (`7.5s`) and minimal optical clock (`2.5s`) in the collapsed pill while playback is running (freezing cleanly while hovered so buttons never shift under the pointer), configurable via **"Clock w/ Track"** in Settings and tray menu.
* **Balanced Two-Row Player &amp; Spotify-Style Artwork Showcase:** Expanded `NowPlaying` fills bottom workspace cleanly with larger `Devices` / `Mixer` / `Transport` controls and a full-width persistent Master Volume bar (`Mute + slider track + %`). Clicking the `76×76` album cover opens an interactive **`232×232` Spotify Cover View** with subtle clipped cover-palette ambient lighting (`<= 320 px` active cover decoding).
* **Microsoft Store MSIX &amp; Native `StartupTask` Compatibility:** Uses runtime `GetCurrentPackageFullName` dispatch so MSIX Store installs manage Windows `StartupTask` (`LightIslandStartup`) cleanly via non-blocking MTA WinRT calls while portable / Scoop / WinGet builds use `HKCU\...\Run`.
* **Native 144 / 240 / 360 Hz Frame Pacing &amp; Zero-Shake Cross-Monitor Drag:** Non-starving QPC deadline scheduler synchronized to live refresh rate (`DwmGetCompositionTimingInfo` + `EnumDisplaySettingsW`), critically damped screen-space springs (`Arbiter::screen_x`, `Arbiter::screen_y`), DIP grab-anchor preservation across mixed-DPI monitors, and pure position commits via `UpdateLayeredWindow`.
* **Monochrome Obsidian / Snowfall / Interactive Showcase Themes:** Clean Pure Obsidian (`blue_px == 0` default), frosted glass cards, WCAG AA `>= 4.5:1` typography across 7 embedded SIL OFL fonts (`Inter`, `Onest`, `Manrope`, `Golos Text`, `Geologica`, `Rubik`, `JetBrains Mono`), and 3D sculpted snowfall.
* **Verified Bluetooth &amp; Visual File Shelf v2:** Strict `BluetoothFindFirstDevice` (`fConnected`) + PKEY newest `FILETIME` battery detection, pure white battery rings, `2×2` visual File Shelf with relative timestamps (`just now`, `2m ago`), full Lightbox, and OLE drag-out.

---

## Install

### Scoop (Recommended — Instant Community Updates)
```powershell
scoop bucket add light-island https://github.com/dancho133/islanddanik
scoop install light-island
```

### WinGet (Submitted — Pending Review) &amp; GitHub Release (`LightIsland.exe` / `LightIsland-x64.msix`)
Manifest submitted via [microsoft/winget-pkgs#504327](https://github.com/microsoft/winget-pkgs/pull/504327). Once merged:
```powershell
winget install dancho133.LightIsland
```
Right now, use Scoop above or download portable `LightIsland.exe` (`2.12 MB`) / CI-built `LightIsland-x64.msix` (`1.16 MB`) directly from [GitHub Releases](https://github.com/dancho133/islanddanik/releases/tag/v2.4.1). Interactive browser demo &amp; Microsoft Store Privacy Policy live at [light-island.vercel.app](https://light-island.vercel.app) ([/privacy](https://light-island.vercel.app/privacy)).

## Windows SmartScreen FAQ

**Why does Windows Defender SmartScreen show "Windows protected your PC"?**  
`LightIsland.exe` is an independent, MIT-licensed binary without a paid EV code-signing certificate yet, so SmartScreen flags new releases by default until they build reputation or ship signed.

**How to verify before running (v2.4.1):**
* Compare the SHA-256 checksum locally in PowerShell:
  ```powershell
  Get-FileHash .\LightIsland.exe -Algorithm SHA256
  ```
  * `LightIsland.exe` (`2,223,104` bytes): `619F0C916DE0D35341A6E06A6BDAED2B4E2B449F559F5AAE4C4008CC57003703`
  * `LightIsland-x64.msix` (`1,214,732` bytes): `2FC48073003EF3753C8A90A4CE0AEADE317AC91B4B2934E4D62975F69F0378FF`
* Inspect the public build logs from `windows-latest` in [GitHub Actions](https://github.com/dancho133/islanddanik/actions/workflows/release.yml) or compile from source with `cargo build --release --locked --bin LightIsland`.
* Requires **no administrator rights**, leaves all runtime data inside `%LOCALAPPDATA%\LightIsland\`, and sends **zero telemetry** (see [Privacy Policy](https://light-island.vercel.app/privacy)).

If you trust the verified binary, click **More info &rarr; Run anyway**.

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
* Embedded open fonts (`Inter`, `Onest`, `Manrope`, `Golos Text`, `Geologica`, `Rubik`, `JetBrains Mono`) under **SIL Open Font License 1.1** — see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
