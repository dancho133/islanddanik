# Light Island v2.1 Staged & Multi-Agent Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Execute sequentially by Stage with fresh reviewer gates (`subagent-driven-development` + `Context Mode`). Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver Light Island v2.1 — a stutter-free 144/240/360 Hz pure-Rust Windows 11 Dynamic Island overlay with monochrome smoked-graphite/silver macOS craft, native variable display typography, enlarged `552×328` Home (Clock + Calendar `Monday, November 30` + inline To-Do + monochrome official-vector Quick Apps), clean repo/AppData reset, fresh GitHub clone install, `aar-loop`, and visual `diagram-design` proof.

**Architecture:** Extract window translation out of the single bounded native-BGRA `GdiDibSurface` via virtual-screen springs `(screen_x, screen_y)` committed atomically through `UpdateLayeredWindowIndirect`, driven by a non-starving QPC deadline scheduler synchronized to `DwmGetCompositionTimingInfo` / `EnumDisplaySettingsW`. Consolidate DirectWrite typography on `IDWriteFactory6` (`Segoe UI Variable` optical sizing + `SF Pro Display` priority) and unify all UI surfaces behind 4 reusable monochrome tokens/primitives with SVG brand vectors.

**Tech Stack:** Rust 2024 (`windows 0.62`, `tiny-skia 0.12`, `serde`/`serde_json`), Win32 DirectWrite + WASAPI Loopback + Layered GDI (`0` D3D11/third-party DLLs), Python (`scripts/gen_icons.py`, `diagram-design`, `aar-loop`), `orca computer` CLI.

**Spec:** [2026-11-30-light-island-v2.1-design.md](file:///C:/Users/%D0%90%D0%B4%D0%BC%D0%B8%D0%BD%D0%B8%D1%81%D1%82%D1%80%D0%B0%D1%82%D0%BE%D1%80/Desktop/islanddanik/docs/superpowers/specs/2026-11-30-light-island-v2.1-design.md)

---

## Global Constraints

- Binary size `LightIsland.exe <= 10 MB`; runtime `PrivateMemorySize64 <= 10.0 MB`; `0` third-party/non-system DLLs (`d3d11.dll`, `dxgi.dll`, etc. forbidden).
- Single-RGBA/BGRA pipeline (`<= 2.5 ms` steady/morph frame budget at 1.0x–1.5x DPI; `0` dropped timer ticks at `1000 Hz` mouse polling).
- Zero `#000000` solid void fill; zero green `(48,209,88)` pixels; zero blue `(78,161,255)` / `(10,132,255)` hover/snap/focus rims; monochrome silver/graphite palette only (`Silver` EQ default).
- Backwards-compatible `settings.json` migration (`schema_version = 3`, aliases for `"rgb"`/`"adaptive"`/`"silver"`) and untouched `%LOCALAPPDATA%\LightIsland\notes.json` (plus UTF-8 BOM tolerance).
- Preserve `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\LightIsland` autostart; zero secrets/keys in git; clean workspace & `%LOCALAPPDATA%\LightIsland` (remove `design-reference/`, `docs/notebook/`, stale test artifacts) before final GitHub push & clean clone reinstall.
- MinGW build rule (`LESSONS.md`): pass ONLY `-L native=<short_libgcc>` with `x86_64-w64-mingw32-clang` (never add `x86_64-w64-mingw32/lib`). Launch detached strictly via Desktop `ShellWindows` (`SWC_DESKTOP`) COM outside sandbox Job Objects.

---

## Multi-Agent Orchestration & Skill Governance Map

```
  [Coordinator (Main Session)] ─── Always enforces: Context Mode · be-ambitious · AAR Loop
       │
       ├── Phase 0 (Done): /grill-me (6 gates) + Parallel Goldfish Review
       │      (egm-design · egm-codebase-details · egm-zoom-out · egm-inventive-catalyst)
       │
       ├── Stage A [Subagent: Engine & Timing] ─── src/platform/{window,monitors}.rs, src/services/arbiter.rs, src/sensors/media.rs
       │      └── Review Gate A: cargo test --locked + QPC/spring unit tests + offscreen timing assert
       │
       ├── Stage B [Subagent: Fonts, Tokens & SVG] ─── assets/icons/svg/, scripts/gen_icons.py, src/config.rs, src/ui/{fonts,icons_data,icons}.rs, src/platform/apps.rs
       │      └── Review Gate B: cargo test --locked + glyph/Cyrillic/contrast/vector asset checks
       │
       ├── Stage C [Coordinator + Renderer UI] ─── src/ui/renderer.rs, src/services/notes.rs, src/platform/window.rs (Home wiring)
       │      └── Review Gate C: offscreen 552x328 + calendar + idle BitBlt tests + bench < 2.5ms + binary <= 10MB
       │
       └── Stage D [Audit, Cleanup & Live Proof] ─── Fresh Reviewer (Apple HIG + Unslop + Antialgorithm)
              ├── Clean repo/AppData -> Secret scan -> GitHub push + release v2.1.0 -> Clean clone build & launch
              ├── Live Verification via orca-computer-use (`orca computer ...` clicks, drag/snap, calendar, To-Do, Ctrl+Alt+H)
              ├── Run aar-loop (`scripts/append_lesson.py`)
              └── Generate diagram-design interactive HTML/SVG/PNG architecture & verification proof
```

**Communication Protocol Between Coordinator & Subagents:**
1. Every subagent receives exact **owned file paths**, exact **Interfaces (`Consumes`/`Produces`)**, and strict **Context Mode** instructions (`ctx_search`, capped `read_file <= 150 lines`, NEVER read `.ico`/`.ttf`/`.icns` binaries).
2. Coordinator inspects each subagent's diff & runs `cargo test --locked` after merging before unlocking the next dependent stage (Stage A -> Stage B+C -> Stage D).
3. Only the **Stage D Verification Gate** uses `orca-computer-use` on the real running `LightIsland.exe` on `WinSta0\Default` (no uncontrolled background `DeepCoder` scripts editing and clicking simultaneously).

---

## Review Focus (Uncovered Input Classes Pinned by Tests)

1. **1000 Hz `WM_MOUSEMOVE` Input Flood During 144/240 Hz Spring Morph:** Scheduler must advance `next_tick_qpc` deterministically and never starve `on_frame_tick` or reset waitable timer on input wakeups (`step_deadline_scheduler_under_input_flood`).
2. **Drag Release Far Outside `HOST_W_DIP` Across Multi-Monitor Negative Coordinates:** Screen-space springs (`screen_x`, `screen_y`) must interpolate smoothly from arbitrary virtual desktop `(x, y)` (including negative secondary monitor coordinates) back to `TopCenter` without single-frame teleport clamping (`screen_spring_glides_across_monitors_without_teleport`).
3. **Mixed-DPI Monitor Seam Mid-Drag + `WM_CAPTURECHANGED` During Alt+Tab:** DIP grab anchor (`grab_from_pill_dip`) prevents cursor offset jump when scaling from `1.0x -> 1.5x`, and capture loss resets drag state without leaking mouse capture (`dpi_change_preserves_dip_grab_and_capture_loss_resets`).
4. **Legacy `%LOCALAPPDATA%\LightIsland\settings.json` (`schema_version: 2`, `"eq_color_mode": "adaptive"`) + UTF-8 BOM `notes.json`:** Loading old settings migrates safely to `Silver` EQ + `SegoeVariable` font while preserving custom `monitor_device`/`dock_position` and loading BOM-prefixed `notes.json` intact (`legacy_v2_config_and_bom_notes_migrate_cleanly`).
5. **Expanded Monochrome Shell Contrast & Zero Forbidden Hues:** Offscreen rendered pixels across `Idle` pill, `Home` Clock/Calendar/To-Do/`2×4` Quick Apps, `SnapPreview` border, and `Silver` EQ must contain **0** green (`g > r + 25 && g > b + 25`), **0** blue border (`b > r + 40`), **0** pure `#000000` solid void fill inside the pill, and `>= 4.5:1` luminance ratio on Clock/Calendar/To-Do primary labels (`offscreen_monochrome_contrast_and_zero_green_blue_audit`).

---

## Stage A: 144/240/360 Hz Engine, QPC Deadline Pacing & Virtual-Screen Drag/Snap

### Task 1: Non-Starving QPC Deadline Scheduler & Dynamic Display Refresh (`src/platform/window.rs`)

**Files:**
- Modify: `src/platform/window.rs` (`DEFAULT_FRAME_HZ`, `refresh_hz_to_period_100ns`, `query_display_refresh_hz`, `QpcClock`, `needs_high_rate_tick`, `refresh_monitors`, message loop `'msg_loop`)
- Modify: `src/sensors/media.rs` (`MediaSnapshot::cover: Option<Arc<CoverArt>>`)

**Interfaces:**
- Produces:
  - `pub struct FrameScheduler { pub next_tick_qpc: i64, pub armed_qpc: Option<i64> }` with pure testable `pub fn advance_deadline(now_qpc: i64, next_qpc: i64, period_qpc: i64) -> (bool, i64)`
  - `pub fn query_effective_refresh_hz(device_name: &str) -> u32` (uses `DwmGetCompositionTimingInfo` `qpcRefreshPeriod`/`rateRefresh`, fallback `EnumDisplaySettingsW` where `<= 1` maps to `60`, clamped `24..=500`)
  - `pub struct MediaSnapshot { ..., pub cover: Option<Arc<CoverArt>>, ... }`

- [ ] **Step 1: Write failing unit tests for deadline scheduler and refresh fallback (`src/platform/window.rs`)**
  Add tests:
  - `step_deadline_scheduler_under_input_flood`: simulate 1000 Hz wakeups at +1 ms intervals with `period_qpc` for 240 Hz; assert ticks fire at ~4.167 ms spacing without resetting `next_qpc`, and after a 40 ms stall `next_qpc` snaps forward to `now_qpc + period_qpc` (no burst catch-up).
  - `refresh_hz_fallback_handles_virtual_and_high_rates`: assert `0`/`1 -> 60`, `240 -> 240`, `360 -> 360`.
- [ ] **Step 2: Run tests to verify failure**
  Run `cargo test --locked window::tests` — FAIL (`advance_deadline` not defined).
- [ ] **Step 3: Implement `MediaSnapshot::cover: Arc<CoverArt>`, `FrameScheduler`, `DwmGetCompositionTimingInfo` + `EnumDisplaySettingsW` refresh query, decouple `WM_MOUSEMOVE` synchronous renders, and add one-shot expiry sleep for static `VolumeHud`/`Notification` holds**
- [ ] **Step 4: Run `cargo test --locked` to verify PASS**

---

### Task 2: Virtual-Screen Springs, DIP Drag Anchor & Atomic `UpdateLayeredWindowIndirect` (`src/services/arbiter.rs`, `src/platform/monitors.rs`, `src/platform/window.rs`)

**Files:**
- Modify: `src/services/arbiter.rs` (add `screen_x: SpringScalar`, `screen_y: SpringScalar`, `screen_initialized: bool`, step methods cleanly matching `omega = 22.0, zeta = 0.88` critically damped feel)
- Modify: `src/platform/monitors.rs` (add `pub fn virtual_desktop_bounds(monitors: &[MonitorInfo]) -> [i32; 4]` & `pub fn clamp_host_virtual(...)`)
- Modify: `src/platform/window.rs` (`PillDragState` using `grab_from_pill_dip: [f32; 2]`, `update_pill_drag`, `finish_pill_drag`, `reposition_host_to_dock`, `WM_DPICHANGED` guard when `self.pill_drag.is_some()`, `WM_CAPTURECHANGED` handler, remove `SetWindowPos` moves during drag/glide!)

**Interfaces:**
- Produces:
  - `Arbiter::screen_x: SpringScalar`, `Arbiter::screen_y: SpringScalar`
  - `Arbiter::step_screen(&mut self, dt_secs: f32) -> bool`
  - `monitors::virtual_desktop_bounds(monitors: &[MonitorInfo]) -> [i32; 4]`

- [ ] **Step 1: Write failing unit tests (`arbiter.rs` & `monitors.rs`)**
  - `screen_spring_glides_across_monitors_without_teleport`: set initial drop at `-1600.0` (left secondary monitor), target `704.0` (primary TopCenter); step 60 frames at `1.0/144.0`; verify monotonic smooth progression from `-1600.0` with `0` jumps > `150.0 px/tick` and convergence to `704.0`.
  - `dpi_change_preserves_dip_grab_and_capture_loss_resets`: compute new screen host corner when DPI switches `1.0x -> 1.5x` under cursor `[1920, 40]`; assert cursor remains anchored on same relative pill point in DIPs (`abs_err < 1.5 px`).
- [ ] **Step 2: Run tests to verify failure**
- [ ] **Step 3: Implement `screen_x`/`screen_y` springs, virtual bounds clamping, `WM_CAPTURECHANGED` + `WM_DPICHANGED` drag guards, and zero-`SetWindowPos` layered position tracking**
- [ ] **Step 4: Run `cargo test --locked` to verify PASS**

---

## Stage B: Typography, Monochrome Tokens, Settings v3 Migration & Official SVG Brand Vectors

### Task 3: `FontPreset`, `IDWriteFactory6` Variable Axes, Tracking & Zero-Alloc Tight Cache (`src/config.rs`, `src/ui/fonts.rs`)

**Files:**
- Modify: `src/config.rs` (`CONFIG_SCHEMA_VERSION = 3`, `FontPreset` enum, `EqColorMode::Silver` default + backwards-compatible serde aliases, schema migration keeping user `monitor_device`/`dock_position`)
- Modify: `src/ui/fonts.rs` (`FontSystem::new`, `FontPreset` selection, `IDWriteFactory6` typographic `"Segoe UI Variable"` + verified `SF Pro Display`, `SetFontAxisValues` (`wght`/`opsz`), `SetCharacterSpacing`, `IDWriteFontFallbackBuilder`, zero-alloc hash lookup + cropped `GetAlphaTextureBounds`, `MAX_TEXT_CACHE = 192`)

**Interfaces:**
- Produces:
  - `pub enum FontPreset { SegoeVariable, Inter, CascadiaMono }`
  - `pub enum EqColorMode { #[default] Silver, Adaptive, Rgb }` (with aliases preserving `"rgb"`, `"adaptive"`)
  - `FontSystem::set_preset(&mut self, preset: FontPreset)`
  - `FontSystem::draw_text(..., tracking_em: f32, ...)` (tight negative display tracking for Hero Clock/Pill Clock without breaking morph cache!)

- [ ] **Step 1: Write failing unit tests (`src/config.rs` & `src/ui/fonts.rs`)**
  - `legacy_v2_config_and_bom_notes_migrate_cleanly`: parse v2 JSON (`"schema_version": 2`, `"eq_color_mode": "adaptive"`) -> asserts `schema_version == 3`, `eq_color_mode == EqColorMode::Silver`, `font_preset == FontPreset::SegoeVariable`, and preserves `dock_position` / `monitor_device`.
  - `font_system_resolves_variable_cyrillic_and_clock_tight_bounds`: rasterizes `"16:41"` at `44.0 DIP` (`SemiBold`, `-0.025` tracking) and `"Понедельник, Заметка"` Cyrillic; asserts non-zero glyph bounds matching crisp pixel width (`w_px > 0`, `font_family` is `"SF Pro Display"` or `"Segoe UI Variable"` or fallback without panic).
- [ ] **Step 2: Run tests to verify failure**
- [ ] **Step 3: Implement `config.rs` migration + `IDWriteFactory6` typographic axes, fallback builder, and zero-alloc `Arc<RasterizedText>` cache**
- [ ] **Step 4: Run `cargo test --locked` to verify PASS**

---

### Task 4: Monochrome SVG Brand Icons & Lightweight `apps.rs` (`assets/icons/svg/`, `scripts/gen_icons.py`, `src/ui/icons_data.rs`, `src/platform/apps.rs`)

**Files:**
- Move SVGs cleanly (`design-reference/svg/*.svg` -> `assets/icons/svg/`) & add/update `gemini.svg`, `chatgpt.svg`, `whatsapp.svg`, `spotify.svg`, `screenshot.svg` (monochrome viewfinder), `everything.svg`, `google.svg`, `taskmgr.svg`, `calendar.svg`, `check.svg`
- Modify: `scripts/gen_icons.py` (point input dir to `assets/icons/svg`, generate crisp `ShapePrim` vectors for `src/ui/icons_data.rs`)
- Modify: `src/ui/icons.rs` & `src/ui/icons_data.rs` (add `IconId::{Whatsapp, Spotify, Everything, Google, TaskMgr, Calendar, ChevronLeft, ChevronRight}` and updated `Gemini`, `ChatGpt`, `Screenshot` paths)
- Modify: `src/platform/apps.rs` (drop heavy `IShellItemImageFactory` Shell COM fallback; ensure ZapFast/Spotifast/Everything/Google/TaskMgr map cleanly by `app.id` to crisp vector icons & keep focus/launch behavior intact)

**Interfaces:**
- Produces:
  - `IconId::{Gemini, ChatGpt, Whatsapp, Spotify, Everything, Google, TaskMgr, Screenshot, Calendar, ChevronLeft, ChevronRight}`
  - `quick_app_icon_id(id: &str) -> IconId`

- [ ] **Step 1: Write failing test (`icons_data` & `apps`)**
  - `brand_vector_icons_parse_non_empty_paths`: assert every `IconId::ALL` parses via `parse_svg_path` with zero errors and `> 0` primitives, including `Gemini`, `ChatGpt`, `Whatsapp`, `Spotify`, `Screenshot`.
- [ ] **Step 2: Run test to verify failure**
- [ ] **Step 3: Update SVGs -> run `python scripts/gen_icons.py` -> remove `IShellItemImageFactory` from `apps.rs`**
- [ ] **Step 4: Run `cargo test --locked` to verify PASS**

---

## Stage C: Native-BGRA Monochrome Renderer, Enlarged `552×328` Home, Inline Calendar & Live To-Do Checklist

### Task 5: Pure Integer Calendar + BOM-Safe `NotesStore` + Renderer Architecture Refactor (`src/services/{calendar.rs,notes.rs}`, `src/ui/renderer.rs`)

**Files:**
- Create: `src/services/calendar.rs` (`CalendarDay`, `MonthGrid`, `local_calendar_snapshot(year, month, day, dow) -> CalendarSnapshot`)
- Modify: `src/services/mod.rs` & `src/services/notes.rs` (`pub mod calendar;`, UTF-8 BOM strip in `load_notes`)
- Modify: `src/ui/renderer.rs`:
  - `EXPANDED_W_DIP = 552.0`, `EXPANDED_H_DIP = 328.0`, `EXPANDED_R_DIP = 36.0`, `HOST_W_DIP = 584.0`, `HOST_H_DIP = 360.0`
  - **Native BGRA premultiplied pipeline** end-to-end (`GdiDibSurface`, `CoverArt` blit, `fill_rr_fast`, `blend_alpha_mask_into_pixmap`, `tiny-skia` inverse channel adapter, `UpdateLayeredWindowIndirect` with `prcDirty` + position-only commit helper!)
  - **Corner SDF strip cache (`<= 256 KB`)** + `4×4` Bayer-dithered Smoked Charcoal gradient (`#1E2025` -> `#131418 @ 0.945`) + asymmetric top silver rim (`#E6E9F0 @ 0.24`) + double-halo monochrome white snap reticle (0 green, 0 blue, 0 flat black)
  - 4 shared primitives: `draw_surface_card`, `draw_task_row`, `draw_glyph_tile`, `draw_calendar_grid`
  - `Idle` pill (`136×34 DIP`): crisp centered `15.5 DIP` clock (`wght 550`, `-0.02em`), green dot deleted completely
  - `Home`: Top Hero Clock (`44 DIP`) + `"Monday, November 30"` button + 7-day strip + top-right Media card (`Silver` EQ default); Bottom Left = interactive To-Do checklist (`NotesStore` shared, inline `+ Add` entry mode, polarity-inverted `#E8EAEE` custom checkmarks); Bottom Right = `2×4` monochrome keycap grid (`125×38 DIP`) with authentic monochrome `Gemini`, `ChatGPT`, `WhatsApp`, `Spotify`, `Capture` viewfinder, `Everything`, `Google`, `Task Mgr`; inline toggleable `7×6` Month Calendar view + Settings controls for `FontPreset` (`Segoe Variable` / `Inter` / `Cascadia`) and `EqColorMode` (`Silver` / `Adaptive` / `RGB`)

**Files Also Wired:**
- Modify: `src/platform/window.rs` (`home_calendar_open: bool`, `calendar_month_offset: i32`, `home_note_adding: bool`, `HitTarget` routing for Home To-Do toggles/inline add, Calendar toggle/month chevrons, `FontPreset` switch, `EqColorMode` 3-way cycle, `Esc` dismissal)

- [ ] **Step 1: Write failing tests (`calendar.rs` + `notes.rs` + `renderer.rs`)**
  - `calendar_nov_30_2026_is_monday_and_42_cell_grid_valid`
  - `offscreen_monochrome_contrast_and_zero_green_blue_audit`: render `Idle`, `Home` default, `Home` w/ checked To-Do, `Home` Calendar open, and `SnapPreview` offscreen via DIB/pixmap; assert `0` saturated green pixels, `0` saturated blue pixels, smoked charcoal gradient center (`R,G,B` in `15..42`, NOT `(0,0,0)`), white snap border (`> 210,210,210`), and `< 2.5 ms` release render latency in bench check.
- [ ] **Step 2: Run tests to verify failure**
- [ ] **Step 3: Implement `calendar.rs`, BOM-safe `notes.rs`, native-BGRA `renderer.rs` primitives/Home layout, and `window.rs` hit wiring**
- [ ] **Step 4: Run `cargo test --locked` (and release render bench) to verify PASS**

---

## Stage D: Unslop/Apple Audit, Clean Sweep, GitHub `v2.1.0` Clean Clone & Live `orca-computer-use` + `AAR` + `diagram-design` Proof

### Task 6: Fresh Multi-Lens Code & Visual Audit + Workspace/AppData Clean Sweep

- [ ] **Step 1: Dispatch fresh reviewer (`egm-codebase-details` / `apple-design-skill` / `unslop`)** over `src/ui/` and offscreen PNG renders (`check` contrast >= 4.5:1, zero slop signs, `< 10 MB` RAM & binary, `0` non-system DLL imports via `dumpbin`/`objdump`). Fix any finding immediately.
- [ ] **Step 2: Clean workspace & `%LOCALAPPDATA%\LightIsland\` cleanly:**
  - Delete `design-reference/`, `docs/notebook/`, `concepts_brief.md`, `docs/superpowers/plans/2026-11-29-islanddanik-pure-rust-v1.md`, temp test folders (`test_media/`, `test_shots/`, `agent-desktop/`), verify `%LOCALAPPDATA%\LightIsland\notes.json` preserved.
  - Update `README.md`, `docs/DESIGN_LOCK.md`, `docs/SPEC.md` (or consolidate concisely so `README.md` matches v2.1 100%).
- [ ] **Step 3: Secret & cleanliness scan:** inspect `git status`, `git diff`, scan for tokens/keys/absolute user credentials, verify `cargo test --locked` and release build pass cleanly.

### Task 7: GitHub Release + Fresh Clean Clone Verification + Live `orca-computer-use` + `AAR Loop` + `diagram-design`

- [ ] **Step 1: Commit & push clean `main` + tag `v2.1.0` to `github.com/dancho133/islanddanik`**, monitor GitHub Actions CI (`windows-latest` MSVC build + release asset upload) until `completed success`.
- [ ] **Step 2: Fresh clean-clone rebuild on user's machine:** verify from fresh clone of `origin/main` cleanly synced into `c:\Users\Администратор\Desktop\islanddanik` (stop running instance -> replace clean repo state -> compile `cargo build --release --locked --bin LightIsland` -> check `.exe` <= 10 MB & `objdump` system-DLLs-only -> ensure `HKCU\...\Run\LightIsland` points to clean path -> launch onto `WinSta0\Default` via Desktop `ShellWindows` COM).
- [ ] **Step 3: Live `orca-computer-use` + telemetry verification:**
  - Run `orca computer capabilities --json`, verify `LightIsland` running cleanly (`PrivateMemorySize64 <= 10 MB`, `Ctrl+Alt+H` registered).
  - Test expanding `Home`, inspecting Clock + `"Monday, November 30"`, opening inline Calendar month grid, toggling a To-Do checkbox & verifying `notes.json` persistence, triggering smooth drag & snap-back via `orca computer drag`, taking final visual screenshots (`agent-desktop screenshot --screen 0` / `orca computer`) to visually inspect rendered quality (zero green, zero blue border, crisp monochrome graphite, crisp `Segoe UI Variable` digits!).
- [ ] **Step 4: Run `aar-loop` + generate final `diagram-design` proof:**
  - Run `python ...aar-loop/scripts/append_lesson.py` capturing concrete technical lessons from v2.1 into `LESSONS.md`.
  - Use `diagram-design` to generate the branded interactive HTML/SVG/PNG architecture & verification summary diagram in artifacts showing the full multi-agent pipeline, render/timing path, and verified benchmark/RAM numbers, then present the final concise Russian report with clickable links and exact metrics.
