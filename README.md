# Light Island (`LightIsland.exe`) v2.1.0

Featherweight pure-Rust **Dynamic Island & productivity hub** for Windows 11 — monochrome anodized smoked-graphite chassis (`#1E2025 -> #131418 @ 94.5%`), adaptive 144/240/360 Hz frame pacing, optical `Segoe UI Variable` typography, interactive Home To-Do + Month Calendar, monochrome launcher keycaps, real WASAPI Loopback audio equalizer, and zero third-party DLL dependencies.

---

## Highlights (v2.1.0)

- **Native 144 / 240 / 360 Hz Frame Pacing & Zero-Shake Cross-Monitor Drag:**
  - Non-starving QPC deadline scheduler synced to display refresh rate (`DwmGetCompositionTimingInfo` + `EnumDisplaySettingsW`).
  - Critically damped screen-coordinate springs (`Arbiter::screen_x`, `Arbiter::screen_y`) with virtual-desktop clamping, DIP grab-anchor preservation across mixed-DPI monitors, and pure position commits via `UpdateLayeredWindow`.
  - Analytic SDF rounded chassis + `CornerStripCache` + DirectWrite grayscale glyph caching targeting sub-3 ms release frame rendering.
- **Monochrome Smoked-Graphite Palette (Zero Flat Black, Zero Green/Blue Clutter):**
  - Layered Bayer-dithered graphite chassis (`#1E2025 -> #131418`), asymmetric top silver specular bevel, double silver-white snap reticle & perimeter halo, and WCAG AA `>= 4.5:1` text contrast.
  - Configurable `FontPreset` (`Segoe UI Variable` default with optical size + `-0.025em` display tracking & tabular digits, `Inter`, `Cascadia Mono`) and `EqColorMode` (`Silver` default, `Adaptive` album-art gradient, `Rgb`).
- **Enlarged `552x328 DIP` Home Hub (`Host 584x360 DIP`):**
  - Clean `16:41` optical Idle clock pill (optional `:ss`).
  - Home dashboard with hero clock, clickable `"Monday, November 30"` header + 7-day Monday-first week strip toggling an inline `7x6` Month Calendar grid (`<`, `Today`, `>`), compact top-right Now Playing card, inline interactive To-Do checklist (`NotesStore` persisted under `%LOCALAPPDATA%\LightIsland\notes.json`), and `2x4` monochrome Quick Launch keycaps (`Everything`, `Google`, `Gemini`, `ChatGPT`, `ZapFast` / WhatsApp vector, `Spotifast` / Spotify vector, `Task Mgr`, `Capture` viewfinder).
- **Live System Integration:**
  - **Media & Audio**: WinRT SMTC (`GlobalSystemMediaTransportControls`) + real WASAPI Loopback FFT-free 6-band frequency equalizer gated to pause/hide cleanly when inactive + per-app audio mixer.
  - **Bluetooth Battery, Focus Timer / Stopwatch, File Shelf & Region Capture**: WPD/XInput/PnP battery polling, Countdown/Stopwatch Focus tab, drag-in/drag-out OLED File Shelf, and virtual-screen region capture to clipboard + PNG.

---

## Hotkeys & Interaction

| Action | Trigger |
|---|---|
| Toggle / Wake Island | `Ctrl + Alt + H` |
| Expand smart tab | Click pill |
| Drag & snap to edge (`Top` / `Left` / `Right` / `Bottom`) | Drag pill body (magnetic snap halo within `44 DIP` of edge) |
| Collapse & reset to Top-Center | Double-click pill body |
| Volume adjustment | Scroll mouse wheel over pill |

---

## Build from Source

Requires Rust `>= 1.88` (MSVC on Windows CI or GNU + WinLibs on local GNU target) and Python 3 if regenerating icon paths via `scripts/gen_icons.py`.

```powershell
cargo test --locked
cargo build --release --locked
```

Output binary: `target/release/LightIsland.exe`

Configuration & user data live under `%LOCALAPPDATA%\LightIsland\` (`settings.json`, `notes.json`, `screenshots/`, `logs/`).
