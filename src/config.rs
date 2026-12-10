use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Current settings schema version.
pub const CONFIG_SCHEMA_VERSION: u32 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiLanguage {
    #[default]
    En,
    Ru,
}

impl UiLanguage {
    pub fn toggle(self) -> Self {
        match self {
            UiLanguage::En => UiLanguage::Ru,
            UiLanguage::Ru => UiLanguage::En,
        }
    }
}

/// Detects the current Windows user UI language (`Russian` -> `Ru`, everything else -> `En`).
pub fn detect_windows_ui_language() -> UiLanguage {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    let langid = unsafe { GetUserDefaultUILanguage() };
    let primary = langid & 0x03FF;
    if primary == 0x0019 {
        UiLanguage::Ru
    } else {
        UiLanguage::En
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum DockPosition {
    #[default]
    TopCenter,
    Left,
    Right,
    Bottom,
    Custom {
        x_frac: f32,
        y_frac: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeStyle {
    #[default]
    Obsidian,
    Frost,
    Aurora,
    Prism,
}

impl ThemeStyle {
    /// True when the shell border/surface shimmers gently over time.
    pub fn is_animated(self) -> bool {
        !matches!(self, ThemeStyle::Obsidian)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EqColorMode {
    #[default]
    Silver,
    Adaptive,
    Rgb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FontPreset {
    #[default]
    Onest,
    Manrope,
    GolosText,
    Geologica,
    Rubik,
    JetBrainsMono,
    Inter,
    SegoeVariable,
    CascadiaMono,
}

impl FontPreset {
    pub const ALL: &'static [FontPreset] = &[
        FontPreset::Manrope,
        FontPreset::Onest,
        FontPreset::GolosText,
        FontPreset::Geologica,
        FontPreset::Rubik,
        FontPreset::JetBrainsMono,
        FontPreset::Inter,
        FontPreset::SegoeVariable,
        FontPreset::CascadiaMono,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            FontPreset::Onest => "Onest",
            FontPreset::Manrope => "Manrope",
            FontPreset::GolosText => "Golos Text",
            FontPreset::Geologica => "Geologica",
            FontPreset::Rubik => "Rubik",
            FontPreset::JetBrainsMono => "JetBrains Mono",
            FontPreset::Inter => "Inter",
            FontPreset::SegoeVariable => "Segoe Variable",
            FontPreset::CascadiaMono => "Cascadia Mono",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            FontPreset::Onest => "Onest",
            FontPreset::Manrope => "Manrope",
            FontPreset::GolosText => "Golos Text",
            FontPreset::Geologica => "Geologica",
            FontPreset::Rubik => "Rubik",
            FontPreset::JetBrainsMono => "JB Mono",
            FontPreset::Inter => "Inter",
            FontPreset::SegoeVariable => "Segoe Var",
            FontPreset::CascadiaMono => "Cascadia",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickAppKind {
    Exe,
    ShortcutAltSpace,
    BraveUrl,
    BuiltinScreenshot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickAppEntry {
    pub id: String,
    pub label: String,
    pub kind: QuickAppKind,
    pub target: String,
    #[serde(default)]
    pub args: Vec<String>,
}

/// Persistent application settings stored under `%LOCALAPPDATA%\LightIsland\settings.json`.
fn missing_schema_version() -> u32 {
    0
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    #[serde(default = "missing_schema_version")]
    pub schema_version: u32,
    pub monitor_device: Option<String>,
    pub dock_position: DockPosition,
    pub drag_locked: bool,
    pub idle_show_clock: bool,
    pub idle_show_seconds: bool,
    #[serde(default = "default_true")]
    pub compact_clock_cycle: bool,
    pub auto_hide_fullscreen: bool,
    pub user_hidden: bool,
    pub focus_minutes: u32,
    pub eq_color_mode: EqColorMode,
    pub font_preset: FontPreset,
    pub clock_font_preset: FontPreset,
    pub theme_style: ThemeStyle,
    pub snowfall_enabled: bool,
    pub language: UiLanguage,
    pub shelf_paths: Vec<String>,
    pub quick_apps: Vec<QuickAppEntry>,
}

pub fn default_quick_apps() -> Vec<QuickAppEntry> {
    let local_app = std::env::var_os("LOCALAPPDATA")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Local"));

    let everything_pf = PathBuf::from(r"C:\Program Files\Everything\Everything.exe");
    let everything_pf86 = PathBuf::from(r"C:\Program Files (x86)\Everything\Everything.exe");
    let everything_local = local_app.join("Programs").join("Everything").join("Everything.exe");
    let everything_path = if everything_pf.exists() {
        everything_pf
    } else if everything_pf86.exists() {
        everything_pf86
    } else if everything_local.exists() {
        everything_local
    } else {
        everything_pf
    };

    let google_exe = local_app
        .join("Google")
        .join("Google")
        .join("latest")
        .join("google.exe");
    let zapfast_exe = local_app.join("Programs").join("ZapFast").join("zapfast.exe");
    let spotifast_exe = local_app.join("Programs").join("Spotifast").join("spotifast.exe");

    vec![
        QuickAppEntry {
            id: "everything".into(),
            label: "Everything".into(),
            kind: QuickAppKind::Exe,
            target: everything_path.to_string_lossy().into_owned(),
            args: Vec::new(),
        },
        QuickAppEntry {
            id: "google".into(),
            label: "Google".into(),
            kind: QuickAppKind::ShortcutAltSpace,
            target: google_exe.to_string_lossy().into_owned(),
            args: Vec::new(),
        },
        QuickAppEntry {
            id: "gemini".into(),
            label: "Gemini".into(),
            kind: QuickAppKind::BraveUrl,
            target: "https://gemini.google.com/app".into(),
            args: Vec::new(),
        },
        QuickAppEntry {
            id: "chatgpt".into(),
            label: "ChatGPT".into(),
            kind: QuickAppKind::BraveUrl,
            target: "https://chatgpt.com/".into(),
            args: Vec::new(),
        },
        QuickAppEntry {
            id: "zapfast".into(),
            label: "ZapFast".into(),
            kind: QuickAppKind::Exe,
            target: zapfast_exe.to_string_lossy().into_owned(),
            args: Vec::new(),
        },
        QuickAppEntry {
            id: "spotifast".into(),
            label: "Spotifast".into(),
            kind: QuickAppKind::Exe,
            target: spotifast_exe.to_string_lossy().into_owned(),
            args: Vec::new(),
        },
        QuickAppEntry {
            id: "taskmgr".into(),
            label: "Task Mgr".into(),
            kind: QuickAppKind::Exe,
            target: std::env::var_os("WINDIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
                .join("System32")
                .join("Taskmgr.exe")
                .to_string_lossy()
                .into_owned(),
            args: Vec::new(),
        },
        QuickAppEntry {
            id: "screenshot".into(),
            label: "Capture".into(),
            kind: QuickAppKind::BuiltinScreenshot,
            target: "screenshot".into(),
            args: Vec::new(),
        },
    ]
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            monitor_device: None,
            dock_position: DockPosition::TopCenter,
            drag_locked: false,
            idle_show_clock: true,
            idle_show_seconds: false,
            compact_clock_cycle: true,
            auto_hide_fullscreen: true,
            user_hidden: false,
            focus_minutes: 25,
            eq_color_mode: EqColorMode::Silver,
            font_preset: FontPreset::Onest,
            clock_font_preset: FontPreset::Manrope,
            theme_style: ThemeStyle::Obsidian,
            snowfall_enabled: true,
            language: detect_windows_ui_language(),
            shelf_paths: Vec::new(),
            quick_apps: default_quick_apps(),
        }
    }
}

/// Returns the per-user writable application data directory (`%LOCALAPPDATA%\LightIsland`).
pub fn app_data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("LightIsland")
}

pub fn legacy_app_data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("IslandDanik")
}

fn raw_schema_version(path: &Path) -> Option<u32> {
    let raw = fs::read_to_string(path).ok()?;
    let trimmed = raw.trim_start_matches('\u{FEFF}');
    let val: serde_json::Value = serde_json::from_str(trimmed).ok()?;
    val.get("schema_version")?.as_u64().map(|v| v as u32)
}

pub fn load_config_with_migration(path: &Path, legacy_path: &Path) -> AppConfig {
    load_config_with_migration_info(path, legacy_path).0
}

pub fn load_config_with_migration_info(path: &Path, legacy_path: &Path) -> (AppConfig, u32) {
    let mut prev_ver_out = CONFIG_SCHEMA_VERSION;
    let mut cfg = if path.exists() {
        let prev_ver = raw_schema_version(path);
        prev_ver_out = prev_ver.unwrap_or(0);
        let loaded = load_config(path);
        if prev_ver.is_none_or(|v| v < CONFIG_SCHEMA_VERSION) {
            let _ = save_config(path, &loaded);
        }
        loaded
    } else if legacy_path.exists() {
        prev_ver_out = 0;
        let mut migrated = load_config(legacy_path);
        migrated.schema_version = CONFIG_SCHEMA_VERSION;
        let _ = save_config(path, &migrated);
        migrated
    } else {
        AppConfig::default()
    };
    if cfg.quick_apps.is_empty() {
        cfg.quick_apps = default_quick_apps();
    }
    (cfg, prev_ver_out)
}

/// Loads application settings from `path`, falling back to `AppConfig::default()` if missing or corrupt.
pub fn load_config(path: &Path) -> AppConfig {
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(err) => {
            if err.kind() != std::io::ErrorKind::NotFound {
                crate::logging::log_line(
                    "WARN",
                    &format!("failed to read config {:?}, using defaults: {}", path, err),
                );
            }
            return AppConfig::default();
        }
    };
    let raw = raw.trim_start_matches('\u{FEFF}');
    let mut cfg: AppConfig = match serde_json::from_str(raw) {
        Ok(parsed) => parsed,
        Err(err) => {
            let bak = path.with_extension("json.corrupt.bak");
            let _ = fs::copy(path, &bak);
            crate::logging::log_line(
                "WARN",
                &format!("failed to parse config {:?} (backed up to {:?}), using defaults: {}", path, bak, err),
            );
            return AppConfig::default();
        }
    };
    if cfg.schema_version < CONFIG_SCHEMA_VERSION {
        if cfg.schema_version < 3 {
            cfg.eq_color_mode = EqColorMode::Silver;
        }
        if cfg.schema_version < 5 {
            cfg.font_preset = FontPreset::Onest;
            cfg.clock_font_preset = FontPreset::Manrope;
            cfg.theme_style = ThemeStyle::Obsidian;
            cfg.snowfall_enabled = true;
            cfg.user_hidden = false;
        }
        if cfg.schema_version < 6 && serde_json::from_str::<serde_json::Value>(raw)
            .ok()
            .and_then(|v| v.get("language").cloned())
            .is_none()
        {
            cfg.language = detect_windows_ui_language();
        }
        cfg.schema_version = CONFIG_SCHEMA_VERSION;
    }
    cfg.focus_minutes = cfg.focus_minutes.clamp(1, 180);
    cfg
}

/// Atomically writes `cfg` as pretty JSON to `path` via a sibling `.json.tmp` file.
pub fn save_config(path: &Path, cfg: &AppConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create config directory {:?}: {}", parent, e))?;
    }
    let tmp_path = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("failed to serialize config: {}", e))?;

    let write_res = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(json.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp_path, path)?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("failed to write config {:?}: {}", path, err));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn legacy_config_without_schema_version_migrates_to_current_schema() {
        let dir = std::env::temp_dir().join("light_island_test_missing_schema_v5");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let legacy = dir.join("legacy.json");
        std::fs::write(&path, r#"{"focus_minutes": 40, "user_hidden": true}"#).unwrap();
        let cfg = load_config_with_migration(&path, &legacy);
        assert_eq!(cfg.schema_version, CONFIG_SCHEMA_VERSION);
        assert_eq!(cfg.focus_minutes, 40);
        assert!(!cfg.user_hidden);
        assert_eq!(cfg.theme_style, ThemeStyle::Obsidian);
        assert_eq!(cfg.font_preset, FontPreset::Onest);
        assert_eq!(cfg.clock_font_preset, FontPreset::Manrope);
        let persisted = std::fs::read_to_string(&path).unwrap();
        assert!(persisted.contains(&format!("\"schema_version\": {}", CONFIG_SCHEMA_VERSION)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    fn temp_test_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "islanddanik_test_{}_{}",
            name,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn roundtrip_atomic_save_and_load() {
        let dir = temp_test_dir("cfg_roundtrip");
        let path = dir.join("nested").join("settings.json");
        let cfg = AppConfig {
            monitor_device: Some("\\\\.\\DISPLAY1".to_string()),
            idle_show_clock: false,
            user_hidden: true,
            focus_minutes: 45,
            shelf_paths: vec!["C:\\test\\a.txt".to_string()],
            ..AppConfig::default()
        };

        save_config(&path, &cfg).expect("save_config should succeed");
        let loaded = load_config(&path);
        assert_eq!(loaded, cfg);
        assert!(!path.with_extension("json.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_json_falls_back_to_default() {
        let dir = temp_test_dir("cfg_corrupt");
        let path = dir.join("settings.json");
        std::fs::write(&path, "{not-valid-json").unwrap();
        let loaded = load_config(&path);
        assert_eq!(loaded, AppConfig::default());
        assert!(path.with_extension("json.corrupt.bak").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bom_prefixed_json_parses_cleanly() {
        let dir = temp_test_dir("cfg_bom");
        let path = dir.join("settings.json");
        std::fs::write(&path, "\u{FEFF}{\"auto_hide_fullscreen\": false}").unwrap();
        let loaded = load_config(&path);
        assert!(!loaded.auto_hide_fullscreen);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn quick_apps_seed_user_requested_tools_and_migration_works() {
        let apps = default_quick_apps();
        assert!(apps.len() >= 8);
        let ids: Vec<&str> = apps.iter().map(|a| a.id.as_str()).collect();
        for req in ["everything", "google", "gemini", "chatgpt", "zapfast", "spotifast", "taskmgr", "screenshot"] {
            assert!(ids.contains(&req), "missing default quick app {req}");
        }

        let dir = temp_test_dir("cfg_migrate");
        let new_path = dir.join("LightIsland").join("settings.json");
        let old_path = dir.join("IslandDanik").join("settings.json");
        let old_cfg = AppConfig {
            focus_minutes: 45,
            ..Default::default()
        };
        save_config(&old_path, &old_cfg).unwrap();

        let loaded = load_config_with_migration(&new_path, &old_path);
        assert_eq!(loaded.focus_minutes, 45);
        assert_eq!(loaded.dock_position, DockPosition::TopCenter);
        assert_eq!(loaded.eq_color_mode, EqColorMode::Silver);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn eq_color_mode_defaults_to_silver_and_roundtrips_variants() {
        let dir = temp_test_dir("cfg_eq_mode");
        let path = dir.join("settings.json");
        std::fs::write(&path, r#"{"focus_minutes": 30}"#).unwrap();
        let legacy = load_config(&path);
        assert_eq!(legacy.eq_color_mode, EqColorMode::Silver);

        let mut cfg = legacy;
        cfg.eq_color_mode = EqColorMode::Adaptive;
        save_config(&path, &cfg).unwrap();
        let reloaded = load_config(&path);
        assert_eq!(reloaded.eq_color_mode, EqColorMode::Adaptive);

        cfg.eq_color_mode = EqColorMode::Rgb;
        save_config(&path, &cfg).unwrap();
        assert_eq!(load_config(&path).eq_color_mode, EqColorMode::Rgb);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_v2_config_and_font_preset_migrate_cleanly() {
        let dir = temp_test_dir("cfg_v2_to_v5");
        let path = dir.join("settings.json");
        std::fs::write(
            &path,
            r#"{"schema_version":2,"monitor_device":"\\\\.\\DISPLAY2","dock_position":{"mode":"left"},"eq_color_mode":"adaptive","focus_minutes":50}"#,
        )
        .unwrap();
        let cfg = load_config(&path);
        assert_eq!(cfg.schema_version, CONFIG_SCHEMA_VERSION);
        assert_eq!(cfg.eq_color_mode, EqColorMode::Silver);
        assert_eq!(cfg.font_preset, FontPreset::Onest);
        assert_eq!(cfg.clock_font_preset, FontPreset::Manrope);
        assert_eq!(cfg.theme_style, ThemeStyle::Obsidian);
        assert!(cfg.snowfall_enabled);
        assert!(!cfg.user_hidden);
        assert_eq!(cfg.monitor_device.as_deref(), Some("\\\\.\\DISPLAY2"));
        assert_eq!(cfg.dock_position, DockPosition::Left);
        assert_eq!(cfg.focus_minutes, 50);

        // v4 config with Prism + hidden state upgrades cleanly to current defaults
        let v4_path = dir.join("v4_settings.json");
        std::fs::write(
            &v4_path,
            r#"{"schema_version":4,"user_hidden":true,"font_preset":"onest","theme_style":"prism","snowfall_enabled":true}"#,
        )
        .unwrap();
        let legacy_dummy = dir.join("nonexistent_legacy.json");
        let v4_migrated = load_config_with_migration(&v4_path, &legacy_dummy);
        assert_eq!(v4_migrated.schema_version, CONFIG_SCHEMA_VERSION);
        assert!(!v4_migrated.user_hidden);
        assert_eq!(v4_migrated.theme_style, ThemeStyle::Obsidian);
        assert_eq!(v4_migrated.clock_font_preset, FontPreset::Manrope);
        assert_eq!(v4_migrated.font_preset, FontPreset::Onest);
        assert!(v4_migrated.snowfall_enabled);
        // Verify upgraded config was persisted cleanly
        assert_eq!(raw_schema_version(&v4_path), Some(CONFIG_SCHEMA_VERSION));

        let mut mod_cfg = cfg;
        mod_cfg.font_preset = FontPreset::GolosText;
        mod_cfg.clock_font_preset = FontPreset::Geologica;
        mod_cfg.theme_style = ThemeStyle::Aurora;
        mod_cfg.snowfall_enabled = false;
        mod_cfg.eq_color_mode = EqColorMode::Rgb;
        save_config(&path, &mod_cfg).unwrap();
        let round = load_config(&path);
        assert_eq!(round.font_preset, FontPreset::GolosText);
        assert_eq!(round.clock_font_preset, FontPreset::Geologica);
        assert_eq!(round.theme_style, ThemeStyle::Aurora);
        assert!(!round.snowfall_enabled);
        assert_eq!(round.eq_color_mode, EqColorMode::Rgb);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v5_config_preserves_custom_fonts_and_eq_while_migrating_to_v6() {
        let dir = temp_test_dir("cfg_v5_to_v6");
        let path = dir.join("settings.json");
        let legacy = dir.join("legacy.json");
        std::fs::write(
            &path,
            r#"{"schema_version":5,"font_preset":"rubik","clock_font_preset":"golos_text","eq_color_mode":"adaptive","theme_style":"obsidian","snowfall_enabled":true}"#,
        )
        .unwrap();
        let (cfg, prev_ver) = load_config_with_migration_info(&path, &legacy);
        assert_eq!(prev_ver, 5);
        assert_eq!(cfg.schema_version, CONFIG_SCHEMA_VERSION);
        assert_eq!(cfg.font_preset, FontPreset::Rubik);
        assert_eq!(cfg.clock_font_preset, FontPreset::GolosText);
        assert_eq!(cfg.eq_color_mode, EqColorMode::Adaptive);
        assert!(matches!(cfg.language, UiLanguage::En | UiLanguage::Ru));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v6_config_migrates_to_v7_with_clock_cycle_enabled_by_default() {
        let dir = temp_test_dir("cfg_v6_to_v7");
        let path = dir.join("settings.json");
        let legacy = dir.join("legacy.json");
        std::fs::write(
            &path,
            r#"{"schema_version":6,"language":"ru","font_preset":"inter","clock_font_preset":"manrope","eq_color_mode":"silver","idle_show_clock":true}"#,
        )
        .unwrap();
        let (cfg, prev_ver) = load_config_with_migration_info(&path, &legacy);
        assert_eq!(prev_ver, 6);
        assert_eq!(cfg.schema_version, 7);
        assert_eq!(cfg.language, UiLanguage::Ru);
        assert_eq!(cfg.font_preset, FontPreset::Inter);
        assert!(cfg.compact_clock_cycle);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
