<p align="center">
  <img src="assets/logo/light-island-app.svg" width="112" height="112" alt="Light Island logo" />
</p>

<h1 align="center">Light Island</h1>

<p align="center">
  Featherweight pure-Rust Dynamic Island &amp; productivity overlay for Windows 11.<br/>
  <strong>1.19 MB</strong> single <code>.exe</code> &bull; <strong>~5.8–8.2 MB</strong> private RAM &bull; <strong>144 Hz</strong> spring physics &bull; <strong>Zero</strong> external runtime DLLs.
</p>

---

## Why Pure Rust + Direct `UpdateLayeredWindow`?

| Metric | Electron / WebView2 Overlays | Light Island v2.0 (Pure Rust) |
| :--- | :---: | :---: |
| **Executable size** | ~150–200+ MB + helper scripts | **1.19 MB** (`1,248,768` bytes) |
| **Private RAM** | ~150–350+ MB | **~5.8–6.7 MB** idle / **~8.2 MB** active (`PrivateMemorySize64`) |
| **Idle CPU** | 1–5% background renderer | **0.0%** when hidden or Idle Clock (`MsgWaitForMultipleObjectsEx`) |
| **Frame pacing** | Chromium vsync / IPC jitter | **1.94 ms** warm / **2.25 ms** transition (`< 6.94 ms` at 144 Hz) |
| **Dependencies** | Chromium / Node / GPU UMDs | Windows system DLLs only (`0` third-party DLLs) |
| **Focus safety** | Steals active game/editor focus | `WS_EX_NOACTIVATE` + `MA_NOACTIVATE` |

By rasterizing antialiased vectors directly into a pre-allocated 32-bpp premultiplied DIB with `tiny-skia` + in-memory `DirectWrite` (`Inter` Latin+Cyrillic subsets, zero disk writes) and pushing pixels through `UpdateLayeredWindow(ULW_ALPHA)`, Light Island keeps crisp squircles, top specular highlights, and true click-through alpha transparency without mapping ~38 MB of GPU vendor user-mode drivers (`nvwgf2umx.dll` / DirectComposition heaps) into memory.

---

## Features (v2.0)

* **Home &amp; Quick Apps (`Home`):** Clean digital clock (`HH:MM` + seconds in expanded view) alongside a 2&times;4 quick-launch grid (`Everything`, `Google`, `Gemini`, `ChatGPT`, `ZapFast`, `Spotifast`, `Task Mgr`, `Capture`) using native system/app icons (`PrivateExtractIconsW` / `ExtractIconExW`).
* **Media &amp; Dismiss to Clock (`Media`):** Event-driven WinRT `GlobalSystemMediaTransportControls` (`SMTC`) prioritizing `Spotifast`, `ZapFast`, `Spotify`, `Yandex`, `Brave`, `Chrome`, `Edge`, `Firefox`, `VLC`, `AIMP`, `foobar2000`, and `MusicBee`, rounded cover art (`WIC` lazy LRU cache), interactive seek bar, real-time `WASAPI Loopback` 6-band FFT equalizer with vibrant **RGB** &amp; **Adaptive Cover Art** modes, and one-click **Dismiss (`×`)** back to the Idle Clock pill (auto-resumes on track change or resume).
* **macOS Volume HUD &amp; Per-App Mixer (`Audio`):** Core Audio `IAudioEndpointVolumeCallback` + `IMMNotificationClient` auto-rebind, mouse-wheel scrolling directly over the collapsed pill (`VolumeHud`), progressive 3-wave speaker icon, hover-expanding volume capsule, and per-application mixer sliders.
* **Wireless &amp; Gamepad Batteries (`Devices`):** SetupAPI Bluetooth battery property (`{104EA319-6EE2-4701-BD47-8DDBF425BBE5}, 2`) with `ContainerId` deduplication, `XInput` 4-step battery mapping, and Apple Watch-style colored rings.
* **Focus Chronograph (`Focus`):** 60-tick dial with `Timer` / `Stopwatch` modes, `5m` / `15m` / `25m` / `45m` presets, `+/- 1m` adjustments, and `Split` dual-pill mode (`12` DIP click-through gap) alongside playing media.
* **File Shelf (`Shelf`):** `WM_DROPFILES` drag-in staging, single-click launch, and native OLE `DoDragDrop` (`CF_HDROP`) drag-out into any Windows window.
* **Notes &amp; Clipboard History (`Notes`):** Atomic persistent tasks (`notes.json`) with keyboard input (`WS_EX_NOACTIVATE` transient toggle + automatic foreground window restoration on `Esc`/blur) next to a live `WM_CLIPBOARDUPDATE` clipboard history that filters sensitive formats.
* **Live Windows Notifications &amp; Area Capture:** Parses recent Windows toast banners from `wpndatabase.db-wal`, plus built-in drag-to-capture screen region screenshots (`Ctrl+Alt+X` or `Capture`) saved to `%LOCALAPPDATA%\LightIsland\screenshots\` and copied to the clipboard.
* **Cross-Monitor Dragging, Magnetic Edges &amp; Fullscreen Auto-Hide:** Drag anywhere across displays with magnetic `TopCenter`, `Left`, `Right`, `Bottom`, and `Custom` edge snapping (`double-click` resets to `TopCenter`), system tray menu, autostart toggle (`HKCU\...\Run`), `Ctrl+Alt+H` visibility hotkey, and automatic `SW_HIDE` over `QUNS_RUNNING_D3D_FULL_SCREEN` or borderless fullscreen apps.

---

## Shortcuts &amp; Data Paths

| Shortcut / Action | Behavior |
| :--- | :--- |
| **`Ctrl + Alt + H`** | Toggle Light Island visibility |
| **`Ctrl + Alt + X`** | Start drag-to-capture Area Screenshot |
| **Hover / Click pill** | Expand active tab (`Home` or `NowPlaying`) |
| **Scroll wheel on pill** | Adjust master volume &amp; show `VolumeHud` |
| **Drag pill** | Move across monitors &amp; snap to edges |
| **Double-click pill** | Reset dock position to primary `TopCenter` |
| **Right-click pill / tray** | Open full context menu (Monitor, Dock, Autostart, Logs, Exit) |

User data is stored cleanly inside `%LOCALAPPDATA%\LightIsland\` (`settings.json`, `notes.json`, `logs\app.log`, `screenshots\`). Existing `IslandDanik` settings migrate automatically on first launch.

---

## Build &amp; Test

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

*(Under non-ASCII Windows user profiles where `ld.exe` chokes on UTF-8 paths, link via `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-clang` and `RUSTFLAGS="-L native=<8.3 short gcc lib path>".)*

## Architecture &amp; Docs

* [docs/SPEC.md](docs/SPEC.md) — Subsystem architecture, Win32 APIs, and resource contracts
* [docs/DESIGN_LOCK.md](docs/DESIGN_LOCK.md) — Colors, DPI layout constants, and typography spec
* [assets/logo/light-island-app.svg](assets/logo/light-island-app.svg) &amp; [assets/logo/light-island-mark.svg](assets/logo/light-island-mark.svg) — Brand icons
* [scripts/gen_icons.py](scripts/gen_icons.py) — Build/maintenance helper generating `src/ui/icons_data.rs` and `assets/icons/icon.ico`

## License &amp; Credits

* Source code: [MIT](LICENSE)
* Bundled typography: `Inter` (`Regular`, `Medium`, `SemiBold` Latin+Cyrillic subsets) under [SIL Open Font License 1.1](assets/fonts/OFL-Inter.txt)
