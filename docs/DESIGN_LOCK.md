# DESIGN LOCK — Light Island v2.1.0 (Monochrome Smoked Graphite)

This specification defines the authoritative visual tokens, layout geometry, typography, and monochrome icon assets implemented across `src/ui/` and `assets/icons/svg/`.

## 1. Surface & Palette Tokens

* **Host Surface Window:** `HOST_W_DIP = 584.0`, `HOST_H_DIP = 360.0` (transparent host margins around active pill + shadow).
* **Primary Expanded Shell:** `552 x 328 DIP`, corner radius `36 DIP` (`EXPANDED_W_DIP = 552.0`, `EXPANDED_H_DIP = 328.0`, `EXPANDED_R_DIP = 36.0`).
* **Collapsed Idle Pill:** Optical clock pill without status dots (`#1E2025 -> #131418 @ 94.5%`).
* **Chassis Gradient:** Top `#1E2025` to Bottom `#131418` at `94.5%` opacity with subtle Bayer dithering (zero flat `#000000` solid fills).
* **Specular Rim & Halo:** Delicate silver top edge reflection + outer perimeter hairline; active drag-snap displays a double silver-white halo and directional dock reticle.
* **Prohibited Colors:** Zero legacy green dots/accents and zero saturated blue UI chrome; active monochrome indicators use crisp silver-white (`#E8EAEE`–`#F4F6FA`) paired with dark ink (`#121317`), maintaining `>= 4.5:1` WCAG AA contrast for secondary metadata and completed tasks.

## 2. Variable Typography (`src/ui/fonts.rs`)

* **Default Preset (`FontPreset::SegoeVariable`):** `"Segoe UI Variable"` (or `"Segoe UI Variable Display"` under legacy GDI grouping) with variable weight (`400`/`500`/`600`/`700`), optical size axis (`opsz`), tabular figures (`tnum`), and `-0.025em` tracking on display clocks.
* **Optional Presets:** Embedded `Inter` (`Regular`/`Medium`/`SemiBold`) and `Cascadia Mono`.
* **Clock Scale:** Collapsed Idle pill renders at `15.5 DIP` (`14.0 DIP` with `:ss`), optically centered; Home hero clock renders at `38.0 DIP` with optional `13.5 DIP` `:ss`.
* **Ellipsis Trimming:** DirectWrite `DrawInlineObject` forwards ellipsis inline objects so long track titles and To-Do labels cleanly truncate with `...`.

## 3. Equalizer Modes (`EqColorMode`)

* `Silver` (**default**): Pure monochrome pearl-silver gradient matched to the graphite chassis.
* `Adaptive`: Dynamic dual-tone gradient extracted from active SMTC album artwork.
* `Rgb`: Animated multi-hue spectrum driven by live WASAPI Loopback frequency bands.

## 4. Vector Iconography (`assets/icons/svg/` -> `src/ui/icons_data.rs`)

All 45 icons (`IconId::ALL`) are authored as clean `24x24` dual-layer monochrome SVG assets in `assets/icons/svg/`, compiled into static Rust primitives via `scripts/gen_icons.py`, including:

* **Quick Launch Keycaps:** `everything.svg`, `google.svg`, `gemini.svg`, `chatgpt.svg`, `whatsapp.svg` (mapped to `zapfast`), `spotify.svg` (mapped to `spotifast`), `taskmgr.svg`, `screenshot.svg` (monochrome camera viewfinder).
* **System & Navigation:** `play`, `pause`, `prev`, `next`, `volume3`, `volume_mute`, `speaker_base`, `speaker_wave1..3`, `airpods`, `headphones`, `mouse`, `keyboard`, `gamepad`, `display`, `sliders`, `shelf`, `pin`, `waveform`, `timer`, `stopwatch`, `chevron_up`, `close`, `home`, `notes`, `clipboard`, `lock`, `unlock`, `calendar`, `chevron_left`, `chevron_right`, `apps`, `plus`, `check`, `dismiss`, `bell`.
