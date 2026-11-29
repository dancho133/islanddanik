# Lessons

Written by /aar-loop after each session's After Action Review. Read this file before starting a new task in this project. Every entry should be concrete and checkable, never vague.

## 2026-11-29 -- When linking x86_64-pc-windows-gnu Rust binaries under a non-ASCII Windows user directory (e.g. Администратор), set CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-clang and pass the 8.3 short path for gcc lib dir in RUSTFLAGS (-L native=<short>).
- Expected: Standard cargo test and cargo build --release would link cleanly with default GNU linker.
- Actual: WinLibs ld.exe choked on UTF-8 profile paths and failed linking until clang + 8.3 short paths were passed.
- Why: GNU ld.exe on Windows does not handle UTF-8 response/library paths under Cyrillic user profiles.
- tags: rust,windows,mingw,build

## 2026-11-29 -- For sub-10MB Windows overlay apps, prefer ID2D1DCRenderTarget + CreateDIBSection + UpdateLayeredWindow(ULW_ALPHA) with WS_EX_LAYERED (never combining SetWindowRgn with UpdateLayeredWindow) instead of ID3D11Device + DirectComposition.
- Expected: D3D11 + DirectComposition would stay under 10 MB RAM like a minimal Direct2D overlay.
- Actual: D3D11 pulled GPU vendor UMD DLLs (nvwgf2umx.dll / nvgpucomp64.dll) pushing Private Bytes far above budget; switching to CreateDCRenderTarget + UpdateLayeredWindow removed GPU vendor UMD DLLs and reduced footprint to ~10.1-10.3 MB Private Bytes and 0.71 MB exe.
- Why: Direct3D hardware device creation maps vendor UMD heaps and shader compilers into every overlay process; layered GDI/Direct2D avoids GPU UMD injection while preserving per-pixel alpha click-through.
- tags: win32,direct2d,memory,ui

## 2026-11-29 -- Treat only QUNS_RUNNING_D3D_FULL_SCREEN (never QUNS_BUSY) plus non-shell foreground rect >= rcMonitor as game-fullscreen in SHQueryUserNotificationState checks.
- Expected: SHQueryUserNotificationState returning non-ACCEPT_NOTIFICATIONS would indicate fullscreen games.
- Actual: Windows 11 routinely returns QUNS_BUSY (2) on the normal desktop, hiding the overlay permanently until filtered strictly to QUNS_RUNNING_D3D_FULL_SCREEN.
- Why: QUNS_BUSY reports general busy/presentation hints on Windows desktop rather than exclusive fullscreen rendering.
- tags: win32,gamemode,fullscreen

## 2026-11-29 -- Test interactive Windows GUIs launched on WinSta0\Default using agent-desktop launch <abs_exe> (with AGENT_DESKTOP_HOME pointed to a single-user ACL folder) and agent-desktop mouse-move/mouse-click --headed --xy X,Y rather than PowerShell Start-Process.
- Expected: Start-Process from shell commands would appear on the user's visible desktop for screenshot verification.
- Actual: Start-Process inside the sandboxed PowerShell shell created windows on hidden exebox-* desktops invisible to screen captures and tied to the task Job Object.
- Why: Antigravity command execution runs inside an isolated Win32 desktop/Job Object unless delegated to agent-desktop launch.
- tags: testing,windows,agent-desktop

## 2026-11-29 -- Wrap Win32 GWLP_USERDATA state in RefCell, drop mutable borrows before modal Win32 calls (TrackPopupMenuEx, DoDragDrop), and flush+drop File writers before fs::rename when rotating logs on Windows.
- Expected: Raw &mut AppController pointers in wnd_proc and std::fs::rename during live logging would work without UB or OS lock errors.
- Actual: Modal loops re-enter wnd_proc synchronously causing mutable aliasing UB, and Windows blocks renaming an open log handle with ERROR_SHARING_VIOLATION.
- Why: Win32 modal message loops dispatch re-entrant messages inside the same call stack, and Windows holds exclusive sharing locks on open std::fs::File handles.
- tags: rust,win32,safety,logging

## 2026-11-29 -- Prefer PrivateExtractIconsW / ExtractIconExW + lazy WICImagingFactory over eager IShellItemImageFactory and startup full-WAL scans to keep overlay private RAM under 7 MB.
- Expected: Extracting 8 Quick App icons via IShellItemImageFactory and reading wpndatabase.db-wal from offset 0 would add minimal overhead.
- Actual: IShellItemImageFactory mapped Shell COM/urlmon/iertutil/WindowsCodecs (+4,596 KB private bytes) and reading ~958 KB of WAL added +2,024 KB; switching to PrivateExtractIconsW -> ExtractIconExW (+112 KB), lazy WIC initialization (-1 MB), and seeding only the trailing 16 KB of WAL (+48 KB) cut live PrivateMemorySize64 from ~12.4 MB to ~5.8-6.7 MB idle.
- Why: Explorer's Shell item image factory drags heavy web/codec DLLs and thumbnail caches into the caller process, whereas user32/shell32 icon resource extraction stays minimal.
- tags: win32,memory,icons,notifications

## 2026-11-29 -- Render tiny-skia directly into GdiDibSurface via PixmapMut::from_bytes (swapping RGBA<->BGRA over dirty_rect) and never pre-scale PixmapPaint transforms when draw_pixmap already applies DPI scaling.
- Expected: Drawing via an intermediate tiny_skia::Pixmap and applying scale on both Pixmap::scale and PixmapPaint::from_scale would look sharp and allocate negligibly.
- Actual: Keeping a duplicate full-surface Pixmap wasted ~1 MB and an extra memcpy, while double-scaling transforms shrunk rounded album art/icons into tiny corner artifacts; rendering directly into the pre-zeroed DIB slice and mapping transform scales once against the logical rect eliminated the artifact and hit 1.94 ms warm / 2.25 ms transition frames (< 6.944 ms 144 Hz budget).
- Why: Skia/tiny-skia transforms compose cumulatively, and UpdateLayeredWindow DIBs can be mutated directly in place without intermediate heap framebuffers.
- tags: rendering,tiny-skia,performance,144hz

## 2026-11-29 -- Quote coordinate pairs in PowerShell CLI calls ("x,y"), trim UTF-8 BOMs (\u{FEFF}) in serde_json file loaders, and guard WM_MOUSEWHEEL + cross-dock bounds continuity.
- Expected: Passing unquoted 960,36 in PowerShell, editing settings.json with Set-Content -Encoding UTF8, wheeling over the pill, and double-clicking a Left-docked pill would behave seamlessly.
- Actual: PowerShell split unquoted 960,36 into two args, Windows PowerShell 5.1 wrote UTF-8 BOM breaking serde_json, WM_MOUSEWHEEL missed collapsed HitTarget::PillBody and got stolen by 140ms hover_dwell, and preserve_screen_continuity across disjoint Top/Left HWND rects left geom_x=-498 clipped off-host during reset.
- Why: Interactive desktop tests on WinSta0\Default expose PowerShell/Windows encoding quirks and real pointer/HWND timing interactions that headless unit tests miss.
- tags: powershell,testing,win32,ux

## 2026-11-29 -- Exercise Win32 BitBlt capture paths against offscreen CreateDIBSection DCs in unit tests and guard screen GetDC/BitBlt fallback against ERROR_INVALID_HANDLE (0x80070006) under isolated exebox-* desktops.
- Expected: capture_virtual_screen_bgra() would always succeed inside cargo test.
- Actual: Antigravity shell commands run inside a non-interactive exebox-* desktop where Windows blocks cross-desktop screen BitBlt with 0x80070006 (though real user WinSta0\Default captures work); adding SRCCOPY fallback on CAPTUREBLT failure plus unconditional offscreen DIB BitBlt -> crop -> PNG unit coverage preserves real test rigor without flaky desktop failures.
- Why: Isolated Windows stations deny access to WinSta0 display DCs by design, requiring offscreen DIB tests plus desktop-aware error handling.
- tags: testing,win32,screenshot,windows
