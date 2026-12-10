# Light Island v2.4.0 — Microsoft Store & Organic Growth Launch Kit

## 1. Microsoft Store Submission Checklist (Partner Center — `$19` One-Time Fee)

1. Register an **Individual developer account** at [partner.microsoft.com](https://partner.microsoft.com/) (one-time fee, approx. `$19 USD`).
2. Under **Apps and games -> New product -> MSIX or PWA app**, reserve the name **Light Island**.
3. Copy your assigned **Package Identity Name** (`Identity.Name`) and **Publisher** (`CN=...` GUID) from **Product Management -> Product Identity**.
4. Rebuild the Store package with your Partner Center identity:
   ```powershell
   .\scripts\build_msix.ps1 -ExePath target\release\LightIsland.exe -OutMsix target\LightIsland-Store.msix -Version "2.4.0.0" -Publisher "CN=YOUR-GUID-FROM-PARTNER-CENTER"
   ```
   *(Or replace `Name`/`Publisher` in `packaging/msix/AppxManifest.xml` for CI tags).*
5. Upload `LightIsland-Store.msix` into your Store submission:
   - **Privacy Policy URL:** `https://light-island-win.vercel.app/privacy`
   - **`runFullTrust` Restricted Capability Declaration:**
     > *Light Island renders a top-edge global overlay window (`UpdateLayeredWindow` with `WS_EX_NOACTIVATE`), reads local active media sessions via Windows SMTC, enumerates local Bluetooth LE battery state, captures user-requested desktop screenshots (`Ctrl+Alt+X`), and integrates Windows `StartupTask` (`LightIslandStartup`) for optional launch at sign-in.*
   - **Age Rating:** IARC 3+ (Utility, zero UGC/ads/telemetry).
   - **Screenshots (`1366×768`+):** Attach crisp desktop captures of `Track ↔ Clock`, `Two-Row Player`, `Spotify Cover View`, `File Shelf`, and `3D Snowfall`.

---

## 2. Authentic Developer & Windows Community Launches (Zero Fake Stars)

> **Why organic wins:** Developers inspect commit history, binary size, and live RAM. A 7-second real desktop transformation + transparent benchmarks converts real daily users into authentic stars, Scoop/WinGet installs, and Awesome-Rust/Windows listings.

### A. Short Vertical Reel / TikTok / YouTube Shorts (`7 seconds`, `9:16`)
Inspired by what performs on `r/Windows11` & Reels (`Stock Windows 11 -> Dynamic Island`):
- **0.0–1.5s:** Empty top bar of Stock Windows 11 desktop + hook caption: *"Stock Windows 11 top bar vs 2 MB Pure Rust"*
- **1.5–3.2s:** Light Island appears (`21:28` -> smooth Track ↔ Clock morph with `"Только сегодня"` / `"Midnight City"`, live white wireless earbuds ring `60%`, 3D top-rim snowfall).
- **3.2–5.0s:** Cursor clicks cover thumbnail -> smooth expansion into **232×232 Spotify Cover Showcase** + drag `VolumeBar` slider + drop screenshot onto `File Shelf` (`just now`).
- **5.0–7.0s:** Overlay badge: `Free · MIT · ~2.1 MB exe · < 10 MB RAM · scoop install light-island`. Pin link to GitHub / Vercel website in comments!

### B. `r/Windows11` Post Draft
**Title:** *I built a ~2 MB Dynamic Island for Windows 11 in pure Rust (< 10 MB RAM, open source MIT, no Electron)*  
**Body:**  
Most desktop notch/island overlays wrap Electron or WebView2 and idle at 150–300 MB RAM. I wrote **Light Island** directly in Rust using `tiny-skia`, `DirectWrite`, and `UpdateLayeredWindow(ULW_ALPHA)` so it stays under 10 MB RAM and paces cleanly at 144/240/360 Hz:
- **Track ↔ Clock compatibility:** Smoothly alternates song title (`7.5s`) and minimal clock (`2.5s`) without shifting under your cursor.
- **Balanced Player + Spotify Artwork Zoom:** Click the cover art for a full 232×232 view, scrub timeline, toggle WASAPI 6-band EQ, or open per-app Audio Mixer.
- **Visual 2×2 File Shelf:** `Ctrl+Alt+X` region screenshot or drop files with relative timestamps (`just now`, `2m ago`), full preview, and drag-out into Telegram/browsers.
- **Verified Wireless Devices:** Queries real Bluetooth connection state (`fConnected`) + PKEY battery timestamps so offline paired gear doesn't clutter your tray.
- **Bilingual EN / RU UI**, zero telemetry, zero background updater.

Try live demo without installing: `https://light-island-win.vercel.app`  
Repo & binary (`v2.4.0`): `https://github.com/dancho133/islanddanik`  
Install via Scoop: `scoop bucket add light-island https://github.com/dancho133/islanddanik; scoop install light-island`

### C. `r/rust` / `Show HN` Post Draft
**Title:** *Show HN: Light Island – A 2 MB Pure Rust Dynamic Island overlay for Windows 11 using UpdateLayeredWindow + tiny-skia*  
**Technical highlights to open discussion:**
- Why we ditched `ID3D11Device` (mapping GPU UMDs added ~38 MB private working set) for direct CPU-to-DIB `tiny-skia` + `UpdateLayeredWindowIndirect` partial dirty rects (< 3 ms per frame at 144 Hz, `< 10 MB` warm RSS).
- QPC `CreateWaitableTimerExW` (`HIGH_RESOLUTION`) non-starving frame scheduler + critically damped springs for cross-DPI monitor continuity.
- Safe Win32 pattern: `RefCell` around `GWLP_USERDATA` dropped before modal loops (`TrackPopupMenuEx`, `DoDragDrop`), MTA thread isolation for WinRT SMTC/`StartupTask` vs STA shell drag-drop, and `GetCurrentPackageFullName` dual-path packaging (MSIX Store + standalone portable/Scoop/WinGet).

### D. Habr / DTF (RU) Post Outline
- Заголовок: *Как я написал Dynamic Island для Windows 11 на чистом Rust размером ~2 МБ и < 10 МБ RAM (вместо 200 МБ Electron)*
- Сравнение с `NotchPixel` ($9.99) и WebView2-оверлеями, разбор графического пайплайна (`tiny-skia` + DirectWrite + `UpdateLayeredWindow`), честный Bluetooth (`DEVPKEY_Device_IsConnected`), и ссылки на GitHub + интерактивный симулятор на сайте.
