pub mod apps;
pub mod autostart;
pub mod gamemode;
pub mod monitors;
pub mod screenshot;
pub mod tray;
pub mod window;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_APP_SENSOR: u32 = WM_APP + 1;
pub const WM_APP_TRAY: u32 = WM_APP + 2;
pub const WM_APP_VSYNC: u32 = WM_APP + 3;
pub const WM_APP_SHELF_DROP: u32 = WM_APP + 4;
pub const WM_APP_SCREENSHOT_DONE: u32 = WM_APP + 5;
pub const WM_APP_SHELF_DRAG_OVER: u32 = WM_APP + 6;

pub const SENSOR_MEDIA: usize = 1;
pub const SENSOR_AUDIO: usize = 2;
pub const SENSOR_BATTERY: usize = 3;
pub const SENSOR_GAMEMODE: usize = 4;
pub const SENSOR_NOTIFICATION: usize = 5;
pub const SENSOR_SHELF: usize = 6;
pub const SENSOR_AUTOSTART: usize = 7;

/// Posts a lightweight notification from background sensor threads to the UI HWND without blocking.
pub fn post_sensor_wake(hwnd_raw: isize, sensor_id: usize) {
    if hwnd_raw != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd_raw as *mut core::ffi::c_void)),
                WM_APP_SENSOR,
                WPARAM(sensor_id),
                LPARAM(0),
            );
        }
    }
}
