# Light Island v2.4 & Distribution (Stage 2 / PR #3) Design Specification

**Date:** 2026-12-10  
**Target Repository:** `dancho133/islanddanik`  
**Preceding Release:** [`v2.3.0`](https://github.com/dancho133/islanddanik/releases/tag/v2.3.0) (`c927aaf` on `main`)  
**Target Deliverables:** PR #3 (`feat/v2.4.0-player-store-web` -> `main` + `v2.4.0` GitHub Release -> MSIX / WinGet / Scoop -> Vercel website deploy)

---

## 1. Problem Statement

With `v2.3.0` live on `main` and GitHub Releases (`2,130,944` bytes exe, `91/91` tests passing, `< 3 ms` render budget), the core engine is stable, yet two gaps block everyday ergonomics and organic adoption:

1. **Media UX gaps observed on desktop captures:**
   - **No collapsed-pill clock visibility during music playback:** In [`Arbiter::effective_state`](../../src/services/arbiter.rs), active media forces `IslandVisualState::Compact` indefinitely, hiding the clock (`21:28`) until audio stops or pauses for `PAUSE_AUTO_RETURN_MS` (`8s`).
   - **Unbalanced Expanded Media (`NowPlaying`) bottom workspace:** In [`render_expanded_media`](../../src/ui/renderer.rs), the lower dock occupies `y0 + 194..266`, leaving `62 DIP` of empty black void down to `y0 + 328` while compressing `Devices`, `Mixer`, transport, and volume onto a single crowded row.
   - **Non-interactive album artwork & `128 px` cover cap:** Clicking the cover thumbnail in `NowPlaying` has no action, and `MAX_COVER_DIM = 128` in [`src/sensors/media.rs`](../../src/sensors/media.rs) blurs artwork if scaled up into a showcase view.
2. **Distribution, Microsoft Store, and GitHub discovery gaps:**
   - GitHub API metadata for `dancho133/islanddanik` shows `topics: []`, `homepage: null`, `license: "NOASSERTION"` (due to an appended font notice in [`LICENSE`](../../LICENSE)), `stargazers_count: 1`, and static SVGs in [`README.md`](../../README.md) rather than real animated captures.
   - No `web/` source exists in this repository; `https://light-island.vercel.app/` serves stale HTML referencing an older `1.7 MB` build with an EV-cert warning, lacks a Microsoft Store `/privacy` route, and belongs to another Vercel team than active CLI session `danik291221-2479`.
   - [`src/platform/autostart.rs`](../../src/platform/autostart.rs) writes directly to `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, which fails MSIX AppContainer certification when packaged for Microsoft Store (`MakeAppx.exe` is available locally in Windows SDK `10.0.22621.0`).

---

## 2. Goals & Non-Goals

### Goals
1. **Track ↔ Clock Compatibility (`Compact` + `Idle` Timer Alternation):** When media is playing and `idle_show_clock && compact_clock_cycle` are enabled, smoothly alternate the collapsed pill on a deterministic `10s` cadence (`7.5s` Track / `2.5s` Clock) using existing `Arbiter` spring interpolation, frozen while hovered, with user toggles in Settings and the system tray.
2. **Balanced Two-Row Lower Controls in `NowPlaying`:** Rebalance `NowPlaying` (`!mixer_open && !media_cover_zoom`) with symmetric margins (`16 DIP` outer tray inset, `26 DIP` bottom clearance leaving clean toast separation) across an enlarged control row (`Devices`, `Mixer`, `296 DIP` transport dock) and a full-width `504 DIP` Master Volume bar (`Mute + slider track + %`).
3. **Clickable Cover Art ("Spotify View"):** Decode active SMTC artwork up to `320 px` (`MAX_COVER_CACHE = 2`) in [`src/sensors/media.rs`](../../src/sensors/media.rs) and add `HitTarget::ToggleCoverArtView` (`76×76` art in standard view, bumped from `74×74`) to open a `232×232 DIP` artwork showcase with subtle ambient cover-palette shading clipped cleanly to pill bounds, metadata, seek bar, transport, and compact volume bar.
4. **Canonical MIT License & MSIX-Safe Autostart:** Extract all 7 SIL OFL embedded font notices from [`LICENSE`](../../LICENSE) into [`THIRD_PARTY_NOTICES.md`](../../THIRD_PARTY_NOTICES.md) so GitHub detects `MIT`, and add `GetCurrentPackageFullName` dispatch in [`src/platform/autostart.rs`](../../src/platform/autostart.rs) using non-blocking MTA `WinRT` calls for `StartupTask` when packaged as MSIX.
5. **Website `web/` + `/privacy` + Vercel Deploy:** Build a bilingual (`EN/RU`), sub-100 KB static showcase in `web/` featuring an interactive Island simulator, honest comparison vs paid tools (`NotchPixel`), `scoop` / `winget` / GitHub Release installers, and `/privacy`, deployed under active Vercel team `danik291221-2479`.
6. **MSIX, `winget`, `scoop` & Organic Growth Kit:** Add [`packaging/msix/`](../../packaging/msix/), CI `.msix` artifact output in [`release.yml`](../../.github/workflows/release.yml), two-phase `packaging/winget/` + `bucket/light-island.json` manifests (backfilled from tagged `v2.4.0` SHA-256), repository metadata (`topics`, `homepage`), real capture scripts, and [`docs/LAUNCH_KIT.md`](../../docs/LAUNCH_KIT.md).

### Non-Goals
- **No automated Store submission or paid EV cert purchase by the agent:** Partner Center registration (`` `$19` `` fee) and portal upload stay user-executed using the CI-built `.msix` and pinned `/privacy` URL.
- **No artificial star buying or bot engagement scripts:** All launch workflows focus on authentic packages, verified benchmarks, and organic developer communities.
- **No custom Vercel domain transfer:** Deploying under `danik291221-2479` publishes a live `.vercel.app` URL immediately; updating `light-island.vercel.app` requires access to the original Vercel team account.
- **No background auto-updater service:** Keeping zero background updater threads preserves the `< 10 MB` idle private memory target and removes network persistence complexity; updates arrive through Store, WinGet, Scoop, or GitHub Releases.

---

## 3. Proposed Architecture

### 3.1 Desktop Application (`v2.4.0`)

**Files:** Modify [`Cargo.toml`](../../Cargo.toml), [`Cargo.lock`](../../Cargo.lock), [`LICENSE`](../../LICENSE), [`src/config.rs`](../../src/config.rs), [`src/i18n.rs`](../../src/i18n.rs), [`src/sensors/media.rs`](../../src/sensors/media.rs), [`src/services/arbiter.rs`](../../src/services/arbiter.rs), [`src/platform/autostart.rs`](../../src/platform/autostart.rs), [`src/platform/tray.rs`](../../src/platform/tray.rs), [`src/ui/renderer.rs`](../../src/ui/renderer.rs), [`src/platform/window.rs`](../../src/platform/window.rs); Create `THIRD_PARTY_NOTICES.md`.

#### A. Compact Track ↔ Clock Timer Alternation & Settings Layout
- **Manifest & Config (`Cargo.toml`, `src/config.rs`):**
  - Bump crate `version` from `"2.3.0"` to `"2.4.0"`.
  - Bump `SCHEMA_VERSION` to `7`; add `pub compact_clock_cycle: bool` (`#[serde(default = "default_true")]`) to `AppConfig`; update existing `schema_version` unit assertions and add a `v6 -> v7` migration test preserving all prior settings.
- **Arbiter Timing State (`src/services/arbiter.rs`):**
  - Extend `Arbiter` with `pub compact_clock_cycle: bool`, `media_cycle_epoch_ms: u64`, `media_cycle_frozen_at_ms: Option<u64>`, `media_cycle_last_key: String`, and `pending_cycle_reset_on_leave: bool`.
  - **Cycle predicate (`media_shows_clock_phase`):** Active only when:
    `self.is_media_visible(snap) && snap.media_playing && !matches!(snap.focus_phase, Some(FocusPhase::Running | FocusPhase::Paused | FocusPhase::Completed)) && idle_show_clock && self.compact_clock_cycle`
  - **State precedence (`effective_state`):** Pass `idle_show_clock: bool` into `effective_state(&self, now_ms: u64, snap: &ActivitySnapshot, idle_show_clock: bool)`. When `media_shows_clock_phase(now_ms, snap, idle_show_clock)` returns `true` (`elapsed = now_ms.saturating_sub(self.media_cycle_epoch_ms) % 10_000 >= 7_500`), return `IslandVisualState::Idle` **before** falling through to the `media_live || focus_live || snap.shelf_count > 0` `Compact` branch. For paused media (`!snap.media_playing`), existing `PAUSE_AUTO_RETURN_MS` (`8s`) continues to apply unchanged.
  - **Deterministic reset & Hover Freeze:** When `snap.media_key` changes or playback transitions idle/paused -> playing while unhovered, set `media_cycle_epoch_ms = now_ms`. When pointer hover over the collapsed pill (`pill_hovered`) is active, store `media_cycle_frozen_at_ms = Some(now_ms)` (independent of the `140ms` `hover_since_ms` dwell timeout and pointer-down clears) and pause phase evaluation; if `media_key` changes during hover, set `pending_cycle_reset_on_leave = true`. On pointer leave, either reset `media_cycle_epoch_ms = now_ms` if pending, or shift `media_cycle_epoch_ms += now_ms.saturating_sub(frozen_ms)` so cadence resumes smoothly without cursor dodging.
- **Wake Scheduling, Tray & i18n (`src/platform/window.rs`, `src/platform/tray.rs`, `src/i18n.rs`):**
  - Update `static_wake_delay_100ns` to include the next `7_500 ms` / `2_500 ms` cycle boundary whenever the cycle predicate is eligible and not hover-frozen, eliminating up to `450 ms` `TIMER_SLOW` drift on Obsidian mode.
  - Add `"Clock w/ Track"` / `"Часы в треке"` strings (`I18nStrings`), `CMD_TOGGLE_CLOCK_CYCLE = 1012` in [`tray.rs`](../../src/platform/tray.rs) `MenuSnapshot` + `show_context_menu` + `handle_tray_cmd`, and `HitTarget::ToggleCompactClockCycle`.
  - **Settings 3×3 Grid Geometry (`src/ui/renderer.rs`):** Rebalance Settings inside `y0 + 48..302` (`4 DIP` clearance above `y0 + 306..322` toast):
    - Row 1 (`Dock`, `Reset`, `Monitor`, `EN/RU`): `y0 + 48, h = 24`.
    - Toggles Grid (3 rows × 3 cols, `168w × 23h`, `y0 + 76, 103, 130` — exact `4 DIP` vertical gaps): slots `(0,0..1,2)` hold the 6 existing toggles; `(2,0)` holds **`"Clock w/ Track"` / `"Часы в треке"`** (`HitTarget::ToggleCompactClockCycle`, visually dimmed when `!idle_show_clock`, plus explanatory toast if toggled while `idle_show_clock == false`); `(2,1)` holds a read-only frosted shortcut pill (`"Ctrl+Alt+H / X"`); `(2,2)` holds `"v2.4.0 · MIT"` so zero cell sits blank.
    - Row 4 (`Theme` & `EQ`): `y0 + 157, h = 25` (`4 DIP` gaps above and below).
    - Row 5 (`Clock Font` & `UI Font` panels): `y0 + 186, h = 116` (`y0 + 186..302`), button rows at `y0 + 210, 240, 270` (`h = 26`, `4 DIP` gaps, `6 DIP` bottom padding).

#### B. Balanced Two-Row Expanded Media Deck
Layout geometry inside `552 × 328 DIP` expanded card (`!mixer_open && !media_cover_zoom`):
- **Header (`y0 + 11..39`):** Unchanged tab strip and right controls.
- **Now Playing Hero (`y0 + 48..124`):**
  - Clickable Cover Art: `DipRect::from_xywh(x0 + 22.0, y0 + 48.0, 76.0, 76.0)` (`r = 16 DIP`, bumped from `74×74`), mapped to `HitTarget::ToggleCoverArtView`, displaying a subtle scrim and corner expand glyph on hover.
  - Title & Artist (`x0 + 112..446`), `EQ` toggle (`x0 + 456, y0 + 54, 42×34`), `DismissMedia` (`x0 + 502, y0 + 56, 28×28`).
- **Seek Bar (`y0 + 128..164`):** Visual track at `y0 + 136` (`6.0 DIP`, `8.0 DIP` hover), `22 DIP` hit rect `(x0 + 22, y0 + 128, 508, 22)`, timestamps at `y0 + 148..164`.
- **Two-Row Volumetric Control Deck (`y0 + 172..302`, enclosed in borderless frosted tray `x0 + 16, y0 + 172, w = 520, h = 130, r = 24` -> `4 DIP` clearance above `y0 + 306` toast, `26 DIP` bottom padding):**
  - **Control Row A (`y0 + 180..240`):**
    - `Devices` pill (`x0 + 24, y0 + 184, 136, 52`, `r = 18`): white battery ring + device icon + `%` + chevron (`HitTarget::Tab(IslandTab::Devices)`).
    - `Mixer` pill (`x0 + 168, y0 + 184, 56, 52`, `r = 18`): `22 DIP` sliders icon (`HitTarget::ToggleMixer`).
    - `Transport` dock (`x0 + 232, y0 + 180, 296, 60`, `r = 22`, ending at `x0 + 528`): `4 DIP` outer inner pad + `Prev` (`76×52`) + `10` gap + Hero `Play/Pause` (`116×52`) + `10` gap + `Next` (`76×52`) + `4 DIP` outer inner pad = `296 DIP`.
  - **Volume Row B (`y0 + 248..294`, `46 DIP` high spanning `x0 + 24..528 = 504 DIP`):**
    - Full-width frosted Volume bar (`r = 18`):
      - `VolumeMute` (`x0 + 28, y0 + 251, 44, 40`) -> `HitTarget::VolumeMute`.
      - `VolumeBar` (`x0 + 78, y0 + 251, 390, 40`, visual `8 DIP` pill track at `y0 + 267..275` with active fill and hover thumb) -> `HitTarget::VolumeBar`.
      - Percentage label (`x0 + 472, y0 + 251, 52, 40`, `14pt SemiBold`, right-aligned `"83%"` / mute badge).
- **Shared Track Geometry Helpers (`src/ui/renderer.rs`, `src/platform/window.rs`):**
  - Replace hardcoded seek/volume bounds with `seek_track_rect(pill, media_cover_zoom) -> DipRect` and `volume_track_rect(pill, visual, mixer_open, media_cover_zoom, vol_expand_t) -> Option<DipRect>`, wired across `apply_seek_at`, `apply_volume_at`, `volume_scalar_from_hit`, `over_vol_capsule`, rendering, and geometry unit tests.

#### C. Spotify-Style Cover Art Showcase
- **Bounded Artwork Resolution & RAM Budget (`src/sensors/media.rs`, `src/ui/renderer.rs`):**
  - Decode SMTC cover art up to `320 px` (`MAX_COVER_DIM = 320`) with `MAX_COVER_CACHE = 2` (`<= 0.8 MB` worst-case RGBA cache).
  - Pass `frame.shelf_page` to `sync_shelf_thumbs` and unconditionally retain only active-page Shelf thumbnails (`+ active preview`), keeping warm runtime RAM strictly `< 10 MB` without Win32 PSAPI polling.
- **State Lifecycle & Hit Testing (`src/platform/window.rs`, `src/ui/renderer.rs`):**
  - Add `pub media_cover_zoom: bool` to `AppController` and `RenderFrameData`, and pass `media_cover_zoom: bool` into `expanded_hit_regions`, `hit_test`, and all 5 existing call sites.
  - Enforce mutual exclusion (`ToggleCoverArtView` sets `mixer_open = false`; `ToggleMixer` sets `media_cover_zoom = false`).
  - Clear `media_cover_zoom = false` across all exit paths: `collapse_island()`, `trigger_screenshot()`, `WM_LBUTTONDBLCLK`, `CMD_TOGGLE_EXPAND`, `DismissMedia`, tab switch away from `NowPlaying`, and inside `on_frame_tick_at` whenever `!is_media_visible`.
- **Visual & Hit Layout (`render_expanded_media_cover_zoom`):**
  - **Clipped Ambient Glow:** In `render_expanded_contents` (before `render_expanded_header`), when `active_tab == NowPlaying && media_cover_zoom && !mixer_open && frame.theme_style == ThemeStyle::Obsidian && self.cover_pixmap.is_some()`, draw a soft `cover_palette` glow (`<= 0.18` alpha, fading cleanly to `0.0` inside pill bounds and clipped to `EXPANDED_R_DIP` rounded rect). Zero blue tint occurs when artwork is absent or zoom is inactive.
  - **Left Square Showcase (`x0 + 22, y0 + 54, 232, 232`, `r = 20`):** Clickable via `HitTarget::ToggleCoverArtView` with subtle hover darken + collapse glyph; when `cover_pixmap.is_none()`, renders a monochrome frosted disc/music card so proportions hold.
  - **Right Controls Column (`x0 + 272..530`, width `258 DIP`):**
    - Top bar (`y0 + 54..82`): `EQ` button (`x0 + 272, y0 + 54, 42, 28`, `HitTarget::ToggleEqColor`) and `"Back"` / `"Назад"` pill (`x0 + 448, y0 + 54, 82, 28`, `HitTarget::ToggleCoverArtView`).
    - Metadata: Single-line `19.0pt SemiBold` Title (`x0 + 272, y0 + 94, 258, 30`, DirectWrite `DWRITE_WORD_WRAPPING_NO_WRAP` with ellipsis trimming) and `13.0pt Medium` Artist (`x0 + 272, y0 + 128, 258, 22`).
    - Seek Bar: `22 DIP` hit rect `(x0 + 272, y0 + 166, 258, 22)` matching `seek_track_rect(pill, true)` (visual bar `y0 + 174, 6.0`/`8.0h`); timestamps at `y0 + 188..204`.
    - Transport dock (`x0 + 272, y0 + 210, 258, 52`, `r = 18`): `Prev` (`x0 + 276, y0 + 214, 68, 44`), `Play/Pause` (`x0 + 350, y0 + 214, 102, 44`), `Next` (`x0 + 458, y0 + 214, 68, 44`).
    - Volume strip (`x0 + 272, y0 + 268, 258, 32`, `r = 14`, ending at `y0 + 300`, `6 DIP` above `y0 + 306` toast): `VolumeMute` (`x0 + 276, y0 + 271, 36, 26`), `VolumeBar` (`x0 + 316, y0 + 271, 166, 26` matching `volume_track_rect`), `%` label (`x0 + 486, y0 + 271, 40, 26`).

#### D. MSIX Store Autostart & Canonical MIT Licensing
- **Canonical License & 7-Font OFL Attribution (`LICENSE`, `THIRD_PARTY_NOTICES.md`):**
  - Restore [`LICENSE`](../../LICENSE) to canonical OSI MIT text so GitHub reports `MIT`.
  - Document copyright and SIL OFL 1.1 notices for **all 7** bundled font families listed in [`src/ui/fonts.rs`](../../src/ui/fonts.rs) (`Inter`, `Onest`, `Manrope`, `GolosText`, `Geologica`, `Rubik`, `JetBrainsMono`) inside `THIRD_PARTY_NOTICES.md`.
- **MSIX Package Dispatch & Non-Blocking MTA `StartupTask` (`Cargo.toml`, `Cargo.lock`, `src/platform/autostart.rs`):**
  - Enable `"ApplicationModel"` in [`Cargo.toml`](../../Cargo.toml) (`windows` crate features) and refresh [`Cargo.lock`](../../Cargo.lock) so CI `--locked` passes.
  - Implement `has_msix_package_identity() -> bool` via safe dynamic lookup of `GetCurrentPackageFullName` in `kernel32.dll`.
  - When packaged as MSIX, run `Windows::ApplicationModel::StartupTask::GetAsync("LightIslandStartup")` and `RequestEnableAsync` / `Disable` on a short-lived MTA worker thread (`COM COINIT_MULTITHREADED`, bounded `1.5s` timeout) — never blocking the STA `OleInitialize` UI thread or right-click `show_context_menu` — updating a cached state boolean reflected in Settings/Tray.
  - Handle `StartupTaskState::DisabledByUser` and `StartupTaskState::DisabledByPolicy` cleanly by returning a typed status that triggers a localized toast directing the user to Windows Settings -> Startup Apps. When unpackaged (`.exe`, `winget`, `scoop`), use `HKCU\...\Run\LightIsland`.

---

### 3.2 Website, Privacy Policy & Vercel Hosting (`web/`, `vercel.json`)

**Files:** Create `vercel.json`, `web/index.html`, `web/privacy.html`, `web/styles.css`, `web/app.js`, `web/assets/light-island-logo.svg`.

#### A. Bilingual Interactive Showcase (`web/`)
- **Zero-dependency static bundle:** Plain HTML/CSS/ES6 JS (`< 100 KB` gzipped) with strict CSP + security headers in `vercel.json` and safe `textContent` DOM updates (zero `innerHTML` interpolation from query params).
- **Interactive Light Island Simulator:** Hero interactive capsule switching live between Clock (`21:28`), Track ↔ Clock alternation, Two-Row Expanded Media (`Devices` / `Mixer` / full Volume bar), Spotify Cover Art zoom, `2×2` File Shelf, and 3D Snowfall toggle.
- **Fact-Checked Product Comparison:** Honest capability table comparing Light Island (`Free MIT`, pure Rust Win32/Direct2D/tiny-skia, target `<= 2.2 MB` binary, `< 10 MB` RAM, `144/240/360 Hz` QPC springs, Shelf Lightbox, RU/EN) against paid notch tools (`NotchPixel`, `` `$9.99` ``).
- **Install Cards:** Copyable `scoop bucket add light-island https://github.com/dancho133/islanddanik; scoop install light-island`, `winget install dancho133.LightIsland`, verified `v2.4.0` GitHub Release download (transparently explaining SmartScreen on unsigned open-source builds), and Microsoft Store slot.

#### B. Microsoft Store Privacy Policy (`/privacy`) & Vercel Deployment
- **`web/privacy.html` + `vercel.json` (`cleanUrls: true`):** Explicitly states zero telemetry, zero analytics trackers, zero crash uploads, local-only data in `%LOCALAPPDATA%\LightIsland`, and notes that clicking documentation/release links opens external browser targets outside Microsoft Store / Vercel app scope.
- **Deployment Target:** Deploy via `vercel --prod` under active account team `danik291221-2479` (providing a pinned permanent `.vercel.app` `/privacy` URL for Partner Center), and link it from [`README.md`](../../README.md) and GitHub repo `homepage`.

---

### 3.3 Packaging, Package Managers & Launch Kit

**Files:** Modify [`.github/workflows/release.yml`](../../.github/workflows/release.yml), [`README.md`](../../README.md), [`README.ru.md`](../../README.ru.md); Create `packaging/msix/AppxManifest.xml`, `packaging/msix/Assets/*`, `packaging/winget/*.yaml`, `bucket/light-island.json`, `scripts/gen_store_assets.py`, `scripts/build_msix.ps1`, `scripts/record_demo.ps1`, `docs/LAUNCH_KIT.md`.

#### A. MSIX Store & CI Release Pipeline
- **`packaging/msix/AppxManifest.xml` & Assets:** Target `Windows.Desktop` (`MinVersion="10.0.19041.0"`), `<rescap:Capability Name="runFullTrust" />`, `<uap5:StartupTask TaskId="LightIslandStartup" Executable="LightIsland.exe" EntryPoint="Windows.FullTrustApplication" />`, synced 4-part version `2.4.0.0`, and Partner-Center-replaceable `Publisher` placeholder.
- **Asset Generator (`scripts/gen_store_assets.py`):** Uses Python `resvg-py` / `cairosvg` fallback or pure Pillow + SVG path renderer (documented upfront) to produce deterministic crisp PNG Store tiles (`50×50`, `44×44` + `targetsize`, `150×150`, `310×150`) committed under `packaging/msix/Assets/`.
- **Packaging Script & CI (`scripts/build_msix.ps1`, `.github/workflows/release.yml`):** Reuses [`build.rs`](../../build.rs)'s Windows Kits path discovery in an isolated staging dir to run `MakeAppx.exe` (supporting an optional `-TestSign` flag with ephemeral dev cert + `SignTool.exe` for local sideload testing), and updates `release.yml` to build, upload, and attach `LightIsland-x64.msix` alongside `LightIsland.exe` on `v*` tags.

#### B. WinGet, Scoop & Two-Phase Hash Backfill
- **WinGet (`packaging/winget/`):** `dancho133.LightIsland.yaml`, `.installer.yaml` (`InstallerType: portable`, `Commands: [lightisland]`), `.locale.en-US.yaml`, `.locale.ru-RU.yaml`.
- **Scoop (`bucket/light-island.json`):** Bucket manifest inside `dancho133/islanddanik` supporting `scoop bucket add light-island https://github.com/dancho133/islanddanik` followed by `scoop install light-island` with `autoupdate`.
- **Two-Phase Release Flow:** Create PR #3 -> merge -> tag `v2.4.0` -> wait for CI to publish official `LightIsland.exe` & `LightIsland-x64.msix` -> compute real SHA-256 checksums -> commit exact hashes into `packaging/winget/` & `bucket/light-island.json` in follow-up commit/tag-free sync so hashes never point at local un-released binaries.

#### C. GitHub Discovery, Real Captures & Organic Launch Kit
- Populate GitHub `topics` and `homepage` cleanly via `gh api` (verifiable repository metadata only).
- `scripts/record_demo.ps1` automates desktop capture frames on `WinSta0\Default` + lossless WebP/GIF assembly for `README.md`, `README.ru.md`, and a `1280×640` GitHub OpenGraph preview image.
- [`docs/LAUNCH_KIT.md`](../../docs/LAUNCH_KIT.md) provides copy-ready posts (`r/Windows11`, `r/rust`, `Show HN`, Habr), Microsoft Store Partner Center submission checklist, and `9:16` 7-second showcase video script.

---

### 3.4 Delivery & Verification Workflow

1. **Pre-Implementation Verification:** All Rust units compile and pass `cargo test --locked --all-targets` and `cargo clippy --all-targets -- -D warnings`.
2. **Test Gates (`v2.4.0`):**
   - `Arbiter`: exact `7.5s` / `2.5s` Track ↔ Clock alternation boundaries, hover freeze (`media_cycle_frozen_at_ms`) + `pending_cycle_reset_on_leave`, shelf precedence, and wake-boundary delta checks.
   - `Config & Autostart`: `v6 -> v7` migration test, `format_run_command`, `has_msix_package_identity()` unpackaged check, `DisabledByUser` mapping.
   - `Geometry & Pixels`: hit-region non-overlap across all `NowPlaying` states (`Standard`, `Mixer`, `CoverZoom`), Settings 3×3 layout clearance above toasts, `seek_track_rect`/`volume_track_rect` round-trips, Obsidian `blue_px == 0` when cover art absent or zoom closed, and `WCAG AA` contrast (`>= 4.5:1`).
3. **Live Desktop & Website Checks:**
   - Capture real desktop frames on `WinSta0\Default` (`Compact` Track, `Compact` Clock, `NowPlaying` Two-Row Deck, `CoverZoom` artwork view, `Settings` RU/EN, `WM_CLOSE` private memory check verifying `<= 10 MB`).
   - Verify `web/` + `/privacy` HTTP `200`, CSP headers, mobile/desktop responsiveness, and `LightIsland.exe` + `LightIsland-x64.msix` local packagability before PR #3 merge and `v2.4.0` tag release.

---

## 4. Evaluation of Alternatives Considered

1. **Collapsed Clock + Track Layout (`3.1.A`):**
   - *Option 1 (Rejected): Permanent split dual-pill (`[21:28]` + `[Track]`)* — increases horizontal top-edge occupancy from `256` to `334 DIP`, intruding further over maximized browser tab strips.
   - *Option 2 (Rejected): Inline clock inside `256 DIP` (`[Art | Track | 21:28 | EQ]`)* — compresses track titles down to ~5–6 characters on Cyrillic names like `"Только сегодня"`.
   - *Option 3 (Selected): Deterministic `10s` (`7.5s` Track / `2.5s` Clock) `Arbiter` alternation + hover freeze + Settings toggle* — retains full track readability and clean `136 DIP` clock symmetry using existing spring physics.
2. **Lower `NowPlaying` Control Density (`3.1.B`):**
   - *Option 1 (Rejected): Reduce `EXPANDED_H_DIP` globally from `328` to `270`* — breaks shared card geometry across `Settings` (`3×3` fonts), `Shelf` (`2×2` gallery), `Focus`, and `Home` calendar.
   - *Option 2 (Rejected): Keep single bottom row with wider horizontal buttons* — still leaves `~50 DIP` empty vertical space below buttons and still requires hovering/expanding volume to adjust levels.
   - *Option 3 (Selected): Two-row balanced dock (`Row A` Devices/Mixer/Transport + `Row B` `504 DIP` persistent Master Volume slider)* — eliminates dead bottom space and turns volume adjustment into a single direct click/drag.
3. **Spotify Cover Art Showcase Strategy (`3.1.C`):**
   - *Option 1 (Rejected): Decode `1024 px` covers or cache `5 × 320 px` entries (`~2 MB`)* — pushes warm process working set above the `< 10 MB` target when combined with Shelf thumbnails.
   - *Option 2 (Selected): `MAX_COVER_DIM = 320` + `MAX_COVER_CACHE = 2` on single worker thread + page-scoped Shelf eviction* — sharp on `232 DIP` showcase (`<= 0.8 MB` cover cache) within the strict `< 10 MB` RAM ceiling.
4. **Store Autostart Compatibility (`3.1.D`):**
   - *Option 1 (Rejected): Keep `HKCU\...\Run` unconditionally in Store builds* — blocked by Windows App Certification Kit `StartupTask` requirements and leaves broken toggle behavior under AppContainer.
   - *Option 2 (Selected): Runtime `GetCurrentPackageFullName` dispatch (`MTA WinRT StartupTask` vs `HKCU\...\Run`)* — preserves single-binary portability across Store, WinGet, Scoop, and portable `.exe`.
5. **Website Architecture & Hosting (`3.2`):**
   - *Option 1 (Rejected): Next.js / Vite / Astro SPA bundle* — introduces Node build dependencies and JS bundle overhead inside a lean Rust repository for a 2-route marketing + `/privacy` page.
   - *Option 2 (Rejected): GitHub Pages (`docs/`)* — lacks clean URL rewrite control/custom CSP headers via `vercel.json` and splits away from Vercel hosting already familiar in the project.
   - *Option 3 (Selected): Zero-dependency static `web/` + `vercel.json` deployed to Vercel* — instant builds, clean `/privacy` routing, strict CSP headers, and zero maintenance dependencies.
6. **Distribution & Installer Formats (`3.3`):**
   - *Option 1 (Rejected): Traditional MSI / InnoSetup / NSIS `.exe` installer wrapping GitHub Releases alone* — adds setup wizard bloat for a single `~2 MB` portable executable and lacks Microsoft Store support.
   - *Option 2 (Selected): Portable `.exe` + CI `MakeAppx` `.msix` + `winget` (`portable`) + repo-hosted `scoop` bucket + organic developer launch kit* — covers casual Store users, CLI developers, and portable users cleanly without paid star inflation or unverified marketing tactics.

---

## 5. Risks & Mitigations

| Risk | Severity | Impact | Mitigation |
| :--- | :--- | :--- | :--- |
| Clock alternation shifts width as cursor approaches pill | High | Accidental missed clicks on collapsed pill | Lock phase using persistent `media_cycle_frozen_at_ms` keyed to active pointer hover (`!pill_hovered` resumes), defer `media_key` resets until leave, and schedule exact wake deadlines in `static_wake_delay_100ns`. |
| Raising cover resolution (`320 px`) + Shelf thumbs pushes RAM `> 10 MB` | High | Violates lightweight `< 10 MB` private RAM guarantee | Restrict `MAX_COVER_CACHE = 2` (`<= 0.8 MB`) and unconditionally prune `RenderAssets::shelf_thumbs` outside active `shelf_page`; verify live `PrivateMemorySize64` across all tabs. |
| Calling `StartupTask` WinRT on STA UI thread causes `RPC_E_CHANGED_MODE` or tray stall | High | Frozen context menu / failed Store toggle | Dispatch `StartupTask` WinRT calls exclusively on a bounded (`1.5s`) MTA thread updating cached state; display localized toast if `DisabledByUser` / `DisabledByPolicy`. |
| Cover-zoom ambient backdrop bleeds corners or fails Obsidian monochrome audit | Medium | Visual artifacts on rounded corners or test failure | Paint `cover_palette` tint clipped to `EXPANDED_R_DIP` rounded rect **before** `render_expanded_header`, gated on `ThemeStyle::Obsidian && media_cover_zoom && cover_pixmap.is_some()`. |
| `NowPlaying` bottom deck or Settings fonts touch transient toast bar (`y0 + 306`) | Medium | Clipped status feedback banners | Keep Settings `Fonts` (`<= y0 + 302`) and `NowPlaying` tray (`<= y0 + 302`) at least `4 DIP` above toast rect `y0 + 306..322`; enforce bounds via layout assertions. |
| Malformed/huge SMTC album art payload slows decode or spikes memory | Medium | Temporary memory spike or media freeze | Enforce streaming/bounds decode downsampling inside `src/sensors/media.rs` before allocating RGBA buffers, capping target dimensions at `320 px`. |
| Long titles in `media_cover_zoom` / compact pill clip abruptly across DPI scales | Low | Unreadable track labels | Use DirectWrite character ellipsis trimming cleanly across DPI presets (`DWRITE_WORD_WRAPPING_NO_WRAP`) and verify `100%`/`125%` screenshots. |
| WinGet / Scoop SHA-256 drift or unsigned `.msix` local sideload error | Medium | Broken `winget`/`scoop` hash check or test sideload block | Use two-phase release workflow (tag `v2.4.0` -> CI `.exe`/`.msix` -> backfill SHA-256); pass optional `-TestSign` cert in `build_msix.ps1` for local sideload testing. |
| Store submission flags `runFullTrust` or SmartScreen warns on unsigned `.exe` | Medium | Delayed Store review or user hesitation on `.exe` download | Declare explicit `StartupTask` + hosted `/privacy` URL, document Store transparency cleanly, and explain reproducible GitHub Actions builds on `web/`. |
| `web/` dynamic DOM updates or missing security headers introduce XSS / clickjacking risk | Low | Unsafe static site surface | Zero `innerHTML` usage (`textContent` only) plus `Content-Security-Policy`, `X-Content-Type-Options`, and `Referrer-Policy` headers in `vercel.json`. |
