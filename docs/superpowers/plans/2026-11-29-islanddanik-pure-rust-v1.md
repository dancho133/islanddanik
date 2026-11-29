# IslandDanik Pure Rust v1.0 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:executing-plans` (or `superpowers:subagent-driven-development`) to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build and verify a standalone Pure Rust Windows 11 Dynamic Island (`<= 10 MB` executable, `<= 10 MB` RAM target, zero WebView2/Electron/PowerShell) that preserves all 16 recovered Apple SF Hierarchical SVGs and ships v1.0 Core features cleanly on GitHub.

**Architecture:** Direct Win32 (`WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP`) + `Direct2D1` + `DirectWrite` + `DirectComposition` UI compositor paired with event-driven WinRT SMTC, Core Audio, SetupAPI/XInput, and `SetWinEventHook` fullscreen detection running on dedicated background threads. Cross-process click-through is enforced via DPI-scaled `SetWindowRgn`, and `user_hidden` / `game_hidden` flags independently drive `ShowWindow(SW_HIDE)`.

**Tech Stack:** Rust (`edition = "2024"` / `2021`), `windows` `0.62`, `serde` + `serde_json`, `Inter` OFL subsetted TTFs, Python SVG-to-Rust vector codegen, GitHub Actions `windows-latest` MSVC CI.

**Spec:** `docs/SPEC.md` and `docs/DESIGN_LOCK.md`

## Global Constraints

- Binary size on disk: `<= 10 MB` (`<= 10,485,760` bytes), zero non-system DLL dependencies (`llvm-objdump -p` check).
- Runtime RAM target: `<= 10 MB` Working Set in steady Idle/Compact mode; `< 0.5%` CPU when idle; `0%` FPS loss in fullscreen games (`ShowWindow(SW_HIDE)`).
- Strict Design Lock: pure `#000000` shell, `0.5px` top specular highlight `rgba(255,255,255,0.16)`, `9999px`/`38px` radii, all 16 recovered SVGs from `design-reference/svg/*.svg` intact with dual-opacity layers, `tabular-nums` on all numbers, no Lucide/Material icons, no WebView2/Electron/PowerShell.
- Zero focus steals on default controls (`WS_EX_NOACTIVATE` + `MA_NOACTIVATE`).
- Zero `.unwrap()` on mutex locks or Windows API results in production threads; rotating file logger at `%LOCALAPPDATA%\IslandDanik\logs\app.log`.
- Strict TDD Red-Green cycle for every task (`cargo test` passes after every task).

## Review Focus

- Mixed-DPI multi-monitor coordinates (`1536x864` @ 125% primary + secondary displays): window centering, `WM_DPICHANGED`, and `SetWindowRgn` clip geometry stay aligned without blur or cut edges.
- `Split` mode two-pill gap (`12px` transparent hole): clicks between the left media pill and right timer/battery bubble pass cleanly to underlying apps.
- Orthogonal hide flags (`user_hidden` vs `game_hidden`): exiting a fullscreen game does NOT un-hide an island the user explicitly hid via button/`Ctrl+Alt+H`/tray.
- Bluetooth & SMTC robustness: wrong GUID (`0x104E0919...`) eliminated in favor of `{104EA319-6EE2-4701-BD47-8DDBF425BBE5}, 2`, `xinput1_4.dll` loaded once, SMTC `Try*Async() == false` triggers `VK_MEDIA_*` fallback, and `H:MM:SS` / `LIVE` tracks format without overflow.
- Default audio endpoint hot-swap (`IMMNotificationClient`) and File Shelf missing-file safety without panics.

---

### Task 1: Project Scaffold, Pure Rust Release Profile, Logging & Config

**Files:**
- Create: `Cargo.toml`
- Create: `.cargo/config.toml`
- Create: `build.rs`
- Create: `src/lib.rs`
- Create: `src/main.rs`
- Create: `src/logging.rs`
- Create: `src/config.rs`

**Interfaces:**
- Produces: `logging::init_logging(log_dir: &Path) -> PathBuf`, `config::AppConfig` (`schema_version: u32`, `monitor_device: Option<String>`, `idle_show_clock: bool`, `user_hidden: bool`, `focus_minutes: u32`, `shelf_paths: Vec<String>`), `config::load_config(path: &Path) -> AppConfig`, `config::save_config(path: &Path, cfg: &AppConfig) -> Result<(), String>`.

- [ ] **Step 1: Write failing tests in `src/config.rs` & `src/logging.rs` for atomic save/load roundtrip, corrupt-JSON fallback, and log rotation.**
- [ ] **Step 2: Run `cargo test` -> verify FAIL (files/crates missing).**
- [ ] **Step 3: Create `Cargo.toml` (`windows = 0.62`, `serde`, `serde_json`, `[profile.release]` `opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"`), `.cargo/config.toml` (static CRT on gnu `-C target-feature=+crt-static` / msvc), `build.rs` (embeds app icon `.rc` cleanly), `src/logging.rs`, `src/config.rs`, `src/lib.rs`, `src/main.rs` stub.**
- [ ] **Step 4: Run `cargo test` & `cargo build --release` -> verify PASS, check `.exe` size `<= 10 MB` and `llvm-objdump -p` has zero non-system DLL imports.**
- [ ] **Step 5: Commit `chore: scaffold Pure Rust binary, logging, and atomic config`.**

---

### Task 2: SVG-to-Rust Vector Compiler & 16 SF Hierarchical Icons

**Files:**
- Create: `scripts/gen_icons.py`
- Create: `src/ui/mod.rs`
- Create: `src/ui/icons.rs`

**Interfaces:**
- Produces: `pub enum IconId { Play, Pause, Prev, Next, Volume3, VolumeMute, AirPods, Headphones, Mouse, Keyboard, Gamepad, Display, Sliders, Shelf, Pin, Waveform, Timer, ChevronUp, Close }`, `pub enum ShapePrim { Path { d: &'static str, fill: Option<f32>, stroke_opacity: Option<f32>, stroke_width: f32, round: bool }, Rect { x: f32, y: f32, w: f32, h: f32, rx: f32, fill_opacity: Option<f32>, stroke_opacity: Option<f32>, stroke_width: f32 }, Circle { cx: f32, cy: f32, r: f32, fill_opacity: Option<f32>, stroke_opacity: Option<f32>, stroke_width: f32 } }`, `pub fn icon_shapes(id: IconId) -> &'static [ShapePrim]`, `pub fn parse_svg_path(d: &str) -> Vec<PathSegment>`.

- [ ] **Step 1: Write failing unit tests in `src/ui/icons.rs` asserting all 16 recovered `IconId` variants return non-empty primitives, `Volume3` has 4 primitives with opacities `(1.0, 1.0, 0.65, 0.34)`, and `parse_svg_path` accurately parses `M`, `m`, `L`, `l`, `H`, `V`, `C`, `A`, `Z` on every single icon path.**
- [ ] **Step 2: Run `cargo test icons` -> verify FAIL.**
- [ ] **Step 3: Write `scripts/gen_icons.py` to generate `src/ui/icons.rs` directly from `design-reference/svg/*.svg` (+ 3 clean-room UI icons `Timer`, `ChevronUp`, `Close`) and implement `parse_svg_path` (including SVG arc `A` to cubic Bezier conversion for Direct2D `AddBeziers`!).**
- [ ] **Step 4: Run `python scripts/gen_icons.py` and `cargo test icons` -> verify PASS.**
- [ ] **Step 5: Commit `feat: compile all 16 recovered SF Hierarchical SVGs into Rust vector geometries`.**

---

### Task 3: Per-Monitor V2 DPI & Monitor Topology (`src/platform/monitors.rs`)

**Files:**
- Create: `src/platform/mod.rs`
- Create: `src/platform/monitors.rs`

**Interfaces:**
- Consumes: `config::AppConfig`
- Produces: `pub struct MonitorInfo { pub device_name: String, pub friendly_name: String, pub x: i32, pub y: i32, pub width: i32, pub height: i32, pub dpi: u32, pub is_primary: bool }`, `pub fn enumerate_monitors() -> Vec<MonitorInfo>`, `pub fn resolve_target_monitor<'a>(monitors: &'a [MonitorInfo], saved_device: Option<&str>) -> &'a MonitorInfo`, `pub fn compute_top_center_origin(mon: &MonitorInfo, win_phys_w: i32) -> (i32, i32)`, `pub fn dip_to_phys(dip: f32, dpi: u32) -> i32`, `pub fn phys_to_dip(phys: i32, dpi: u32) -> f32`.

- [ ] **Step 1: Write failing tests in `src/platform/monitors.rs` covering 125% DPI (`120` DPI) scaling, primary `(0,0)` sorting when secondary monitor is at `(-1920, 0)`, and stable `device_name` fallback.**
- [ ] **Step 2: Run `cargo test monitors` -> verify FAIL.**
- [ ] **Step 3: Implement `monitors.rs` using `EnumDisplayMonitors`, `GetMonitorInfoW`, and `GetDpiForMonitor`.**
- [ ] **Step 4: Run `cargo test monitors` -> verify PASS.**
- [ ] **Step 5: Commit `feat: add PerMonitorV2 DPI math and multi-monitor enumeration`.**

---

### Task 4: Activity Arbiter, Spring Physics & Focus Timer (`src/services/arbiter.rs`, `src/services/timer.rs`)

**Files:**
- Create: `src/services/mod.rs`
- Create: `src/services/arbiter.rs`
- Create: `src/services/timer.rs`

**Interfaces:**
- Produces: `pub enum IslandState { Idle, Compact, Split, Expanded }`, `pub enum IslandTab { NowPlaying, Devices, Focus, Shelf }`, `pub struct ArbiterSnapshot`, `pub struct IslandArbiter`, `pub struct FocusTimer`, `pub fn format_duration(seconds: f64, is_live: bool) -> String`.

- [ ] **Step 1: Write failing unit tests for: `format_duration` (`195*60+8 -> "3:15:08"`, `0` live -> `"LIVE"`), orthogonal `user_hidden`/`game_hidden`, hover-dwell `140ms` threshold, click-outside collapse (ignored when `pinned`), `Split` activation when media + focus timer are both active, and spring animation convergence (`is_animating() == false` within 500ms).**
- [ ] **Step 2: Run `cargo test services` -> verify FAIL.**
- [ ] **Step 3: Implement `timer.rs` and `arbiter.rs`.**
- [ ] **Step 4: Run `cargo test services` -> verify PASS.**
- [ ] **Step 5: Commit `feat: add Activity Arbiter, spring physics, and Focus Timer`.**

---

### Task 5: Hardware & Media Sensors (`src/sensors/media.rs`, `src/sensors/audio.rs`, `src/sensors/battery.rs`)

**Files:**
- Create: `src/sensors/mod.rs`
- Create: `src/sensors/media.rs`
- Create: `src/sensors/audio.rs`
- Create: `src/sensors/battery.rs`

**Interfaces:**
- Produces: `MediaSnapshot`, `MediaEngine` (SMTC event callbacks on MTA thread + `is_known_player` priority + `VK_MEDIA_*` fallback + WIC `<=128x128` BGRA LRU cache), `AudioSnapshot`, `AudioEngine` (`IAudioEndpointVolumeCallback` + `IMMNotificationClient`), `DeviceBattery`, `BatteryEngine` (fixed `{104EA319-6EE2-4701-BD47-8DDBF425BBE5}, 2` + `ContainerId` dedup + `OnceLock` XInput).

- [ ] **Step 1: Write failing unit tests for: `select_best_session` (`knownPlayers` priority over non-media apps), `clean_bt_device_name` (strips `Hands-Free`, `Stereo`, `A2DP`), `classify_device_icon`, `dedup_devices_by_container`, `BatteryEngine` GUID constant assertion (`0x104EA319_6EE2_4701_BD47_8DDBF425BBE5`), and 5-entry LRU cover eviction.**
- [ ] **Step 2: Run `cargo test sensors` -> verify FAIL.**
- [ ] **Step 3: Implement `media.rs`, `audio.rs`, and `battery.rs`.**
- [ ] **Step 4: Run `cargo test sensors` -> verify PASS.**
- [ ] **Step 5: Commit `feat: implement event-driven WinRT SMTC, CoreAudio, and fixed SetupAPI/XInput sensors`.**

---

### Task 6: Custom Font Loader & Direct2D / DirectComposition Renderer (`src/ui/fonts.rs`, `src/ui/renderer.rs`)

**Files:**
- Create: `src/ui/fonts.rs`
- Create: `src/ui/renderer.rs`

**Interfaces:**
- Consumes: `ui/icons.rs`, `services/arbiter.rs`, `sensors/*`, `assets/fonts/Inter-*.ttf`
- Produces: `pub struct IslandRenderer`, `pub struct HitTarget { pub rect: DipRect, pub action: UiAction }`, `pub fn compute_pill_rects(snap: &ArbiterSnapshot) -> Vec<DipRect>`, `IslandRenderer::new(hwnd: HWND, dpi: u32)`, `IslandRenderer::render(snap: &ArbiterSnapshot, clock_text: &str, dpi: u32) -> Result<Vec<HitTarget>, String>`.

- [ ] **Step 1: Write failing tests for: embedded Inter font byte headers (`0x00010000` / `OTTO`), `compute_pill_rects` producing 1 rect in `Idle`/`Compact`/`Expanded` and 2 separated rects with a 12px gap in `Split`, and `HitTarget` click-zone resolution for Play/Prev/Next/Volume/Tabs/Hide.**
- [ ] **Step 2: Run `cargo test ui` -> verify FAIL.**
- [ ] **Step 3: Implement `fonts.rs` (DirectWrite `IDWriteFontCollectionLoader` + `SF Pro` system probe + `tnum`/`cv02..cv11` typography) and `renderer.rs` (D3D11 + DXGI swapchain + DirectComposition + Direct2D squircle shell, top highlight, SF SVG paths, album art bitmap upload, waveform, battery rings, volume capsule, focus timer, and file shelf view).**
- [ ] **Step 4: Run `cargo test ui` -> verify PASS.**
- [ ] **Step 5: Commit `feat: implement Direct2D/DirectComposition renderer and Inter DirectWrite loader`.**

---

### Task 7: Win32 Overlay Window, `SetWindowRgn`, GameMode, Tray, Autostart & File Shelf

**Files:**
- Create: `src/platform/window.rs`
- Create: `src/platform/gamemode.rs`
- Create: `src/platform/tray.rs`
- Create: `src/platform/autostart.rs`
- Create: `src/services/shelf.rs`
- Modify: `src/main.rs`

**Interfaces:**
- Produces: `gamemode::is_rect_covering_monitor`, `window::build_window_rgn_rects(rects: &[DipRect], dpi: u32) -> HRGN`, `shelf::FileShelf`, full Win32 message loop (`WM_PAINT`, `WM_TIMER` only while animating/hover-dwelling/timer-ticking, `WM_MOUSEMOVE`, `WM_LBUTTONDOWN`, `WM_MBUTTONDOWN`, `WM_MOUSEWHEEL`, `WM_DROPFILES`, `WM_DEVICECHANGE`, `WM_DPICHANGED`, `WM_HOTKEY`, `WM_TRAYICON`, `WM_APP_WAKE`).

- [ ] **Step 1: Write failing tests for: `is_rect_covering_monitor` (exclusive/borderless fullscreen vs normal window vs desktop), `FileShelf` dedup/8-item cap/missing-file check, and `build_rgn_coords` multi-rect DPI scaling.**
- [ ] **Step 2: Run `cargo test` -> verify FAIL.**
- [ ] **Step 3: Implement `window.rs` (`SetWindowRgn`, transient `WH_MOUSE_LL` ONLY while expanded to catch click-outside without stealing focus, `RegisterHotKey(Ctrl+Alt+H)`), `gamemode.rs` (`SetWinEventHook` + `SHQueryUserNotificationState`), `tray.rs`, `autostart.rs`, `shelf.rs`, and wire `src/main.rs`.**
- [ ] **Step 4: Run `cargo test` and `cargo build --release` -> verify PASS.**
- [ ] **Step 5: Commit `feat: wire Pure Rust Win32 overlay, game auto-hide, tray, autostart, and file shelf`.**

---

### Task 8: End-to-End Verification, RAM/Size Benchmarks, GitHub CI & Deployment

**Files:**
- Create: `.github/workflows/release.yml`
- Create: `LICENSE` (MIT + third-party OFL notice)
- Create: `README.md`

- [ ] **Step 1: Verify release binary (`<= 10 MB` on disk, zero non-system DLLs via `llvm-objdump -p`).**
- [ ] **Step 2: Launch `target/release/islanddanik.exe` live on Windows 11 and verify:**
  - Process `WorkingSet64` (`<= 10 MB` target) and CPU `%` in steady state
  - `IsHungAppWindow == false` and zero Ghost Window
  - Zero focus steal (`GetForegroundWindow()` stays on active test window when clicking Play/Pause/Volume/Tabs)
  - Visual screenshot via `agent-desktop` confirming `#000000` pill, SF SVGs, `Inter` typography, and `Expanded` tabs
- [ ] **Step 3: Run multi-angle code review & adversarial check (via `run_workflow` or direct audit) and fix any Critical/Important findings with TDD.**
- [ ] **Step 4: Create GitHub repository `dancho133/islanddanik`, push `main` + `feat/v1-pure-rust`, and verify `.github/workflows/release.yml` cloud MSVC build passes green.**
- [ ] **Step 5: Run `/aar-loop` reflection and record `LESSONS.md`.**
