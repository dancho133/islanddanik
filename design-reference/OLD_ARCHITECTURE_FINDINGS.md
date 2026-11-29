# Windows Dynamic Island — Architecture & Reverse-Engineering Findings (Clean-Room)

> **Статус документа:** Завершено исследование (Clean-Room Reverse Engineering & Industry Benchmark).  
> **Лицензионная чистота:** Настоящий документ составлен исключительно на основе анализа общедоступной спецификации Windows API, WinRT API, Win32/COM и сравнительного анализа открытых проектов без копирования стороннего исходного кода.

---

## 1. Исполнительное резюме (Executive Summary)

В ходе Этапа 0 был проведен глубокий технический анализ:
1. **Windows-референса `Ronikkkk/dynamic-island-pc`** (архитектура Electron + фоновые PowerShell-процессы).
2. **macOS-аналогов Dynamic Island**:
   - `TheBoredTeam/boring.notch` (SwiftUI, MediaRemoteAdapter, NotchDrop Shelf integration);
   - `Ebullioscopic/Atoll` (SwiftUI, минималистичный режим, виджеты экрана блокировки, аппаратные метрики);
   - `Lakr233/NotchDrop` (интеграция шторки для drag-and-drop файлов).
3. **Реальных отзывов и жалоб пользователей (Reddit r/windowsapps, r/software, GitHub)**:
   - Основные боли: постоянная загрузка CPU (5–50% одного ядра) в простое, подёргивания мыши (input micro-stuttering) из-за глобальных хуков, кража фокуса и просадка FPS в играх, утечки памяти при смене обложек альбомов.

---

## 2. Разбор референса `Ronikkkk/dynamic-island-pc`: Критические дефекты

| Подсистема | Реализация в `dynamic-island-pc` | Выявленные проблемы | Наше Clean-Room решение на Rust (Tauri v2) |
|---|---|---|---|
| **Архитектура процесса** | Electron (Chromium + Node.js) + периодический spawn процессов `powershell.exe` | 150–400 МБ RAM, постоянный запуск дочерних CLI-процессов, огромный оверхед на парсинг JSON из stdout | Единый бинарный процесс Rust (~35–60 МБ RAM) с нативными вызовами Win32/COM/WinRT |
| **Медиа (SMTC)** | Запуск `media.ps1` с бесконечным циклом опроса (`Start-Sleep -Milliseconds 600`) | Polling-цикл 600 мс нагружает CPU; конвертация обложек в Base64 Data URL на лету засоряет GC | Подписка на нативные события WinRT `MediaPlaybackSession` и `CurrentSessionChanged` без поллинга. Потоковая отдача обложек через Tauri IPC/asset protocol |
| **Громкость** | Вызов `volume.ps1` через `execFile` при каждом движении ползунка | Задержка 80–200 мс на вызов процесса PowerShell; щелчки и рассинхрон при прокрутке колёсиком | Нативный COM-интерфейс `IAudioEndpointVolume` (in-process, 0.01 мс) + регистрация коллбэка `IAudioEndpointVolumeCallback` для двусторонней синхронизации |
| **Батареи Bluetooth / XInput** | Запуск `batt.ps1`, компилирующий C#-код через `Add-Type` внутри PowerShell, сканирование SetupAPI с интервалом | Блокировка потоков, высокий CPU-пик при компиляции и перечислении устройств | Нативный SetupAPI `SetupDiGetClassDevsW` + подписка на системные сообщения `WM_DEVICECHANGE`. Опрос XInput только при активных геймпадах с интервалом 5 с |
| **Click-Through и Hover** | `setInterval(..., 50)` в Node.js опрашивает координаты курсора через `screen.getCursorScreenPoint()` и вызывает `win.setIgnoreMouseEvents(!over)` | 20 таймеров в секунду, рассинхрон границ окна и HTML-элемента, дребезг курсора | Нативная обработка сообщения `WM_NCHITTEST`: окно возвращает `HTTRANSPARENT`, когда мышь вне пилюли острова, и `HTCLIENT`, когда внутри. 0% CPU, 0 мс задержки |
| **Игровой режим (Fullscreen)** | Поллинг `GetForegroundWindow()` и `GetWindowRect()` раз в секунду в PowerShell-скрипте | Не определяет часть DirectX/Vulkan игр в Borderless Fullscreen; крадёт фокус при всплытии | Системный Win32 API `SHQueryUserNotificationState` (`QUNS_RUNNING_D3D_FULL_SCREEN` / `QUNS_PRESENTATION_MODE`) + флаги окна `WS_EX_NOACTIVATE \| WS_EX_TOPMOST` |

---

## 3. Системные механики Windows: Clean-Room спецификация

### 3.1. WinRT SMTC (System Media Transport Controls)
* **Интерфейс:** `Windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager`.
* **Получение менеджера:** `GlobalSystemMediaTransportControlsSessionManager::RequestAsync()`.
* **Событийно-ориентированная модель (Zero Polling):**
  - Вместо цикла опроса регистрируются обработчики событий:
    - `CurrentSessionChanged` — смена активного источника медиа (Spotify, Yandex Music, Браузер, AIMP).
    - `MediaPropertiesChanged` — смена трека, артиста, альбома или обложки.
    - `PlaybackInfoChanged` — изменение статуса (Playing / Paused / Stopped / Record).
    - `TimelinePropertiesChanged` — обновление позиции воспроизведения и длительности.
* **Обложки альбомов:**
  - `session.TryGetMediaPropertiesAsync()` возвращает `Thumbnail: IRandomAccessStreamWithContentType`.
  - Поток читается напрямую в буфер в памяти Rust (`IRandomAccessStream::GetInputStreamAt`) и передаётся во фронтенд в бинарном виде или через локальный протокол без избыточного кодирования Base64 в цикле.
* **Управление и резервный механизм:**
  - Первичный канал: `session.TryPlayAsync()`, `session.TryPauseAsync()`, `session.TrySkipNextAsync()`, `session.TrySkipPreviousAsync()`, `session.TryChangePlaybackPositionAsync()`.
  - Запасной fallback (для плееров, игнорирующих команды SMTC): эмуляция клавиатурных медиаклавиш через `SendInput` с виртуальными кодами `VK_MEDIA_PLAY_PAUSE (0xB3)`, `VK_MEDIA_NEXT_TRACK (0xB0)`, `VK_MEDIA_PREV_TRACK (0xB1)`.

### 3.2. Core Audio (Громкость системы и динамический динамик)
* **COM-интерфейсы:**
  - `IMMDeviceEnumerator` (CLSID: `MMDeviceEnumerator`, IID: `A95664D2-9614-4F35-A746-DE8DB63617E6`).
  - `GetDefaultAudioEndpoint(eRender, eConsole, &endpoint)`.
  - `endpoint->Activate(__uuidof(IAudioEndpointVolume), CLSCTX_ALL, NULL, (void**)&volume)`.
* **Чтение и установка уровня:**
  - Чтение: `volume->GetMasterVolumeLevelScalar(&floatLevel)` (диапазон `0.0f .. 1.0f`).
  - Установка: `volume->SetMasterVolumeLevelScalar(newLevel, &eventContextGuid)`.
  - Mute: `volume->SetMute(BOOL, &eventContextGuid)` и `volume->GetMute(&isMuted)`.
* **Обратная связь (Reactive Event):**
  - Реализация интерфейса `IAudioEndpointVolumeCallback` и вызов `volume->RegisterControlChangeNotify(callback)`.
  - Любое изменение громкости аппаратно (колёсико на клавиатуре, системный микшер) мгновенно шлёт событие во фронтенд для перерисовки 3-полосной иконки динамика без единого таймера опроса.

### 3.3. Батареи беспроводных устройств (Bluetooth LE, SetupAPI PnP, XInput)
* **1. Устройства Bluetooth (наушники, мыши, клавиатуры):**
  - **SetupAPI PnP:**
    - Использование функции `SetupDiGetClassDevsW(NULL, NULL, NULL, DIGCF_ALLCLASSES | DIGCF_PRESENT)`.
    - Чтение свойства `DEVPKEY_Device_BatteryPercentage`:
      - GUID fmtid: `{104EA319-6EE2-4701-BD47-8DDBF425BBE5}`
      - PID: `2`
      - Тип данных: `DEVPROP_TYPE_BYTE` (значение 0..100).
    - Имя устройства: `DEVPKEY_NAME` (`{A45C254E-DF1C-4EFD-8020-67D146A850E0}, 14`) либо `DEVPKEY_Device_DeviceDesc` (`... , 2`).
    - Идентификатор контейнера `DEVPKEY_Device_ContainerId` (`{8C7ED206-3F8A-4827-B3AB-AE9E1FAEFCC}, 2`) для дедупликации составных устройств (например, правый + левый наушник).
  - **Обновление по событиям:**
    - Окно регистрируется на `RegisterDeviceNotificationW` для получения `WM_DEVICECHANGE`, обновляя список только при физическом подключении/отключении устройств.
* **2. Геймпады Xbox (XInput):**
  - Динамическая загрузка `xinput1_4.dll` (или fallback на `xinput9_1_0.dll`).
  - Функция `XInputGetBatteryInformation(dwUserIndex, BATTERY_DEVTYPE_GAMEPAD, &batteryInfo)`.
  - Маппинг уровней:
    - `BATTERY_LEVEL_EMPTY (0)` -> 5%
    - `BATTERY_LEVEL_LOW (1)` -> 35%
    - `BATTERY_LEVEL_MEDIUM (2)` -> 65%
    - `BATTERY_LEVEL_FULL (3)` -> 100%
  - Опрос: Только при наличии подключенных контроллеров с интервалом 5–10 секунд.

### 3.4. Окно острова: Zero-CPU Click-Through и No Focus Steal
* **Стили окна Win32:**
  - `WS_EX_TOPMOST` — окно всегда поверх обычных окон.
  - `WS_EX_NOACTIVATE` — окно не отнимает фокус ввода у активного приложения при клике.
  - `WS_EX_TOOLWINDOW` — окно не отображается на панели задач и в `Alt+Tab`.
  - `WS_EX_LAYERED` — аппаратная прозрачность без артефактов.
* **Интеллектуальный Hit-Testing (взамен таймеров):**
  - Подменяется оконная процедура (Window Subclassing / `SetWindowLongPtrW`).
  - При поступлении сообщения `WM_NCHITTEST`:
    - Координаты курсора `(GET_X_LPARAM(lParam), GET_Y_LPARAM(lParam))` транслируются в клиентские координаты окна.
    - Rust-бэкенд знает актуальную форму острова (пилюля/карточка заданного размера и скругления).
    - Если курсор находится вне геометрии острова: возвращается `HTTRANSPARENT (-1)`. Windows моментально транслирует клики и наведение на окно под островом!
    - Если курсор над островом: возвращается `HTCLIENT (1)`. Клик перехватывается островом.
    - Результат: 0% CPU в простое, нет лагов при быстром движении мыши.

### 3.5. Мультимониторность и Per-Monitor V2 DPI
* **Win32 DPI Awareness:** `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`.
* **Перечисление мониторов:** `EnumDisplayMonitors`, получение геометрии через `GetMonitorInfoW`.
* **Перемещение острова:** Окно пересчитывает координаты центра верхней грани выбранного монитора с учётом масштабирования DPI (`GetDpiForMonitor` / `WM_DPICHANGED`), исключая размытие и скачки размера.

### 3.6. Fullscreen & Game Mode Detection
* **Системный API:** `SHQueryUserNotificationState(&state)`.
  - Значения:
    - `QUNS_RUNNING_D3D_FULL_SCREEN` — запущено полноэкранное 3D-приложение (DirectX/Vulkan).
    - `QUNS_PRESENTATION_MODE` — режим презентации.
* **Дополнительная проверка (Borderless Fullscreen):**
  - `GetForegroundWindow()` -> `GetWindowRect()` -> сравнение с `monitorInfo.rcMonitor`.
  - Если активное окно покрывает весь монитор и не принадлежит самому приложению: остров автоматически плавно скрывается (fade out / translate up), предотвращая падение FPS и перекрытие игрового HUD.

---

## 4. Бенчмарк UX-паттернов из macOS (Boring Notch, Atoll, NotchDrop)

1. **Мгновенный отклик при hover:**
   - Не делать задержки на открытие (0–80 мс максимум), но предусмотреть защиту от случайного задевания курсором (hit area скруглена точно по форме пилюли, а не прямоугольником окна).
2. **Apple Watch Battery Ring:**
   - Чёткое разделение: внутри кольца находится иконка типа устройства, а процент выносится под кольцо в `tabular-nums`. На маленьких экранах попытка поместить текст внутрь кольца делает его нечитаемым.
3. **File Shelf (NotchDrop паттерн):**
   - Drag-over зона активируется, когда пользователь тащит файл к верхней грани экрана. Остров плавно раскрывается в полку, позволяя бросить файл и сохранить его во временный буфер для последующего перетаскивания в другое окно.
4. **Визуализатор звука (Waveform):**
   - 6 полос эквалайзера с разной высотой и фазой анимации в развёрнутом виде и 4 полосы в свёрнутом виде. Плавная остановка при паузе (scaleY 0.24, opacity 0.45).

---

## 5. Вывод для архитектуры (`SPEC.md`)
1. Базовый стек **Tauri v2 + Rust + React/TypeScript** полностью покрывает все требования к производительности, обеспечивая доступ к сырым Win32/WinRT/COM API и минимальный footprint памяти (< 60-80 МБ RAM).
2. Архитектура должна быть полностью **событийной (Event-Driven)**: никаких `setInterval` на SMTC, Volume или Bluetooth.
3. Все 16 SVG-иконок и стилистика из `design-reference/ios-dynamic-island-svg-kit.html` принимаются как нерушимый визуальный стандарт.
