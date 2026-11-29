use std::mem::size_of;
use std::sync::Once;
use windows::core::BOOL;
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

static DPI_INIT: Once = Once::new();

/// Enables Per-Monitor DPI v2 awareness once per process. Safe to invoke multiple times.
pub fn enable_per_monitor_dpi_v2() {
    DPI_INIT.call_once(|| unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    });
}

/// Snapshot of one active physical display monitor in Win32 physical pixels and effective DPI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorInfo {
    pub device_name: String,
    pub rect_px: [i32; 4], // [left, top, right, bottom]
    pub work_px: [i32; 4],
    pub dpi: u32,
    pub is_primary: bool,
}

impl MonitorInfo {
    pub fn width_px(&self) -> i32 {
        (self.rect_px[2] - self.rect_px[0]).max(0)
    }

    pub fn height_px(&self) -> i32 {
        (self.rect_px[3] - self.rect_px[1]).max(0)
    }

    pub fn scale(&self) -> f32 {
        (self.dpi.max(48) as f32) / 96.0
    }

    /// Computes centered physical `(x_px, y_px, width_px, height_px)` for a DIP host rectangle.
    pub fn overlay_bounds_px(
        &self,
        win_w_dip: f32,
        win_h_dip: f32,
        top_margin_dip: f32,
    ) -> [i32; 4] {
        let s = self.scale();
        let w_px = (win_w_dip * s).round().max(1.0) as i32;
        let h_px = (win_h_dip * s).round().max(1.0) as i32;
        let top_px = (top_margin_dip * s).round() as i32;
        let x_px = self.rect_px[0] + (self.width_px() - w_px) / 2;
        let y_px = self.rect_px[1] + top_px;
        [x_px, y_px, w_px, h_px]
    }
}

/// Selects the configured monitor by Win32 device name, falling back to primary then first.
pub fn select_monitor<'a>(
    monitors: &'a [MonitorInfo],
    preferred_device: Option<&str>,
) -> Option<&'a MonitorInfo> {
    if let Some(pref) = preferred_device
        && let Some(found) = monitors.iter().find(|m| m.device_name == pref)
    {
        return Some(found);
    }
    monitors
        .iter()
        .find(|m| m.is_primary)
        .or_else(|| monitors.first())
}

unsafe extern "system" fn monitor_enum_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _lprc: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = unsafe { &mut *(lparam.0 as *mut Vec<MonitorInfo>) };
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if !unsafe { GetMonitorInfoW(hmon, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO) }
        .as_bool()
    {
        return BOOL(1);
    }

    let mut dpi_x: u32 = 96;
    let mut dpi_y: u32 = 96;
    if unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }.is_err()
        || dpi_x == 0
    {
        dpi_x = 96;
    }

    let end = info
        .szDevice
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(info.szDevice.len());
    let device_name = String::from_utf16_lossy(&info.szDevice[..end]);
    let r = info.monitorInfo.rcMonitor;
    let w = info.monitorInfo.rcWork;
    let is_primary = (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;

    list.push(MonitorInfo {
        device_name,
        rect_px: [r.left, r.top, r.right, r.bottom],
        work_px: [w.left, w.top, w.right, w.bottom],
        dpi: dpi_x,
        is_primary,
    });
    BOOL(1)
}

/// Enumerates active desktop monitors with `EnumDisplayMonitors` and `GetDpiForMonitor`.
pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    enable_per_monitor_dpi_v2();
    let mut list: Vec<MonitorInfo> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(monitor_enum_proc),
            LPARAM(&mut list as *mut Vec<MonitorInfo> as isize),
        );
    }
    list.sort_by(|a, b| {
        b.is_primary
            .cmp(&a.is_primary)
            .then_with(|| a.rect_px[0].cmp(&b.rect_px[0]))
            .then_with(|| a.rect_px[1].cmp(&b.rect_px[1]))
    });
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centers_overlay_at_125_percent_dpi_and_negative_secondary_origin() {
        let primary_125 = MonitorInfo {
            device_name: "\\\\.\\DISPLAY1".to_string(),
            rect_px: [0, 0, 1920, 1080],
            work_px: [0, 0, 1920, 1032],
            dpi: 120,
            is_primary: true,
        };
        assert!((primary_125.scale() - 1.25).abs() < 1e-4);
        // 480 DIP * 1.25 = 600 px -> x = (1920 - 600)/2 = 660; top_margin 8 DIP * 1.25 = 10 px
        let bounds = primary_125.overlay_bounds_px(480.0, 200.0, 8.0);
        assert_eq!(bounds, [660, 10, 600, 250]);

        let left_100 = MonitorInfo {
            device_name: "\\\\.\\DISPLAY2".to_string(),
            rect_px: [-1920, 0, 0, 1080],
            work_px: [-1920, 0, 0, 1080],
            dpi: 96,
            is_primary: false,
        };
        let bounds_left = left_100.overlay_bounds_px(480.0, 200.0, 8.0);
        assert_eq!(bounds_left, [-1200, 8, 480, 200]);
    }

    #[test]
    fn selects_preferred_or_falls_back_to_primary() {
        let mons = vec![
            MonitorInfo {
                device_name: "\\\\.\\DISPLAY2".to_string(),
                rect_px: [-1920, 0, 0, 1080],
                work_px: [-1920, 0, 0, 1080],
                dpi: 96,
                is_primary: false,
            },
            MonitorInfo {
                device_name: "\\\\.\\DISPLAY1".to_string(),
                rect_px: [0, 0, 1920, 1080],
                work_px: [0, 0, 1920, 1032],
                dpi: 120,
                is_primary: true,
            },
        ];
        assert_eq!(
            select_monitor(&mons, Some("\\\\.\\DISPLAY2")).unwrap().device_name,
            "\\\\.\\DISPLAY2"
        );
        assert_eq!(
            select_monitor(&mons, Some("\\\\.\\MISSING")).unwrap().device_name,
            "\\\\.\\DISPLAY1"
        );
        assert_eq!(select_monitor(&mons, None).unwrap().device_name, "\\\\.\\DISPLAY1");
    }

    #[test]
    fn enumerate_live_windows_monitors_finds_primary() {
        let mons = enumerate_monitors();
        if std::env::var_os("CI").is_some() && mons.is_empty() {
            return;
        }
        assert!(!mons.is_empty(), "expected at least one active monitor");
        assert!(mons.iter().any(|m| m.is_primary));
        assert!(mons.iter().all(|m| m.dpi >= 96 && m.width_px() > 0 && m.height_px() > 0));
    }
}
