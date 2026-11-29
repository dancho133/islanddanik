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
| **Runtime memory (RAM)** | `<= 10 MB` Working Set (idle/compact) | `Get-Process` `WorkingSet64` / Task Manager after 60s steady state |
| **Idle CPU** | `< 0.5%` (target `~0.0%`) | Event-driven WinRT/COM callbacks; render loop sleeps (`WM_PAINT` / timer) when spring animations are settled |
| **Animation cadence** | `60–120 FPS` (`< 8 ms` frame render) | Direct2D + DirectComposition GPU composition synchronized to DWM VSync |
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
│   ├── window.rs         # Win32 overlay HWND, SetWindowRgn, WM_DPICHANGED, RegisterHotKey (Ctrl+Alt+H), transient outside-click hook
│   ├── gamemode.rs       # SetWinEventHook + SHQueryUserNotificationState + borderless fullscreen detection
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
    ├── icons.rs          # Generated/verified 16 SF Hierarchical vector geometries from design-reference/svg/*.svg
    ├── fonts.rs          # Custom DirectWrite in-memory collection for bundled Inter subset + local SF Pro probe + OpenType features
    └── renderer.rs       # Direct2D1 + DirectComposition + DXGI swapchain renderer, hit-test region map, layout & interactions
```

---

## 3. Core Subsystem Specifications

### 3.1. Windowing, Click-Through & Input (`platform/window.rs`, `platform/monitors.rs`)
* **Process DPI:** Manifest/API `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)` before any window creation.
* **Window Styles:** `WS_POPUP` with `WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP` (for DirectComposition alpha swapchain; zero child HWNDs).
* **Cross-Process Click-Through (`SetWindowRgn`):** Every animation/state frame updates the physical bounding region in screen-scaled device pixels using `CreateRoundRectRgn` (or `CombineRgn(RGN_OR)` for `Split` mode's two separated pills with a transparent 12 px gap). Everything outside the pill region is physically excluded by Windows USER32 and passes directly to underlying apps at 0% CPU.
* **Visibility State Machine:** Orthogonal flags `user_hidden: bool` (toggled by Hide button, Tray left-click/menu, or `Ctrl+Alt+H`) and `game_hidden: bool` (toggled by `gamemode.rs`). `effective_visible = !user_hidden && !game_hidden`. When false, execute `ShowWindow(hwnd, SW_HIDE)` once; when true, `ShowWindow(hwnd, SW_SHOWNOACTIVATE)`.
* **Hover-Dwell, Click Expand & Click-Outside Collapse:**
  * Moving cursor inside pill triggers a short `140 ms` dwell timer before expanding (prevents accidental expansion when sweeping cursor toward browser tabs), OR clicking the pill expands immediately.
  * While `Expanded`, a lightweight transient mouse/foreground check detects clicks outside the expanded card (only active while expanded; zero hook overhead in `Idle`/`Compact`) and collapses back to `Idle`/`Compact`.
  * Explicit Hide button (in Expanded header) or middle-click sets `user_hidden = true` and hides via `SW_HIDE`.

### 3.2. Direct2D + DirectComposition Rendering (`ui/renderer.rs`, `ui/icons.rs`, `ui/fonts.rs`)
* **Swapchain & Composition:** `ID3D11Device` -> `IDXGIDevice` -> `IDCompositionDevice` -> `IDCompositionTarget` -> `IDCompositionVisual` bound to `IDXGISwapChain1` (`DXGI_ALPHA_MODE_PREMULTIPLIED`).
* **Fonts:** Probe system DirectWrite collection for `"SF Pro Display"` / `"SF Pro Text"`. If absent (standard Windows 11), render with embedded `Inter` TTF subset (Latin + Cyrillic, SIL OFL 1.1) registered via `IDWriteFontCollectionLoader` in memory (`0` disk writes), enabling OpenType `"cv02"`, `"cv03"`, `"cv04"`, `"cv11"`, and `"tnum"` (`tabular-nums`).
* **SVG Rendering:** All 16 icons in `design-reference/svg/*.svg` parsed into static Rust path/rect/circle commands with exact `fill_opacity` / `stroke_opacity` / `stroke_width` / `round` cap/join flags rendered onto `ID2D1DeviceContext` (`ID2D1PathGeometry`).

### 3.3. System Sensors (`sensors/`)
* **Media (`media.rs`):** Dedicated MTA thread (`COINIT_MULTITHREADED`) initializing `GlobalSystemMediaTransportControlsSessionManager::RequestAsync()` with exponential backoff retry if Windows media service isn't ready at boot. Registers `CurrentSessionChanged`, `MediaPropertiesChanged`, `PlaybackInfoChanged`, `TimelinePropertiesChanged` callbacks. Prioritizes `knownPlayers` (`spotify`, `yandex`, `chrome`, `brave`, `msedge`, `firefox`, `vlc`, `aimp`, `foobar`, `musicbee`, etc.). If `TryTogglePlayPauseAsync` / `TrySkipNextAsync` / `TrySkipPreviousAsync` fails or returns `false`, falls back to `SendInput(VK_MEDIA_*)`. Decodes thumbnails via Windows `IWICImagingFactory` scaled to `<= 128x128` premultiplied BGRA cached in a 5-entry LRU. Formats duration as `H:MM:SS` (`>= 1h`) / `M:SS` / `LIVE` (`0s`).
* **Audio (`audio.rs`):** Dedicated MTA thread subscribing to `IAudioEndpointVolumeCallback` and `IMMNotificationClient` (re-binds automatically on `OnDefaultDeviceChanged`). Mouse wheel over the volume capsule changes scalar volume by `+/- 4%`; click toggles mute (`SetMute`).
* **Battery (`battery.rs`):** Enumerates `DIGCF_ALLCLASSES | DIGCF_PRESENT` with `{104EA319-6EE2-4701-BD47-8DDBF425BBE5}, 2`, `DEVPKEY_NAME` / `DEVPKEY_Device_DeviceDesc` fallback, and `DEVPKEY_Device_ContainerId` (`{8c7ed206-3f8a-4827-b3ab-ae9e1faefc6c}, 2`) deduplication; validates `1..=100`% and strips Bluetooth profile suffixes (`Hands-Free`, `Stereo`, `A2DP`, `Avrcp Transport`). Triggered by `WM_DEVICECHANGE` + 60s fallback. Loads `xinput1_4.dll` once via `OnceLock`.

### 3.4. Services (`services/`)
* **Activity Arbiter (`arbiter.rs`):** Drives `Hidden`, `Idle` (clock `HH:MM` + status dot), `Compact` (cover + title + battery ring + 4-bar waveform, or active timer pill), `Split` (media pill + timer/battery bubble with 12 px transparent gap), and `Expanded` (`408x176` base scaled by DPI) across 4 clean tabs (`Now Playing`, `Devices`, `Focus`, `Shelf`).
* **Focus / Timer (`timer.rs`):** Countdown presets (15m / 25m / 45m / custom +/-1m) + stopwatch; displays live `MM:SS` in `Split`/`Compact`; non-destructive quiet mode (never mutates fragile OS Registry DND keys).
* **File Shelf (`shelf.rs`):** Registers Win32 `IDropTarget` (falling back to `DragAcceptFiles` / `WM_DROPFILES`) on the window; stores up to 8 file path references (`PathBuf`), renders icon + filename + size, supports click-to-open (`ShellExecuteW`), copy path, and outbound `DoDragDrop` (`CF_HDROP`).

### 3.5. Build & Cloud CI
* **Local Dev & Test:** `cargo test` + `cargo build --release` via local Rust (`x86_64-pc-windows-gnu` with `opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"`, `-C target-feature=+crt-static` so zero external MinGW DLLs are imported).
* **Cloud Release (GitHub Actions):** `.github/workflows/release.yml` builds on `windows-latest` (`x86_64-pc-windows-msvc`), runs full tests, checks PE size (`<= 10 MB`) and imports, and attaches release `.exe` artifact.
