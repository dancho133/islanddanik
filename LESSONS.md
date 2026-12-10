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

## 2026-12-04 -- Keep RefCell<CaptureState> across screenshot WndProc (dropping borrows before DestroyWindow and clipboard calls), clear GWLP_USERDATA in WM_NCDESTROY, and wrap GDI buffers in RAII guards.
- Expected: Using raw &mut CaptureState in screenshot WndProc or keeping RefCell borrows across Win32 calls would remain safe during normal region drags.
- Actual: Code review audit caught that a raw mutable pointer across Win32 calls re-introduced the exact WndProc aliasing UB pattern, and leaked/unvalidated GDI buffers or non-zeroed GWLP_USERDATA risked dangling state on early failures or post-destroy messages.
- Why: Win32 message pumps dispatch synchronous messages inside DestroyWindow and clipboard calls; scoping RefCell borrows before Win32 calls, clearing GWLP_USERDATA before Box::from_raw / in WM_NCDESTROY, and adding SetCapture + temporary VK_ESCAPE RegisterHotKey prevent re-entrant UB and escape-key drops.
- tags: win32,safety,ub,screenshot,gdi

## 2026-12-04 -- Reset armed_qpc = None when an auto-reset high-res WaitableTimer signals WAIT_OBJECT_0, and keep a finite 4 ms timeout fallback when CreateWaitableTimerExW is unavailable.
- Expected: Leaving armed_qpc set or sleeping INFINITE without a timer handle would work identically across 240Hz ticks.
- Actual: An auto-reset timer clears its signaled state on wait wake; retaining stale armed_qpc prevented re-arming with the next deadline until external input, and INFINITE fallback risked indefinite waits when no timer existed.
- Why: Auto-reset synchronization timers disarm automatically upon WAIT_OBJECT_0 wakeup and must re-arm explicitly with the next computed 100ns QPC deadline.
- tags: timing,240hz,waitable-timer,win32

## 2026-12-04 -- Avoid deadlocks and UI freezes by setting shutdown flags under Condvar mutexes, driving ReadDirectoryChangesW over OVERLAPPED + stop_event, and cancelling WinRT async ops at 1500 ms.
- Expected: Signaling shutdown atomics outside Mutex/Condvar locks, using CancelIoEx on a synchronous directory handle, and blocking .join() on WinRT IAsyncOperation calls would tear down cleanly.
- Actual: Unsynchronized Condvar shutdown risked lost-wakeup deadlocks on AudioMonitor::drop (and holding mutex across client.Stop()/Reset() stalled UI messages), synchronous CancelIoEx raced CloseHandle, and unbounded WinRT .join() / 7.5s startup sleeps hung worker shutdown.
- Why: Setting the shutdown AtomicBool with Release under the Condvar mutex prevents lost wakeups, OVERLAPPED WaitForMultipleObjects with a manual-reset stop_event wakes immediately without handle races, and polling WinRT status with Cancel() caps COM teardown under --locked without adding windows-future.
- tags: concurrency,audio,notifications,media,win32

## 2026-12-04 -- Track SQLite WAL salt1/salt2 (bytes 16..24) alongside active-frame binary search, use std::ptr::without_provenance(1) for MAKEINTRESOURCEW(1), and check Clippy rules proactively.
- Expected: Tracking file length alone for wpndatabase.db-wal and using 1 as *const u16 (or ptr::dangling()) for icon resource ID 1 would suffice.
- Actual: SQLite WAL checkpoints rewrite salt1/salt2 while keeping the preallocated file size unchanged (dropping post-checkpoint toasts without salt reset), while ptr::dangling::<u16>() returns address 2 (align_of::<u16>()) instead of resource ID 1.
- Why: Checkpoint salt rotation restarts WAL frame validity from offset 0 without shrinking file metadata, and MAKEINTRESOURCEW(1) requires integer provenance 1 (without_provenance::<u16>(1)) rather than type-aligned dangling pointers.
- tags: sqlite,wal,win32,clippy,safety

## 2026-12-05 -- Never assume danikuse pc launch leaves a GUI running after run_command exits; Windows Job Object kills shell descendants on command end, so report launch scope accurately and check outside-shell state.
- Expected: Launching LightIsland.exe via danikuse pc launch at the end of a turn would keep it running on WinSta0\Default for Ctrl+Alt+H.
- Actual: Windows terminated the child PID as soon as run_command exited, so pressing Ctrl+Alt+H found no running overlay.
- Why: danikuse CLI runs inside the agent shell Job Object (JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE); processes launched there die when the command returns.
- tags: windows,danikuse,job-object,testing

## 2026-12-05 -- Confirm visual theme, font list visibility, snow style, and icon/button aesthetic with the user before changing defaults to chromatic RGB borders or 1px flat snow dots.
- Expected: Defaulting to Prism RGB border, single-button font cycle, outline earbuds, and sparse 1px interior snow dots would match what the user asked for.
- Actual: User wanted deep pure black (no RGB border), an explicit font list to pick from, 3D top-surface snow over Dynamic Island, and richer Apple-grade AirPods/button geometry.
- Why: Ambiguous aesthetic terms ('переливалось', 'список шрифтов', 'снег на Dynamic Island') were resolved by guessing defaults instead of running /grill-me Q&A first.
- tags: ui,theme,fonts,snow,ux

## 2026-12-10 -- Run git fetch origin and compare HEAD..origin/main before starting work or assuming local branch matches GitHub remote.
- Expected: Local main branch would reflect the latest commits and SVG assets pushed to GitHub.
- Actual: Local main at ff7c786 was 4 commits behind origin/main (814b348) after cloud commits landed directly on GitHub.
- Why: Remote/cloud commits do not update local refs without fetch; fix applied to AGENTS.md.
- tags: git,github,workflow,sync,fix-applied

## 2026-12-10 -- Verify Bluetooth live connection (BluetoothFindFirstDevice fConnected / DEVPKEY_Device_IsConnected) and PKEY_BT_BATTERY PID 7 FILETIME instead of assuming DIGCF_PRESENT means connected.
- Expected: SetupDiGetClassDevsW(DIGCF_PRESENT) would return only active Bluetooth devices with live battery percentages.
- Actual: Windows kept offline paired devices (CHARGE MINI from 2026-08-19, NEO MusicLamp from 2026-12-09) present with frozen cached battery percentages while BatteryMonitor lacked periodic polling.
- Why: DIGCF_PRESENT enumerates cached PnP devnodes for remembered BT devices; fix applied to AGENTS.md.
- tags: bluetooth,win32,setupapi,battery,fix-applied
