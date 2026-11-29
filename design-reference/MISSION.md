# МИССИЯ
Ты — ведущий Systems + UI/Motion инженер. Твоя задача — спроектировать и собрать с нуля open-source десктопное приложение **Dynamic Island для Windows 11**, которое:
1. Имеет всю ключевую логику референса `https://github.com/Ronikkkk/dynamic-island-pc/tree/main` (Island for Windows), но работает **стабильнее, быстрее и с меньшим потреблением ОЗУ/CPU**.
2. Визуально и по физике анимаций **строго следует моему дизайн-эталону** в папке `design-reference/ios-dynamic-island-svg-kit.html` (Apple SF Symbols Hierarchical, чистый чёрный `#000000`, никакой дешёвой «AI-слоп» и Android-эстетики).
3. Готово к публикации на GitHub под лицензией MIT (чистый код, Clean-Room реализация — **запрещено** копировать проприетарный исходный код или ассеты 1-в-1).

---

## DESIGN LOCK (ЖЁСТКИЙ ВИЗУАЛЬНЫЙ КОНТРАКТ — НЕ НАРУШАТЬ)
Перед написанием любого UI-кода **обязательно прочитай** `design-reference/ios-dynamic-island-svg-kit.html` и используй его как **единственный источник правды (Single Source of Truth)** для визуала:
- **Иконки:** Используй строго мои 16 SVG-иконок (Apple SF Hierarchical: плотные сглаженные силуэты + двухуровневая прозрачность `fill-opacity` / `stroke-opacity`). **Запрещено** подменять их на стандартные тонкие wireframe-иконки из Lucide / Material / Heroicons.
- **Корпус острова:** Чистый `#000000` с тонкой верхней бликовой гранью (`inset 0 0.5px 0 rgba(255,255,255,0.16)`), непрерывным скруглением (`40px` в Expanded, `9999px` в Compact) и глубокой мягкой тенью. Никаких неоновых рамок и кислотных градиентов.
- **Компоновка без визуального шума:**
  - Вкладка **Now Playing:** обложка со скруглением `14px`, название/артист с плотным трекингом (`-0.02em`), живой 6-полосный Apple-эквалайзер справа, тонкий скраббер `5px`, по центру 3 крупные кнопки транспорта, слева компактная пилюля устройства с мини-кольцом заряда, справа 3-ступенчатый динамик громкости с выезжающим ползунком на hover и поддержкой колёсика мыши.
  - Вкладка **Devices:** 4 круговых кольца заряда (AirPods/Наушники, Мышь, Клавиатура, Xbox) с **иконкой устройства внутри кольца** и процентом снизу в `tabular-nums` (запрещено впихивать мелкие цифры внутрь тонкого кольца).
  - Вкладка **File Shelf:** минималистичная полка для перетаскивания файлов.
- **Типографика:** Inter / SF Pro с `font-feature-settings: "cv02","cv03","cv04","cv11"` и `tabular-nums` для всех чисел.
- **Анимации:** Только пружинная физика (spring physics) 60–120 FPS через GPU-композитинг (`transform`, `opacity`, `clip-path`).

---

## СТЕК ИНСТРУМЕНТОВ И РЕСУРСОВ (ПОДКЛЮЧИ ПОЭТАПНО)

Перед установкой любого инструмента прочитай его `README.md` и проверь актуальную команду установки. Не выдумывай флаги и CLI-команды.

### Этап 0. Исследование и реверс-инжиниринг (Clean-Room)
1. **REA (Reverse Engineer Anything)** — https://github.com/morluto/rea (https://rea.tools/)
   - Используй REA (MCP или CLI) для анализа системной механики Windows-референса (`Ronikkkk/dynamic-island-pc` или его бинарника, если он доступен локально).
   - Цель: понять, как надёжно реализованы WinRT SMTC (медиа), Core Audio (громкость), Bluetooth GATT / PnP / XInput (батареи), Topmost-окно без кражи фокуса и скрытие поверх полноэкранных игр.
   - Зафиксируй выводы в `docs/ARCHITECTURE_FINDINGS.md` без копирования чужого кода.

2. **Agent-Reach** — https://github.com/Panniantong/agent-reach
   - Используй `agent-reach` (только публичный режим — без личных cookies) для поиска реальных жалоб пользователей на Reddit, YouTube и GitHub по Dynamic Island для Windows и лучших UX-паттернов из macOS-аналогов:
     - Boring Notch: https://github.com/TheBoredTeam/boring.notch
     - Atoll (вдохновлён Alcove): https://github.com/Ebullioscopic/Atoll
     - NotchDrop: https://github.com/Lakr233/NotchDrop

### Этап 1. Архитектура приложения (Windows 11)
- **Рекомендуемый стек:** Tauri v2 (Rust backend для Windows API + лёгкий React/TypeScript frontend поверх WebView2).
  - *Правило:* Сначала покажи мне `SPEC.md` с архитектурой, рисками и списком зависимостей и **дождись моего подтверждения перед написанием кода**.
- **Обязательные системные модули:**
  - **Медиаплеер:** WinRT `GlobalSystemMediaTransportControlsSessionManager` (обложка, название, артист, Play/Pause/Prev/Next, прогресс, живой эквалайзер).
  - **Громкость в плеере:** выезжающий ползунок при наведении на динамик + прокрутка **колёсиком мыши** (`IAudioEndpointVolume`, шаг 2–5%, динамическая подсветка 3 волн на иконке).
  - **Заряд беспроводных устройств:** круговые кольца (наушники, мышь, клавиатура, геймпад Xbox) во вкладке Devices и мини-индикатор в свёрнутом острове (с настройкой видимости). Использовать WinRT Bluetooth LE GATT Battery Service (`0x180F`), PnP `DEVPKEY_Bluetooth_Battery` и XInput.
  - **Мультимониторность:** выбор монитора в настройках + перетаскивание острова на второй экран с сохранением позиции и поддержкой DPI (`PerMonitorV2`).
  - **Fullscreen / Game Mode:** авто-скрытие при активном полноэкранном приложении (DirectX/Vulkan), чтобы не воровать фокус и не ронять FPS.

### Этап 2. UI-библиотеки и аудит качества
- **islandcn** (стек активностей, 4 состояния: idle / compact / split / expanded, пружинные кривые под Apple): https://github.com/opencoredev/islandcn
- **plush-ui** (мягкие компоненты для окна настроек): https://github.com/dominikmartn/plush-ui
- **Vercel Web Interface Guidelines** (обязательный UI-аудит): https://github.com/vercel-labs/web-interface-guidelines
- **unslop-anything** (проверка, чтобы UI не выглядел «AI-сгенерированным»): https://github.com/erkamyaman

### Этап 3. Оптимизация и безопасность на Rust
- **fast-anything** — https://github.com/EL4CTEO/fast-anything — точечный перенос горячих 5% чистых функций (FFT-визуализатор, расчёты) в Rust с проверкой совпадения результатов (`scan` → `port` → `verify` → `enable` → `bench`).
- **rust-anything** — https://github.com/erkamyaman/rust-anything — поэтапный перенос более крупных модулей в Rust с мостом и сверкой поведения (`profile` → `analyze` → `bridge` → `diff` → `gate`).
- **safe-anything** — https://github.com/erkamyaman — аудит безопасности перед релизом на GitHub.
- **Целевые метрики:** `< 0.5% CPU` в простое, `< 80 MB RAM`, отклик анимации `< 8 ms`, `0%` падения FPS в играх.

---

## ПРОТОКОЛ РАБОТЫ (СТРОГО ПО ШАГАМ)
1. **Шаг 1 (Ресёрч и `SPEC.md`):** Прочитай `design-reference/ios-dynamic-island-svg-kit.html`, проведи ресёрч через `Agent-Reach` / `REA`, выдай `SPEC.md` и **остановись на согласование**.
2. **Шаг 2 (UI-прототип):** Перенеси дизайн и все 16 SVG из `design-reference/ios-dynamic-island-svg-kit.html` в Tauri + React с 4 состояниями (`idle`, `compact`, `split`, `expanded`) и пружинной физикой `islandcn`.
3. **Шаг 3 (Windows-модули по одному):** (а) SMTC + громкость на hover/wheel → проверка; (б) Bluetooth/Xbox батареи → проверка; (в) мультимониторность + Fullscreen-детектор → проверка.
4. **Шаг 4 (Полировка и Rust):** Прогони `fast-anything` / `rust-anything`, проверь UI по Vercel Web Interface Guidelines + `unslop-anything` и безопасность через `safe-anything`.
5. **Шаг 5 (Релиз на GitHub):** Собери `README.md` с GIF-демо, таблицей замеров RAM/CPU, лицензией MIT и GitHub Actions (`.msi` / `.exe`).