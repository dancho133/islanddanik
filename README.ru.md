<p align="center">
  <img src="assets/logo/light-island-app.svg" width="112" height="112" alt="Логотип Light Island" />
</p>

<h1 align="center">Light Island</h1>

<p align="center">
  Лёгкий <strong>Dynamic Island и панель продуктивности</strong> для Windows 11 на чистом Rust.<br/>
  <strong>&le; 2.2 МБ</strong> один <code>.exe</code> &bull; <strong>&lt; 10 МБ</strong> оперативной памяти &bull; <strong>144 / 240 / 360 Гц</strong> QPC-анимации &bull; <strong>0</strong> сторонних DLL.
</p>

<p align="center">
  <a href="https://github.com/dancho133/islanddanik/releases/latest"><strong>Скачать v2.4.1 (.exe / .msix)</strong></a>
  &nbsp;&bull;&nbsp;
  <a href="https://light-island.vercel.app"><strong>Интерактивный сайт</strong></a>
  &nbsp;&bull;&nbsp;
  <a href="https://light-island.vercel.app/privacy"><strong>Политика конфиденциальности</strong></a>
  &nbsp;&bull;&nbsp;
  <a href="README.md"><strong>English README</strong></a>
</p>

---

## Что нового в v2.4.1

* **v2.4.1 — плавность 144+ Гц на вводе, безопасность и ОЗУ:** Цикл рендера разделён на 3 состояния `PacingMode` (`Idle` / `Ambient60` / `HighRate`) с окном 300 мс на полной герцовке при наведении, клике и скролле; исправлен `DwmGetCompositionTimingInfo(HWND::default())`, включён `opt-level = 3` для `tiny-skia` (`2.12 MB` exe), добавлены защита от UNC/SMB-путей в аватарах уведомлений, `CancelIoEx` для `ReadDirectoryChangesW`, zero-copy передача буфера скриншота и байтовый скан WAL.
* **Совместимость трека и часов (`7.5с` / `2.5с`):** Компактный остров во время музыки плавно чередует название трека (`7.5с`) и минималистичные часы (`2.5с`), замирая при наведении курсора. Настраивается переключателем **«Часы в треке»** в Настройках и меню трея.
* **Двухрядный плеер и крупная обложка как в Spotify:** Перекомпонованная нижняя панель `NowPlaying` без пустот: увеличенные кнопки `Устройства`, `Микшер`, `Управление треком` и широкий ползунок громкости. Клик по обложке раскрывает **витрину `232×232` в стиле Spotify** с мягким свечением палитры обложки (`<= 320 px`).
* **Поддержка Microsoft Store (MSIX `StartupTask`) и WinGet / Scoop:** Определение пакетной установки (`GetCurrentPackageFullName`) для `StartupTask` в Store и привычный `HKCU\...\Run` для portable / Scoop / WinGet сборок.
* **Честный заряд Bluetooth и Полка файлов 2×2:** Строгая проверка живого подключения (`BluetoothFindFirstDevice` + свежее `FILETIME` батареи), чисто белые кольца заряда, время добавления (`только что`, `2 мин назад`), Lightbox-просмотр и перетаскивание файлов из полки (OLE `DoDragDrop`).
* **3D-снег, Заметки, Фокус-таймер, EN/RU на лету:** Переключение языка прямо внутри острова, 7 встроенных шрифтов с полной поддержкой кириллицы, `< 3 мс` рендер на `tiny-skia` + DirectWrite.

---

## Быстрая установка

### Scoop
```powershell
scoop bucket add light-island https://github.com/dancho133/islanddanik
scoop install light-island
```

### WinGet / GitHub Releases
```powershell
winget install dancho133.LightIsland
```

## Лицензия

* Код: [MIT License](LICENSE)
* Встроенные шрифты (SIL Open Font License 1.1): [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)
