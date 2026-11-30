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

## 2026-11-30 -- Disable expanded tab hit-regions until the expand morph settles (treating mid-morph pills as HitTarget::PillBody), clear hover_since_ms on WM_LBUTTONDOWN, and snap dragged pills by outer bounds + cursor proximity (snap_dock_from_drag).
- Expected: Hover-dwell auto-expand (140 ms) and snap_dock_from_center would let TopCenter pill drags grab PillBody and snap cleanly to Bottom/Left/Right.
- Actual: Drags arriving ~150 ms after cursor entry hit Expanded mid-spring (geom_x sliding 190->24 DIP), sweeping Tab(Focus)/Tab(Shelf) hit-boxes directly under the centered cursor (258.4 DIP) and blocking drag initiation; additionally wide Compact/Expanded cards clamped at monitor edges missed narrow center-only edge snap thresholds.
- Why: Computing hit-regions relative to an animating rect slides header buttons across a stationary cursor, and screen-clamped wide cards keep their geometric center farther from edges than Idle width.
- tags: ui,win32,drag,ux

## 2026-11-30 -- Gate WASAPI Loopback capture behind visibility/playback state (Condvar park + IAudioClient Stop/Reset when hidden/paused) and drive live WinSta0\Default SMTC+audio E2E tests via agent-desktop launch msedge.exe with --autoplay-policy=no-user-gesture-required.
- Expected: Background PowerShell WinRT MediaPlayer scripts would drive Windows SMTC and WASAPI loopback audio for automated screenshot verification.
- Actual: Shell Start-Job commands ran inside isolated exebox-* desktops invisible to WinSta0\Default SMTC, and console powershell.exe -WindowStyle Hidden did not supersede paused Brave SMTC; launching msedge.exe --app via agent-desktop published live SMTC + PCM audio at ~6.4 MB RAM while idle loopback consumed ~0s CPU.
- Why: Windows isolates SMTC discovery to the interactive session desktop, and gating WASAPI loopback avoids continuous audio-buffer polling when the equalizer is not shown.
- tags: audio,wasapi,smtc,testing

## 2026-11-30 -- When linking x86_64-pc-windows-gnu with LLVM-MinGW clang under WinLibs, pass --sysroot=<MSVCRT mingw64 short path> (BrechtSanders.WinLibs.POSIX.MSVCRT) alongside its 8.3 libgcc/mingw lib paths instead of mixing UCRT crt2.o.
- Expected: Passing any WinLibs gcc lib dir in RUSTFLAGS would link x86_64-w64-mingw32-clang cleanly.
- Actual: Picking LLVM-MinGW UCRT sysroot or WinLibs.POSIX.UCRT produced _XcptFilter and -lgcc_eh linker errors under Rust gnu target's -lmsvcrt.
- Why: LLVM-MinGW's UCRT crt2.o mismatches Rust gnu target's MSVCRT runtime libs, whereas --sysroot pointing to WinLibs POSIX MSVCRT supplies matching MSVCRT CRT + libgcc.
- tags: rust,windows,linker,mingw

## 2026-11-30 -- Forward DirectWrite IDWriteTextRenderer::DrawInlineObject to inlineobject.Draw(...) with an unaliased renderer pointer, and resolve 'Segoe UI Variable' via IDWriteFactory6 typographic collection vs 'Segoe UI Variable Display' in legacy GDI collections.
- Expected: SetTrimming with CreateEllipsisTrimmingSign and querying 'Segoe UI Variable' would automatically render '...' and resolve fonts across all DirectWrite paths.
- Actual: A no-op DrawInlineObject silently omitted trimming ellipses, and non-Factory6 collections only expose 'Segoe UI Variable Display' while Preset selection prioritized an unintended family.
- Why: DirectWrite draws trimming signs as inline objects via DrawInlineObject, and Windows groups Segoe UI Variable subfamilies differently under GDI vs Typographic models.
- tags: directwrite,typography,windows,ui

## 2026-11-30 -- Sample post-render QPC (app.clock.now_qpc()) after on_frame_tick_at when computing high-res waitable timer delays, clip full pixmap rows in apply_pill_sdf_clip, sync outside-click hook bounds after render/position commit, and assert >= 4.5:1 WCAG AA contrast in offscreen render tests.
- Expected: Subtracting pre-frame now_qpc, skipping rows outside pill y0..y1, and picking low-alpha gray text visually would suffice.
- Actual: Pre-frame QPC subtracted render time twice lowering 240Hz throughput, skipped rows risked mid-morph bleed, and low-alpha gray dates fell to 4.31:1 contrast before offscreen pixel luminance assertions caught it.
- Why: True high-Hz pacing requires subtracting post-frame QPC from the next deadline, and premultiplied alpha text over #17191E requires measuring real blended RGB against 4.5:1 WCAG luminance.
- tags: timing,240hz,rendering,wcag,ui

## 2026-11-30 -- Clamp fill_rr_bordered_fast, draw_text_tracked, draw_arc_ring, and draw_rounded_pixmap inside active_clip_px, erase outside-pill pixels cleanly via exact sd_sh shadow alpha (never A=88 over RGB>0), apply sh_cov only to (1 - body_cov) in draw_squircle_shell, and test collapse sequences + all corners over pure white #FFFFFF.
- Expected: Post-render apply_pill_sdf_clip and zero_dib_rect(prev_dirty_px) alone would keep collapsed layered windows transparent on light desktops.
- Actual: Shrinking pills pushed fixed-offset Quick Launch cards outside curr_dirty where apply_pill_sdf_clip stamped A=88 black ghost rectangles over white pages, while sh_cov*(1-body_a) caused visible alpha 246 vs 241 corner/center seams on white backgrounds.
- Why: UpdateLayeredWindowIndirect only clears inside prev_dirty_px and premultiplied corner alphas (246 vs 241) become starkly visible against #FFFFFF browser backgrounds.
- tags: rendering,alpha,white-bg,layered-window,clipping
