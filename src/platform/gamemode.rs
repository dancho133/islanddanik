use crate::platform::monitors::MonitorInfo;
use crate::platform::{SENSOR_GAMEMODE, post_sensor_wake};
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_SYSTEM_FOREGROUND, GetClassNameW, GetForegroundWindow, GetWindowRect, IsIconic,
    IsWindowVisible, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

pub fn is_monitor_rect_match(fg_mon_rect: [i32; 4], target_rect: [i32; 4]) -> bool {
    fg_mon_rect == target_rect
}

pub fn is_rect_covering_monitor(win_rect: [i32; 4], mon_rect: [i32; 4], tol_px: i32) -> bool {
    win_rect[0] <= mon_rect[0] + tol_px
        && win_rect[1] <= mon_rect[1] + tol_px
        && win_rect[2] >= mon_rect[2] - tol_px
        && win_rect[3] >= mon_rect[3] - tol_px
        && (win_rect[2] - win_rect[0]) > 0
        && (win_rect[3] - win_rect[1]) > 0
}

pub fn should_ignore_shell_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "" | "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "LightIslandOverlay"
            | "LightIslandScreenshot"
            | "IslandDanikOverlay"
    )
}

/// Returns `true` when an exclusive D3D fullscreen app or borderless game covers `target`.
pub fn is_fullscreen_active(target: &MonitorInfo, self_hwnd: HWND) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg == self_hwnd {
            return false;
        }
        if !IsWindowVisible(fg).as_bool() || IsIconic(fg).as_bool() {
            return false;
        }

        let mut cls_buf = [0u16; 128];
        let len = GetClassNameW(fg, &mut cls_buf) as usize;
        let cls = String::from_utf16_lossy(&cls_buf[..len.min(cls_buf.len())]);
        if should_ignore_shell_class(&cls) {
            return false;
        }

        if let Ok(quns) = SHQueryUserNotificationState()
            && quns == QUNS_RUNNING_D3D_FULL_SCREEN
        {
            let fg_hmon = MonitorFromWindow(fg, MONITOR_DEFAULTTONULL);
            if !fg_hmon.is_invalid() {
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(fg_hmon, &mut mi).as_bool() {
                    let fg_rect = [
                        mi.rcMonitor.left,
                        mi.rcMonitor.top,
                        mi.rcMonitor.right,
                        mi.rcMonitor.bottom,
                    ];
                    return is_monitor_rect_match(fg_rect, target.rect_px);
                }
            }
            return false;
        }

        let mut rect = RECT::default();
        let dwm_ok = DwmGetWindowAttribute(
            fg,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut _,
            std::mem::size_of::<RECT>() as u32,
        )
        .is_ok();
        if !dwm_ok && GetWindowRect(fg, &mut rect).is_err() {
            return false;
        }

        is_rect_covering_monitor([rect.left, rect.top, rect.right, rect.bottom], target.rect_px, 2)
    }
}

static HOOK_NOTIFY_HWND: AtomicIsize = AtomicIsize::new(0);

unsafe extern "system" fn fg_winevent_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_obj: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    let target = HOOK_NOTIFY_HWND.load(Ordering::Relaxed);
    post_sensor_wake(target, SENSOR_GAMEMODE);
}

pub struct ForegroundHook {
    hook: HWINEVENTHOOK,
}

impl ForegroundHook {
    pub fn install(hwnd_raw: isize) -> Self {
        HOOK_NOTIFY_HWND.store(hwnd_raw, Ordering::Relaxed);
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(fg_winevent_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        Self { hook }
    }
}

impl Drop for ForegroundHook {
    fn drop(&mut self) {
        if !self.hook.is_invalid() {
            unsafe {
                let _ = UnhookWinEvent(self.hook);
            }
        }
        HOOK_NOTIFY_HWND.store(0, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_maximized_browser_from_borderless_fullscreen_game() {
        let mon = MonitorInfo {
            device_name: "\\\\.\\DISPLAY1".into(),
            rect_px: [0, 0, 1920, 1080],
            work_px: [0, 0, 1920, 1032],
            dpi: 120,
            is_primary: true,
        };
        assert!(!is_rect_covering_monitor([0, 0, 1920, 1032], mon.rect_px, 2));
        assert!(is_rect_covering_monitor([-1, 0, 1921, 1080], mon.rect_px, 2));
        assert!(should_ignore_shell_class("Progman"));
        assert!(should_ignore_shell_class("WorkerW"));
        assert!(should_ignore_shell_class("Shell_TrayWnd"));
        assert!(!should_ignore_shell_class("UnrealWindow"));
    }
}
