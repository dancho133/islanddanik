# 02 — SPEC.md (Архитектура, IPC, метрики SLO и риски)

Dynamic Island for Windows 11 — Technical Specification (SPEC.md)Dynamic Island for Windows 11 — Technical Specification (SPEC.md)Целевые метрики (SLO)Целевые метрики (SLO)

- CPU в покое: < 0.5%

- RAM (с WebView2): < 80 МБ

- Задержка анимаций: < 8 мс (60–120 FPS)

- Влияние на игры (DirectX / Vulkan): 0% падения FPS

СтекСтек

- Backend: Tauri v2 + Rust (windowscrate v0.58+):MediaEngine: WinRT GlobalSystemMediaTransportControlsSessionManager(событийная модель без поллинга, обложки через LRU-кэш, fallback на VK_MEDIA_*).AudioEngine: Core Audio IAudioEndpointVolume+ реактивный IAudioEndpointVolumeCallback.BatteryEngine: SetupAPI DEVPKEY_Device_BatteryPercentage+ WM_DEVICECHANGE + XInput (xinput1_4.dll) для Xbox-геймпада.WindowManager: WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, прозрачный оверлей, WM_NCHITTEST (HTTRANSPARENT вне острова, HTCLIENTвнутри), мультимониторность (EnumDisplayMonitors, PerMonitorV2 DPI, определение основного монитора по (0, 0)).GameModeDetector: SHQueryUserNotificationState(QUNS_RUNNING_D3D_FULL_SCREEN).Системный трей + автозагрузка через HKCU\Software\Microsoft\Windows\CurrentVersion\Runбез UAC.

- Frontend: React 19 + TypeScript + Tailwind CSS + пружинная физика (cubic-bezier(0.22, 1.14, 0.36, 1)). Без Lucide/Heroicons/Material.

IPC-контрактIPC-контракт

- Commands: media_play_pause, media_next, media_prev, media_seek, get_volume, set_volume, toggle_mute, get_batteries, get_monitors, set_monitor, set_island_geometry, set_pinned, shelf_drop_files, shelf_open_file, shelf_clear.

- Events: media_state_changed, media_track_changed, media_timeline_changed, volume_changed, batteries_changed, fullscreen_state_changed.
