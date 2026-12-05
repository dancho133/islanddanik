# DESIGN LOCK — Light Island v2.2.1 (Pure Obsidian & 3D Winter Edition)

This specification defines the authoritative visual tokens, layout geometry, typography, and vector assets implemented across `src/ui/` and `assets/`.

## 1. Surface, Theme & Palette Tokens

* **Host Surface Window:** `HOST_W_DIP = 584.0`, `HOST_H_DIP = 360.0` (transparent host margins around active pill + shadow).
* **Primary Expanded Shell:** `552 x 328 DIP`, corner radius `36 DIP` (`EXPANDED_W_DIP = 552.0`, `EXPANDED_H_DIP = 328.0`, `EXPANDED_R_DIP = 36.0`).
* **Pure Obsidian Glass Fill (`ThemeStyle::Obsidian`, default):** Deep matte/glossy obsidian black `#040406`–`#070709` at `94.5%` opacity (`alpha = 241`) with Bayer dithering and a delicate silver-white hairline contour (macOS Notch / Alcove style, zero flat `#000000` solid 255-alpha fills and zero default RGB perimeter glare).
* **Optional Ambient Themes:** `Frost` (icy silver shimmer), `Aurora`, `Prism`.
* **Borderless Frosted Glass Controls:** Cards, Quick Launch tiles, Settings panels, and the Now Playing macOS Control Center dock use borderless dark frosted glass (`fill_glass_surface_fast`) with top-to-bottom luminance gradients and delicate top specular catchlights (zero `1px` gray wireframe borders).
* **Volumetric 3D Winter Snow:** Zero-allocation procedural 3D snowcap/snowy ridge along the top edge of the Dynamic Island with ambient shadow + 24 deterministic 3D-shaded parallax snowflakes (`SNOW_SEEDS`) falling from above onto the snowcap and around the outer perimeter edges (zero interior 1px text noise, strictly bounded within `dirty_bounds_for_layout`).

## 2. Variable Typography (`src/ui/fonts.rs` & `assets/fonts/`)

* **Split Typography Presets:** `clock_font_preset` defaults to **Manrope** (`75 KB`, large optical clocks & Focus timer readout) and `font_preset` defaults to **Onest** (`99 KB`, Cyrillic UI text, labels, tasks, and titles).
* **Bundled Open-Source Variable & Static Presets:** `Manrope` (`75 KB`), `Onest` (`99 KB`), `Golos Text` (`124 KB`), `Geologica` (`111 KB`), `Rubik` (`111 KB`), `JetBrains Mono` (`105 KB`), `Inter` (`Regular`/`Medium`/`SemiBold`), plus `Segoe Variable` and `Cascadia Mono`, exposed in side-by-side 3x3 Settings selectors with explicit DirectWrite `wght` axis handling.
* **Clock & Workspace Scale:** Idle pill clock `15.5 DIP` (`13.8 DIP` with `:ss`); Home hero clock `36.5 DIP` (`33.5 DIP` with `:ss`); Now Playing grouped Control Center dock enlarged to `48 DIP` utility capsules / `52 DIP` transport CTA.

## 3. Vector Iconography (`assets/icons/svg/` -> `src/ui/icons_data.rs`)

All `48` icons (`IconId::ALL`) are `24x24` vector shapes compiled into static Rust primitives via `scripts/gen_icons.py`, including the dimensional two-tone Apple AirPods Pro silhouette (`airpods.svg` with pearl housing, silicone ear-tip contour, dark acoustic speaker grille cutouts, and zero wire stroke), studio `headphones.svg`, `snowflake.svg`, `palette.svg`, `calendar_plus.svg`, and the `Quick Launch` keycap emblems.
