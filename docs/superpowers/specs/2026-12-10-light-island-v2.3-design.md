# Light Island v2.3 Design Specification

**Date:** 2026-12-10  
**Target Repo:** `dancho133/islanddanik`  
**Delivery Split (Approved Approach 2):**
- **PR #1 (This Spec — Rust App `v2.3.0` via GitHub CI -> Local Update):** Fix all 5 visual/sensor/UX gaps, add `RU / EN` language switching, verify on GitHub Actions + local desktop (`144/240 Hz`, `< 10 MB` RAM, `< 3 MB` `.exe`), publish `v2.3.0` release, then install locally.
- **PR #2 (Follow-up PR — Website `web/` + Microsoft Store MSIX + Winget + Launch Kit):** Rebuild and host website source inside `web/` (multilingual `EN/RU/...`, interactive island demo, NotchPixel comparison, Privacy Policy), wire Vercel deployment, add MSIX (`MakeAppx.exe`) + `winget` packaging in CI, and prepare launch assets for organic GitHub stars.

---

## 1. Intent & Ambition (`be-ambitious`)

**Goal beyond the goal:** Make Light Island a zero-friction, genuinely trustworthy pure-Rust Windows 11 Dynamic Island (`< 3 MB` exe, `~6-8 MB` RAM) that beats paid `$9.99` closed-source alternatives (e.g. NotchPixel) on accuracy, visual polish, and usability before launching distribution in PR #2.

- **Altitude:**
  1. Eliminate the 5 user-facing trust & polish breakers in `v2.2.3` (red compact battery ring, ghost disconnected Bluetooth devices & stale `%`, opaque `shot_...` File Shelf filenames with no previews, flat `1.1 DIP` snow strip, English-only UI).
  2. Verify every fix against real Windows PnP hardware (`BluetoothAPIs.dll` + SetupAPI `FILETIME`), real WIC screenshot thumbnails, offscreen `tiny-skia` pixel/alpha/WCAG tests, and GitHub Actions CI before touching the user's installed binary.
- **Depth:** Diagnose directly from live OS behavior (`BluetoothFindFirstDevice` `fConnected`, `DEVPKEY_Device_IsConnected`, `{104EA319-6EE2-4701-BD47-8DDBF425BBE5}` PID 2 & PID 7 `FILETIME`), WIC `IWICImagingFactory` thumbnail scaling, and SDF crystal geometry.
- **Outside Judges:** `cargo test --locked`, `cargo clippy --all-targets -- -D warnings`, `headless_tiny_skia_renderer_draws_and_meets_144hz_budget`, CI exe size `< 10 MB` (target `< 2.5 MB`), live desktop inspection of all tabs/states on `WinSta0\Default`.

---

## 2. PR #1 Scope: Five Core Improvements + RU/EN Localization

### 2.1 Monochrome White Battery Rings Everywhere (`src/ui/renderer.rs`)
- **Problem:** In `render_compact_media` and `render_expanded_devices`, `if pct <= 10` switched the battery arc ring color to red `(229, 72, 77)`, which drew an unintended red indicator next to playing tracks.
- **Change:**
  - Always render the battery percentage arc ring in crisp monochrome white:
    - Compact pill (`render_compact_media`): `(236, 238, 244)` at full `alpha`.
    - Wireless Devices cards (`render_expanded_devices`): `(236, 238, 244)` at full `alpha`.
  - Keep `EqColorMode` (`Silver`, `Adaptive`, `Rgb`) and equalizer bar colors completely untouched.

### 2.2 Live Connected-Only Bluetooth & Accurate Battery (`src/sensors/battery.rs`, `src/platform/window.rs`)
- **Problem:** `poll_wireless_batteries()` queried `SetupDiGetClassDevsW` with `DIGCF_PRESENT | DIGCF_ALLCLASSES` only. Windows keeps unpaired-cache/remembered offline `BTHENUM` and `BTHHFENUM` devnodes `DIGCF_PRESENT` with frozen historical `PKEY_BT_BATTERY` values (e.g. `CHARGE MINI` from `2026-08-19` at `10%`, `NEO MusicLamp` from `2026-12-09` at `100%`). Furthermore, `deduplicate_bt_devices` picked `max(percent)` rather than the newest timestamp, and `window.rs` only polled every `15s` when the `Devices` tab was actively open.
- **Design:**
  1. **Live Bluetooth connection lookup:**
     - Call Win32 `BluetoothFindFirstDevice` / `BluetoothFindNextDevice` / `BluetoothFindDeviceClose` (`bthprops.cpl` / `BluetoothAPIs.dll`, loaded cleanly via `LoadLibraryW` or `windows` crate `Win32_Devices_Bluetooth` if enabled, or safe `GetProcAddress` wrapper with exact `BLUETOOTH_DEVICE_INFO` / `BLUETOOTH_DEVICE_SEARCH_PARAMS` ABI to avoid adding extra crate weight) with `fReturnAuthenticated = TRUE`, `fReturnRemembered = TRUE`, `fReturnConnected = TRUE`, `fIssueInquiry = FALSE`. Build a `HashSet<u64>` (normalized 48-bit MAC addresses) of devices where `fConnected != 0`.
     - For each SetupAPI node in `BTHENUM`, `BTHLE`, `BTHLEDevice`, `BTHHFENUM` / `System`:
       - Read `DEVPKEY_Device_IsConnected` (`{83DA6326-97A6-4088-9453-A1923F573B29}, 15`, `DEVPROP_TYPE_BOOLEAN`).
       - Extract Bluetooth MAC address from `DEVPKEY_Bluetooth_DeviceAddress` (`{2BD67D8B-8BEB-48D5-87E0-6CDA3428040A}, 1`), `{3B2CE006-5E61-4FDE-BAB8-9B8AAC9B26DF}, 8` (`Bluetooth#Bluetooth...-<mac>`), or PnP instance ID (`DEV_<MAC>` / `&<MAC>_`).
       - Accept a Bluetooth node **if and only if** its MAC is in `connected_macs` OR (for BLE/non-MAC nodes) `DEVPKEY_Device_IsConnected == Some(true)`. Never admit disconnected paired devices.
  2. **Freshest battery value instead of `max`:**
     - Read `PKEY_BT_BATTERY_TIMESTAMP` (`{104EA319-6EE2-4701-BD47-8DDBF425BBE5}, 7`, `DEVPROP_TYPE_FILETIME` -> `u64` 100ns ticks).
     - Add `timestamp_100ns: u64` to `RawBtBattery`. In `deduplicate_bt_devices`, when merging nodes sharing a `container_id` (or normalized name), replace `percent` whenever `item.timestamp_100ns > existing_ts` (falling back to `!= 0` / latest observed when `timestamp_100ns == existing_ts`), never blindly taking `max(percent)`.
     - Preserve clean device names (prefer non-`"Hands-Free"` / non-`"Bluetooth Peripheral Device"` friendly name from the connected `BTHENUM\Dev_*` or `BTH` record when available).
  3. **Background cadence:**
     - Keep `15s` refresh when `Devices` tab is open; add a low-cost `25s` background refresh when at least one wireless device is currently tracked or when compact media is visible, plus immediate `300ms`-debounced refresh on `WM_DEVICECHANGE`.
     - Pure unit tests cover `deduplicate_bt_devices` with timestamp precedence and filtering of `connected == false` entries via a pure filter helper.

### 2.3 File Shelf v2: Visual Preview Cards, Timestamps, Newest-First & Inline Preview (`src/services/shelf.rs`, `src/ui/renderer.rs`, `src/platform/window.rs`)
- **Problem:** `render_expanded_shelf` displays plain text rows showing `shot_20261210_204430_631.png` + file size, oldest-first, with no image preview.
- **Design:**
  1. **Metadata & Ordering (`src/services/shelf.rs`):**
     - Extend `ShelfItem` with:
       - `modified_unix_secs: u64` (from `std::fs::Metadata::modified()`; fallback `0`).
       - `time_label: String` (`HH:MM` local time formatted cleanly).
       - `is_image: bool` (`.png`, `.jpg`, `.jpeg`, `.webp`, `.bmp`, `.gif`, `.ico`).
       - `is_screenshot: bool` (matches `shot_YYYYMMDD_HHMMSS_...` or located inside `%LOCALAPPDATA%\LightIsland\screenshots`).
       - `thumb: Option<Arc<CoverArt>>` (lazy cached thumbnail, max `220 × 120` px premultiplied BGRA via `IWICImagingFactory`, preserving aspect ratio).
     - Sort `FileShelf::items` **newest-first** (`0` = most recent):
       - *(Builder Call — Recency & v5 Migration):* When loading a legacy config (`schema_version < 6`), sort existing `shelf_paths` once by `modified_unix_secs` descending so prior `push()`-ordered screenshots (`20:44:30`, `20:44:33`, `20:44:36`) flip to newest-first (`20:44:36` first). For all new `FileShelf::add_paths` calls (screenshots or dropped files), insert newly added items at the **front** (index `0`, in reverse or batch-preserving order) and truncate the tail to `MAX_SHELF_ITEMS = 12`, preserving `cfg.shelf_paths` order directly across restarts (`from_config_paths`). That way, dropping an older file from Desktop still shows it immediately at index `0` on Page 1 instead of burying or silently dropping it.
     - Thumbnail decoding runs asynchronously on a lightweight on-demand worker (or reused lazy `WIC` helper thread) waking the window with `SENSOR_SHELF` (or `post_sensor_wake`) so `WM_DROPFILES` / screenshots never block the UI pump, and RAM stays `< 10 MB` (12 thumbnails at `200×110×4` is at most ~1 MB worst case, and `MAX_SHELF_THUMBS_RAM` caps decoded thumbnails to the active items).
  2. **Visual Card Grid UI (`src/ui/renderer.rs`):**
     - Show a **2×2 visual card grid** (`254 × 106 DIP` each, `8 DIP` gap, header `y0+50..78`, grid `y0+84..304`) displaying up to 4 cards per page; if `shelf.len() > 4`, show compact `< 1/3 >` pagination pills in the File Shelf header next to `Clear`.
     - Each card shows:
       - **Image files:** Large crisp rounded thumbnail preview (`242 × 68 DIP`, aspect-fill or centered-contain over dark glass well), subtle top-right `×` remove button (`HitTarget::ShelfRemove(i)`), and a clean bottom strip:
         - For screenshots: **hide `shot_...` completely**; show **`20:44 · 2m ago`** (localized `RU`/`EN`, computed live from `now_unix_secs - modified_unix_secs`) on the left and `198 KB` on the right!
         - For non-screenshot images: clean short filename + `HH:MM` / size.
       - **Non-image files / Folders:** Centered vector icon (`Shelf` / `Notes` / folder glyph) + clean filename + `HH:MM` + size (`Folder` / `MB`).
     - **Interactions (`src/platform/window.rs`):**
       - **Drag (`>= 6.0 DIP` mouse movement on card):** Initiates native OLE `begin_shelf_drag_out(&item.path)` (`DoDragDrop` with `CF_HDROP`) so users can drag any screenshot/file directly into Telegram, Discord, browsers, or Explorer. (Also verify `HitTarget::ShelfOpen(idx)` excludes `ShelfRemove(idx)` hit rect.)
       - **Click (`< 6.0 DIP` release) on image card:** Opens an **inline Lightbox Preview** right inside the expanded island (`shelf_preview_idx: Option<usize>`) rendering the decoded image cleanly at full island content width (`~516 × 208 DIP`) with action pills: **Copy Image** (`write_clipboard_bgra_dib`), **Open File** (`open_shelf_item`), **Back**.
       - **Click on non-image / folder card:** Opens via `open_shelf_item(&item.path)`.
       - Note on `renderer.rs` `sync_shelf_thumbs`: keep `HashMap<PathBuf, Pixmap>` cached in `RenderAssets` keyed by `(path, modified_unix_secs)` so thumbnails convert RGBA/BGRA once and draw at `144/240 Hz` with zero per-frame allocations.

### 2.4 Detailed 3D Winter Snow (`src/ui/renderer.rs`)
- **Problem:** At `TOP_MARGIN_DIP = 8.0` and initial height `1.12 DIP`, the top snowdrift renders as a thin flat white strip (`~1.5px` high) with small dot/lobe particles.
- **Design:**
  - Increase `TOP_MARGIN_DIP` from `8.0` to `12.0` (`HOST_H_DIP` from `360.0` to `364.0`) so snow mounds and falling flakes above the pill have clean headroom without clipping.
  - Upgrade `SnowSimState` & `draw_winter_snow_3d`:
    - **Sculpted 3D Snowdrift Cushions:** Higher baseline pillowed drifts (`2.4 .. 5.8 DIP` across natural cosine/noise lobes, tapering softly at pill corners, capped cleanly up to `6.4 DIP`), with rich 4-stop cool-silver subsurface shading *(Builder Call — Global Zero-Blue Audit Lock)* (`#FFFFFF` specular crest -> `#F0F4FA` lit snow -> `#D2DAE4` midtone -> `#B4BECB` lower shadow, keeping `B - R <= 23` and `B - G <= 13` so the global `blue_px == 0` anti-blue-glare pixel invariant passes unmodified) + crisp soft ambient occlusion (`0.50` alpha) cast downward onto the dark obsidian rim + gentle overhang icicle/cornice curves on the lip.
    - **Detailed 6-Branch Crystalline Flakes:** Replace `6.0*ang` petal blobs with true analytical **6-fold dendritic snowflake SDF** (6 primary hexagonal arms + symmetrical V-branches at 60° rotated smoothly per particle phase) for foreground flakes (`depth == 2`, `r = 3.2..4.0 DIP`), faceted hex crystals (`depth == 1`), and soft bokeh dust (`depth == 0`) strictly over the island span (`zone == 0`), plus smooth melt/puff dispersion when hovering or morphing.
    - Maintain zero heap allocations per frame and stay strictly under the `6.944 ms` (`144 Hz`) / `4.167 ms` (`240 Hz`) frame budget.

### 2.5 Bilingual `RU / EN` Switcher Inside Dynamic Island (`src/i18n.rs`, `src/config.rs`, `src/services/calendar.rs`, `src/platform/tray.rs`, `src/ui/renderer.rs`)
- **Config (`src/config.rs`):**
  - Add `pub enum UiLanguage { En, Ru }` (`#[serde(rename_all = "snake_case")]`) and `pub language: UiLanguage` to `AppConfig` (`CONFIG_SCHEMA_VERSION = 6`).
  - Default detection for fresh configs (`Default::default()`): query `GetUserDefaultUILanguage()` (`0x19` primary lang ID = Russian -> `UiLanguage::Ru`, otherwise `UiLanguage::En`). Existing v5 configs migrate cleanly with `schema_version = 6` preserving all settings.
- **Static Translation Table (`src/i18n.rs`):**
  - Create `src/i18n.rs` providing zero-allocation `&'static str` helpers (`pub fn tr(lang: UiLanguage) -> &'static Strings` or `Strings` struct of `&'static str` fields) covering:
    - Calendar weekday names, short 2-letter headers (`Mo..Su` / `Пн..Вс`), month names (`January..December` / `Январь..Декабрь` + genitive `"30 ноября"` for header `"Понедельник, 30 ноября"`!), `"Today"` / `"Сегодня"`, `"Today's Tasks"` / `"Задачи на сегодня"`.
    - Home (`"Quick Launch"` / `"Быстрый запуск"`, `"Nothing Playing"` / `"Ничего не играет"`, `"No tasks yet"` / `"Задач пока нет"`).
    - Now Playing (`"App Mixer"` / `"Микшер"`, `"Controls"` / `"Плеер"`, `"Audio"` / `"Звук"`, `"No active per-app audio streams"` / `"Нет активных потоков"`).
    - Devices (`"Wireless Devices"` / `"Устройства"`, `"Refresh"` / `"Обновить"`, `"Ready for Wireless Audio"` / `"Ожидание устройств"`, `"AirPods, headsets & Xbox controllers appear automatically"` / `"Наушники и геймпады появятся после подключения"`).
    - Focus (`"Focus"` / `"Фокус"`, `"Stopwatch"` / `"Секундомер"`, `"Start"` / `"Старт"`, `"Pause"` / `"Пауза"`, `"Resume"` / `"Далее"`, `"Reset"` / `"Сброс"`, `"Split"` / `"Отделить"`, `"Merge"` / `"Собрать"`, `"Save"` / `"Сохр."`).
    - Shelf (`"File Shelf"` / `"Полка файлов"`, `"Clear"` / `"Очистить"`, `"just now"` / `"только что"`, `"{}m ago"` / `"{} мин назад"`, `"Copy"` / `"Копировать"`, `"Open"` / `"Открыть"`, `"Back"` / `"Назад"`).
    - Notes/Clipboard (`"+ Add task or note..."` / `"+ Новая задача..."`, `"Clipboard"` / `"Буфер обмена"`).
    - Settings (`"Lock Position"` / `"Закрепить"`, `"Idle Clock"` / `"Часы в покое"`, `"Home Seconds"` / `"Секунды"`, `"Fullscreen Hide"` / `"Скрывать в играх"`, `"Run at Startup"` / `"Автозапуск"`, `"3D Winter Snow"` / `"3D Снег"`, `"Theme"` / `"Тема"`, `"EQ"` / `"Эквалайзер"`, `"Clock Display Font"` / `"Шрифт часов"`, `"UI & Cyrillic Font"` / `"Шрифт интерфейса"`, `"Language"` / `"Язык"`).
    - Toasts & Win32 Tray Menu (`show_context_menu` accepts `lang: UiLanguage` and displays full Russian or English menu + `"Язык: Русский / English"` toggle command!).
- **UI Placement in Settings:**
  - In `render_expanded_settings` Row 1 (`y0 + 50`): keep `Top / Left / Right / Bottom` dock pills (compact `46px` wide each), `Reset` (`64px`), `Monitor` (`134px`), and add a crisp **`EN | RU`** language toggle pill (`76px`, `HitTarget::ToggleLanguage`) right on Row 1 (`x0 + 458.0, y0 + 50.0, 76.0, 26.0`) — zero extra vertical crowding, visible on first glance! (Verify non-overlap across all hit-regions in unit tests.)

---

## 3. GitHub Cloud-First Delivery Workflow (PR #1 -> CI -> Local Install -> PR #2)

1. Implement PR #1 on a clean branch `feat/v2.3.0-polish` off `origin/main` (`814b348`).
2. Bump `Cargo.toml` version to `2.3.0`, update `docs/DESIGN_LOCK.md` & `README.md` metrics/features if needed for v2.3.0.
3. Verify locally via `cargo clippy --all-targets -- -D warnings` and `cargo test --locked` + `cargo test --release --locked headless_tiny_skia_renderer_draws_and_meets_144hz_budget`.
4. Push branch & open PR to `dancho133/islanddanik`, confirm GitHub Actions `Build & Release` passes 100%, merge PR #1, tag `v2.3.0` so GitHub Actions builds and publishes the official `v2.3.0` release `LightIsland.exe`.
5. Download the official CI-built `LightIsland.exe` (or sync local repo and install into `%LOCALAPPDATA%\LightIsland\LightIsland.exe` cleanly after stopping the old process), and verify live on `WinSta0\Default` with screenshots.
6. Then open **PR #2** (`web/` multilingual website + Vercel deploy + Microsoft Store MSIX + Winget + social launch assets).
