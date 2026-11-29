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
