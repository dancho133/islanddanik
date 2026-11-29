#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(err) = islanddanik::platform::window::run_overlay_app() {
        islanddanik::logging::log_line("ERROR", &err);
        eprintln!("IslandDanik error: {}", err);
    }
}
