# Dynamic Island for Windows 11 (`IslandDanik`) — Technical Specification v1.0 (Pure Rust)

* **Author:** `dancho133`
* **Date:** `2026-11-29`
* **License:** MIT (Clean-room implementation; `Inter` font bundled under SIL OFL 1.1)
* **Design Reference:** [DESIGN_LOCK.md](DESIGN_LOCK.md) & [design-reference/svg/](../design-reference/svg/play.svg)

---

## 1. Performance & Footprint SLOs (Hard Contracts)

| Metric | Target | Measurement Method |
| :--- | :--- | :--- |
| **Executable size** | `<= 10 MB` (target `2–5 MB`) | Release `.exe` byte count on disk; `llvm-objdump -p` confirms zero non-system DLL dependencies |
| **Runtime memory (RAM)** | `~10 MB` Private Bytes (`PrivateMemorySize64`, target `<= 10 MB`) | `Get-Process` `PrivateMemorySize64` after steady-state settle (Zero-GPU-UMD layered Direct2D; ~10.1–10.3 MB measured with active SMTC + BT devices) |
| **Idle CPU** | `< 0.5%` (target `~0.0%`) | Event-driven WinRT/COM callbacks; render loop stops ticks once springs settle |
| **Animation cadence** | `60–120 FPS` (`< 8 ms` frame render) | `ID2D1DCRenderTarget` + premultiplied BGRA DIB + `UpdateLayeredWindow` (`ULW_ALPHA`) |
| **Game FPS impact** | `0%` FPS drop | `ShowWindow(SW_HIDE)` on exclusive/borderless fullscreen, preserving DXGI Independent Flip / MPO |
| **Focus safety** | `0` focus steals | `WS_EX_NOACTIVATE` + `MA_NOACTIVATE` on all interactive controls (`GetForegroundWindow()` invariant) |

---

## 2. Architecture & Layering

Zero WebView2, zero Electron, zero `powershell.exe` child processes. Single native Windows binary in `src/`:

```text
src/
├── main.rs               # Entry point (#![windows_subsystem = "windows"] in release), single-instance mutex, crash hook
├── lib.rs                # Shared module exports for unit & integration tests
├── logging.rs            # Rotating file logger (%LOCALAPPDATA%\IslandDanik\logs\app.log) + panic hook
├── config.rs             # Atomic JSON settings (%LOCALAPPDATA%\IslandDanik\settings.json)
├── platform/
│   ├── mod.rs
│   ├── monitors.rs       # EnumDisplayMonitors, GetDpiForMonitor, PerMonitorV2 math, primary (0,0) detection
│   ├── window.rs         # Win32 WS_EX_LAYERED overlay HWND, WM_DPICHANGED, Ctrl+Alt+H hotkey, transient outside-click hook
│   ├── gamemode.rs       # SetWinEventHook + QUNS_RUNNING_D3D_FULL_SCREEN + borderless fullscreen detection
│   ├── tray.rs           # Native Shell_NotifyIconW tray menu (Show/Hide, Monitor submenu, Autostart check, Open Logs, Exit)
│   └── autostart.rs      # HKCU\Software\Microsoft\Windows\CurrentVersion\Run (no UAC)
├── sensors/
│   ├── mod.rs
│   ├── media.rs          # Event-driven WinRT SMTC on dedicated MTA thread + knownPlayers filter + VK_MEDIA_* fallback + WIC <=128x128 LRU cover cache
│   ├── audio.rs          # Core Audio IAudioEndpointVolume + IAudioEndpointVolumeCallback + IMMNotificationClient
│   └── battery.rs        # SetupAPI {104EA319-6EE2-4701-BD47-8DDBF425BBE5},2 + ContainerId dedup + WM_DEVICECHANGE + OnceLock XInput
├── services/
│   ├── mod.rs
│   ├── arbiter.rs        # Deterministic UI state machine (Hidden/Idle/Compact/Split/Expanded), tabs, spring physics, hover-dwell
│   ├── timer.rs          # Focus/Pomodoro countdown + stopwatch + Island quiet mode (non-destructive)
│   └── shelf.rs          # Lightweight File Shelf (inbound IDropTarget/WM_DROPFILES + outbound DoDragDrop CF_HDROP / shell open)
└── ui/
    ├── mod.rs
    ├── icons.rs          # Generated/verified 16 SF Hierarchical + 3 geometric vector icons (`IconId::ALL`, 19 total)
    ├── fonts.rs          # Custom DirectWrite in-memory collection for bundled Inter subset + local SF Pro probe + OpenType features
    └── renderer.rs       # ID2D1DCRenderTarget + UpdateLayeredWindow renderer, hit-test region map, layout & interactions
```

---

## 3. Core Subsystem Specifications

### 3.1. Windowing, Click-Through & Input (`platform/window.rs`, `platform/monitors.rs`)
* **Process DPI:** Manifest/API `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)` before any window creation.
* **Window Styles:** `WS_POPUP` with `WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED` (zero child HWNDs, zero Direct3D GPU UMD DLL injection).
* **Per-Pixel Alpha Click-Through (`UpdateLayeredWindow`):** The host window (`460x240` DIP scaled by monitor DPI) renders transparent backdrop margins with `alpha = 0` and only fills the active pill/shadow region (`Idle`, `Compact`, `Split` with `12` DIP transparent gap, `VolumeHud`, `Expanded`). Windows `USER32`/`DWM` automatically passes mouse clicks outside non-zero alpha pixels straight through to underlying apps at `0%` CPU.
* **Visibility State Machine:** Orthogonal flags `user_hidden: bool` (toggled by Hide button, Tray left-click/menu, or `Ctrl+Alt+H`) and `game_hidden: bool` (toggled by `gamemode.rs`). `effective_visible = !user_hidden && !game_hidden`. When false, execute `ShowWindow(hwnd, SW_HIDE)` once; when true, `ShowWindow(hwnd, SW_SHOWNOACTIVATE)`.
* **Hover-Dwell, Click Expand & Click-Outside Collapse:**
  * Moving cursor inside pill triggers a short `140 ms` dwell timer before expanding (prevents accidental expansion when sweeping cursor toward browser tabs), OR clicking the pill expands immediately.
  * While `Expanded`, a lightweight transient `WH_MOUSE_LL` hook detects clicks outside the expanded card (installed only while expanded; zero hook overhead in `Idle`/`Compact`) and collapses back to `Idle`/`Compact`.
  * Explicit Hide button (in Expanded header) or middle-click sets `user_hidden = true` and hides via `SW_HIDE`.

### 3.2. Direct2D Layered Rendering (`ui/renderer.rs`, `ui/icons.rs`, `ui/fonts.rs`)
* **Layered Surface Composition:** `ID2D1Factory1` -> `ID2D1DCRenderTarget` (`D2D1_RENDER_TARGET_TYPE_SOFTWARE`, `DXGI_FORMAT_B8G8R8A8_UNORM`, `D2D1_ALPHA_MODE_PREMULTIPLIED`) -> `CreateCompatibleDC` + `CreateDIBSection` (32-bpp BGRA) -> `UpdateLayeredWindow(ULW_ALPHA)`. Avoids loading ~38 MB NVIDIA/AMD D3D11 user-mode driver DLLs into the overlay process.
* **Fonts:** Probe system DirectWrite collection for `"SF Pro Display"` / `"SF Pro Text"`. If absent (standard Windows 11), render with embedded `Inter` TTF subset (Latin + Cyrillic, SIL OFL 1.1) registered via `IDWriteFontCollectionLoader` in memory (`0` disk writes), enabling OpenType `"cv02"`, `"cv03"`, `"cv04"`, `"cv11"`, and `"tnum"` (`tabular-nums`).
* **SVG Rendering:** All 16 icons in `design-reference/svg/*.svg` (+ 3 minimal clean-room geometric controls: `Timer`, `ChevronUp`, `Close`) parsed into static Rust path/rect/circle commands with exact `fill_opacity` / `stroke_opacity` / `stroke_width` / `round` cap/join flags rendered onto `ID2D1DCRenderTarget` (`ID2D1PathGeometry`).

### 3.3. System Sensors (`sensors/`)
* **Media (`media.rs`):** Dedicated MTA thread (`COINIT_MULTITHREADED`) initializing `GlobalSystemMediaTransportControlsSessionManager::RequestAsync()` with exponential backoff retry if Windows media service isn't ready at boot. Registers `CurrentSessionChanged`, `MediaPropertiesChanged`, `PlaybackInfoChanged`, `TimelinePropertiesChanged` callbacks. Prioritizes `knownPlayers` (`spotify`, `yandex`, `chrome`, `brave`, `msedge`, `firefox`, `vlc`, `aimp`, `foobar`, `musicbee`, etc.). If `TryTogglePlayPauseAsync` / `TrySkipNextAsync` / `TrySkipPreviousAsync` fails or returns `false`, falls back to `SendInput(VK_MEDIA_*)`. Decodes thumbnails via Windows `IWICImagingFactory` scaled to `<= 128x128` premultiplied BGRA cached in a 5-entry LRU. Formats duration as `H:MM:SS` (`>= 1h`) / `M:SS` / `LIVE` (`0s`).
* **Audio (`audio.rs`):** Dedicated MTA thread subscribing to `IAudioEndpointVolumeCallback` and `IMMNotificationClient` (re-binds automatically on `OnDefaultDeviceChanged`). Mouse wheel over the volume capsule changes scalar volume by `+/- 4%`; click toggles mute (`SetMute`).
* **Battery (`battery.rs`):** Enumerates `DIGCF_ALLCLASSES | DIGCF_PRESENT` with `{104EA319-6EE2-4701-BD47-8DDBF425BBE5}, 2`, `DEVPKEY_NAME` / `DEVPKEY_Device_DeviceDesc` fallback, and `DEVPKEY_Device_ContainerId` (`{8c7ed206-3f8a-4827-b3ab-ae9e1faefc6c}, 2`) deduplication; validates `1..=100`% and strips Bluetooth profile suffixes (`Hands-Free`, `Stereo`, `A2DP`, `Avrcp Transport`). Triggered by `WM_DEVICECHANGE` + 60s fallback. Loads `xinput1_4.dll` once via `OnceLock`.

### 3.4. Services (`services/`)
* **Activity Arbiter (`arbiter.rs`):** Drives `Hidden`, `Idle` (`124x34` clock `HH:MM` + status dot), `Compact` (`228x36` cover + title + battery ring + 4-bar waveform, or active timer pill), `Split` (`214x36` media pill + `12` DIP click-through gap + `78x36` timer/battery bubble), `VolumeHud` (`248x38` capsule), and `Expanded` (`384x186` DIP scaled by monitor DPI) across 4 tabs (`Now Playing`, `Devices`, `Focus`, `Shelf`).
* **Focus / Timer (`timer.rs`):** Countdown presets (15m / 25m / 45m / custom +/-1m); displays live `MM:SS` in `Split`/`Compact`; non-destructive quiet mode (never mutates fragile OS Registry DND keys).
* **File Shelf (`shelf.rs`):** Registers `DragAcceptFiles` / `WM_DROPFILES` on the overlay window; stores up to 8 file path references (`PathBuf`), renders filename + size, supports click-to-open (`ShellExecuteW`), outbound `DoDragDrop` (`CF_HDROP` via `SHCreateItemFromParsingName` / `IDataObject`), and quick clear.

### 3.5. Build & Cloud CI
* **Local Dev & Test:** `cargo test` + `cargo build --release` via local Rust (`x86_64-pc-windows-gnu` with `opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"`, `-C target-feature=+crt-static` so zero external MinGW DLLs are imported).
* **Cloud Release (GitHub Actions):** `.github/workflows/release.yml` builds on `windows-latest` (`x86_64-pc-windows-msvc`), runs full tests, checks PE size (`<= 10 MB`) and imports, and attaches release `.exe` artifact.
