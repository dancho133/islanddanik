# DESIGN LOCK — Light Island v2.3.0 (Pure Obsidian & Crystal 3D Snow Edition)

This specification defines the authoritative visual tokens, layout geometry, typography, and vector assets implemented across `src/ui/` and `assets/`.

## 1. Surface, Theme & Palette Tokens

* **Host Surface Window:** `HOST_W_DIP = 584.0`, `HOST_H_DIP = 364.0`, `TOP_MARGIN_DIP = 12.0` (transparent host margins around active pill, shadow, and falling 3D snow crystals).
* **Primary Expanded Shell:** `552 x 328 DIP`, corner radius `36 DIP` (`EXPANDED_W_DIP = 552.0`, `EXPANDED_H_DIP = 328.0`, `EXPANDED_R_DIP = 36.0`).
* **Pure Obsidian Glass Fill (`ThemeStyle::Obsidian`, default):** Deep matte/glossy obsidian black `#040406`–`#070709` at `94.5%` opacity (`alpha = 241`) with Bayer dithering and a delicate silver-white hairline contour (macOS Notch / Alcove style, zero flat `#000000` solid 255-alpha fills and zero default RGB perimeter glare).
* **Optional Ambient Themes:** `Frost` (icy silver shimmer), `Aurora`, `Prism`.
* **Borderless Frosted Glass Controls:** Cards, Quick Launch tiles, Settings panels, and the Now Playing macOS Control Center dock use borderless dark frosted glass (`fill_glass_surface_fast`) with top-to-bottom luminance gradients and delicate top specular catchlights (zero `1px` gray wireframe borders).
* **Physics-Driven Volumetric 3D Snow (`SnowSimState`):** Zero-allocation 240Hz-safe snow physics engine with a live 96-bin sculpted heightfield (`2.4..6.2 DIP`) + smooth lagging drape using cool-silver highlights (`#FFFFFF -> #F0F4FA -> #D2DAE4 -> #B4BECB`, `blue_px == 0`), 36 falling flakes featuring analytical 6-branch dendritic ice crystals, angle-of-repose relaxation, and 24 shedding powder puffs triggered by hover or pill morphs — strictly bounded inside `dirty_bounds_for_layout` with zero interior text noise.
* **Pure Monochrome Battery Rings & Bilingual `EN / RU` Control:** All wireless device battery rings remain crisp pure white (`#ECEEF4`) regardless of charge level, while every UI surface, calendar date, and tray action switches live between English and Russian (`src/i18n.rs`) with Windows UI language auto-detection.

## 2. Variable Typography (`src/ui/fonts.rs` & `assets/fonts/`)

* **Split Typography Presets:** `clock_font_preset` defaults to **Manrope** (`75 KB`, large optical clocks & Focus timer readout) and `font_preset` defaults to **Onest** (`99 KB`, Cyrillic UI text, labels, tasks, and titles).
* **Bundled Open-Source Variable & Static Presets:** `Manrope` (`75 KB`), `Onest` (`99 KB`), `Golos Text` (`124 KB`), `Geologica` (`111 KB`), `Rubik` (`111 KB`), `JetBrains Mono` (`105 KB`), `Inter` (`Regular`/`Medium`/`SemiBold`), plus `Segoe Variable` and `Cascadia Mono`, exposed in side-by-side 3x3 Settings selectors with explicit DirectWrite `wght` axis handling.
* **Clock & Workspace Scale:** Idle pill clock `15.5 DIP` (`13.8 DIP` with `:ss`); Home hero clock `36.5 DIP` (`33.5 DIP` with `:ss`); Now Playing grouped Control Center dock enlarged to `48 DIP` utility capsules / `52 DIP` transport CTA.

## 3. Vector Iconography (`assets/icons/svg/` -> `src/ui/icons_data.rs`)

All `48` icons (`IconId::ALL`) are `24x24` vector shapes compiled into static Rust primitives via `scripts/gen_icons.py`, including the dimensional two-tone Apple AirPods Pro silhouette (`airpods.svg` with pearl housing, silicone ear-tip contour, dark acoustic speaker grille cutouts, and zero wire stroke), studio `headphones.svg`, `snowflake.svg`, `palette.svg`, `calendar_plus.svg`, and the `Quick Launch` keycap emblems.
