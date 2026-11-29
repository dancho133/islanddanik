# IslandDanik — Pure Rust Dynamic Island for Windows 11

* **Author:** dancho133
* **Date:** 2026-11-29
* **Status:** Draft v2 (Updated per User Pivot — Pending Alignment & Step 4 Handoff)

## Reviewer Status (Round 1 — Pre-Pivot Baseline)

| Reviewer | Lens | Status |
| :--- | :--- | :--- |
| `egm-design` | Architecture, DWM/Win32, Security & Cost Economics | completed |
| `egm-codebase-details` | Recovered Codebase, Electron Reference & Observability | completed |
| `egm-zoom-out` | Skeptical Architect / YAGNI / Simplification | completed |
| `egm-comprehension` | Naive Reader / Mental Model & Undefined Contracts | completed |
| `egm-implementation-readiness` | Build Toolchain, IPC Contracts & Verification Gates | completed |
| `egm-structural` | Workspace, UI Information Architecture & Layering | completed |
| `egm-inventive-catalyst` | TRIZ Contradiction Elimination & Ideal Final Result | completed |

*(Note: Round 1 reviewed the Tauri v2 + 9-feature baseline; user accepted the `egm-inventive-catalyst` / `egm-zoom-out` recommendations to pivot to Pure Rust Win32 + Direct2D and a phased v1.0 Core release.)*

---

## Overview

IslandDanik is an MIT-licensed, pure-Rust Dynamic Island desktop overlay for Windows 11 developed in `c:\Users\Администратор\Desktop\islanddanik`. It replaces the installed Electron-based **Island Bar** (`corzyyy.DynamicIslandforPC` v1.0.24.0, 269.20 MB on disk across `WindowsApps`, `Island for Windows.exe` = 188.8 MB, `"Segoe UI"`, 8 spawned `powershell.exe` helper scripts) without embedding Chromium, WebView2, or Electron.

**Core promise & budgets:**
* **Disk size:** `<= 10 MB` single native `.exe` (target ~2–5 MB via MSVC static linking / stripped LTO release).
* **Runtime memory:** `<= 10 MB` RAM working set (eliminating WebView2/Chromium's 45–80+ MB multi-process footprint).
* **CPU & Gaming:** `< 0.5%` CPU at idle (event-driven WinRT/COM, zero polling), `0%` FPS loss in games (`SW_HIDE` evacuation during exclusive & borderless fullscreen).
* **Visual Design Lock:** Pure `#000000` squircle body (`9999px` pill / `40px` expanded) with `0.5px` top highlight, spring animation (`60–120 FPS` via DirectComposition), Apple-style typography (`Inter` / local `SF Pro` / `Segoe UI Variable` with `tabular-nums`), and **all 16 recovered vector SVG icons** preserved faithfully in [design-reference/svg/](file:///c:/Users/Администратор/Desktop/islanddanik/design-reference/svg/play.svg).

---

## Analysis

### 1. Why Pure Rust (Win32 + Direct2D + DirectWrite + DirectComposition) Solves Both Budgets
* **Eliminating WebView2 hits `<= 10 MB` RAM and `<= 10 MB` disk simultaneously:** The previous Tauri v2 build (`C:\ProgramData\island-target\release\app.exe`) took `26.69 MB` on disk + `160.8 KB` `WebView2Loader.dll` + ~50 MB WebView2 RAM. Rendering directly on Windows 11's built-in GPU compositor (`Direct2D` + `DirectComposition` + `DirectWrite`) removes the browser engine completely, dropping binary size to ~2–5 MB and RAM to ~5–10 MB.
* **16 Recovered SVGs stay intact 1-в-1:** All 16 Apple SF Hierarchical icons (`play`, `pause`, `prev`, `next`, `volume3`, `volumemute`, `airpods`, `headphones`, `mouse`, `keyboard`, `gamepad`, `display`, `sliders`, `shelf`, `pin`, `waveform`) were recovered from Recycle Bin (`$RSY5SE8`) and exported as standalone `.svg` files in [design-reference/svg/](file:///c:/Users/Администратор/Desktop/islanddanik/design-reference/svg/play.svg) alongside [sf-icons.tsx](file:///c:/Users/Администратор/Desktop/islanddanik/design-reference/sf-icons.tsx) and [ios-dynamic-island-svg-kit.html](file:///c:/Users/Администратор/Desktop/islanddanik/design-reference/ios-dynamic-island-svg-kit.html). In Pure Rust, these exact SVG path coordinates and dual-opacity layers (`fill-opacity` / `stroke-opacity`) are compiled into `ID2D1PathGeometry` vector passes so they scale crisply at any DPI with zero raster loss.

### 2. Solving the Win32 Interaction, Focus, and DPI Traps
* **Zero Cross-Process Hit-Test Leaks (`SetWindowRgn` + Tight Bounds):** Instead of a static `600x320` transparent box relying on `HTTRANSPARENT` (which in Win32 only routes to sibling windows in the *same* thread), the island window shrinks/clips its physical `HWND` and `SetWindowRgn` in physical DPI-scaled pixels (`GetDpiForWindow(hwnd) / 96.0`) strictly to the active pill silhouette (plus optional secondary split bubble). Clicks outside the black pill go straight to Chrome/games/desktop at `0%` CPU.
* **Deliberate Hover/Click & Instant Hide:**
  * **Idle state:** Minimal top-center pill displaying subtle clock (`HH:MM`, `tabular-nums`) or active status dot.
  * **Expand / Collapse:** Short hover-dwell (~120–150 ms, preventing accidental pops when dragging tabs) or click on the pill opens the expanded card (`408px` scaled by monitor DPI). Clicking outside (detected via lightweight transient hook only while expanded) or clicking the collapse button returns to Idle/Compact.
  * **Full Hide:** Clicking the explicit Hide button, tray icon, or `Ctrl+Alt+H` hides the window (`SW_HIDE`, tracked via `user_hidden` flag independent from `game_hidden`).
* **Zero Focus Steal + Conditional Text Input (for v1.1 Notes):** Default `WS_EX_NOACTIVATE` + `MA_NOACTIVATE` keeps games and editors focused while controlling music/volume. When future text inputs (`Notes`/`Clipboard` search in v1.1) are explicitly clicked, the window temporarily accepts keyboard focus and restores the prior foreground `HWND` on close.
* **Game Evacuation (`0%` FPS Drop):** Out-of-context `SetWinEventHook` + `SHQueryUserNotificationState` (`QUNS_RUNNING_D3D_FULL_SCREEN` / `QUNS_BUSY`) and borderless fullscreen monitor-rect checks call `ShowWindow(hwnd, SW_HIDE)` once, preserving DXGI `Hardware: Independent Flip` / MPO scanout.

### 3. Fixing Verified Bugs from the Recovered Codebase
* **Bluetooth Battery GUID Fix:** Use `{104EA319-6EE2-4701-BD47-8DDBF425BBE5}, 2` (`ContainerId` `{8c7ed206-3f8a-4827-b3ab-ae9e1faefc6c}, 2` deduplication, `DEVPKEY_Device_DeviceDesc` fallback, `1..=100` validation) instead of the broken `0x104E0919...` GUID in old `battery.rs`. Load `xinput1_4.dll` once (`OnceLock`) instead of leaking handles every 10 s.
* **Event-Driven SMTC & Core Audio:** Replace 500 ms `.join()` polling with WinRT `CurrentSessionChanged` / `MediaPropertiesChanged` / `PlaybackInfoChanged` callbacks, `knownPlayers` session selection, `Try*Async() == false` -> `VK_MEDIA_*` fallback, WIC-downscaled (`<= 128x128`) LRU album art cache, `H:MM:SS` formatting, and `IAudioEndpointVolumeCallback` + `IMMNotificationClient` for default-device switches.
* **Observability:** Initialize rotating file logger (`%LOCALAPPDATA%\IslandDanik\logs\app.log`) + panic hook (`std::panic::set_hook`) and structured health checks from day one (zero `.unwrap()` on mutexes).

### 4. Cloud Build Infrastructure Audit (Oracle Cloud vs. GitHub Actions)
* **Oracle Cloud SSH Check (`81.208.166.33`):** Verified via SSH that the VM runs **Ubuntu 22.04 `aarch64` (2-core ARM64)** with **1.7 GiB free RAM** (0 swap), **7.3 GiB free disk**, and only `docker` + `git` installed (no Rust/Windows SDK). Cross-compiling Windows MSVC/Direct2D crates there risks OOM/disk exhaustion, and a Linux ARM VM cannot execute or visually verify Windows 11 DWM/SMTC/tray GUIs.
* **Clean Cloud Solution:** Use **GitHub Actions (`windows-latest` runner)** for clean, zero-install cloud MSVC `.exe` builds (MIT public repos run free, native `link.exe` + Windows SDK preinstalled), keeping the user's Windows SSD free of 5+ GB VS Build Tools while still testing the resulting `<= 10 MB` `.exe` directly on Windows 11. (Local `cargo check` / fast incremental builds can also run locally using existing Rust + `rust-lld`, or inside GitHub Actions on push.)

---

## Goals vs. Non-Goals

### In-Scope Goals — v1.0 Core (Current Release Target)
* **Pure Rust Native UI & Shell:** Win32 + Direct2D + DirectWrite + DirectComposition (`<= 10 MB` `.exe`, `<= 10 MB` RAM target, `< 0.5%` idle CPU, `0%` game FPS drop).
* **Recovered Design Lock Assets:** 16 recovered SF Hierarchical SVGs compiled to Direct2D vector paths, `#000000` squircle shell with `0.5px` top highlight, spring physics (`cubic-bezier(0.22, 1.14, 0.36, 1)`), bundled `Inter` subset (OFL) via `IDWriteFontCollectionLoader` (or local `SF Pro` priority) with `tabular-nums`.
* **Core States & Controls:** `Idle` (minimal clock/dot), `Compact` (mini cover + title + ring + 4-bar waveform), `Split` (dual activity), `Expanded` (`408px` card); hover-dwell (~120 ms) or click expand, click-outside/button collapse, explicit hide (`Ctrl+Alt+H` / button / tray), fullscreen auto-hide (`SW_HIDE`), multi-monitor DPI-aware placement, HKCU Run autostart (no UAC).
* **v1.0 Core Modules:**
  1. **Now Playing + Volume:** WinRT SMTC events + WIC cover cache + Core Audio `IAudioEndpointVolume` slider & mouse-wheel control.
  2. **Devices:** SetupAPI Bluetooth battery rings (fixed GUID + `ContainerId` dedup) + XInput Xbox controllers.
  3. **Timer / Focus:** Live countdown in Compact/Split pill + Island quiet mode (non-destructive; no unsafe Registry DND corruption).
  4. **File Shelf (lightweight):** Native `IDropTarget` inbound file tray + `DoDragDrop` / click-to-open/copy.

### Deferred to v1.1 (Post-v1.0 Verification)
* **Area Screenshot:** Native Win32/Direct2D borderless capture window (`DXGI Desktop Duplication` + `BitBlt` mixed-DPI fallback + WIC PNG).
* **Clipboard History:** `WM_CLIPBOARDUPDATE` ring buffer filtering `ExcludeClipboardContentFromMonitorProcessing` / `CanIncludeInClipboardHistory`.
* **Notes & Reminders:** Click-to-focus text field with automatic previous-`HWND` focus restoration.
* **Day Summary:** `SetWinEventHook(WINEVENT_OUTOFCONTEXT)` + `GetLastInputInfo` AFK cutoff + `winsqlite3.dll` daily rollups.
* **Telegram/Discord Live Notifications:** Hardened `winsqlite3.dll` read-only `-wal` watcher (SQL `WHERE` allowlist) or optional signed MSIX Sparse Package for `UserNotificationListener`.

### Out-of-Scope Non-Goals
* Electron, Chromium, WebView2 runtime, or `powershell.exe` child scripts.
* Weather, LORE lyrics scraping, RTSS FPS/GPU overlay, Pro licensing/paywall.
* Installing Visual Studio Build Tools on user's Windows PC or using the 1.7 GB-free ARM64 Oracle Cloud VM for Windows builds.

---

## Alternatives Weighed

| Area | Option Considered | Status | Technical Reason |
| :--- | :--- | :--- | :--- |
| **UI Stack** | Optimized Tauri v2 + WebView2 | **Rejected (user pivot)** | Even stripped to ~6–8 MB `.exe`, WebView2 occupies ~45–80 MB RAM across Chromium processes, exceeding the `<= 10 MB` RAM goal. |
| **UI Stack** | Pure Rust Win32 + Direct2D + DirectWrite + DirectComposition | **Selected** | Uses Windows 11's resident GPU compositor for ~2–5 MB `.exe`, `<= 10 MB` RAM, tight `SetWindowRgn` hit-testing, and exact vector rendering of the 16 recovered SVGs. |
| **Release Scope** | All 9 features in v1.0 | **Rejected (user confirmed v1.0 first)** | Shipping Media, Volume, Devices, Timer/Focus, and File Shelf in v1.0 eliminates 60–70% of initial Win32/privacy surface area and prevents scope stall. |
| **Cloud Build** | Oracle Cloud SSH (`81.208.166.33`) | **Rejected after inspection** | ARM64 Ubuntu with only 1.7 GB free RAM / 7.3 GB free disk and no Rust/WinSDK; cannot run or visually test Windows 11 overlays. |
| **Cloud Build** | GitHub Actions (`windows-latest`) | **Selected** | Free native x64 Windows MSVC runner builds clean single-`.exe` releases in the cloud with zero SSD bloat on user's PC. |

---

## Key Decisions & Staging for Next Steps

* **Author:** `dancho133`
* **Recovered Assets Location:** [design-reference/](file:///c:/Users/Администратор/Desktop/islanddanik/design-reference/ios-dynamic-island-svg-kit.html) (16 `.svg` files in `svg/`, `sf-icons.tsx`, `ios-dynamic-island-svg-kit.html`, `MISSION.md`, `WATCHDOG.md`, `OLD_SPEC.md`, `OLD_ARCHITECTURE_FINDINGS.md`).
* **Local Cleanup Pending User Final Ok:** `C:\ProgramData\island-target` (`2,387.66 MB`), `C:\Users\Администратор\AppData\Local\com.dynamicisland.win` (`154.29 MB`), and Recycle Bin `$RSY5SE8` (`618.54 MB`) occupy **3.16 GB on SSD** (0 MB RAM) and can now be purged cleanly without losing any SVGs or docs.
* **Next Gate:** Confirm alignment on this Pure Rust v1.0 `concepts_brief.md` (and optional cleanup execution), then proceed to `/egm-draft` (formal architectural specification) and `/executing-plans`.
