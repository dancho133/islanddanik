#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(err) = light_island::platform::window::run_overlay_app() {
        light_island::logging::log_line("ERROR", &err);
        eprintln!("Light Island error: {}", err);
    }
}
