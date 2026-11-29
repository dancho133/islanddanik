# Dynamic Island for Windows 11 — Technical Specification (SPEC.md)

> **Статус документа:** Предложено на согласование (Шаг 1 Протокола MISSION.md).  
> **Лицензия:** MIT (Clean-Room реализация, отсутствие проприетарного стороннего кода).  
> **Единственный источник правды для UI/UX:** `design-reference/ios-dynamic-island-svg-kit.html`.

---

## 1. Цель проекта и глобальные требования

Создание высокопроизводительного, визуально безупречного десктопного приложения **Dynamic Island для Windows 11**, сочетающего системные возможности Windows (SMTC, Core Audio, Bluetooth LE / PnP, XInput, Fullscreen/Game mode) с премиальной физикой анимаций и строгим следованием Apple Human Interface Guidelines / SF Hierarchical Style.

### Ключевые метрики производительности (SLO):
- **CPU в состоянии покоя (idle):** `< 0.5%` (одно ядро).
- **Потребление оперативной памяти (RAM):** `< 80 МБ` (вместе с WebView2).
- **Задержка отклика анимаций (Input-to-render latency):** `< 8 мс` (60–120 FPS).
- **Влияние на игры (DirectX / Vulkan):** `0%` падения FPS (автоматический stealth-режим).

---

## 2. Design Lock (Жёсткий визуальный контракт)

Никакие отклонения от дизайн-эталона в `design-reference/ios-dynamic-island-svg-kit.html` не допускаются.

### 2.1. Иконографика (16 SF Hierarchical SVG)
Запрещено использовать стандартные wireframe-иконки (Lucide, Heroicons, Material). Используются исключительно 16 векторных глифов Apple SF Hierarchical с двухуровневой оптической плотностью (`fill-opacity` и `stroke-opacity`):
1. `play` (`play.fill`)
2. `pause` (`pause.fill`)
3. `prev` (`backward.fill`)
4. `next` (`forward.fill`)
5. `volume-3` (`speaker.wave.3.fill`) — 3-ступенчатый динамик с реактивной подсветкой волн
6. `volume-mute` (`speaker.slash.fill`) — перечёркнутый динамик
7. `airpods` (`airpodspro`) — силуэт наушников с двухуровневой плотностью
8. `headphones` (`headphones`) — полноразмерные наушники
9. `mouse` (`magicmouse.fill`) — оптическая мышь
10. `keyboard` (`keyboard.fill`) — клавиатура с островными клавишами
11. `gamepad` (`gamecontroller.fill`) — геймпад (D-Pad + кнопки)
12. `display` (`display`) — монитор Studio Display
13. `sliders` (`slider.horizontal.3`) — иконка параметров/кастомизации
14. `shelf` (`tray.and.arrow.down.fill`) — полка для перетаскивания файлов
15. `pin` (`pin.fill`) — закрепление острова
16. `waveform` (`waveform`) — 5-полосный статический индикатор волны

### 2.2. Корпус острова и физические материалы
- **Цвет основания:** Чистый чёрный `#000000` без оттенков серого или синего.
- **Бликовая верхняя грань:** `box-shadow: inset 0 0.5px 0 rgba(255, 255, 255, 0.16)`.
- **Контурная микрообводка:** `0 0 0 1px rgba(255, 255, 255, 0.075)`.
- **Глубокая многослойная тень:** `0 30px 70px -10px rgba(0, 0, 0, 0.85), 0 10px 24px -6px rgba(0, 0, 0, 0.65)`.
- **Скругление углов (Continuous Corner Radius):**
  - Compact / Idle: `9999px` (чистая пилюля).
  - Expanded: `40px` (мягкий Apple Squircle).
- **Переходы и пружины:** `cubic-bezier(0.22, 1.14, 0.36, 1)` (spring physics) исключительно через GPU-композитинг (`transform`, `opacity`, `clip-path`).

### 2.3. Четыре состояния острова
1. **Idle:** минималистичная чёрная пилюля у верхнего края экрана (или скрыта по настройке, если нет активностей).
2. **Compact:** ширина `max-w-[236px]`, высота `34px`, отступы `7px 14px`. Слева: микрообложка `22x22` (`rounded-[6px]`) + название трека `12.5px`. Справа: мини-кольцо батареи `20x20` + живой 4-полосный эквалайзер `14px`.
3. **Split:** двухкомпонентный режим при наличии двух независимых параллельных активностей (например, медиаплеер слева + таймер/заряд справа) с чёрным разделителем.
4. **Expanded:** ширина `max-w-[408px]`, скругление `40px`, отступы `20px 24px`.
   - **Вкладка Now Playing:**
     - Обложка `52x52` (`rounded-[14px]`).
     - Название трека (`15px font-semibold`) и артист (`13px text-white/50`).
     - Живой 6-полосный эквалайзер Apple с высотами 3..5px и индивидуальными фазовыми задержками (`animation-delay`).
     - Скраббер высотой `5px` со скруглённым ползунком и временем в `tabular-nums`.
     - Транспортный ряд: слева кнопка быстрого переключения на устройства с мини-кольцом заряда (`84%`), по центру кнопки `Prev` (36px), `Play/Pause` (44px, фон `rgba(255,255,255,0.11)`), `Next` (36px), справа — выезжающая капсула громкости.
     - **Капсула громкости:** при наведении или фокусе плавно выезжает ползунок (`width: 68px`), поддерживается прокрутка колёсиком мыши (шаг 4%), динамическая подсветка 3 волн в зависимости от уровня (0% = mute, >0% = 1 волна, >35% = 2 волны, >70% = 3 волны).
   - **Вкладка Devices:**
     - Заголовок с кнопками действий: Studio Display (выбор монитора), Pin (закрепление), Sliders (настройки).
     - Сетка из 4 колонок беспроводных устройств (наушники, мышь, клавиатура, геймпад).
     - Аутентичные кольца заряда Apple Watch (`r=18`, `stroke-width=3.4`) с **иконкой устройства строго внутри кольца**, процентом снизу крупным шрифтом в `tabular-nums` и подписью устройства. (Запрещено впихивать мелкие цифры внутрь тонкого кольца).
   - **Вкладка File Shelf:**
     - Зона перетаскивания файлов с иконкой `shelf` (44x44), поясняющим текстом и счётчиком файлов.

### 2.4. Типографика
- Семейство шрифтов: `-apple-system, BlinkMacSystemFont, "SF Pro Display", "SF Pro Text", "Inter", system-ui, sans-serif`.
- Свойства OpenType: `font-feature-settings: "cv02", "cv03", "cv04", "cv11"`.
- Числа и таймеры: строго `font-variant-numeric: tabular-nums` (исключает «дёргание» верстки при смене секунд и процентов).

---

## 3. Технологический стек и архитектура

### 3.1. Архитектурная схема

```
┌─────────────────────────────────────────────────────────────────┐
│                      WINDOWS 11 OS RUNTIME                      │
│                                                                 │
│  ┌──────────────┐ ┌──────────────┐ ┌──────────────┐ ┌────────┐  │
│  │  WinRT SMTC  │ │ Core Audio   │ │ SetupAPI PnP │ │ XInput │  │
│  │ (Media/Art)  │ │ (Endpoints)  │ │ & Bluetooth  │ │ (Xbox) │  │
│  └──────┬───────┘ └──────┬───────┘ └──────┬───────┘ └───┬────┘  │
│         │ Events         │ Callback       │ WM_DEVCHG   │ Poll  │
└─────────┼────────────────┼────────────────┼─────────────┼───────┘
          │                │                │             │
┌─────────▼────────────────▼────────────────▼─────────────▼───────┐
│                 TAURI V2 RUST BACKEND CORE                      │
│                                                                 │
│  ┌───────────────────────────────────────────────────────────┐  │
│  │ Windows Subsystem Native Modules (windows-rs):            │  │
│  │  - MediaEngine (SMTC Session Listener + Cover Art Cache)  │  │
│  │  - AudioEngine (IAudioEndpointVolume + Reactive Callback) │  │
│  │  - BatteryEngine (SetupAPI DEVPKEY_Battery + XInput DLL)  │  │
│  │  - MonitorEngine (EnumDisplayMonitors + PerMonitorV2 DPI) │  │
│  │  - GameModeDetector (SHQueryUserNotificationState)        │  │
│  └─────────────────────────────┬─────────────────────────────┘  │
│                                │                                │
│  ┌─────────────────────────────▼─────────────────────────────┐  │
│  │ Win32 Window Manager & Subclassing:                       │  │
│  │  - WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW    │  │
│  │  - WM_NCHITTEST -> HTTRANSPARENT / HTCLIENT               │  │
│  │  - Zero-CPU Click-Through (No global hooks / No polling)  │  │
│  └─────────────────────────────┬─────────────────────────────┘  │
│                                │ Typed IPC Events (serde-json)  │
└────────────────────────────────┼────────────────────────────────┘
                                 │
┌────────────────────────────────▼────────────────────────────────┐
│             WEBVIEW2 FRONTEND (REACT 19 + TYPESCRIPT)           │
│                                                                 │
│  ┌───────────────────────────────────────────────────────────┐  │
│  │ UI State Machine: idle | compact | split | expanded       │  │
│  │ 16 Apple SF Hierarchical SVG Icons (Solid Glyphs)         │  │
│  │ Spring Physics Motion Engine (islandcn / cubic-bezier)    │  │
│  │ Tabs: Now Playing | Wireless Devices | File Shelf         │  │
│  │ Dynamic Audio Reactive Waveform & Dynamic Volume Capsule  │  │
│  └───────────────────────────────────────────────────────────┘  │
└─────────────────────────────────────────────────────────────────┘
```

### 3.2. Компоненты стека
- **Ядро приложения:** Tauri v2 (`tauri` crate v2.x).
- **Системные привязки Windows:** `windows` crate (v0.58+) с включением фич:
  - `Win32_Foundation`, `Win32_UI_WindowsAndMessaging`, `Win32_UI_Shell`, `Win32_Graphics_Gdi`, `Win32_Media_Audio`, `Win32_Media_Audio_Endpoints`, `Win32_Devices_DeviceAndDriverInstallation`, `Win32_Devices_Properties`, `Media_Control`, `Storage_Streams`.
- **Сериализация:** `serde`, `serde_json`.
- **Фронтенд-фреймворк:** React 19 + TypeScript.
- **Стилизация:** Tailwind CSS + кастомный токен-набор Apple SF Design System.
- **Компоненты и анимации:** `islandcn` паттерны пружин (Framer Motion или нативный Web Animations API / CSS cubic-bezier).

---

## 4. Системные модули (Rust Backend)

### 4.1. Модуль `MediaEngine` (SMTC)
- **Инициализация:** `GlobalSystemMediaTransportControlsSessionManager::RequestAsync()`.
- **Подписка на события:**
  - `CurrentSessionChanged`: определение нового активного плеера.
  - `MediaPropertiesChanged`: получение обновлённых `Title`, `Artist`, `AlbumTitle`, `Thumbnail`.
  - `PlaybackInfoChanged`: обновление `PlaybackStatus` (Playing, Paused, Stopped).
  - `TimelinePropertiesChanged`: обновление `Position`, `EndTime`, `StartTime`.
- **Обработка обложек:**
  - Чтение `Thumbnail` через `IRandomAccessStreamWithContentType`.
  - Потоковая передача в локальный кэш памяти (LRU на 5 последних треков).
  - Отдача во фронтенд через Tauri Asset Protocol (`asset://` или бинарный IPC payload), полностью исключая утечки памяти и Base64-накладные расходы.
- **Команды управления:**
  - `TryPlayAsync()`, `TryPauseAsync()`, `TrySkipNextAsync()`, `TrySkipPreviousAsync()`, `TryChangePlaybackPositionAsync()`.
  - Fallback: при отказе плеера — эмуляция виртуальных клавиш `VK_MEDIA_NEXT_TRACK`, `VK_MEDIA_PREV_TRACK`, `VK_MEDIA_PLAY_PAUSE`.

### 4.2. Модуль `AudioEngine` (Core Audio)
- **Инициализация:** `CoCreateInstance` для `MMDeviceEnumerator` -> `GetDefaultAudioEndpoint(eRender, eConsole)`.
- **Активация интерфейса:** `endpoint.Activate(IAudioEndpointVolume)`.
- **Реактивный коллбэк:** регистрация реализации `IAudioEndpointVolumeCallback` через `RegisterControlChangeNotify`.
- **Команды из UI:**
  - `set_volume(level: f32)`: вызов `SetMasterVolumeLevelScalar(level, &GUID_NULL)`.
  - `toggle_mute()`: вызов `SetMute(!current, &GUID_NULL)`.
- **События в UI:**
  - `volume_changed { level: f32, is_muted: bool }` шлётся в UI при любых изменениях (в том числе при аппаратном изменении с клавиатуры или регулятора наушников).

### 4.3. Модуль `BatteryEngine` (Bluetooth LE & XInput)
- **Bluetooth LE и устройства с драйвером батареи:**
  - Вызов `SetupDiGetClassDevsW` с флагами `DIGCF_ALLCLASSES | DIGCF_PRESENT`.
  - Запрос свойства `DEVPKEY_Device_BatteryPercentage` (`{104EA319-6EE2-4701-BD47-8DDBF425BBE5}, 2`).
  - Получение имени через `DEVPKEY_NAME` / `DEVPKEY_Device_DeviceDesc`.
  - Идентификация категории (`airpods`, `headphones`, `mouse`, `keyboard`, `gamepad`) по имени и классу устройства.
  - Подписка на системные сообщения `WM_DEVICECHANGE` для обновления списка без агрессивных интервалов.
- **Контроллеры Xbox (XInput):**
  - Подключение к `xinput1_4.dll`.
  - Вызов `XInputGetBatteryInformation(user_index, BATTERY_DEVTYPE_GAMEPAD, &info)`.
  - Опрос с интервалом 5–10 секунд только при наличии подключенных геймпадов.

### 4.4. Модуль `WindowManager` (Zero-CPU Hit-Testing & Multi-Monitor)
- **Конфигурация окна:**
  - Стили: `WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED`.
  - Отсутствие кражи фокуса при кликах по кнопкам воспроизведения или ползунку.
- **Субклассирование `WM_NCHITTEST`:**
  - При движении мыши Windows посылает окну запрос `WM_NCHITTEST`.
  - Оконная процедура на Rust проверяет координаты: если курсор находится вне текущего физического контура острова (с учётом актуального размера и скругления `compact` или `expanded`), возвращается `HTTRANSPARENT (-1)`.
  - Все клики и события наведения мыши передаются лежащему ниже приложению без задержек и без использования глобальных хуков мыши (`SetWindowsHookEx`), которые вызывали зависания в референсе.
  - Если курсор внутри острова — возвращается `HTCLIENT (1)`.
- **Мультимониторность и DPI:**
  - Перечисление мониторов через `EnumDisplayMonitors`.
  - Поддержка `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`.
  - Сохранение выбранного монитора в настройках (`settings.json`).
  - Возможность плавного переноса острова на любой подключенный дисплей с автоматическим центрированием по горизонтали.

### 4.5. Модуль `GameModeDetector` (Fullscreen & Focus Protection)
- **Проверка:** системный вызов `SHQueryUserNotificationState(&state)`.
- Если `state == QUNS_RUNNING_D3D_FULL_SCREEN` или активное окно в фокусе покрывает весь экран (`GetForegroundWindow` rect == monitor rect) и не является рабочим столом:
  - Остров плавно сворачивается / скрывается (`opacity: 0`, `pointer-events: none`).
  - Приложение не производит никаких перерисовок в GPU, гарантируя 0% падения FPS в играх.

---

## 5. Контракт IPC (Tauri Commands & Events)

### 5.1. Tauri Commands (Frontend -> Rust)
```typescript
// Медиа
invoke("media_play_pause");
invoke("media_next");
invoke("media_prev");
invoke("media_seek", { positionMs: number });

// Громкость
invoke("get_volume"): Promise<{ level: number; isMuted: boolean }>;
invoke("set_volume", { level: number }); // 0.0 .. 1.0
invoke("toggle_mute"): Promise<boolean>;

// Батареи
invoke("get_batteries"): Promise<DeviceBattery[]>;

// Окно и мониторы
invoke("get_monitors"): Promise<MonitorInfo[]>;
invoke("set_monitor", { monitorId: string });
invoke("set_island_geometry", { width: number; height: number; isCompact: boolean });
invoke("set_pinned", { pinned: boolean });

// Полка файлов (File Shelf)
invoke("shelf_drop_files", { paths: string[] });
invoke("shelf_open_file", { path: string });
invoke("shelf_clear");
```

### 5.2. Tauri Events (Rust -> Frontend)
```typescript
// Медиа-события
listen("media_state_changed", (event: MediaState) => {});
listen("media_track_changed", (event: TrackInfo) => {});
listen("media_timeline_changed", (event: TimelineInfo) => {});

// Громкость
listen("volume_changed", (event: { level: number; isMuted: boolean }) => {});

// Батареи
listen("batteries_changed", (event: DeviceBattery[]) => {});

// Игровой режим / скрытие
listen("fullscreen_state_changed", (event: { isFullscreenGameActive: boolean }) => {});
```

---

## 6. Зависимости проекта

### 6.1. Rust (Backend)
```toml
[dependencies]
tauri = { version = "2.0", features = ["tray-icon"] }
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
windows = { version = "0.58", features = [
    "Win32_Foundation",
    "Win32_UI_WindowsAndMessaging",
    "Win32_UI_Shell",
    "Win32_Graphics_Gdi",
    "Win32_Media_Audio",
    "Win32_Media_Audio_Endpoints",
    "Win32_Devices_DeviceAndDriverInstallation",
    "Win32_Devices_Properties",
    "Media_Control",
    "Storage_Streams"
] }
tokio = { version = "1.0", features = ["sync", "time"] }
```

### 6.2. Node.js / React (Frontend)
```json
{
  "dependencies": {
    "react": "^19.0.0",
    "react-dom": "^19.0.0",
    "@tauri-apps/api": "^2.0.0"
  },
  "devDependencies": {
    "typescript": "^5.6.0",
    "tailwindcss": "^3.4.17",
    "vite": "^5.4.0",
    "@vitejs/plugin-react": "^4.3.0"
  }
}
```
*(Примечание: `lucide-react` и сторонние иконочные библиотеки категорически запрещены правилом Design Lock).*

---

## 7. Анализ рисков и стратегии смягчения

| Риск | Уровень | Стратегия смягчения |
|---|---|---|
| **Кража фокуса ввода при взаимодействии** | Высокий | Использование оконного стиля `WS_EX_NOACTIVATE` в сочетании с обработкой кликов без активации окна (`WM_MOUSEACTIVATE -> MA_NOACTIVATE`). |
| **Игнорирование команд SMTC некоторыми плеерами (Яндекс.Музыка)** | Средний | Двухуровневый транспорт: если WinRT `TrySkipNextAsync` возвращает `false`, активируется автоматический fallback на аппаратную клавиатурную посылку `SendInput(VK_MEDIA_NEXT_TRACK)`. |
| **Потребление памяти WebView2** | Средний | Использование легковесного React-бандла, выключение лишних фич браузера в `tauri.conf.json` (`autoplayPolicy`, кэширование только в RAM, `disableFeatures: SpareRendererForSitePerProcess`). |
| **Дребезг курсора при переходе границ окна** | Высокий | Замена таймеров `setInterval(..., 50)` на нативный Win32 `WM_NCHITTEST` (`HTTRANSPARENT`). Никаких глобальных хуков мыши. |
| **DPI-масштабирование на разных мониторах** | Средний | Обработка `WM_DPICHANGED` в Rust, пересчёт физических пикселей в логические и передача актуального devicePixelRatio в WebView2. |

---

## 8. Программа верификации и приёмки (Watchdog Compliance)

После реализации каждого шага проводится аудит по 6 пунктам `WATCHDOG.md`:
1. **Design Lock Audit:** Сверка DOM и SVG с `design-reference/ios-dynamic-island-svg-kit.html`. 16 иконок должны быть байт-в-байт идентичны SF-эталону, цвет `#000000`, верхняя бликовая грань, отсутствие сторонних стилей.
2. **Функциональный тест:** Проверка переключения треков, плавного выезда ползунка громкости, изменения уровня при прокрутке колёсиком мыши, корректного отображения колец заряда.
3. **Clean-Room & Security:** Проверка отсутствия заимствованных блоков кода, скрытых сетевых запросов или попыток запроса повышенных привилегий (UAC).
4. **Качество интерфейса (Vercel Guidelines):** Использование `tabular-nums`, отсутствие layout thrashing, стабильные 60 FPS при раскрытии и свёртывании острова.
5. **Тестирование сборки и ресурсов:** `cargo check`, `npm run build`, замер RAM в Диспетчере задач (`< 80 МБ`), замер CPU в покое (`< 0.5%`).
6. **Тестирование в играх:** Запуск любого 3D-приложения в полноэкранном режиме, проверка полного исчезновения острова и сохранения FPS.
