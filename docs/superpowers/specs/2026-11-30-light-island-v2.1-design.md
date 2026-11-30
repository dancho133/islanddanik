# Light Island v2.1 Design Specification

**Date:** 2026-11-30
**Target Repo:** `dancho133/islanddanik`
**Design Methodologies Applied:** `be-ambitious` + `unslop` + `apple-design-skill` + `antialgorithm` + `egm-brainstorm` (4-lens Goldfish synthesis)

---

## 1. Intent & Ambition Ladder (`be-ambitious`)

**Goal beyond the goal:** Make Light Island feel indistinguishable in smoothness, craft, and typographic calm from a native macOS hardware HUD floating over Windows 11, while proving its latency, contrast, and memory budget against automated instruments rather than eyeball guesses.

- **Altitude:**
  1. Fix reported v2.0 visual/motion friction (16:41 font, choppiness at 144 Hz, drag shake, green dot, blue dock border, flat black void, RGB default, home layout, brand icons).
  2. Unify surface geometry, luminance hierarchy, native Win11 variable optical typography, and atomic QPC/DWM-paced rendering into one shared token/primitive layer across all tabs.
  3. Prove every claim through non-cheating **outside judges**: QPC frame-time telemetry assertions (`< 2.5 ms` morph/steady), offscreen DIB contrast/pixel verification tests, `cargo test --locked`, live `orca-computer-use` UI verification, and a clean fresh-clone GitHub release.
- **Depth:** Diagnose directly from Win32 message-pump execution (`MsgWaitForMultipleObjectsEx` input starvation), DirectWrite `WSS` vs `TYPOGRAPHIC` variable axes (`Segoe UI Variable` missing static 500 weight under WSS), and GDI `SetWindowPos` vs `UpdateLayeredWindow` dual commits rather than tuning spring constants blindly.
- **Range:** Combine Windows Win32/DWM composition mechanics, typographic optical sizing (`IDWriteTextFormat3` + `opsz`/`wght` + display negative tracking), and Swiss industrial machined-aluminum/charcoal surface craft (4-tier elevation + Bayer dither + polarity inversion).

---

## 2. Aesthetic Direction (`unslop` + `apple-design-skill` + `antialgorithm`)

- **Product:** Light Island — pure-Rust Windows 11 floating utility pill (live media + FFT visualizer, optical clock & calendar, inline to-do & clipboard, quick app launcher, file shelf, focus timer, wireless batteries).
- **Character:** Machined, quiet, nocturnal, responsive.
- **World & Material (replacing `#000000` flat void + color noise):**
  Anodized smoked-graphite glass over matte dark bezel wells. Strict monochrome ramp (`0` green `#30D158`, `0` blue `#4EA1FF`/`#0A84FF`, `0` RGB/rainbow defaults):
  - **Outer Smoked Chassis:** Vertical smoked charcoal gradient `#1E2025` (top) → `#131418` (bottom) at `94.5%` opacity with `4×4` Bayer ordered dither (eliminates 8-bit dark-band contour rings).
  - **Outer Specular Rim:** Asymmetric neutral metallic keyline — `#E6E9F0 @ 0.24` across top crown tapering down to `#8E939E @ 0.08` at base, plus `1 px` outer shadow falloff (`0.38` max alpha).
  - **4-Tier Elevation Hierarchy:**
    1. *Recessed Wells (`#101114`, `1 px` top inner shadow `#08090B` + bottom hairline `#FFFFFF @ 0.07`):* Calendar date/week well, Inline To-Do container, drop zones.
    2. *Raised Keycaps (`#272930` → `#202228`, `1 px` top catchlight `#F0F3F8 @ 0.16`):* `2×4` Quick Apps tiles, task rows, action pills.
    3. *Hover / Focused Interactive (`#32353E`, crisp `0.85 DIP` white hairline `#FFFFFF @ 0.34`):* Never blue.
    4. *Polarity-Inverted Active (`#E8EAEE` brushed silver fill + `#131418` dark charcoal ink):* Checked To-Do boxes, ON switches, today calendar badge, active dock reticle, primary buttons.
  - **Monochrome Text Contrast Ladder (`>= 4.5:1` verified against `#181A1F`):**
    - Primary ink: `#F2F4F7` (`~13.1:1`)
    - Secondary pewter: `#A4A9B4` (`~5.9:1`)
    - Muted ash (meta/strikethrough): `#7A808C` (`~4.52:1`)
  - **Dock-Snap Feedback (replacing blue rim):** Double crisp silver-white halo (`2.0 DIP` `#F4F6FA @ 0.95`, `1.0 DIP` `#101114` dark moat, subtle `#FFFFFF @ 0.28` outer bloom) + directional edge docking bar (`24×3 DIP`).
  - **Equalizer Palette (`EqColorMode::Silver` default):** Steel-to-silver luminance ramp mapped from real 6-band WASAPI Loopback FFT energy (`#4E525C` idle/low → `#A4AAB6` mid → `#F4F6FA` crest). `Adaptive` and `Rgb` stay accessible in Settings behind `EqColorMode` with full serde backwards compatibility (`schema_version = 3`).
- **Spacing & Radius Scale (`4px` grid):** Margins `16 / 20`, gaps `8 / 12`, control heights `32 / 36 / 38`, outer shell `552 × 328 DIP` (`r = 36`), inner cards `r = 12..14`, rows/keycaps `r = 8..10`.

---

## 3. Typography System (`src/ui/fonts.rs`)

- **Why v2.0 fell short:** `fonts.rs` only probed `"SF Pro Display"` (not installed), ignored Windows 11's variable `"Segoe UI Variable"`, loaded a stripped 636-glyph static `Inter` at small `13 DIP` offset beside a green dot, lacked `IDWriteFactory6` continuous weight (`wght = 500.0`) & automatic optical size (`opsz = 20..36`), and applied zero negative display tracking.
- **v2.1 Solution:**
  - `FontPreset` config (`SegoeVariable` default | `Inter` | `CascadiaMono`), switchable in Settings.
  - Probe via `IDWriteFactory6::GetSystemFontCollection(..., DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC)`:
    1. `"SF Pro Display"` if user installs it AND `GetFontCount() > 0`
    2. `"Segoe UI Variable"` (`C:\Windows\Fonts\SegUIVar.ttf` — 2,530 glyphs, full Cyrillic + Latin + variable `wght` `300..700` + `opsz` `5..36`)
    3. Embedded `"Inter"` / system `"Segoe UI"` fallback via `IDWriteFontFallbackBuilder` (`IDWriteTextFormat1::SetFontFallback`).
  - Apply OpenType `tnum` (tabular numerals so clocks never jitter horizontally) + `kern` + `IDWriteTextLayout4::SetFontAxisValues` (`wght`, `opsz`) + `IDWriteTextLayout1::SetCharacterSpacing`:
    - Display clock (`>= 24 DIP`): `-0.025 * size` tight tracking, `opsz = 36.0`, `wght = 600.0` (Expanded Home `44 DIP` clock).
    - Pill clock (`15.5 DIP` optical centered inside `136 × 34 DIP` Idle pill, NO green dot): `-0.02 * size`, `opsz = 24.0`, `wght = 550.0`.
    - Small labels (`<= 12 DIP`): zero or slightly open tracking (`+0.01 * size`), minimum contrast `>= 4.5:1`.

---

## 4. Layout & Interactions: Enlarged Home (`552 × 328 DIP`) & Navigation

- **Shared `NotesStore` & No Extra HWNDs (YAGNI + `< 10 MB` RAM):**
  - Expanded canvas: `EXPANDED_W_DIP = 552.0`, `EXPANDED_H_DIP = 328.0` (`HOST_W_DIP = 584.0`, `HOST_H_DIP = 360.0` with `16 DIP` shadow margin).
  - **Header (`h = 44 DIP`):** 6 left tabs (`Home`, `NowPlaying`, `Devices`, `Focus`, `Shelf`, `Notes` [Clipboard + All Tasks]), center drag handle (3 neutral dots), 5 right controls (`Capture`, `Monitor`, `Pin`, `Settings`, `Hide`), bottom hairline separator.
  - **Home Top Band (`y + 52..126`):**
    - *Left (`302 DIP` wide):* Big crisp Clock (`44 DIP`, optional `:ss` muted pewter) + clickable Date trigger (`"Monday, November 30"`, hover underline/pill highlight) + compact non-cluttered 7-day strip (`Mo Tu We Th Fr Sa Su`, today marked by `#E8EAEE` brushed silver pill).
    - *Right (`214 DIP` wide):* Compact Media status card (rounded cover art + title/artist + 5-bar `Silver` FFT EQ; falls back cleanly to top Bluetooth battery or audio level when idle; click jumps to `NowPlaying`).
  - **Home Bottom Split (`y + 134..312`, `4px` grid):**
    - *Default View (`home_calendar_open == false`):*
      - **Left Column (`242 × 174 DIP` recessed well):** **To-Do Checklist** — header (`To-Do` + open count + compact `+` inline add toggle) + up to 4 interactive tasks (`draw_task_row`, instant click toggle with brushed-silver polarity-inverted checkmark badge & strikethrough, synced live with `%LOCALAPPDATA%\LightIsland\notes.json`). Inline quick-entry bar appears at top of list when `+` is clicked (reusing existing `note_draft` / keyboard capture!).
      - **Right Column (`258 × 174 DIP`):** **`2 cols × 4 rows` (`125 × 38 DIP`, `8px` gap) monochrome Quick Apps keycaps**:
        1. `Everything` (`Everything.exe`, crisp loupe vector)
        2. `Google` (`Alt+Space`, clean monochrome `G` emblem)
        3. `Gemini` (Brave URL, authentic 4-point concave sparkle vector)
        4. `ChatGPT` (Brave URL, authentic 6-petal OpenAI knot vector)
        5. `ZapFast` (`zapfast.exe`, authentic monochrome **WhatsApp** handset bubble vector)
        6. `Spotifast` (`spotifast.exe`, authentic monochrome **Spotify** 3-arc waveform circle vector)
        7. `Task Mgr` (`Taskmgr.exe`, crisp pulse telemetry waveform vector)
        8. `Capture` (builtin screenshot trigger, sleek monochrome macOS crop viewfinder vector)
    - *Inline Calendar Overlay (`home_calendar_open == true`):*
      - Clicking `"Monday, November 30"` (or the week strip) toggles the lower panel seamlessly into a crisp **`7 × 6` Month Calendar Grid** (month + year title, `Mo..Su` columns, subtle dim adjacent-month days, today polarity-inverted in brushed silver `#E8EAEE`, Prev/Next month chevrons + `Today` reset pill) using pure integer civil date math (`0` external crates, `0` secondary HWND!). Auto-closes on `Esc`, header click, tab switch, or collapse.

---

## 5. High-Refresh Engine (`144 / 240 / 360 Hz`) & Atomic Drag/Snap Physics

- **Approaches Weighed (`brainstorming`):**
  - *Option A (Rejected — D3D11 + DirectComposition):* Adds `d3d11.dll` / UMD drivers, pushing Private RAM past `10 MB` (`LESSONS.md`: D3D11 pushed baseline >10 MB).
  - *Option B (Rejected — Second Full-Canvas `StaticLayer` Backbuffer):* At `584 × 360 @ 2.0x` DPI, a second `3.21 MB` buffer pushes `2.0x` peak RAM over `10 MB`.
  - **Option C (Selected — Single Native-BGRA DIB + QPC Deadline Loop + `UpdateLayeredWindowIndirect` + Virtual-Screen `(screen_x, screen_y)` Springs + Corner SDF Strip Cache):**
    1. **Zero Input-Wake Timer Starvation:** Run `PeekMessageW` drain first (`WM_MOUSEMOVE` mutates state + sets `dirty = true`, never calling `on_frame_tick()` inline!). Track `next_tick_qpc`; arm `SetWaitableTimer` **only when unarmed or deadline changed**; tick `if now_qpc >= next_tick_qpc` **unconditionally** (`next_tick_qpc += period_qpc; clamp on stall`).
    2. **True Dynamic Display Cadence:** Query `DwmGetCompositionTimingInfo` (`qpcRefreshPeriod`) falling back to `EnumDisplaySettingsW` (`<= 1 -> 60 Hz`, supporting `24..=500 Hz` — natively locks 144 Hz, 240 Hz, 360 Hz). Re-query unconditionally on `refresh_monitors()`, `WM_DISPLAYCHANGE`, `WM_SETTINGCHANGE`. Drop high-rate timer when static (`VolumeHud`/`Notification` post-spring settle uses single expiry deadline wakeup).
    3. **Atomic Single-Commit Drag & Smooth Any-Distance Spring Return:**
       - Store cursor grab in scale-independent DIPs (`grab_from_pill_dip`). Clamp drag against virtual desktop union across monitors; guard `WM_DPICHANGED` mid-drag; handle `WM_CAPTURECHANGED`.
       - Store virtual-screen spring coordinates `(screen_x, screen_y)` inside `Arbiter`.
       - Pure translation frames (drag moves or settled pill glide) bypass pixel clearing/drawing and issue **one** `UpdateLayeredWindowIndirect` (`hdcSrc = None, pptDst = Some(&pt)`) in `~0.05 ms`.
       - Pixel-changing ticks update only `prev_dirty_px ∪ curr_dirty_px` (using **native premultiplied BGRA** throughout — `0` runtime R↔B swizzle, **`Arc<CoverArt>`** `0`-copy cover reuse, cached 4-corner SDF strips `<= 256 KB`, zero-alloc glyph-bounds-clamped `FontSystem` cache `MAX_TEXT_CACHE = 192`).
       - Total frame budget: **`< 2.0 ms`** on steady/morph frames -> sustained **144 Hz & 240 Hz** under `<= 9.5 MB` peak Private RAM (`~6.0–7.2 MB` typical).

---

## 6. Clean Sweep, Autostart & Non-Secret Verification

- **Repo & AppData Cleanup:** Relocate `design-reference/svg/*.svg` → `assets/icons/svg/` (updating `scripts/gen_icons.py`), remove stale `design-reference/`, `docs/notebook/`, legacy `concepts_brief.md`, legacy `docs/superpowers/plans/2026-11-29-*.md`, and stale `%LOCALAPPDATA%\LightIsland\{test_media,test_shots,agent-desktop}`. **Preserve `%LOCALAPPDATA%\LightIsland\notes.json`**.
- **Autostart Durability:** Keep `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\LightIsland` pointed cleanly to canonical built executable, verify via `scripts/check_autostart` / registry query after fresh clone reinstall.
- **Security Scan:** Pre-push check guarantees zero API keys, tokens, personal user paths/credentials, or build artifacts tracked in git.
