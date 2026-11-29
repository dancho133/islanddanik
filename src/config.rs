use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Current settings schema version.
pub const CONFIG_SCHEMA_VERSION: u32 = 1;

/// Persistent application settings stored under `%LOCALAPPDATA%\IslandDanik\settings.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub schema_version: u32,
    pub monitor_device: Option<String>,
    pub idle_show_clock: bool,
    pub user_hidden: bool,
    pub focus_minutes: u32,
    pub shelf_paths: Vec<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            monitor_device: None,
            idle_show_clock: true,
            user_hidden: false,
            focus_minutes: 25,
            shelf_paths: Vec::new(),
        }
    }
}

/// Returns the per-user writable application data directory (`%LOCALAPPDATA%\IslandDanik`).
pub fn app_data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("IslandDanik")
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
    let mut cfg: AppConfig = match serde_json::from_str(&raw) {
        Ok(parsed) => parsed,
        Err(err) => {
            crate::logging::log_line(
                "WARN",
                &format!("failed to parse config {:?}, using defaults: {}", path, err),
            );
            return AppConfig::default();
        }
    };
    if cfg.schema_version == 0 {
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
        let _ = std::fs::remove_dir_all(&dir);
    }
}
