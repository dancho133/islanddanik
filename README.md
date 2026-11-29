# IslandDanik

Pure-Rust Dynamic Island overlay for Windows 11 — **0.71 MB** single `.exe`, **< 10 MB** private RAM, **zero** Electron / WebView2 / PowerShell subprocesses, and exact Apple SF Hierarchical vector glyphs rendered via Direct2D + DirectWrite.

## Why Pure Rust + Direct2D Layered Rendering?

| Metric | Electron Island Bar | IslandDanik (Pure Rust) |
| :--- | :---: | :---: |
| **Executable size** | ~188.8 MB (+ `.ps1` scripts) | **0.71 MB** (`741,888 B`) |
| **Private RAM** | ~150–300+ MB | **~10.1–10.3 MB** (`PrivateMemorySize64`) |
| **External DLL dependencies** | Chromium / Node / GPU UMDs | Windows system DLLs only |
| **Focus safety** | Chromium window events | `WS_EX_NOACTIVATE` + `MA_NOACTIVATE` |
| **Fullscreen games** | Overlay hooks | Auto-hides (`SW_HIDE`) on `QUNS_RUNNING_D3D_FULL_SCREEN` / borderless |

By rendering with Direct2D (`ID2D1DCRenderTarget`) into a 32-bpp premultiplied BGRA DIB and pushing pixels through `UpdateLayeredWindow(ULW_ALPHA)`, IslandDanik keeps crisp `#000000` squircles, top specular rims, and seamless desktop click-through transparency without loading ~38 MB of GPU vendor user-mode driver DLLs.

## Features (v1.0)

* **Media (`Now Playing`):** Event-driven WinRT `GlobalSystemMediaTransportControls` (`SMTC`) on a dedicated MTA thread with known-player priority (`spotify`, `yandex`, `chrome`, `brave`, `msedge`, `firefox`, `vlc`, `aimp`, `foobar`, `musicbee`), `VK_MEDIA_*` fallback, aspect-cropped rounded cover art (`WIC` <= 128x128 LRU cache), `H:MM:SS` / `LIVE` timestamps, and pink-to-violet live waveform bars.
* **Master Volume (`Audio`):** Core Audio `IAudioEndpointVolumeCallback` + `IMMNotificationClient` auto-rebind on default output device changes, transient `VolumeHud` capsule, scroll wheel `+/- 4%`, click mute toggle.
* **Wireless & Gamepad Batteries (`Devices`):** SetupAPI Bluetooth battery property (`{104EA319-6EE2-4701-BD47-8DDBF425BBE5}, 2`) with `ContainerId` deduplication, `XInput` 4-step mapping (`OnceLock`), and Apple Watch-style colored battery rings (`#30D158` / `#FFD60A` / `#FF453A`).
* **Focus Timer & Split Pill (`Focus`):** `15m` / `25m` / `45m` presets + `+/- 1m` fine adjustments; collapses into a `Split` dual-pill (`12` DIP transparent click-through gap) alongside live media.
* **File Shelf (`Shelf`):** Lightweight drag-and-drop shelf (`WM_DROPFILES`), single-click shell launch, and native OLE `DoDragDrop` (`CF_HDROP`) drag-out into any Windows app.
* **System Tray, Multi-Monitor & Hotkey:** `Shell_NotifyIconW` tray menu (Show/Hide, Monitor selector, Launch at startup via `HKCU\...\Run`, Open Logs, Exit) plus global `Ctrl+Alt+H` toggle.
* **Typography & Vector Icons:** Uses local `SF Pro Display` / `SF Pro Text` when installed or falls back in-memory (`0` disk writes) to bundled `Inter` Latin+Cyrillic subsets (`SIL OFL 1.1`) with DirectWrite OpenType `tnum`, `cv02`, `cv03`, `cv04`, `cv11`, plus all 16 recovered SF Hierarchical SVGs in [design-reference/svg/](design-reference/svg/play.svg).

## Architecture & Docs

* [docs/SPEC.md](docs/SPEC.md) — Subsystem architecture, Windows APIs, and footprint contracts
* [docs/DESIGN_LOCK.md](docs/DESIGN_LOCK.md) — Locked colors, DPI layout dimensions, typography, and SVG icon table
* [scripts/gen_icons.py](scripts/gen_icons.py) — Build/maintenance helper that compiles `design-reference/svg/*.svg` into `src/ui/icons_data.rs`

## Build & Test

### MSVC (Recommended / GitHub Actions `windows-latest`)

```powershell
cargo test --locked
cargo build --release --locked --bin islanddanik
```

### MinGW (`x86_64-pc-windows-gnu` on Windows)

```powershell
cargo test
cargo build --release --bin islanddanik
```

*(If your Windows username contains non-ASCII characters and `x86_64-w64-mingw32-gcc` hits linker encoding errors, link via `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-clang` with the 8.3 short `lib/gcc/...` path.)*

## License & Credits

* Source code: [MIT](LICENSE)
* Bundled font: `Inter` (`Regular`, `Medium`, `SemiBold` Latin+Cyrillic subset) under [SIL Open Font License 1.1](assets/fonts/OFL-Inter.txt)
