(function () {
  const I18N = {
    en: {
      navFeatures: "Features",
      navCompare: "Comparison",
      navInstall: "Install",
      navPrivacy: "Privacy",
      starBtn: "Star on GitHub",
      eyebrow: "Pure Rust · Zero Telemetry · Open Source MIT",
      heroTitle: "Dynamic Island for Windows 11. Built like native OS silicon.",
      heroSub: "Sub-2.2 MB pure-Rust overlay with 144/240/360 Hz springs, Spotify cover zoom, Track ↔ Clock alternation, drag-out File Shelf, Bluetooth battery rings, and 3D snowfall.",
      dlBtn: "Download v2.4.0",
      tryHint: "Interactive Preview — click cover art, scrub timeline, drag volume, hover to pause clock alternation",
      simHoverFreeze: "Hovered: Clock cycle paused",
      simLiveCycle: "Alternating: Track (7.5s) ↔ Clock (2.5s)",
      modeCycle: "Track ↔ Clock Cycle",
      modeDeck: "Two-Row Player",
      modeCover: "Spotify Cover View",
      modeShelf: "File Shelf 2×2",
      modeIdle: "Clock Only",
      modeSnow: "Snowfall 3D",
      backLabel: "Back",
      copyLabel: "Copy",
      copiedLabel: "Copied",
      mSizeVal: "≤ 2.2 MB",
      mSizeLbl: "Single portable binary",
      mRamVal: "< 10 MB",
      mRamLbl: "Private Working Set RAM",
      mHzVal: "144–360 Hz",
      mHzLbl: "QPC WaitableTimer springs",
      mLangVal: "EN / RU",
      mLangLbl: "Live in Settings & Tray",
      featTitle: "Everything sits at the top edge — cleanly out of your way.",
      featSub: "Crafted in Pure Rust over tiny-skia, DirectWrite, and UpdateLayeredWindow with zero Chromium or Electron bloat.",
      f1T: "Track ↔ Clock Compatibility",
      f1D: "Alternates playing media (7.5s) and minimal clock (2.5s) in the collapsed pill, freezing smoothly on pointer hover.",
      f2T: "Two-Row Deck & Spotify View",
      f2D: "Balanced lower controls with full-width volume bar plus clickable album artwork that opens a rich 232×232 showcase.",
      f3T: "Visual 2×2 File Shelf",
      f3D: "Drop files or capture screenshots (Ctrl+Alt+X) with live relative timestamps (just now, 2m ago), Lightbox preview, and OLE drag-out.",
      f4T: "Verified Wireless Battery",
      f4D: "Checks real Bluetooth link status and newest Windows PKEY battery timestamps — never shows phantom offline headphones.",
      f5T: "MSIX, WinGet & Scoop Ready",
      f5D: "Supports native Windows Package StartupTask for Microsoft Store alongside instant portable, WinGet, and Scoop installs.",
      f6T: "100% Local & Private",
      f6D: "No ads, no analytics, no accounts, and zero background updater daemons. Everything stays in %LOCALAPPDATA%\\LightIsland.",
      cmpTitle: "Light Island vs. Paid Alternatives",
      cmpSub: "Honest engineering differences against closed-source notch apps such as NotchPixel ($9.99).",
      thSpec: "Capability",
      thLi: "Light Island (MIT Open Source)",
      thAlt: "NotchPixel (Paid Store App)",
      r1k: "Price & Source",
      r1a: "Free forever · Auditable MIT Rust code",
      r1b: "$9.99 paid closed binary",
      r2k: "Footprint & RAM",
      r2a: "~2.1 MB exe · < 10 MB private RAM",
      r2b: "Heavier framework runtime",
      r3k: "Track + Clock & Spotify Cover View",
      r3a: "10s auto-cycle + interactive 232px cover view",
      r3b: "Fixed compact states",
      r4k: "File Shelf & Screenshot Lightbox",
      r4a: "Relative timestamps + drag-out + Space/X capture",
      r4b: "Basic tray drop",
      r5k: "Installers",
      r5a: "MSIX Store, WinGet, Scoop & Portable .exe",
      r5b: "Store only",
      instTitle: "Install in 10 seconds",
      instSub: "Choose Scoop, WinGet, GitHub Release, or inspect the source directly before running.",
      instScoopT: "Scoop Bucket (Zero approval wait)",
      instWingetT: "WinGet / GitHub Release",
      smartTitle: "Note on Windows SmartScreen:",
      smartBody: "Standalone open-source executables compiled on GitHub Actions do not carry a paid $400/yr EV signing certificate, so Windows Defender SmartScreen may show a blue prompt on first launch. You can verify exact source builds in GitHub Actions or click More info -> Run anyway (or wait for the signed Microsoft Store MSIX listing).",
      footNote: "Pure Rust · Windows 11 x64 · Released under MIT License",
      privTitle: "Privacy Policy — Light Island",
      privUpdated: "Effective Date: December 10, 2026",
      privIntro: "Light Island is a local-first Windows 11 desktop utility distributed under the MIT License. Your privacy is absolute: the application collects zero telemetry and operates completely offline.",
      privH1: "1. Zero Data Collection or Transmission",
      privP1: "Light Island does not integrate any analytics SDKs, crash reporting services, advertising identifiers, accounts, or background network updaters. Nothing is transmitted to our servers or third parties.",
      privH2: "2. Local Data Processed Strictly On-Device",
      privP2: "All data needed for overlay functionality stays locally in your Windows user session (%LOCALAPPDATA%\\LightIsland\\): configuration settings, optional Quick Launch paths, local notes/reminders, clipboard history (transient in RAM, never synced), area screenshots stored in screenshots\\, Windows SMTC media titles/artwork, and active Bluetooth battery percentages.",
      privH3: "3. Windows Capabilities & Permissions",
      privP3: "Packaged MSIX builds declare runFullTrust and a user-controlled StartupTask so desktop hotkeys, media controls, layered transparency, and optional Run at Startup function properly on Windows 11.",
      privH4: "4. External Links",
      privP4: "This website and the GitHub repository contain outbound links (e.g., GitHub Releases and Microsoft Store). Navigating to third-party platforms opens external browser pages governed by their respective privacy policies."
    },
    ru: {
      navFeatures: "Возможности",
      navCompare: "Сравнение",
      navInstall: "Установка",
      navPrivacy: "Приватность",
      starBtn: "Звезда на GitHub",
      eyebrow: "Чистый Rust · 0 телеметрии · Open Source MIT",
      heroTitle: "Dynamic Island для Windows 11. Быстрый как часть самой ОС.",
      heroSub: "Невесомый Rust-оверлей ≤ 2.2 МБ: пружины 144/240/360 Гц, обложка как в Spotify, чередование трека и часов, визуальная полка с таймкодами, реальный заряд Bluetooth и 3D-снег.",
      dlBtn: "Скачать v2.4.0",
      tryHint: "Интерактив — нажмите на обложку, перемотайте трек, потяните громкость, наведите для паузы цикла",
      simHoverFreeze: "Наведение: цикл часов на паузе",
      simLiveCycle: "Цикл: Трек (7.5с) ↔ Часы (2.5с)",
      modeCycle: "Трек ↔ Часы",
      modeDeck: "Плеер 2 ряда",
      modeCover: "Обложка Spotify",
      modeShelf: "Полка 2×2",
      modeIdle: "Только часы",
      modeSnow: "3D Снег",
      backLabel: "Назад",
      copyLabel: "Копировать",
      copiedLabel: "Готово",
      mSizeVal: "≤ 2.2 МБ",
      mSizeLbl: "Один portable .exe файл",
      mRamVal: "< 10 МБ",
      mRamLbl: "Приватная память (RAM)",
      mHzVal: "144–360 Гц",
      mHzLbl: "QPC WaitableTimer физика",
      mLangVal: "EN / RU",
      mLangLbl: "На лету в меню и настройках",
      featTitle: "Всё нужное сверху экрана — красиво и без лагов.",
      featSub: "Написано с нуля на чистом Rust поверх tiny-skia, DirectWrite и UpdateLayeredWindow без тяжелого Chromium и Electron.",
      f1T: "Совместимость трека и часов",
      f1D: "Во время музыки компактный остров мягко чередует название трека (7.5с) и часы (2.5с), замирая при наведении курсора.",
      f2T: "Плеер без пустот и вид Spotify",
      f2D: "Удобная двухрядная панель с широким ползунком громкости и кликабельной обложкой 232×232 в стиле Spotify.",
      f3T: "Визуальная полка файлов 2×2",
      f3D: "Скриншоты по Ctrl+Alt+X и перетаскивание файлов с реальным возрастом (только что, 2 мин назад), предпросмотром и drag-out.",
      f4T: "Честный заряд Bluetooth",
      f4D: "Проверяет реальное Bluetooth-соединение и свежие метки батареи Windows — никаких отключённых наушников в списке.",
      f5T: "MSIX, WinGet и Scoop",
      f5D: "Поддержка нативного StartupTask для Microsoft Store, а также установка через WinGet, Scoop или одним .exe.",
      f6T: "100% локально и приватно",
      f6D: "Никакой телеметрии, аккаунтов, рекламы и фоновых апдейтеров. Все данные только у вас в %LOCALAPPDATA%\\LightIsland.",
      cmpTitle: "Light Island против платных аналогов",
      cmpSub: "Честное сравнение с закрытыми приложениями вроде NotchPixel ($9.99).",
      thSpec: "Параметр",
      thLi: "Light Island (MIT Open Source)",
      thAlt: "NotchPixel (Платный Store)",
      r1k: "Цена и исходный код",
      r1a: "Бесплатно · Открытый код на GitHub (MIT)",
      r1b: "$9.99 платный закрытый бинарник",
      r2k: "Размер и память",
      r2a: "~2.1 МБ .exe · < 10 МБ RAM",
      r2b: "Тяжёлый системный рантайм",
      r3k: "Трек + Часы и обложка Spotify",
      r3a: "Авто-цикл 10с + раскрытие обложки по клику",
      r3b: "Статичная мини-пилюля",
      r4k: "Полка файлов и Lightbox",
      r4a: "Время снимков, Lightbox и drag-out",
      r4b: "Простой дроп файлов",
      r5k: "Каналы установки",
      r5a: "MSIX Store, WinGet, Scoop и .exe",
      r5b: "Только магазин",
      instTitle: "Установка за 10 секунд",
      instSub: "Выберите удобный пакетный менеджер или соберите из исходников на GitHub.",
      instScoopT: "Scoop Bucket (мгновенная установка)",
      instWingetT: "WinGet / GitHub Release",
      smartTitle: "Про предупреждение Windows SmartScreen:",
      smartBody: "Автономный open-source .exe с GitHub Actions пока не подписан платным EV-сертификатом ($400/год), поэтому при первом запуске Windows Defender может показать окно защиты. Нажмите «Подробнее -> Выполнить в любом случае» (исходники и сборка полностью прозрачны в GitHub Actions) или используйте релиз MSIX.",
      footNote: "Pure Rust · Windows 11 x64 · Лицензия MIT",
      privTitle: "Политика конфиденциальности — Light Island",
      privUpdated: "Дата вступления в силу: 10 декабря 2026 г.",
      privIntro: "Light Island — локальная утилита для Windows 11 под открытой лицензией MIT. Программа не собирает никакой телеметрии и полностью работает без интернета.",
      privH1: "1. Нулевой сбор и передача данных",
      privP1: "Light Island не содержит аналитики, трекеров, рекламных SDK, учётных записей или фоновой загрузки обновлений. Никакие пользовательские данные не отправляются на внешние серверы.",
      privH2: "2. Локальная обработка только на устройстве",
      privP2: "Настройки, список программ, заметки, временный буфер обмена в ОЗУ, скриншоты (%LOCALAPPDATA%\\LightIsland\\screenshots\\), метаданные треков Windows SMTC и заряд подключённых Bluetooth-устройств обрабатываются исключительно локально на вашем ПК.",
      privH3: "3. Разрешения Windows и MSIX",
      privP3: "Версия для Microsoft Store (MSIX) использует runFullTrust и стандартный Windows StartupTask, чтобы горячие клавиши, управление плеером, прозрачный оверлей и автозапуск работали корректно.",
      privH4: "4. Внешние ссылки",
      privP4: "На сайте и в описании пакета присутствуют ссылки на GitHub Releases и репозитории кода. При переходе по ним открываются внешние страницы браузера со своими правилами конфиденциальности."
    }
  };

  function detectLang() {
    const saved = localStorage.getItem("li_lang");
    if (saved === "ru" || saved === "en") return saved;
    return (navigator.language || "").toLowerCase().startsWith("ru") ? "ru" : "en";
  }

  let lang = detectLang();
  let currentMode = "cycle";
  let isPlaying = true;
  let coverZoom = false;
  let snowOn = true;
  let simElapsedMs = 0;
  let simHover = false;
  let seekSecs = 94;

  function applyTexts() {
    const dict = I18N[lang];
    document.documentElement.lang = lang;
    document.querySelectorAll("[data-i18n]").forEach((el) => {
      const key = el.getAttribute("data-i18n");
      if (dict[key] !== undefined) el.textContent = dict[key];
    });
    document.querySelectorAll(".lang-btn").forEach((b) => {
      b.classList.toggle("active", b.getAttribute("data-lang") === lang);
    });
    updateSimStatus();
  }

  function updateSimStatus() {
    const statusEl = document.getElementById("simStatus");
    if (!statusEl) return;
    const dict = I18N[lang];
    if (currentMode === "cycle") {
      statusEl.textContent = simHover ? dict.simHoverFreeze : dict.simLiveCycle;
    } else {
      statusEl.textContent = dict.tryHint;
    }
  }

  function formatTime(secs) {
    const m = Math.floor(secs / 60);
    const s = Math.floor(secs % 60).toString().padStart(2, "0");
    return m + ":" + s;
  }

  function renderSim() {
    const pill = document.getElementById("simPill");
    if (!pill) return;
    const effMode = coverZoom && currentMode === "deck" ? "cover" : currentMode;
    pill.setAttribute("data-mode", effMode);
    pill.classList.toggle("has-snow", snowOn);
    pill.classList.toggle("has-art-glow", effMode === "cover");

    const clockPhase = currentMode === "cycle" && (simElapsedMs % 10000) >= 7500;
    pill.classList.toggle("is-clock-phase", clockPhase);

    let activeView = "idle";
    if (effMode === "idle" || clockPhase) activeView = "idle";
    else if (effMode === "track" || effMode === "cycle") activeView = "compact";
    else if (effMode === "deck") activeView = "deck";
    else if (effMode === "cover") activeView = "cover";
    else if (effMode === "shelf") activeView = "shelf";

    pill.querySelectorAll(".view").forEach((v) => {
      v.classList.toggle("active", v.getAttribute("data-view") === activeView);
    });

    document.querySelectorAll(".sim-pill[data-sim]").forEach((b) => {
      const m = b.getAttribute("data-sim");
      b.classList.toggle("active", m === currentMode || (m === "cover" && coverZoom && currentMode === "deck"));
    });
    const snowBtn = document.getElementById("btnSnow");
    if (snowBtn) snowBtn.classList.toggle("active", snowOn);

    document.querySelectorAll(".eq-bars").forEach((eq) => eq.classList.toggle("paused", !isPlaying));
    document.querySelectorAll("[data-play-toggle]").forEach((btn) => {
      btn.textContent = isPlaying ? "⏸" : "▶";
    });
    updateSimStatus();
  }

  function initSimulator() {
    const pill = document.getElementById("simPill");
    if (!pill) return;

    pill.addEventListener("mouseenter", () => { simHover = true; updateSimStatus(); });
    pill.addEventListener("mouseleave", () => { simHover = false; updateSimStatus(); });

    document.querySelectorAll(".sim-pill[data-sim]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const m = btn.getAttribute("data-sim");
        currentMode = m;
        coverZoom = m === "cover";
        if (m === "cover") currentMode = "deck";
        simElapsedMs = 0;
        renderSim();
      });
    });

    const snowBtn = document.getElementById("btnSnow");
    if (snowBtn) {
      snowBtn.addEventListener("click", () => { snowOn = !snowOn; renderSim(); });
    }

    document.querySelectorAll("[data-open-cover]").forEach((el) => {
      el.addEventListener("click", () => {
        currentMode = "deck";
        coverZoom = !coverZoom;
        renderSim();
      });
    });
    document.querySelectorAll("[data-open-deck]").forEach((el) => {
      el.addEventListener("click", () => {
        currentMode = "deck";
        coverZoom = false;
        renderSim();
      });
    });
    document.querySelectorAll("[data-play-toggle]").forEach((el) => {
      el.addEventListener("click", () => {
        isPlaying = !isPlaying;
        renderSim();
      });
    });
    document.querySelectorAll(".seek-input").forEach((inp) => {
      inp.addEventListener("input", () => {
        seekSecs = Number(inp.value);
        document.querySelectorAll(".seek-input").forEach((other) => { other.value = inp.value; });
        document.querySelectorAll("[data-pos-time]").forEach((el) => { el.textContent = formatTime(seekSecs); });
        document.querySelectorAll("[data-rem-time]").forEach((el) => { el.textContent = "-" + formatTime(339 - seekSecs); });
      });
    });
    document.querySelectorAll(".vol-slider").forEach((inp) => {
      inp.addEventListener("input", () => {
        const v = Number(inp.value);
        document.querySelectorAll(".vol-slider").forEach((other) => { other.value = inp.value; });
        document.querySelectorAll("[data-vol-pct]").forEach((el) => { el.textContent = v + "%"; });
      });
    });

    setInterval(() => {
      if (currentMode === "cycle" && !simHover && isPlaying) {
        simElapsedMs += 250;
        renderSim();
      }
    }, 250);
    renderSim();
  }

  document.addEventListener("DOMContentLoaded", () => {
    document.querySelectorAll(".lang-btn").forEach((b) => {
      b.addEventListener("click", () => {
        lang = b.getAttribute("data-lang") || "en";
        localStorage.setItem("li_lang", lang);
        applyTexts();
      });
    });
    document.querySelectorAll("[data-copy-target]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const target = document.getElementById(btn.getAttribute("data-copy-target"));
        if (!target || !navigator.clipboard) return;
        navigator.clipboard.writeText(target.textContent.trim()).then(() => {
          btn.textContent = I18N[lang].copiedLabel;
          setTimeout(() => { btn.textContent = I18N[lang].copyLabel; }, 1600);
        });
      });
    });
    applyTexts();
    initSimulator();
  });
})();
