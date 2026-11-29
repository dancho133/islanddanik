#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let local_app_data = islanddanik::config::app_data_dir();
    let _ = islanddanik::logging::init_logging(&local_app_data.join("logs"));
    let _cfg = islanddanik::config::load_config(&local_app_data.join("settings.json"));
}
