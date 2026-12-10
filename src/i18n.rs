use crate::config::UiLanguage;

/// Static UI copy for a single active interface language.
pub struct I18nStrings {
    // Tabs & status
    pub tab_home: &'static str,
    pub tab_now_playing: &'static str,
    pub tab_devices: &'static str,
    pub tab_focus: &'static str,
    pub tab_shelf: &'static str,
    pub tab_notes: &'static str,
    pub tab_settings: &'static str,

    // Home & Calendar
    pub cal_today: &'static str,
    pub cal_todays_tasks: &'static str,
    pub cal_add_reminder_placeholder: &'static str,
    pub cal_add_reminder: &'static str,
    pub home_quick_launch: &'static str,
    pub home_back_to_apps: &'static str,
    pub home_selected_prefix: &'static str,
    pub home_tasks_title: &'static str,
    pub home_audio_ready: &'static str,
    pub home_vol_prefix: &'static str,
    pub home_input_today_placeholder: &'static str,
    pub home_input_date_prefix: &'static str,
    pub home_empty_today: &'static str,
    pub home_empty_date: &'static str,
    pub home_no_tasks: &'static str,
    pub home_add_task_hint: &'static str,
    pub home_nothing_playing: &'static str,
    pub home_open_player_hint: &'static str,
    pub home_click_date_hint: &'static str,
    pub weekday_names: [&'static str; 7],
    pub short_dow: [&'static str; 7],
    pub month_names: [&'static str; 12],
    pub month_genitive_names: [&'static str; 12],
    pub short_months: [&'static str; 12],

    // Media, Notifications & Mixer
    pub notif_default_title: &'static str,
    pub media_playing: &'static str,
    pub media_paused: &'static str,
    pub media_nothing_playing: &'static str,
    pub media_source_hint: &'static str,
    pub media_live: &'static str,
    pub media_audio: &'static str,
    pub media_mute: &'static str,
    pub media_mixer: &'static str,
    pub media_app_mixer: &'static str,
    pub media_controls: &'static str,
    pub media_cover_back: &'static str,
    pub media_no_streams: &'static str,

    // Wireless Devices
    pub devices_title: &'static str,
    pub devices_refresh: &'static str,
    pub devices_ready_title: &'static str,
    pub devices_ready_sub: &'static str,
    pub devices_badge: &'static str,
    pub devices_scanning: &'static str,

    // Focus Timer & Stopwatch
    pub focus_label: &'static str,
    pub stopwatch_label: &'static str,
    pub timer_tab_timer: &'static str,
    pub timer_tab_stopwatch: &'static str,
    pub timer_ready: &'static str,
    pub timer_running: &'static str,
    pub timer_paused: &'static str,
    pub timer_complete: &'static str,
    pub timer_min_suffix: &'static str,
    pub timer_start: &'static str,
    pub timer_pause: &'static str,
    pub timer_resume: &'static str,
    pub timer_reset: &'static str,
    pub timer_split: &'static str,
    pub timer_merge: &'static str,
    pub timer_save: &'static str,

    // File Shelf
    pub shelf_title: &'static str,
    pub shelf_clear: &'static str,
    pub shelf_drop_release: &'static str,
    pub shelf_drop_hint: &'static str,
    pub shelf_compact_fmt: &'static str,
    pub shelf_copy_img: &'static str,
    pub shelf_open_ext: &'static str,
    pub shelf_back: &'static str,
    pub shelf_folder: &'static str,
    pub shelf_added: &'static str,
    pub shelf_screenshot_saved: &'static str,
    pub shelf_copied_img: &'static str,

    // Notes & Clipboard
    pub notes_placeholder: &'static str,
    pub notes_type_enter: &'static str,
    pub notes_empty: &'static str,
    pub clip_title: &'static str,
    pub clip_clear: &'static str,
    pub clip_empty: &'static str,
    pub clip_copied: &'static str,

    // Settings & Theme/EQ names
    pub dock_top: &'static str,
    pub dock_left: &'static str,
    pub dock_right: &'static str,
    pub dock_bottom: &'static str,
    pub settings_reset_pos: &'static str,
    pub settings_monitor_prefix: &'static str,
    pub settings_lock_pos: &'static str,
    pub settings_idle_clock: &'static str,
    pub settings_home_seconds: &'static str,
    pub settings_fullscreen_hide: &'static str,
    pub settings_autostart: &'static str,
    pub settings_snow_3d: &'static str,
    pub settings_clock_cycle: &'static str,
    pub settings_hotkeys_badge: &'static str,
    pub settings_theme_obsidian: &'static str,
    pub settings_theme_frost: &'static str,
    pub settings_theme_aurora: &'static str,
    pub settings_theme_prism: &'static str,
    pub settings_eq_silver: &'static str,
    pub settings_eq_adaptive: &'static str,
    pub settings_eq_rgb: &'static str,
    pub settings_clock_font: &'static str,
    pub settings_ui_font: &'static str,
    pub settings_lang_btn: &'static str,

    // Toasts
    pub toast_pinned: &'static str,
    pub toast_unpinned: &'static str,
    pub toast_centered: &'static str,
    pub toast_single_display: &'static str,
    pub toast_display_switched: &'static str,
    pub toast_lang_switched: &'static str,
    pub toast_capture_failed: &'static str,
    pub toast_launch_failed: &'static str,
    pub toast_media_dismissed: &'static str,
    pub toast_history_cleared: &'static str,
    pub toast_clock_font_prefix: &'static str,
    pub toast_ui_font_prefix: &'static str,
    pub toast_snow_on: &'static str,
    pub toast_snow_off: &'static str,
    pub toast_reminder_added: &'static str,
    pub toast_task_added: &'static str,
    pub toast_clock_cycle_on: &'static str,
    pub toast_clock_cycle_off: &'static str,
    pub toast_clock_cycle_need_idle: &'static str,
    pub toast_autostart_disabled_by_user: &'static str,
    pub toast_autostart_disabled_by_policy: &'static str,

    // Tray
    pub tray_active: &'static str,
    pub tray_hidden: &'static str,
    pub tray_primary: &'static str,
    pub tray_show: &'static str,
    pub tray_hide: &'static str,
    pub tray_collapse: &'static str,
    pub tray_expand: &'static str,
    pub tray_screenshot: &'static str,
    pub tray_idle_clock: &'static str,
    pub tray_clock_cycle: &'static str,
    pub tray_lock_pos: &'static str,
    pub tray_reset_pos: &'static str,
    pub tray_fullscreen: &'static str,
    pub tray_snowfall: &'static str,
    pub tray_display_monitor: &'static str,
    pub tray_autostart: &'static str,
    pub tray_language: &'static str,
    pub tray_exit: &'static str,
}

pub static EN_STRINGS: I18nStrings = I18nStrings {
    tab_home: "Home",
    tab_now_playing: "Media",
    tab_devices: "Devices",
    tab_focus: "Focus",
    tab_shelf: "Shelf",
    tab_notes: "Notes",
    tab_settings: "Settings",

    cal_today: "Today",
    cal_todays_tasks: "Today's Tasks",
    cal_add_reminder_placeholder: "Add reminder...",
    cal_add_reminder: "+ Add reminder",
    home_quick_launch: "Quick Launch",
    home_back_to_apps: "Back to Apps",
    home_selected_prefix: "Selected",
    home_tasks_title: "Tasks",
    home_audio_ready: "Audio Ready",
    home_vol_prefix: "Vol",
    home_input_today_placeholder: "Type reminder & Enter...",
    home_input_date_prefix: "Add for",
    home_empty_today: "+ Add reminder or task...",
    home_empty_date: "+ Add reminder for this day...",
    home_no_tasks: "No tasks yet",
    home_add_task_hint: "Click + or open Notes to add",
    home_nothing_playing: "Nothing Playing",
    home_open_player_hint: "Click to open Media & Mixer",
    home_click_date_hint: "Calendar",
    weekday_names: [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ],
    short_dow: ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"],
    month_names: [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    month_genitive_names: [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    short_months: [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ],

    notif_default_title: "Notification",
    media_playing: "Playing",
    media_paused: "Paused",
    media_nothing_playing: "Nothing Playing",
    media_source_hint: "Spotifast, browser, or local audio",
    media_live: "LIVE",
    media_audio: "Audio",
    media_mute: "Mute",
    media_mixer: "Mixer",
    media_app_mixer: "App Mixer",
    media_controls: "Controls",
    media_cover_back: "Back",
    media_no_streams: "No active per-app audio streams",

    devices_title: "Wireless Devices",
    devices_refresh: "Refresh",
    devices_ready_title: "Ready for Wireless Audio",
    devices_ready_sub: "AirPods, headsets & Xbox controllers appear automatically",
    devices_badge: "Bluetooth LE · XInput Battery Monitor",
    devices_scanning: "Scanning...",

    focus_label: "Focus",
    stopwatch_label: "Stopwatch",
    timer_tab_timer: "Timer",
    timer_tab_stopwatch: "Stopwatch",
    timer_ready: "Ready",
    timer_running: "Running",
    timer_paused: "Paused",
    timer_complete: "Complete!",
    timer_min_suffix: "m",
    timer_start: "Start",
    timer_pause: "Pause",
    timer_resume: "Resume",
    timer_reset: "Reset",
    timer_split: "Split",
    timer_merge: "Merge",
    timer_save: "Save",

    shelf_title: "File Shelf",
    shelf_clear: "Clear",
    shelf_drop_release: "Release to drop onto Shelf",
    shelf_drop_hint: "Drag & drop files onto the pill to stash & drag out",
    shelf_compact_fmt: "Shelf",
    shelf_copy_img: "Copy",
    shelf_open_ext: "Open",
    shelf_back: "Back",
    shelf_folder: "Folder",
    shelf_added: "Added to Shelf",
    shelf_screenshot_saved: "Screenshot saved",
    shelf_copied_img: "Copied Image",

    notes_placeholder: "+ Add task or note...",
    notes_type_enter: "Type note & press Enter...",
    notes_empty: "No tasks yet — click above to add",
    clip_title: "Clipboard",
    clip_clear: "Clear",
    clip_empty: "Copy text anywhere to capture",
    clip_copied: "Copied",

    dock_top: "Top",
    dock_left: "Left",
    dock_right: "Right",
    dock_bottom: "Bottom",
    settings_reset_pos: "Reset",
    settings_monitor_prefix: "Mon:",
    settings_lock_pos: "Lock Position",
    settings_idle_clock: "Idle Clock",
    settings_home_seconds: "Home Seconds",
    settings_fullscreen_hide: "Fullscreen Hide",
    settings_autostart: "Run at Startup",
    settings_snow_3d: "3D Winter Snow",
    settings_clock_cycle: "Clock w/ Track",
    settings_hotkeys_badge: "Ctrl+Alt+H · X",
    settings_theme_obsidian: "Theme: Pure Obsidian",
    settings_theme_frost: "Theme: Winter Frost",
    settings_theme_aurora: "Theme: Northern Aurora",
    settings_theme_prism: "Theme: Obsidian Prism",
    settings_eq_silver: "EQ: Monochrome Silver",
    settings_eq_adaptive: "EQ: Cover Art",
    settings_eq_rgb: "EQ: RGB Spectrum",
    settings_clock_font: "Clock Display Font",
    settings_ui_font: "UI & Cyrillic Font",
    settings_lang_btn: "EN / RU",

    toast_pinned: "Pinned Open",
    toast_unpinned: "Unpinned",
    toast_centered: "Centered Top",
    toast_single_display: "Single Display",
    toast_display_switched: "Display Switched",
    toast_lang_switched: "Language: English",
    toast_capture_failed: "Capture Failed",
    toast_launch_failed: "Launch Failed",
    toast_media_dismissed: "Media Dismissed",
    toast_history_cleared: "History Cleared",
    toast_clock_font_prefix: "Clock Font:",
    toast_ui_font_prefix: "UI Font:",
    toast_snow_on: "Snowfall: On",
    toast_snow_off: "Snowfall: Off",
    toast_reminder_added: "Reminder Added",
    toast_task_added: "Task Added",
    toast_clock_cycle_on: "Track Clock: On",
    toast_clock_cycle_off: "Track Clock: Off",
    toast_clock_cycle_need_idle: "Enable Idle Clock first",
    toast_autostart_disabled_by_user: "Enable in Windows Startup Apps",
    toast_autostart_disabled_by_policy: "Startup blocked by policy",

    tray_active: "Active",
    tray_hidden: "Hidden",
    tray_primary: "Primary",
    tray_show: "Show Island (Ctrl+Alt+H)",
    tray_hide: "Hide Island (Ctrl+Alt+H)",
    tray_collapse: "Collapse",
    tray_expand: "Expand Home",
    tray_screenshot: "Area Screenshot (Ctrl+Alt+X)",
    tray_idle_clock: "Show Clock When Idle",
    tray_clock_cycle: "Clock During Playback",
    tray_lock_pos: "Lock Island Position",
    tray_reset_pos: "Reset to Top Center",
    tray_fullscreen: "Auto-Hide in Fullscreen",
    tray_snowfall: "Winter Snowfall",
    tray_display_monitor: "Display Monitor",
    tray_autostart: "Start with Windows",
    tray_language: "Language: English → Русский",
    tray_exit: "Exit Light Island",
};

pub static RU_STRINGS: I18nStrings = I18nStrings {
    tab_home: "Главная",
    tab_now_playing: "Медиа",
    tab_devices: "Устройства",
    tab_focus: "Фокус",
    tab_shelf: "Полка",
    tab_notes: "Заметки",
    tab_settings: "Настройки",

    cal_today: "Сегодня",
    cal_todays_tasks: "Задачи на сегодня",
    cal_add_reminder_placeholder: "Напоминание...",
    cal_add_reminder: "+ Напоминание",
    home_quick_launch: "Быстрый запуск",
    home_back_to_apps: "К приложениям",
    home_selected_prefix: "Выбрано",
    home_tasks_title: "Задачи",
    home_audio_ready: "Аудио готово",
    home_vol_prefix: "Громк.",
    home_input_today_placeholder: "Напоминание и Enter...",
    home_input_date_prefix: "На",
    home_empty_today: "+ Добавить задачу...",
    home_empty_date: "+ Добавить на этот день...",
    home_no_tasks: "Задач пока нет",
    home_add_task_hint: "Нажмите + или откройте Заметки",
    home_nothing_playing: "Ничего не играет",
    home_open_player_hint: "Нажмите для плеера и микшера",
    home_click_date_hint: "Календарь",
    weekday_names: [
        "Понедельник",
        "Вторник",
        "Среда",
        "Четверг",
        "Пятница",
        "Суббота",
        "Воскресенье",
    ],
    short_dow: ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"],
    month_names: [
        "Январь",
        "Февраль",
        "Март",
        "Апрель",
        "Май",
        "Июнь",
        "Июль",
        "Август",
        "Сентябрь",
        "Октябрь",
        "Ноябрь",
        "Декабрь",
    ],
    month_genitive_names: [
        "января",
        "февраля",
        "марта",
        "апреля",
        "мая",
        "июня",
        "июля",
        "августа",
        "сентября",
        "октября",
        "ноября",
        "декабря",
    ],
    short_months: [
        "янв", "фев", "мар", "апр", "май", "июн", "июл", "авг", "сен", "окт", "ноя", "дек",
    ],

    notif_default_title: "Уведомление",
    media_playing: "Играет",
    media_paused: "Пауза",
    media_nothing_playing: "Ничего не играет",
    media_source_hint: "Spotifast, браузер или звук системы",
    media_live: "ЭФИР",
    media_audio: "Звук",
    media_mute: "Тихо",
    media_mixer: "Микшер",
    media_app_mixer: "Микшер программ",
    media_controls: "Плеер",
    media_cover_back: "Назад",
    media_no_streams: "Нет активных аудиопотоков",

    devices_title: "Беспроводные устройства",
    devices_refresh: "Обновить",
    devices_ready_title: "Нет активных устройств",
    devices_ready_sub: "Наушники и геймпады появятся сразу после подключения",
    devices_badge: "Bluetooth · XInput Монитор заряда",
    devices_scanning: "Поиск...",

    focus_label: "Фокус",
    stopwatch_label: "Секундомер",
    timer_tab_timer: "Таймер",
    timer_tab_stopwatch: "Секундомер",
    timer_ready: "Готов",
    timer_running: "Идёт",
    timer_paused: "Пауза",
    timer_complete: "Готово!",
    timer_min_suffix: "м",
    timer_start: "Старт",
    timer_pause: "Пауза",
    timer_resume: "Далее",
    timer_reset: "Сброс",
    timer_split: "Отделить",
    timer_merge: "Собрать",
    timer_save: "Сохр.",

    shelf_title: "Полка файлов",
    shelf_clear: "Очистить",
    shelf_drop_release: "Отпустите, чтобы добавить на полку",
    shelf_drop_hint: "Перетащите сюда файлы или сделайте скриншот (Ctrl+Alt+X)",
    shelf_compact_fmt: "Полка",
    shelf_copy_img: "Копировать",
    shelf_open_ext: "Открыть",
    shelf_back: "Назад",
    shelf_folder: "Папка",
    shelf_added: "Добавлено на полку",
    shelf_screenshot_saved: "Скриншот на полке",
    shelf_copied_img: "Фото скопировано",

    notes_placeholder: "+ Добавить задачу...",
    notes_type_enter: "Введите и нажмите Enter...",
    notes_empty: "Задач пока нет — добавьте выше",
    clip_title: "Буфер обмена",
    clip_clear: "Очистить",
    clip_empty: "Скопируйте текст в любом окне",
    clip_copied: "Скопировано",

    dock_top: "Верх",
    dock_left: "Лево",
    dock_right: "Право",
    dock_bottom: "Низ",
    settings_reset_pos: "Сброс",
    settings_monitor_prefix: "Экран:",
    settings_lock_pos: "Закрепить",
    settings_idle_clock: "Часы в покое",
    settings_home_seconds: "Секунды",
    settings_fullscreen_hide: "Скрывать в играх",
    settings_autostart: "Автозапуск",
    settings_snow_3d: "3D Снег",
    settings_clock_cycle: "Часы в треке",
    settings_hotkeys_badge: "Ctrl+Alt+H · X",
    settings_theme_obsidian: "Тема: Глубокий чёрный",
    settings_theme_frost: "Тема: Зимний иней",
    settings_theme_aurora: "Тема: Северное сияние",
    settings_theme_prism: "Тема: Призма",
    settings_eq_silver: "EQ: Монохром",
    settings_eq_adaptive: "EQ: Под обложку",
    settings_eq_rgb: "EQ: RGB Спектр",
    settings_clock_font: "Шрифт часов",
    settings_ui_font: "Шрифт интерфейса",
    settings_lang_btn: "RU / EN",

    toast_pinned: "Закреплено",
    toast_unpinned: "Откреплено",
    toast_centered: "По центру сверху",
    toast_single_display: "Один монитор",
    toast_display_switched: "Экран переключён",
    toast_lang_switched: "Язык: Русский",
    toast_capture_failed: "Ошибка захвата",
    toast_launch_failed: "Ошибка запуска",
    toast_media_dismissed: "Плеер скрыт",
    toast_history_cleared: "История очищена",
    toast_clock_font_prefix: "Шрифт часов:",
    toast_ui_font_prefix: "Шрифт:",
    toast_snow_on: "Снег: Вкл",
    toast_snow_off: "Снег: Выкл",
    toast_reminder_added: "Напоминание добавлено",
    toast_task_added: "Задача добавлена",
    toast_clock_cycle_on: "Часы в треке: Вкл",
    toast_clock_cycle_off: "Часы в треке: Выкл",
    toast_clock_cycle_need_idle: "Включите «Часы в покое»",
    toast_autostart_disabled_by_user: "Включите в Автозагрузке Windows",
    toast_autostart_disabled_by_policy: "Автозапуск запрещён политикой",

    tray_active: "Активен",
    tray_hidden: "Скрыт",
    tray_primary: "Основной",
    tray_show: "Показать остров (Ctrl+Alt+H)",
    tray_hide: "Скрыть остров (Ctrl+Alt+H)",
    tray_collapse: "Свернуть",
    tray_expand: "Открыть панель",
    tray_screenshot: "Скриншот области (Ctrl+Alt+X)",
    tray_idle_clock: "Показывать часы в покое",
    tray_clock_cycle: "Часы во время трека",
    tray_lock_pos: "Зафиксировать позицию",
    tray_reset_pos: "Сбросить в центр сверху",
    tray_fullscreen: "Скрывать в полноэкранных играх",
    tray_snowfall: "Зимний 3D-снег",
    tray_display_monitor: "Выбор монитора",
    tray_autostart: "Запускать с Windows",
    tray_language: "Язык: Русский → English",
    tray_exit: "Выйти из Light Island",
};

#[inline]
pub fn tr(lang: UiLanguage) -> &'static I18nStrings {
    match lang {
        UiLanguage::En => &EN_STRINGS,
        UiLanguage::Ru => &RU_STRINGS,
    }
}

/// Formats the compact Shelf pill label with English/Russian pluralization.
pub fn format_shelf_compact(lang: UiLanguage, count: usize) -> String {
    match lang {
        UiLanguage::En => {
            if count == 1 {
                "Shelf · 1 file".to_string()
            } else {
                format!("Shelf · {count} files")
            }
        }
        UiLanguage::Ru => {
            let m10 = count % 10;
            let m100 = count % 100;
            let word = if m10 == 1 && m100 != 11 {
                "файл"
            } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
                "файла"
            } else {
                "файлов"
            };
            format!("Полка · {count} {word}")
        }
    }
}

/// Formats a compact human-readable relative age label (`just now`, `2m ago`, `2 мин назад`, etc.).
pub fn format_relative_age(lang: UiLanguage, age_secs: u64) -> String {
    match lang {
        UiLanguage::En => {
            if age_secs < 45 {
                "just now".to_string()
            } else if age_secs < 3600 {
                format!("{}m ago", age_secs / 60)
            } else if age_secs < 86_400 {
                format!("{}h ago", age_secs / 3600)
            } else {
                format!("{}d ago", age_secs / 86_400)
            }
        }
        UiLanguage::Ru => {
            if age_secs < 45 {
                "только что".to_string()
            } else if age_secs < 3600 {
                format!("{} мин назад", age_secs / 60)
            } else if age_secs < 86_400 {
                format!("{} ч назад", age_secs / 3600)
            } else {
                format!("{} дн назад", age_secs / 86_400)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i18n_en_and_ru_strings_non_empty_and_relative_age_formats() {
        for s in [&EN_STRINGS, &RU_STRINGS] {
            assert!(!s.devices_title.is_empty());
            assert!(!s.shelf_title.is_empty());
            assert!(!s.settings_lang_btn.is_empty());
            assert!(s.weekday_names.iter().all(|w| !w.is_empty()));
            assert!(s.short_dow.iter().all(|w| !w.is_empty()));
            assert!(s.month_names.iter().all(|m| !m.is_empty()));
            assert!(s.month_genitive_names.iter().all(|m| !m.is_empty()));
        }
        assert_eq!(format_relative_age(UiLanguage::En, 10), "just now");
        assert_eq!(format_relative_age(UiLanguage::En, 180), "3m ago");
        assert_eq!(format_relative_age(UiLanguage::Ru, 10), "только что");
        assert_eq!(format_relative_age(UiLanguage::Ru, 125), "2 мин назад");
        assert_eq!(format_relative_age(UiLanguage::Ru, 7200), "2 ч назад");
    }
}
