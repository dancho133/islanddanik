# Design Lock v2 — IslandDanik (Pure Rust Direct2D Edition)

* **Source of Truth:** [ios-dynamic-island-svg-kit.html](../design-reference/ios-dynamic-island-svg-kit.html), [sf-icons.tsx](../design-reference/sf-icons.tsx), and [design-reference/svg/](../design-reference/svg/play.svg).
* **Rule:** All visual tokens and the 16 SVG vector glyphs below are locked. Do not substitute wireframe/Lucide/Material icons or alter shell colors/radii.

---

## 1. Visual Tokens (DIP / Logical Pixels, Scaled by Monitor DPI)

* **Shell fill:** Pure `#000000` (`D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }`).
* **Top specular highlight:** Inner top arc/stroke `rgba(255, 255, 255, 0.16)` (`0.5px` logical).
* **Outer hairline contour:** `1px` `rgba(255, 255, 255, 0.09)` (keeps `#000000` pill crisp on black wallpapers and dark titlebars).
* **Soft outer shadow:** Pre-rendered/Direct2D shadow gaussian halo (`rgba(0,0,0,0.65)` inside expanded window buffer margin) so `SetWindowRgn` clips cleanly or shadows blend naturally over desktop.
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

1. **`Idle` (`124 x 32`):** Black pill at top-center (`top = 6px`), subtle optical camera lens dot (`#141418` with tiny blue/green glint) on left, crisp `HH:MM` clock (`tnum`) centered/right, and subtle status dot (`#30D158` or `#FF9F0A` during focus timer).
2. **`Compact` (`242 x 34`):** Left: `22x22` rounded-`6px` album cover (or timer/status icon); middle: truncated track title; right: `20x20` mini battery ring (if wireless device present) + 4-bar live waveform (`#FF7EB6` -> `#C084FC` gradient).
3. **`Split` (`176 x 34` + `12px` gap + `52 x 34`):** Left pill: active media (`22x22` cover + title + 4-bar wave); `12px` click-through gap; Right bubble: active Focus timer (`MM:SS`) or primary wireless device battery ring.
4. **`Expanded` (`408 x 186`, `radius = 38px`):**
   * **Top micro-bar (height `26px`):** Minimal SF icon switcher (`Now Playing` waveform, `Devices` headphones, `Focus` timer/sliderring, `Shelf` tray) on left + compact `Pin` & `Hide` icons on right.
   * **Tab 1 — Now Playing:** `52x52` `rounded-[14px]` cover, track title + artist, 6-bar waveform, `5px` interactive seek bar with `H:MM:SS` / `-H:MM:SS` `tnum`, transport row (Devices pill left, `Prev`/`Play-Pause` `44px` circle/`Next` center, expanding `VolumeCapsule` right with 3-tier wave opacity).
   * **Tab 2 — Devices:** 4-column grid of Apple Watch battery rings (`r=18`, `stroke=3.4px`, `#30D158` >20%, `#FFD60A` <=20%, `#FF453A` <=10%) with SF icon strictly **inside** the ring and `%` + truncated name **below** in `tnum`, plus monitor selector button (`SFIconDisplay`) in header.
   * **Tab 3 — Focus Timer:** Preset pills (`15m`, `25m`, `45m`, `+1m/-1m`), large `tnum` `MM:SS` readout, Start/Pause/Reset controls.
   * **Tab 4 — File Shelf:** Drag-and-drop dropzone with `SFIconShelf`, count badge, and compact file chips (click to open / drag out / clear).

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
