use crate::config::DockPosition;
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

    pub fn host_bounds_for_dock(
        &self,
        dock: DockPosition,
        host_w_dip: f32,
        host_h_dip: f32,
    ) -> [i32; 4] {
        let s = self.scale();
        let mon_l = self.rect_px[0];
        let mon_t = self.rect_px[1];
        let mon_r = self.rect_px[2];
        let mon_b = self.rect_px[3];
        let mon_w = self.width_px().max(1);
        let mon_h = self.height_px().max(1);
        let w_px = (host_w_dip * s).round().max(1.0).min(mon_w as f32) as i32;
        let h_px = (host_h_dip * s).round().max(1.0).min(mon_h as f32) as i32;

        let work_l = self.work_px[0].max(mon_l);
        let work_t = self.work_px[1].max(mon_t);
        let work_r = self.work_px[2].min(mon_r);
        let work_b = self.work_px[3].min(mon_b);
        let work_w = (work_r - work_l).max(w_px);
        let work_h = (work_b - work_t).max(h_px);

        let (x_px, y_px) = match dock {
            DockPosition::TopCenter => (
                mon_l + (mon_w - w_px) / 2,
                mon_t,
            ),
            DockPosition::Bottom => (
                work_l + (work_w - w_px) / 2,
                work_b - h_px,
            ),
            DockPosition::Left => (
                work_l,
                work_t + (work_h - h_px) / 2,
            ),
            DockPosition::Right => (
                work_r - w_px,
                work_t + (work_h - h_px) / 2,
            ),
            DockPosition::Custom { x_frac, y_frac } => {
                let xf = x_frac.clamp(0.0, 1.0);
                let yf = y_frac.clamp(0.0, 1.0);
                let cx = mon_l + (xf * (mon_w as f32)).round() as i32;
                let cy = mon_t + (yf * (mon_h as f32)).round() as i32;
                let x = if xf < 0.25 {
                    cx - (84.0 * s).round() as i32
                } else if xf > 0.75 {
                    cx + (84.0 * s).round() as i32 - w_px
                } else {
                    cx - w_px / 2
                };
                let y = if yf > 0.55 {
                    cy + (28.0 * s).round() as i32 - h_px
                } else {
                    cy - (26.0 * s).round() as i32
                };
                (x, y)
            }
        };

        let clamped_x = x_px.clamp(mon_l, (mon_r - w_px).max(mon_l));
        let clamped_y = y_px.clamp(mon_t, (mon_b - h_px).max(mon_t));
        [clamped_x, clamped_y, w_px, h_px]
    }
}

/// Magnetic edge snapping when dropping the dragged pill at `center_px` on `mon`.
pub fn snap_dock_from_center(center_px: [i32; 2], mon: &MonitorInfo) -> DockPosition {
    let s = mon.scale();
    let mon_w = mon.width_px().max(1) as f32;
    let mon_h = mon.height_px().max(1) as f32;
    let cx = center_px[0];
    let cy = center_px[1];

    let snap_x_edge = (68.0 * s).round() as i32;
    let snap_top_y = (52.0 * s).round() as i32;
    let snap_top_cx = (72.0 * s).round() as i32;
    let snap_bottom_y = (64.0 * s).round() as i32;

    let work_b = mon.work_px[3].min(mon.rect_px[3]);
    let center_x = mon.rect_px[0] + mon.width_px() / 2;

    if (work_b - cy) <= snap_bottom_y || (mon.rect_px[3] - cy) <= snap_bottom_y {
        DockPosition::Bottom
    } else if (cy - mon.rect_px[1]) <= snap_top_y && (cx - center_x).abs() <= snap_top_cx {
        DockPosition::TopCenter
    } else if (cx - mon.rect_px[0]) <= snap_x_edge {
        DockPosition::Left
    } else if (mon.rect_px[2] - cx) <= snap_x_edge {
        DockPosition::Right
    } else {
        let x_frac = ((cx - mon.rect_px[0]) as f32 / mon_w).clamp(0.05, 0.95);
        let y_frac = ((cy - mon.rect_px[1]) as f32 / mon_h).clamp(0.03, 0.95);
        DockPosition::Custom { x_frac, y_frac }
    }
}

/// Magnetic edge snapping for dragged pills of any width/height (Idle, Compact, Split, Expanded).
pub fn snap_dock_from_drag(
    pill_bounds_px: [i32; 4],
    cursor_px: [i32; 2],
    mon: &MonitorInfo,
) -> DockPosition {
    let s = mon.scale();
    let mon_l = mon.rect_px[0];
    let mon_t = mon.rect_px[1];
    let mon_r = mon.rect_px[2];
    let mon_b = mon.rect_px[3];
    let mon_w = mon.width_px().max(1) as f32;
    let mon_h = mon.height_px().max(1) as f32;

    let [pl, pt, pr, pb] = pill_bounds_px;
    let pill_cx = (pl + pr) / 2;
    let pill_cy = (pt + pb) / 2;
    let center_x = mon_l + mon.width_px() / 2;
    let work_b = mon.work_px[3].min(mon_b);

    let edge_margin = (44.0 * s).round() as i32;
    let cursor_margin = (48.0 * s).round() as i32;
    let bottom_edge_margin = (28.0 * s).round() as i32;
    let snap_top_cx = (72.0 * s).round() as i32;

    if pb >= work_b - bottom_edge_margin
        || cursor_px[1] >= work_b - cursor_margin
        || (mon_b - pill_cy) <= (64.0 * s).round() as i32
    {
        DockPosition::Bottom
    } else if (pt - mon_t) <= edge_margin && (pill_cx - center_x).abs() <= snap_top_cx {
        DockPosition::TopCenter
    } else if (pl - mon_l) <= edge_margin || (cursor_px[0] - mon_l) <= cursor_margin {
        DockPosition::Left
    } else if (mon_r - pr) <= edge_margin || (mon_r - cursor_px[0]) <= cursor_margin {
        DockPosition::Right
    } else {
        let x_frac = ((pill_cx - mon_l) as f32 / mon_w).clamp(0.05, 0.95);
        let y_frac = ((pill_cy - mon_t) as f32 / mon_h).clamp(0.03, 0.95);
        DockPosition::Custom { x_frac, y_frac }
    }
}

/// Computes bounding `[left, top, right, bottom]` across all active physical monitors.
pub fn virtual_desktop_bounds(monitors: &[MonitorInfo]) -> [i32; 4] {
    let Some(first) = monitors.first() else {
        return [0, 0, 1920, 1080];
    };
    let mut out = first.rect_px;
    for m in monitors.iter().skip(1) {
        out[0] = out[0].min(m.rect_px[0]);
        out[1] = out[1].min(m.rect_px[1]);
        out[2] = out[2].max(m.rect_px[2]);
        out[3] = out[3].max(m.rect_px[3]);
    }
    out
}

/// Captures cursor offset inside the active pill in DPI-independent DIPs so cross-monitor DPI seams never jump.
pub fn compute_dip_grab_anchor(
    cursor_px: [i32; 2],
    host_origin_px: [i32; 2],
    pill_local_dip: [f32; 4],
    scale: f32,
) -> [f32; 2] {
    let s = scale.max(0.5);
    let pill_screen_l = (host_origin_px[0] as f32) + pill_local_dip[0] * s;
    let pill_screen_t = (host_origin_px[1] as f32) + pill_local_dip[1] * s;
    [
        ((cursor_px[0] as f32) - pill_screen_l) / s,
        ((cursor_px[1] as f32) - pill_screen_t) / s,
    ]
}

/// Resolves virtual-desktop clamped `(host_origin_px, pill_bounds_px)` at target scale while keeping cursor anchored.
pub fn resolve_drag_host_origin(
    cursor_px: [i32; 2],
    grab_from_pill_dip: [f32; 2],
    pill_local_dip: [f32; 4],
    scale: f32,
    clamp_bounds_px: [i32; 4],
) -> ([i32; 2], [i32; 4]) {
    let s = scale.max(0.5);
    let local_l_px = (pill_local_dip[0] * s).round() as i32;
    let local_t_px = (pill_local_dip[1] * s).round() as i32;
    let local_r_px = (pill_local_dip[2] * s).round() as i32;
    let local_b_px = (pill_local_dip[3] * s).round() as i32;
    let pill_w_px = (local_r_px - local_l_px).max(1);
    let pill_h_px = (local_b_px - local_t_px).max(1);

    let raw_pl = ((cursor_px[0] as f32) - grab_from_pill_dip[0] * s).round() as i32;
    let raw_pt = ((cursor_px[1] as f32) - grab_from_pill_dip[1] * s).round() as i32;
    let pad = 4;
    let min_pl = clamp_bounds_px[0] + pad;
    let max_pl = (clamp_bounds_px[2] - pad - pill_w_px).max(min_pl);
    let min_pt = clamp_bounds_px[1] + pad;
    let max_pt = (clamp_bounds_px[3] - pad - pill_h_px).max(min_pt);

    let pl = raw_pl.clamp(min_pl, max_pl);
    let pt = raw_pt.clamp(min_pt, max_pt);
    let host_x = pl - local_l_px;
    let host_y = pt - local_t_px;
    ([host_x, host_y], [pl, pt, pl + pill_w_px, pt + pill_h_px])
}

pub fn select_monitor_at_point(
    monitors: &[MonitorInfo],
    pt_px: [i32; 2],
) -> Option<&MonitorInfo> {
    monitors
        .iter()
        .find(|m| {
            pt_px[0] >= m.rect_px[0]
                && pt_px[0] < m.rect_px[2]
                && pt_px[1] >= m.rect_px[1]
                && pt_px[1] < m.rect_px[3]
        })
        .or_else(|| {
            monitors.iter().min_by_key(|m| {
                let cx = pt_px[0].clamp(m.rect_px[0], (m.rect_px[2] - 1).max(m.rect_px[0]));
                let cy = pt_px[1].clamp(m.rect_px[1], (m.rect_px[3] - 1).max(m.rect_px[1]));
                let dx = (pt_px[0] - cx) as i64;
                let dy = (pt_px[1] - cy) as i64;
                (dx * dx + dy * dy, !m.is_primary)
            })
        })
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

    #[test]
    fn dock_host_bounds_stay_on_monitor_and_magnetic_snap_detects_edges() {
        let mon = MonitorInfo {
            device_name: "\\\\.\\DISPLAY1".into(),
            rect_px: [0, 0, 1920, 1080],
            work_px: [0, 0, 1920, 1032],
            dpi: 120, // 1.25x
            is_primary: true,
        };
        let hw = 492.0_f32;
        let hh = 292.0_f32;
        for dock in [
            DockPosition::TopCenter,
            DockPosition::Bottom,
            DockPosition::Left,
            DockPosition::Right,
            DockPosition::Custom { x_frac: 0.99, y_frac: 0.99 },
        ] {
            let b = mon.host_bounds_for_dock(dock, hw, hh);
            assert!(b[0] >= mon.rect_px[0], "left clip for {:?}: {:?}", dock, b);
            assert!(b[1] >= mon.rect_px[1], "top clip for {:?}: {:?}", dock, b);
            assert!(b[0] + b[2] <= mon.rect_px[2], "right clip for {:?}: {:?}", dock, b);
            assert!(b[1] + b[3] <= mon.rect_px[3], "bottom clip for {:?}: {:?}", dock, b);
        }

        assert_eq!(snap_dock_from_center([960, 24], &mon), DockPosition::TopCenter);
        assert_eq!(snap_dock_from_center([40, 540], &mon), DockPosition::Left);
        assert_eq!(snap_dock_from_center([1885, 540], &mon), DockPosition::Right);
        assert_eq!(snap_dock_from_center([960, 1020], &mon), DockPosition::Bottom);
        assert!(matches!(snap_dock_from_center([500, 400], &mon), DockPosition::Custom { .. }));

        // Wide Expanded pill (~585x298 px at 1.25x) clamped near edges still snaps cleanly.
        assert_eq!(snap_dock_from_drag([668, 778, 1253, 1076], [960, 995], &mon), DockPosition::Bottom);
        assert_eq!(snap_dock_from_drag([4, 390, 589, 688], [60, 540], &mon), DockPosition::Left);
        assert_eq!(snap_dock_from_drag([1331, 390, 1916, 688], [1880, 540], &mon), DockPosition::Right);
        assert_eq!(snap_dock_from_drag([668, 10, 1253, 308], [960, 30], &mon), DockPosition::TopCenter);
    }

    #[test]
    fn virtual_desktop_and_dip_grab_preserve_anchor_across_dpi_change() {
        let mons = vec![
            MonitorInfo {
                device_name: "\\\\.\\DISPLAY2".into(),
                rect_px: [-1920, 0, 0, 1080],
                work_px: [-1920, 0, 0, 1080],
                dpi: 96, // 1.0x
                is_primary: false,
            },
            MonitorInfo {
                device_name: "\\\\.\\DISPLAY1".into(),
                rect_px: [0, 0, 3840, 2160],
                work_px: [0, 0, 3840, 2088],
                dpi: 144, // 1.5x
                is_primary: true,
            },
        ];
        assert_eq!(virtual_desktop_bounds(&mons), [-1920, 0, 3840, 2160]);

        let pill_dip = [224.0_f32, 8.0, 360.0, 42.0];
        let old_scale = 1.0_f32;
        let start_host_px = [-1400_i32, 0];
        let start_cursor_px = [-1108_i32, 25]; // 68 DIP right of pill_dip.left, 17 DIP below top
        let grab_dip = compute_dip_grab_anchor(start_cursor_px, start_host_px, pill_dip, old_scale);
        assert!((grab_dip[0] - 68.0).abs() < 1e-3);
        assert!((grab_dip[1] - 17.0).abs() < 1e-3);

        // Moving onto 1.5x display at [600, 40] must keep cursor anchored on same relative pill point
        let (new_host_px, new_pill_bounds_px) = resolve_drag_host_origin(
            [600, 40],
            grab_dip,
            pill_dip,
            1.5,
            virtual_desktop_bounds(&mons),
        );
        let rel_dip_x = (600.0 - (new_host_px[0] as f32 + pill_dip[0] * 1.5)) / 1.5;
        let rel_dip_y = (40.0 - (new_host_px[1] as f32 + pill_dip[1] * 1.5)) / 1.5;
        assert!((rel_dip_x - grab_dip[0]).abs() < 1.0, "rel_dip_x={rel_dip_x}");
        assert!((rel_dip_y - grab_dip[1]).abs() < 1.0, "rel_dip_y={rel_dip_y}");
        assert_eq!(new_pill_bounds_px[0], new_host_px[0] + (pill_dip[0] * 1.5).round() as i32);
    }

    #[test]
    fn select_monitor_at_point_picks_nearest_in_l_shaped_gap() {
        let mons = vec![
            MonitorInfo {
                device_name: "DISPLAY1".into(),
                rect_px: [0, 0, 1920, 1080],
                work_px: [0, 0, 1920, 1032],
                dpi: 96,
                is_primary: true,
            },
            MonitorInfo {
                device_name: "DISPLAY2".into(),
                rect_px: [1920, 400, 3840, 1480],
                work_px: [1920, 400, 3840, 1480],
                dpi: 96,
                is_primary: false,
            },
        ];
        // Cursor at (2500, 200) is above DISPLAY2's top edge (y=400), dx=0, dy=200 to DISPLAY2 vs dx=581 to DISPLAY1.
        let picked = select_monitor_at_point(&mons, [2500, 200]).unwrap();
        assert_eq!(picked.device_name, "DISPLAY2");
    }
}
