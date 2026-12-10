# Light Island v2.3.0 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans (or superpowers:subagent-driven-development if selected) to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship Light Island `v2.3.0` (PR #1) via GitHub CI with monochrome-white battery rings, live connected-only Bluetooth battery tracking, File Shelf visual preview cards with timestamps and inline lightbox, detailed 3D crystal snow, and bilingual `RU / EN` switching, then install the CI-built release locally.

**Architecture:** Extend `AppConfig` (`schema_version = 6`) with `UiLanguage` (`En`/`Ru`) and zero-alloc `&'static str` localization tables (`src/i18n.rs`) while preserving existing v5 fonts/themes. Gate Bluetooth enumeration in `src/sensors/battery.rs` on active OS connection state (`BluetoothFindFirstDevice` `fConnected` + `DEVPKEY_Device_IsConnected`) and newest `PKEY_BT_BATTERY` `FILETIME` timestamp. Upgrade `src/services/shelf.rs` with recency-ordered items (`0 = newest`), background WIC thumbnail decoding, and a `2×2` visual card grid + inline preview lightbox in `src/ui/renderer.rs`, alongside white battery arcs and analytical 6-branch dendritic snow.

**Tech Stack:** Rust 2024 (`>= 1.88`), Win32 (`windows 0.62`), DirectWrite, tiny-skia `0.12.0`, WIC (`IWICImagingFactory`), OLE (`DoDragDrop` / `CF_HDROP`), `BluetoothAPIs.dll`, GitHub Actions (`windows-latest`).

**Spec:** [2026-12-10-light-island-v2.3-design.md](docs/superpowers/specs/2026-12-10-light-island-v2.3-design.md)

## Global Constraints

- Binary size `< 10 MB` (target `< 2.5 MB`, zero third-party DLLs); Private RAM `<= 10 MB`.
- `cargo clippy --all-targets -- -D warnings` must pass with 0 warnings; `cargo test --locked` must pass 100%.
- Frame budget under `headless_tiny_skia_renderer_draws_and_meets_144hz_budget`: `< 6.944 ms` (`144 Hz`), target `< 4.2 ms` with `ThemeStyle::Obsidian` + `snowfall_enabled: true`.
- Global anti-blue-glare pixel invariant: `blue_px == 0` (`p[3] > 60 && p[2] > p[0] + 40 && p[2] > p[1] + 25`) and `green_px == 0` under `ThemeStyle::Obsidian` + 3D snow.
- Preserve existing user font/theme/EQ preferences during `v5 -> v6` config migration (`cfg.schema_version < 5` guard for v4/v5 token resets).
- Never use `DIGCF_PRESENT` alone for Bluetooth presence; verify live connection and newest `FILETIME`.

## Review Focus

- **Legacy v5 -> v6 config upgrade:** Loading a user `settings.json` with `schema_version == 5` (e.g. `font_preset: "rubik"`, `clock_font_preset: "golos_text"`, `eq_color_mode: "adaptive"`, oldest-first `shelf_paths`) must preserve custom fonts/EQ while sorting legacy `shelf_paths` once newest-first and picking Windows locale for `language`.
- **Bluetooth node with stale cache + missing `FILETIME`:** A disconnected paired device (`fConnected == false` or `DEVPKEY_Device_IsConnected == false`) or a multi-node device where a lower-percent newer reading replaces an older higher reading must exclude disconnected devices and pick the newer timestamp (never `max(percent)`).
- **Non-image / missing / huge files on File Shelf:** Dropping a folder, `.pdf`, missing/deleted path, or `> 8192 px` image onto File Shelf must never panic or block the UI pump, must sort newly dropped older-mtime files to index `0`, and must clean up stale thumbnails on remove/clear.
- **Unicode / Cyrillic truncation & hit-region non-overlap in `RU` mode:** Longer Russian strings across Settings Row 1 (`EN | RU`), Home Calendar (`Понедельник, 30 ноября`), Focus buttons, and Shelf relative timestamps (`"2 мин назад"`) must pass `expanded_hit_regions` non-overlap tests and stay readable without clipping controls.
- **Shelf card `×` remove vs card click vs drag-out:** Clicking the top-right `×` inside a `2×2` File Shelf card must hit `ShelfRemove(idx)` (not `ShelfOpen(idx)`), releasing `< 6 DIP` must open inline Lightbox (images) or `ShellExecuteW` (non-images), and dragging `>= 6 DIP` must initiate `DoDragDrop` without leaving `pressed_shelf_drag` stuck.

---

### Task 1: Localization Core & Safe v5->v6 Config Migration

**Files:**
- Create: `src/i18n.rs`
- Modify: `src/lib.rs:1-6`
- Modify: `src/config.rs:1-355`
- Modify: `src/services/calendar.rs:1-288`
- Modify: `src/platform/tray.rs:16-241`

**Interfaces:**
- Produces:
  - `pub enum UiLanguage { En, Ru }` (`src/config.rs`)
  - `pub fn detect_windows_ui_language() -> UiLanguage` (`src/config.rs`)
  - `pub struct I18nStrings` & `pub fn tr(lang: UiLanguage) -> &'static I18nStrings` (`src/i18n.rs`)
  - `pub fn format_relative_age(lang: UiLanguage, age_secs: u64) -> String` (`src/i18n.rs`)
  - `pub fn build_calendar_snapshot_lang(today_year: i32, today_month: u32, today_day: u32, month_offset: i32, lang: UiLanguage) -> CalendarSnapshot` (`src/services/calendar.rs`)
  - `pub fn short_date_label_lang(year: i32, month: u32, day: u32, lang: UiLanguage) -> String` (`src/services/calendar.rs`)
  - `pub const CMD_TOGGLE_LANGUAGE: u32 = 1011;` (`src/platform/tray.rs`)
  - `show_context_menu(..., lang: UiLanguage)` & `build_tray_tooltip(..., lang: UiLanguage)` (`src/platform/tray.rs`)

- [ ] **Step 1: Write failing unit tests for `v5->v6` migration, `i18n`, and Russian calendar formatting**

In `src/config.rs` (`mod tests`), `src/i18n.rs` (`mod tests`), and `src/services/calendar.rs` (`mod tests`):
- `v5_config_preserves_custom_fonts_and_eq_while_migrating_to_v6`: writes JSON with `schema_version: 5, font_preset: "rubik", clock_font_preset: "golos_text", eq_color_mode: "adaptive"`, calls `load_config_with_migration`, asserts `cfg.schema_version == 6`, `cfg.font_preset == FontPreset::Rubik`, `cfg.clock_font_preset == FontPreset::GolosText`, `cfg.eq_color_mode == EqColorMode::Adaptive`.
- `i18n_en_and_ru_strings_non_empty_and_relative_age_formats`: asserts `tr(UiLanguage::En)` and `tr(UiLanguage::Ru)` populate all required strings and `format_relative_age(UiLanguage::Ru, 125) == "2 мин назад"`.
- `calendar_snapshot_ru_formats_genitive_date_and_weekdays`: asserts `build_calendar_snapshot_lang(2026, 11, 30, 0, UiLanguage::Ru).header_label == "Понедельник, 30 ноября"` and `week_strip[0].short_label == "Пн"`.

- [ ] **Step 2: Run targeted tests to verify they fail**

Run: `cargo test --locked v5_config_preserves`
Expected: FAIL (`UiLanguage` / `build_calendar_snapshot_lang` / `i18n` not defined).

- [ ] **Step 3: Implement `UiLanguage`, `src/i18n.rs`, localized `calendar.rs` & `tray.rs`, and `v5->v6` guard in `src/config.rs`**

- Export `pub mod i18n;` in `src/lib.rs`.
- Add `UiLanguage { En, Ru }` (`#[serde(rename_all = "snake_case")]`) and `pub language: UiLanguage` to `AppConfig`, bump `CONFIG_SCHEMA_VERSION = 6`, initialize `language: detect_windows_ui_language()` in `AppConfig::default()` using `GetUserDefaultUILanguage() & 0xFF == 0x19` (`Ru` vs `En`), and move v5 font/theme/snow/user_hidden resets behind `if cfg.schema_version < 5` in `load_config`. Also expose `pub fn raw_schema_version_or_zero(path: &Path) -> u32` or return `(AppConfig, u32)` helper (`load_config_with_migration_info`) so startup knows if `prev_ver < 6` to perform the one-time legacy `shelf_paths` mtime sort.
- Build static `&'static I18nStrings` constants `EN_STRINGS` and `RU_STRINGS` in `src/i18n.rs`, plus `format_relative_age(lang, age_secs)` (`just now` / `только что`, `Xm ago` / `X мин назад`, `Xh ago` / `X ч назад`, `Xd ago` / `X дн назад`).
- Keep `build_calendar_snapshot` delegating to `build_calendar_snapshot_lang(..., UiLanguage::En)` so existing tests stay untouched.
- Localize `build_tray_tooltip` and `show_context_menu` in `src/platform/tray.rs` with `CMD_TOGGLE_LANGUAGE`.

- [ ] **Step 4: Run tests to verify Task 1 passes**

Run: `cargo test --locked config::tests calendar::tests i18n::tests tray`
Expected: PASS.

- [ ] **Step 5: Commit Task 1**

```powershell
git add src/lib.rs src/i18n.rs src/config.rs src/services/calendar.rs src/platform/tray.rs
git commit -m "feat(i18n): add RU/EN localization tables, calendar/tray i18n, and non-destructive v6 config migration"
```

---

### Task 2: Live Connected-Only Bluetooth & Timestamp-Accurate Battery

**Files:**
- Modify: `src/sensors/battery.rs:1-437`
- Modify: `src/platform/window.rs` (around `battery_poll_tick_ms`)

**Interfaces:**
- Produces:
  - Updated `RawBtBattery { pub container_id: String, pub raw_name: String, pub percent: u8, pub timestamp_100ns: u64, pub connected: bool, pub bt_mac: Option<u64> }` (`src/sensors/battery.rs`)
  - `pub fn parse_bt_mac_from_str(s: &str) -> Option<u64>` (`src/sensors/battery.rs`)
  - `pub fn deduplicate_bt_devices(raw: Vec<RawBtBattery>) -> Vec<DeviceBattery>` (filters `connected == true`, selects newest `timestamp_100ns` on merge)

- [ ] **Step 1: Write failing unit tests for connected filtering, MAC parsing, and newest-`FILETIME` precedence**

In `src/sensors/battery.rs` (`mod tests`):
- `filters_disconnected_devices_and_prefers_newest_timestamp`: feeds `CHARGE MINI` (`connected: false, percent: 10`), `NEO MusicLamp` (`connected: false, percent: 100`), and two nodes for `Redmi Buds 6 Lite` (`connected: true, percent: 60, timestamp_100ns: 1000` and `connected: true, percent: 50, timestamp_100ns: 2000`); asserts `items.len() == 1`, `items[0].name == "Redmi Buds 6 Lite"`, and `items[0].percent == 50`.
- `parses_bt_mac_from_pnp_instance_id_and_address_strings`: asserts `"BTHENUM\\DEV_948B93B29EB8\\7&..."` and `"Bluetooth#Bluetooth70:08:94:51:10:12-94:8b:93:b2:9e:b8"` both parse `0x948B_93B2_9EB8`.

- [ ] **Step 2: Run battery tests to verify they fail**

Run: `cargo test --locked sensors::battery::tests`
Expected: FAIL (`timestamp_100ns` / `connected` / `parse_bt_mac_from_str` missing).

- [ ] **Step 3: Implement live connection & timestamp polling in `src/sensors/battery.rs` and background cadence in `src/platform/window.rs`**

- Load `BluetoothFindFirstDevice` / `BluetoothFindNextDevice` / `BluetoothFindDeviceClose` dynamically from `BluetoothAPIs.dll` (falling back safely to empty set if unavailable) with exact `#[repr(C)]` `BLUETOOTH_DEVICE_SEARCH_PARAMS` (`fReturnAuthenticated=1, fReturnRemembered=1, fReturnConnected=1`) and `BLUETOOTH_DEVICE_INFO` (`dwSize`, `Address: u64`, `fConnected: i32`) to collect `HashSet<u64>` of currently connected Bluetooth MAC addresses + friendly names.
- Define `PKEY_BT_BATTERY_TIMESTAMP` (`{104EA319-6EE2-4701-BD47-8DDBF425BBE5}, 7`), `DEVPKEY_DEVICE_IS_CONNECTED` (`{83DA6326-97A6-4088-9453-A1923F573B29}, 15`), `DEVPKEY_BT_DEVICE_ADDRESS` (`{2BD67D8B-8BEB-48D5-87E0-6CDA3428040A}, 1`), and `PKEY_BT_ASSOC_ID` (`{3B2CE006-5E61-4FDE-BAB8-9B8AAC9B26DF}, 8`).
- In `poll_wireless_batteries()`, scan `BTHENUM`, `BTHLE`, `BTHLEDevice`, and `BTHHFENUM`; determine `connected` by checking `(mac in connected_macs) || (read_devprop_bool(DEVPKEY_DEVICE_IS_CONNECTED) == Some(true))`; read `PKEY_BT_BATTERY_TIMESTAMP` (`FILETIME` low+high -> `u64`). Update existing battery unit tests in `battery.rs` to supply `connected: true, timestamp_100ns: ...`.
- In `src/platform/window.rs`, extend the `battery_poll_tick_ms` check so whenever `!self.battery.snapshot().is_empty()` or `self.arbiter.is_media_visible(&snap)`, it polls every `25_000 ms` (keeping `15_000 ms` when `IslandTab::Devices` is open).

- [ ] **Step 4: Run battery tests to verify Task 2 passes**

Run: `cargo test --locked sensors::battery::tests`
Expected: PASS.

- [ ] **Step 5: Commit Task 2**

```powershell
git add src/sensors/battery.rs src/platform/window.rs
git commit -m "fix(battery): show only connected Bluetooth devices and use newest PKEY_BT_BATTERY FILETIME"
```

---

### Task 3: File Shelf v2 — Recency Prepend, Async WIC Thumbnails, 2×2 Cards & Lightbox

**Files:**
- Modify: `src/platform/mod.rs:19-24`
- Modify: `src/services/shelf.rs:1-407`
- Modify: `src/ui/renderer.rs` (RenderFrameData, RenderAssets, HitTarget, expanded_hit_regions, render_expanded_shelf)
- Modify: `src/platform/window.rs` (AppState shelf preview/page state, click/drag/lightbox handlers, SENSOR_SHELF wake)

**Interfaces:**
- Produces:
  - `pub const SENSOR_SHELF: usize = 6;` (`src/platform/mod.rs`)
  - Extended `ShelfItem { path, display_name, size_label, is_dir, is_image, is_screenshot, modified_unix_secs, time_label, thumb: Option<Arc<CoverArt>> }` (`src/services/shelf.rs`)
  - `FileShelf::from_config_paths_migrated(paths: &[String], sort_legacy_by_mtime: bool) -> Self` (`src/services/shelf.rs`)
  - `FileShelf::add_paths<I: IntoIterator<Item = PathBuf>>(&mut self, paths: I) -> usize` (inserts newest at index `0`, truncates to `MAX_SHELF_ITEMS = 12`)
  - `pub struct ShelfThumbWorker` (`start(hwnd_raw) -> Self`, `request_missing(&self, items: &[ShelfItem])`, `take_ready(&self) -> Vec<(PathBuf, u64, Arc<CoverArt>)>`) (`src/services/shelf.rs`)
  - `HitTarget::ShelfPage(i32)`, `HitTarget::ShelfPreviewCopy(usize)`, `HitTarget::ShelfPreviewExternal(usize)`, `HitTarget::ShelfPreviewClose` (`src/ui/renderer.rs`)

- [ ] **Step 1: Write failing unit tests for File Shelf ordering, screenshot naming detection, WIC thumbnail scaling math, and card hit-regions**

In `src/services/shelf.rs` (`mod tests`) and `src/ui/renderer.rs` (`mod tests`):
- `add_paths_prepends_newest_first_even_for_older_mtime_and_caps_at_max`: adds 3 files, then adds an older-mtime file `"old.png"`, asserts `"old.png"` is at index `0`; adds 15 files, asserts `len() == 12` and oldest tail evicted.
- `legacy_migration_sorts_existing_paths_newest_mtime_first`: creates 3 temp files with distinct modified times (or passes `sort_legacy_by_mtime: true`), asserts newest `mtime` ends at index `0`.
- `is_screenshot_filename_detects_shot_pattern`: asserts `"shot_20261210_204430_631.png"` -> `is_screenshot == true, is_image == true`, `"report.pdf"` -> `is_screenshot == false, is_image == false`.
- `shelf_card_remove_button_does_not_overlap_card_open_hit_region`: asserts `expanded_hit_regions` for `IslandTab::Shelf` with 4 items gives non-overlapping rects for `ShelfOpen(i)` and `ShelfRemove(i)`.

- [ ] **Step 2: Run targeted tests to verify they fail**

Run: `cargo test --locked services::shelf::tests`
Expected: FAIL.

- [ ] **Step 3: Implement File Shelf v2 metadata, async WIC thumbnail decoder, 2×2 card grid, Lightbox preview, and verified drag-out**

- In `src/platform/mod.rs`: add `pub const SENSOR_SHELF: usize = 6;`.
- In `src/services/shelf.rs`:
  - Populate `modified_unix_secs` (via `SystemTime::UNIX_EPOCH`), `time_label` (`HH:MM` via `FileTimeToSystemTime` / `SystemTimeToTzSpecificLocalTime` or Win32 `GetLocalTime` offset), `is_image`, `is_screenshot`.
  - Update `add_paths` to insert newly admitted items at index `0` (preserving multi-drop order `[first..]` at front) and truncate to `MAX_SHELF_ITEMS = 12`. Implement `from_config_paths_migrated(paths, sort_legacy_by_mtime)`.
  - Implement `ShelfThumbWorker` (single background thread with lazy `CoInitializeEx(COINIT_MULTITHREADED)` + `IWICImagingFactory` decoding image files `<= 240 × 126` px `GUID_WICPixelFormat32bppPBGRA` into `Arc<CoverArt>`, capped in-memory cache of `12` entries, posting `post_sensor_wake(hwnd_raw, SENSOR_SHELF)`).
- In `src/ui/renderer.rs`:
  - Add `shelf_thumbs: HashMap<(PathBuf, u64), Pixmap>` in `RenderAssets`, `shelf_page: usize` and `shelf_preview_idx: Option<usize>` in `RenderFrameData` (plus `now_unix_secs: u64` for live relative age strings).
  - Render `2×2` visual cards (`254 × 106 DIP`, `8 DIP` gap) for current page (`4` cards/page), with rounded image preview (`242 × 68 DIP`), top-right `×` remove pill (`24 × 24 DIP` excluded from `ShelfOpen` hit rect!), hidden `shot_...` prefix (displaying `"{time_label} · {age}"` and `size_label` in `10.5 DIP`), plus `<` `1/3` `>` header pager when `shelf.len() > 4`.
  - When `shelf_preview_idx` is `Some(idx)` for an image item, render the inline Lightbox (`~516 × 204 DIP` scaled image + bottom pill buttons: `Copy`, `Open`, `Back`).
- In `src/platform/window.rs`:
  - Wire `ShelfThumbWorker`, `SENSOR_SHELF` handling (apply decoded `thumb` onto matching `ShelfItem`s), `shelf_page`, `shelf_preview_idx`, `ShelfPreviewCopy` (`write_clipboard_bgra_dib`), `ShelfPreviewExternal` (`open_shelf_item`), `ShelfPreviewClose`, and `WM_LBUTTONDOWN`/`WM_MOUSEMOVE`/`WM_LBUTTONUP` (`>= 6.0 DIP` -> `DeferredModal::DragShelf(path)`, `< 6.0 DIP` -> inline Lightbox for images / `open_shelf_item` for non-images).

- [ ] **Step 4: Run shelf tests to verify Task 3 passes**

Run: `cargo test --locked services::shelf::tests`
Expected: PASS.

- [ ] **Step 5: Commit Task 3**

```powershell
git add src/platform/mod.rs src/services/shelf.rs src/ui/renderer.rs src/platform/window.rs
git commit -m "feat(shelf): add 2x2 WIC thumbnail preview cards, newest-first recency, relative timestamps, and inline lightbox"
```

---

### Task 4: White Percentage Rings, Detailed 3D Snow & Bilingual Settings UI

**Files:**
- Modify: `src/ui/renderer.rs` (`TOP_MARGIN_DIP`, `HOST_H_DIP`, `render_compact_media`, `render_expanded_devices`, `SnowSimState`, `draw_winter_snow_3d`, all UI text calls, `render_expanded_settings`, `expanded_hit_regions`, unit tests)
- Modify: `src/platform/window.rs` (`RenderFrameData` wiring, `HitTarget::ToggleLanguage`, `CMD_TOGGLE_LANGUAGE`, localized toasts, `build_calendar_snapshot_lang`)

**Interfaces:**
- Produces:
  - `HitTarget::ToggleLanguage` (`src/ui/renderer.rs`)
  - `pub language: UiLanguage` + `pub now_unix_secs: u64` + `pub shelf_page: usize` + `pub shelf_preview_idx: Option<usize>` on `RenderFrameData<'a>` (`src/ui/renderer.rs`)
  - `TOP_MARGIN_DIP: f32 = 12.0`, `HOST_H_DIP: f32 = 364.0` (`src/ui/renderer.rs`)

- [ ] **Step 1: Write failing unit tests for white battery rings, 3D snow invariants (`blue_px == 0`), and `RU / EN` Settings hit-region non-overlap**

In `src/ui/renderer.rs` (`mod tests`):
- `compact_low_battery_ring_stays_white_not_red`: renders `Compact` media frame with `DeviceBattery { percent: 8, .. }`, inspects right-side ring pixels before the waveform (`pill.right - 54 .. pill.right - 38`), asserts zero red pixels (`r > g + 40 && r > b + 40`) and bright monochrome white pixels (`r >= 200 && g >= 200 && b >= 200`).
- `russian_ui_settings_and_all_tabs_render_and_pass_non_overlap`: calls `expanded_hit_regions` across all 7 tabs including `Settings` (`ToggleLanguage` present) and `Shelf` (`ShelfPage`, `ShelfPreviewCopy`, etc.), asserts 0 overlapping hit rects, renders every tab with `UiLanguage::Ru` and asserts non-empty pixels + `blue_px == 0` and `green_px == 0`.

- [ ] **Step 2: Run targeted renderer tests to verify they fail**

Run: `cargo test --locked ui::renderer::tests::compact_low_battery`
Expected: FAIL (red ring at 8%, `ToggleLanguage` missing).

- [ ] **Step 3: Implement white rings, detailed 3D crystal snow, and full `RU / EN` UI rendering**

- **White rings:** In `render_compact_media` and `render_expanded_devices`, remove `if pct <= 10 { (229, 72, 77) } else { ... }` and render rings strictly in `(236, 238, 244)`. Leave `draw_waveform_bars` / `eq_bar_color` untouched.
- **Detailed 3D snow:** Set `TOP_MARGIN_DIP = 12.0`, `HOST_H_DIP = 364.0`. Raise `SnowSimState::new()` initial mound profile (`2.4 .. 5.2 DIP` multi-lobe ridges, `max_cap_dip = 6.2`), render 4-stop cool-silver subsurface gradient (`#FFFFFF -> #F0F4FA -> #D2DAE4 -> #B4BECB`, strictly preserving `B - R <= 23` and `B - G <= 13` for `blue_px == 0`) with downward ambient occlusion (`0.50` alpha), and replace the foreground snowflake particle kernel (`depth == 2`) with an analytical **6-fold dendritic crystal SDF** (6 hexagonal arms + symmetrical angled side branches rotated smoothly by `rot`, `r = 3.2..4.0 DIP`) while keeping `depth == 0/1` crisp bokeh discs — zero heap allocations.
- **Bilingual UI & Settings Row 1 `EN | RU` pill:**
  - In `render_expanded_settings` & `expanded_hit_regions`: adjust Row 1 widths (`Top/Left/Right/Bottom` `46×26` at `x0+18`, gap `4`; `Reset` `62×26` at `x0+218`; `Monitor` `170×26` at `x0+284`; `EN | RU` `74×26` at `x0+460`, right edge `x0+534` matching content column).
  - Route all visible strings across `render_expanded_header`, `render_expanded_home`, `render_expanded_home_calendar`, `render_expanded_media`, `render_expanded_devices`, `render_expanded_focus`, `render_expanded_shelf`, `render_expanded_notes`, `render_expanded_settings`, `render_compact`, `render_split`, `render_notification`, and `window.rs` toasts through `crate::i18n::tr(frame.language)` and `short_date_label_lang`.
  - Update `window.rs` to pass `language`, `now_unix_secs`, `shelf_page`, `shelf_preview_idx` into `RenderFrameData` and handle `HitTarget::ToggleLanguage` + `CMD_TOGGLE_LANGUAGE` (flipping `self.cfg.language`, rebuilding `cached_calendar` via `build_calendar_snapshot_lang`, saving config, and updating tray tooltip).
  - Update existing renderer test literals (`RenderFrameData` structs in `renderer.rs` tests) for the new fields.

- [ ] **Step 4: Run full local test & clippy suite + 144Hz release benchmark**

Run:
`cargo clippy --all-targets -- -D warnings`
`cargo test --locked`
`cargo test --release --locked headless_tiny_skia_renderer_draws_and_meets_144hz_budget -- --nocapture`
Expected: `0` warnings, all tests PASS, average frame time `< 6.944 ms` (`< 4.2 ms` target).

- [ ] **Step 5: Commit Task 4**

```powershell
git add src/ui/renderer.rs src/platform/window.rs
git commit -m "feat(ui): white battery rings, sculpted 3D dendritic snow, and RU/EN UI switcher"
```

---

### Task 5: Version Bump (`v2.3.0`), GitHub PR & CI Release, Local Install & Live Verification

**Files:**
- Modify: `Cargo.toml:3`
- Modify: `docs/DESIGN_LOCK.md` (reflect `TOP_MARGIN_DIP = 12.0`, `HOST_H_DIP = 364.0`, `UiLanguage` & white battery ring)
- Modify: `README.md` (update release badge/notes to `v2.3.0`)

- [ ] **Step 1: Update `Cargo.toml` (`version = "2.3.0"`), `docs/DESIGN_LOCK.md`, and `README.md`, then re-run `cargo clippy` + `cargo test --locked`**

Run:
`cargo clippy --all-targets -- -D warnings`
`cargo test --locked`
Expected: PASS cleanly.

- [ ] **Step 2: Commit, push `feat/v2.3.0-polish`, open PR, and wait for GitHub Actions `Build & Release` to succeed**

Run:
```powershell
git add Cargo.toml docs/DESIGN_LOCK.md README.md docs/superpowers/plans/2026-12-10-light-island-v2.3-plan.md
git commit -m "chore(release): prepare Light Island v2.3.0"
git push -u origin feat/v2.3.0-polish
gh pr create --title "feat(v2.3.0): white battery rings, live BT filter, File Shelf v2 previews, 3D snow & RU/EN" --body "..."
```
Monitor `gh pr checks` until `build-windows` passes (`cargo test --locked`, `cargo clippy`, `cargo build --release`, `< 10 MB` check).

- [ ] **Step 3: Fresh whole-branch code review & merge PR #1 -> tag `v2.3.0` -> verify GitHub Release artifact**

Dispatch a final reviewer subagent on `origin/main..HEAD`, resolve any findings (re-running checks if edited), merge PR #1 to `main`, push tag `v2.3.0`, and wait for `release-windows` workflow to publish `LightIsland.exe` on `https://github.com/dancho133/islanddanik/releases/tag/v2.3.0`.

- [ ] **Step 4: Sync local `main` and install official CI-built `LightIsland.exe` into `%LOCALAPPDATA%\LightIsland\LightIsland.exe`**

- Pull `main` (`git checkout main; git pull --ff-only origin main`).
- Download `LightIsland.exe` from GitHub Release `v2.3.0` (`gh release download v2.3.0 -p LightIsland.exe ...`).
- Cleanly stop running `LightIsland.exe` if needed, copy verified binary to `$env:LOCALAPPDATA\LightIsland\LightIsland.exe`, and open/verify live on `WinSta0\Default` (checking Compact white ring, File Shelf visual previews + timestamps, Wireless Devices showing only connected `Redmi Buds 6 Lite`, 3D snow, and `RU / EN` toggle; remembering `AGENTS.md` rule: do not claim an app launched via `danikuse pc launch` stays open after `run_command` exits — let user launch or open Explorer folder at the end).
