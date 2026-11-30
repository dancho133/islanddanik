# Design Lock v2 — IslandDanik (Pure Rust Direct2D Edition)

* **Source of Truth:** [ios-dynamic-island-svg-kit.html](../design-reference/ios-dynamic-island-svg-kit.html), [sf-icons.tsx](../design-reference/sf-icons.tsx), and [design-reference/svg/](../design-reference/svg/play.svg).
* **Rule:** All visual tokens and the 16 SVG vector glyphs below are locked. Do not substitute wireframe/Lucide/Material icons or alter shell colors/radii.

---

## 1. Visual Tokens (DIP / Logical Pixels, Scaled by Monitor DPI)

* **Shell fill:** Pure `#000000` (`D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }`).
* **Top specular highlight:** Inner top arc/stroke `rgba(255, 255, 255, 0.16)` (`0.5px` logical).
* **Outer hairline contour:** `1px` `rgba(255, 255, 255, 0.09)` (keeps `#000000` pill crisp on black wallpapers and dark titlebars).
* **Soft outer shadow:** Layered multi-pass ambient shadow halo drawn into the premultiplied DIB buffer around the pill (`HOST_W_DIP = 460`, `HOST_H_DIP = 240`, top offset `12` DIP) so rounded borders and specular rims blend cleanly via `UpdateLayeredWindow(ULW_ALPHA)` over any wallpaper.
* **Corner radii:**
  * `Idle` / `Compact` / `Split`: `height / 2` (full pill, equivalent to `9999px`).
  * `Expanded`: `36px–40px` continuous Apple-style rounded rect.
* **Spring interpolation:** Critically/underdamped spring curve matching `cubic-bezier(0.22, 1.14, 0.36, 1)` (~380–460 ms settle, immediately sleeping render ticks once settled).

## 2. Typography

* **Font priority:** System `"SF Pro Display"` / `"SF Pro Text"` if installed -> Embedded `"Inter"` subset (Regular `400`, Medium `500`, SemiBold `600`, Latin + Cyrillic, SIL OFL 1.1) -> `"Segoe UI Variable"`.
* **OpenType features:** `tnum` (`DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES`) mandatory on clocks, timers, track timestamps, volume %, and battery %. Stylistic sets `cv02`, `cv03`, `cv04`, `cv11` enabled when supported by `Inter`.
* **Scale:**
  * `Idle` clock: `12px` Medium, `rgba(255,255,255,0.88)`, `tnum`.
  * `Compact` title: `12.5px` Medium, `rgba(255,255,255,0.95)`, ellipsis trimmed.
  * `Expanded` title: `15px` SemiBold `#FFFFFF`; artist: `13px` Regular `rgba(255,255,255,0.52)`.
  * Timestamps / percentages: `11–11.5px` Medium `tnum`.

## 3. Island States & Dimensions (Logical DIPs at 100% Scale)

1. **`Idle` (`124 x 34`):** Black pill at top-center (`top = 12` DIP inside layered host), subtle optical camera lens dot (`#141418` with tiny blue/green glint) on left, crisp `HH:MM` clock (`tnum`) centered/right, and subtle status dot (`#30D158` or `#FF9F0A` during focus timer).
2. **`Compact` (`256 x 36`):** Left: `22x22` rounded-`6px` album cover (or timer/status icon); middle: truncated track title; right: `20x20` mini battery ring (if wireless device present) + 6-bar real-time WASAPI Loopback FFT equalizer (RGB spectrum or adaptive album-art gradient).
3. **`Split` (`236 x 36` + `12px` gap + `82 x 36`):** Left pill: active media (`22x22` cover + title + 6-bar live equalizer); `12px` transparent click-through gap; Right bubble: active Focus timer (`MM:SS`) or primary wireless device battery ring.
4. **`VolumeHud` (`276 x 42`):** Transient master audio volume / mute capsule shown on OS volume changes.
5. **`Expanded` (`472 x 264`, `radius = 38px`):**
   * **Top micro-bar (height `26px`):** Minimal SF icon switcher (`Home`, `Now Playing`, `Devices`, `Focus`, `Shelf`, `Notes`) on left + `Screenshot`, `Display`, `Pin`, `Settings`, `Hide` icons on right.
   * **Tab 1 — Now Playing:** `56x56` `rounded-[14px]` cover, track title + artist, clickable 6-bar RGB/adaptive equalizer, `5px` interactive seek bar with `H:MM:SS` / `-H:MM:SS` `tnum`, transport row (Devices badge + App Mixer left, `Prev`/`Play-Pause` `44px` circle/`Next` center, hover-expanding `VolumeCapsule` right).
   * **Tab 2 — Devices:** Up to 4-column grid of Apple Watch battery rings (`#30D158` >20%, `#FFD60A` <=20%, `#FF453A` <=10%) with SF icon strictly **inside** the ring and `%` + truncated name **below** in `tnum`, plus monitor switcher button (`SFIconDisplay`) in header.
   * **Tab 3 — Focus Timer:** Preset pills (`15m`, `25m`, `45m`, `+1m/-1m`), large `tnum` `MM:SS` readout (`SemiBold`), Start/Pause/Reset controls.
   * **Tab 4 — File Shelf:** Drag-and-drop dropzone with `SFIconShelf`, count badge, and compact file chips (click to open / drag out via `DoDragDrop` / clear).

## 4. Locked 16 Apple SF Hierarchical SVGs (+ Minimal Geometric Timer/Close Primitives)

All 16 glyphs from `design-reference/svg/*.svg` are compiled directly into `src/ui/icons.rs`:
1. `play.svg` (`play.fill`)
2. `pause.svg` (`pause.fill`)
3. `prev.svg` (`backward.fill`)
4. `next.svg` (`forward.fill`)
5. `volume3.svg` (`speaker.wave.3.fill`)
6. `volumemute.svg` (`speaker.slash.fill`)
7. `airpods.svg` (`airpodspro`)
8. `headphones.svg` (`headphones`)
9. `mouse.svg` (`magicmouse.fill`)
10. `keyboard.svg` (`keyboard.fill`)
11. `gamepad.svg` (`gamecontroller.fill`)
12. `display.svg` (`display`)
13. `sliders.svg` (`slider.horizontal.3`)
14. `shelf.svg` (`tray.and.arrow.down.fill`)
15. `pin.svg` (`pin.fill`)
16. `waveform.svg` (`waveform`)

For Focus Timer (`timer` circular ring + hand), Hide (`chevron.up`), and Close (`xmark`), use strictly clean-room 2-layer rounded-cap geometric primitives matching the same `24x24` coordinate grid and `fill-opacity`/`stroke-opacity` contrast.
