use crate::config::{DockPosition, EqColorMode, QuickAppEntry, QuickAppKind};
use crate::platform::apps::{ExtractedIcon, extract_app_icon};
use crate::sensors::audio::{AppAudioSession, AudioSnapshot};
use crate::sensors::battery::DeviceBattery;
use crate::sensors::media::{CoverArt, MediaSnapshot};
use crate::sensors::notifications::ToastNotification;
use crate::services::arbiter::{Arbiter, IslandTab, IslandVisualState};
use crate::services::clipboard::ClipEntry;
use crate::services::notes::NoteItem;
use crate::services::shelf::ShelfItem;
use crate::services::timer::{FocusPhase, FocusTimer, TimerMode, format_duration};
use crate::ui::fonts::{AlignX, FontRole, FontSystem};
use crate::ui::icons::{IconId, PathCmd, ShapePrim, parse_svg_path};
use crate::ui::icons_data::icon_shapes;
use std::collections::HashMap;
use std::mem::size_of;
use tiny_skia::{
    Color, FillRule, Paint, Path, PathBuilder, Pixmap, PixmapMut, SpreadMode, Stroke, Transform,
};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
    HBITMAP, HDC, HGDIOBJ, ReleaseDC, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};

pub const HOST_W_DIP: f32 = 516.0;
pub const HOST_H_DIP: f32 = 308.0;
pub const TOP_MARGIN_DIP: f32 = 8.0;
pub const SPLIT_GAP_DIP: f32 = 12.0;

pub const EXPANDED_W_DIP: f32 = 472.0;
pub const EXPANDED_H_DIP: f32 = 264.0;
pub const EXPANDED_R_DIP: f32 = 38.0;
pub const SEEK_X_DIP: f32 = 22.0;
pub const SEEK_W_DIP: f32 = 428.0;
pub const VOL_X_DIP: f32 = 336.0;
pub const VOL_W_DIP: f32 = 96.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DipRect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl DipRect {
    pub fn from_xywh(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        }
    }

    pub fn width(self) -> f32 {
        (self.right - self.left).max(0.0)
    }

    pub fn height(self) -> f32 {
        (self.bottom - self.top).max(0.0)
    }

    pub fn center_x(self) -> f32 {
        (self.left + self.right) * 0.5
    }

    pub fn center_y(self) -> f32 {
        (self.top + self.bottom) * 0.5
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }

    pub fn overlaps(self, other: Self) -> bool {
        self.left < other.right
            && self.right > other.left
            && self.top < other.bottom
            && self.bottom > other.top
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PillLayout {
    pub rects: Vec<DipRect>,
    pub radius_dip: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitTarget {
    PillBody,
    Tab(IslandTab),
    Collapse,
    HideOverlay,
    PinToggle,
    CycleMonitor,
    ScreenshotTrigger,
    DismissMedia,
    DismissNotification,
    PrevTrack,
    PlayPause,
    NextTrack,
    SeekBar,
    VolumeMute,
    VolumeBar,
    ToggleMixer,
    AppVolSlider(u32),
    AppVolMute(u32),
    RefreshDevices,
    TimerModeToggle,
    TimerAdjust(i32),
    TimerToggle,
    TimerReset,
    TimerPreset(u32),
    ShelfOpen(usize),
    ShelfRemove(usize),
    ShelfClear,
    QuickApp(usize),
    NoteInputFocus,
    NoteAddSubmit,
    NoteToggle(usize),
    NoteDelete(usize),
    ClipCopy(usize),
    ClipClear,
    SetDock(u8),
    ToggleDragLock,
    ToggleIdleClock,
    ToggleIdleSeconds,
    ToggleAutoHide,
    ToggleAutostart,
    ToggleEqColor,
    ResetPosition,
}

#[derive(Debug, Clone, Copy)]
pub struct HitRegion {
    pub rect: DipRect,
    pub target: HitTarget,
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smoothstep(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

pub fn anchor_rect_in_host(
    w: f32,
    h: f32,
    dock: DockPosition,
    host_w_dip: f32,
    host_h_dip: f32,
) -> DipRect {
    let (x, y) = match dock {
        DockPosition::TopCenter => ((host_w_dip - w) * 0.5, TOP_MARGIN_DIP),
        DockPosition::Bottom => ((host_w_dip - w) * 0.5, host_h_dip - 14.0 - h),
        DockPosition::Left => (12.0, (host_h_dip - h) * 0.5),
        DockPosition::Right => (host_w_dip - 12.0 - w, (host_h_dip - h) * 0.5),
        DockPosition::Custom { x_frac, y_frac } => {
            let x = if x_frac < 0.25 {
                12.0
            } else if x_frac > 0.75 {
                host_w_dip - 12.0 - w
            } else {
                (host_w_dip - w) * 0.5
            };
            let y = if y_frac > 0.55 {
                host_h_dip - 14.0 - h
            } else {
                TOP_MARGIN_DIP
            };
            (x, y)
        }
    };
    DipRect::from_xywh(
        x.clamp(4.0, (host_w_dip - w - 4.0).max(4.0)),
        y.clamp(4.0, (host_h_dip - h - 4.0).max(4.0)),
        w,
        h,
    )
}

pub fn compute_target_rect(
    state: IslandVisualState,
    dock: DockPosition,
    host_w_dip: f32,
    host_h_dip: f32,
) -> (DipRect, f32) {
    let (w, h, r) = match state {
        IslandVisualState::Hidden => (0.0, 0.0, 0.0),
        IslandVisualState::Idle => (136.0, 34.0, 17.0),
        IslandVisualState::Compact => (256.0, 36.0, 18.0),
        IslandVisualState::Split => (334.0, 36.0, 18.0),
        IslandVisualState::VolumeHud => (276.0, 42.0, 21.0),
        IslandVisualState::Notification => (348.0, 48.0, 24.0),
        IslandVisualState::Expanded => (EXPANDED_W_DIP, EXPANDED_H_DIP, EXPANDED_R_DIP),
    };
    if w <= 0.0 {
        return (DipRect::from_xywh(host_w_dip * 0.5, TOP_MARGIN_DIP, 0.0, 0.0), 0.0);
    }
    (anchor_rect_in_host(w, h, dock, host_w_dip, host_h_dip), r)
}

/// Computes layout for backwards-compatible tests and deterministic layout snapshots.
pub fn compute_pill_layout(
    state: IslandVisualState,
    expand_t: f32,
    split_t: f32,
    host_w_dip: f32,
) -> PillLayout {
    let t_exp = expand_t.clamp(0.0, 1.15);
    if state == IslandVisualState::Split && t_exp < 0.08 {
        let gap = lerp(0.0, SPLIT_GAP_DIP, split_t.clamp(0.0, 1.0));
        let main_w = 236.0_f32;
        let badge_w = 82.0_f32;
        let total_w = main_w + gap + badge_w;
        let x0 = (host_w_dip - total_w) * 0.5;
        return PillLayout {
            rects: vec![
                DipRect::from_xywh(x0, TOP_MARGIN_DIP, main_w, 36.0),
                DipRect::from_xywh(x0 + main_w + gap, TOP_MARGIN_DIP, badge_w, 36.0),
            ],
            radius_dip: 18.0,
        };
    }

    let (base, base_r) = compute_target_rect(state, DockPosition::TopCenter, host_w_dip, HOST_H_DIP);
    if t_exp <= 0.001 && state != IslandVisualState::Expanded {
        return PillLayout {
            rects: if base.width() > 0.0 { vec![base] } else { Vec::new() },
            radius_dip: base_r,
        };
    }

    let (exp_r, exp_rad) = compute_target_rect(
        IslandVisualState::Expanded,
        DockPosition::TopCenter,
        host_w_dip,
        HOST_H_DIP,
    );
    let w = lerp(base.width().max(136.0), exp_r.width(), t_exp);
    let h = lerp(base.height().max(34.0), exp_r.height(), t_exp);
    let r = lerp(base_r.max(17.0), exp_rad, t_exp).clamp(16.0, 40.0);
    let x = (host_w_dip - w) * 0.5;
    PillLayout {
        rects: vec![DipRect::from_xywh(x, TOP_MARGIN_DIP, w, h)],
        radius_dip: r,
    }
}

pub fn compute_docked_layout(
    arbiter: &Arbiter,
    state: IslandVisualState,
    dock: DockPosition,
    host_w_dip: f32,
    host_h_dip: f32,
) -> PillLayout {
    if state == IslandVisualState::Hidden {
        return PillLayout {
            rects: Vec::new(),
            radius_dip: 0.0,
        };
    }

    let x = arbiter.geom_x.value;
    let y = arbiter.geom_y.value;
    let w = arbiter.geom_w.value.max(40.0);
    let h = arbiter.geom_h.value.max(24.0);
    let r = arbiter.geom_r.value.clamp(12.0, 42.0);

    if state == IslandVisualState::Split && arbiter.expand_spring.value < 0.08 && arbiter.split_spring.value > 0.02 {
        let gap = lerp(0.0, SPLIT_GAP_DIP, arbiter.split_spring.value.clamp(0.0, 1.0));
        let main_w = (w - gap) * 0.73;
        let badge_w = (w - gap - main_w).max(58.0);
        let rects = match dock {
            DockPosition::Right => vec![
                DipRect::from_xywh(x + badge_w + gap, y, main_w, h),
                DipRect::from_xywh(x, y, badge_w, h),
            ],
            _ => vec![
                DipRect::from_xywh(x, y, main_w, h),
                DipRect::from_xywh(x + main_w + gap, y, badge_w, h),
            ],
        };
        return PillLayout { rects, radius_dip: r.min(18.0) };
    }

    let _ = (host_w_dip, host_h_dip);
    PillLayout {
        rects: vec![DipRect::from_xywh(x, y, w, h)],
        radius_dip: r,
    }
}

pub fn expanded_hit_regions(
    pill: DipRect,
    tab: IslandTab,
    shelf_count: usize,
    quick_apps_len: usize,
    notes_len: usize,
    clips_len: usize,
    mixer_open: bool,
    app_sessions_len: usize,
    vol_expand_t: f32,
) -> Vec<HitRegion> {
    let x0 = pill.left;
    let y0 = pill.top;
    let mut regions = Vec::new();

    // Header Left: 6 SF Icon Tabs (28x26, gap 5 -> 18..211)
    for (i, t) in [
        IslandTab::Home,
        IslandTab::NowPlaying,
        IslandTab::Devices,
        IslandTab::Focus,
        IslandTab::Shelf,
        IslandTab::Notes,
    ]
    .iter()
    .enumerate()
    {
        regions.push(HitRegion {
            rect: DipRect::from_xywh(x0 + 18.0 + (i as f32) * 33.0, y0 + 12.0, 28.0, 26.0),
            target: HitTarget::Tab(*t),
        });
    }

    // Header Right: Screenshot, Display, Pin, Settings, Hide/Close (26x26, gap 5 -> 300..450)
    for (i, tgt) in [
        HitTarget::ScreenshotTrigger,
        HitTarget::CycleMonitor,
        HitTarget::PinToggle,
        HitTarget::Tab(IslandTab::Settings),
        HitTarget::HideOverlay,
    ]
    .iter()
    .enumerate()
    {
        regions.push(HitRegion {
            rect: DipRect::from_xywh(x0 + 300.0 + (i as f32) * 31.0, y0 + 12.0, 26.0, 26.0),
            target: *tgt,
        });
    }

    match tab {
        IslandTab::Home => {
            // Live Status Chip on right of Hero Clock
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 258.0, y0 + 50.0, 194.0, 46.0),
                target: HitTarget::Tab(IslandTab::NowPlaying),
            });
            // 2x4 Quick Apps Grid (104x64, gap 8)
            for i in 0..quick_apps_len.min(8) {
                let col = (i % 4) as f32;
                let row = (i / 4) as f32;
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(
                        x0 + 18.0 + col * 112.0,
                        y0 + 110.0 + row * 72.0,
                        104.0,
                        64.0,
                    ),
                    target: HitTarget::QuickApp(i),
                });
            }
        }
        IslandTab::NowPlaying => {
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 380.0, y0 + 52.0, 38.0, 34.0),
                target: HitTarget::ToggleEqColor,
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 424.0, y0 + 54.0, 26.0, 26.0),
                target: HitTarget::DismissMedia,
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + SEEK_X_DIP, y0 + 120.0, SEEK_W_DIP, 18.0),
                target: HitTarget::SeekBar,
            });

            if mixer_open {
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 382.0, y0 + 154.0, 68.0, 22.0),
                    target: HitTarget::ToggleMixer,
                });
                for i in 0..app_sessions_len.min(3) {
                    let ry = y0 + 182.0 + (i as f32) * 24.0;
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 20.0, ry, 24.0, 20.0),
                        target: HitTarget::AppVolMute(i as u32),
                    });
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 162.0, ry, 246.0, 20.0),
                        target: HitTarget::AppVolSlider(i as u32),
                    });
                }
            } else {
                // Devices pill + Mixer button on left
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 22.0, y0 + 174.0, 72.0, 34.0),
                    target: HitTarget::Tab(IslandTab::Devices),
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 100.0, y0 + 174.0, 34.0, 34.0),
                    target: HitTarget::ToggleMixer,
                });
                // Center Transport
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 170.0, y0 + 172.0, 36.0, 36.0),
                    target: HitTarget::PrevTrack,
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 214.0, y0 + 168.0, 44.0, 44.0),
                    target: HitTarget::PlayPause,
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 266.0, y0 + 172.0, 36.0, 36.0),
                    target: HitTarget::NextTrack,
                });
                // Right Expanding Volume Capsule (anchored at right edge x0 + 450)
                let cap_w = lerp(42.0, 138.0, vol_expand_t.clamp(0.0, 1.0));
                let cap_x = x0 + 450.0 - cap_w;
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(cap_x, y0 + 172.0, 34.0, 36.0),
                    target: HitTarget::VolumeMute,
                });
                if vol_expand_t > 0.20 && cap_w > 60.0 {
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(cap_x + 36.0, y0 + 174.0, (cap_w - 42.0).max(20.0), 32.0),
                        target: HitTarget::VolumeBar,
                    });
                }
            }
        }
        IslandTab::Devices => {
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 384.0, y0 + 52.0, 68.0, 24.0),
                target: HitTarget::RefreshDevices,
            });
        }
        IslandTab::Focus => {
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 210.0, y0 + 54.0, 242.0, 32.0),
                target: HitTarget::TimerModeToggle,
            });
            for (i, &mins) in [5u32, 15, 25, 45].iter().enumerate() {
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 210.0 + (i as f32) * 62.0, y0 + 96.0, 56.0, 32.0),
                    target: HitTarget::TimerPreset(mins),
                });
            }
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 210.0, y0 + 136.0, 117.0, 30.0),
                target: HitTarget::TimerAdjust(-1),
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 335.0, y0 + 136.0, 117.0, 30.0),
                target: HitTarget::TimerAdjust(1),
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 210.0, y0 + 180.0, 152.0, 42.0),
                target: HitTarget::TimerToggle,
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 370.0, y0 + 180.0, 82.0, 42.0),
                target: HitTarget::TimerReset,
            });
        }
        IslandTab::Shelf => {
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 384.0, y0 + 52.0, 68.0, 24.0),
                target: HitTarget::ShelfClear,
            });
            for i in 0..shelf_count.min(5) {
                let ry = y0 + 86.0 + (i as f32) * 32.0;
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 18.0, ry, 400.0, 28.0),
                    target: HitTarget::ShelfOpen(i),
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 424.0, ry, 28.0, 28.0),
                    target: HitTarget::ShelfRemove(i),
                });
            }
        }
        IslandTab::Notes => {
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 18.0, y0 + 54.0, 200.0, 32.0),
                target: HitTarget::NoteInputFocus,
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 222.0, y0 + 54.0, 32.0, 32.0),
                target: HitTarget::NoteAddSubmit,
            });
            for i in 0..notes_len.min(4) {
                let ry = y0 + 94.0 + (i as f32) * 38.0;
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 18.0, ry, 204.0, 32.0),
                    target: HitTarget::NoteToggle(i),
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 226.0, ry, 28.0, 32.0),
                    target: HitTarget::NoteDelete(i),
                });
            }
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 404.0, y0 + 54.0, 48.0, 24.0),
                target: HitTarget::ClipClear,
            });
            for i in 0..clips_len.min(4) {
                let ry = y0 + 88.0 + (i as f32) * 40.0;
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 266.0, ry, 186.0, 34.0),
                    target: HitTarget::ClipCopy(i),
                });
            }
        }
        IslandTab::Settings => {
            for i in 0..4u8 {
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 18.0 + (i as f32) * 80.0, y0 + 70.0, 74.0, 28.0),
                    target: HitTarget::SetDock(i),
                });
            }
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 342.0, y0 + 70.0, 110.0, 28.0),
                target: HitTarget::ResetPosition,
            });

            let toggles = [
                HitTarget::ToggleDragLock,
                HitTarget::ToggleIdleClock,
                HitTarget::ToggleIdleSeconds,
                HitTarget::ToggleAutoHide,
                HitTarget::ToggleAutostart,
                HitTarget::ToggleEqColor,
            ];
            for (idx, tgt) in toggles.iter().enumerate() {
                let col = (idx % 2) as f32;
                let row = (idx / 2) as f32;
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(
                        x0 + 18.0 + col * 221.0,
                        y0 + 106.0 + row * 35.0,
                        213.0,
                        30.0,
                    ),
                    target: *tgt,
                });
            }
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 18.0, y0 + 211.0, 434.0, 30.0),
                target: HitTarget::CycleMonitor,
            });
        }
    }

    regions
}

#[allow(clippy::too_many_arguments)]
pub fn hit_test(
    x_dip: f32,
    y_dip: f32,
    state: IslandVisualState,
    layout: &PillLayout,
    tab: IslandTab,
    shelf_count: usize,
    quick_apps_len: usize,
    notes_len: usize,
    clips_len: usize,
    mixer_open: bool,
    app_sessions_len: usize,
    vol_expand_t: f32,
) -> Option<HitTarget> {
    if state == IslandVisualState::Expanded
        && let Some(&pill) = layout.rects.first()
    {
        if pill.width() < EXPANDED_W_DIP - 48.0 || pill.height() < EXPANDED_H_DIP - 24.0 {
            return pill.contains(x_dip, y_dip).then_some(HitTarget::PillBody);
        }
        for r in expanded_hit_regions(
            pill,
            tab,
            shelf_count,
            quick_apps_len,
            notes_len,
            clips_len,
            mixer_open,
            app_sessions_len,
            vol_expand_t,
        ) {
            if r.rect.contains(x_dip, y_dip) {
                return Some(r.target);
            }
        }
        if pill.contains(x_dip, y_dip) {
            return Some(HitTarget::PillBody);
        }
        return None;
    }
    if state == IslandVisualState::Notification
        && let Some(&pill) = layout.rects.first()
    {
        let dis = DipRect::from_xywh(pill.right - 34.0, pill.center_y() - 12.0, 24.0, 24.0);
        if dis.contains(x_dip, y_dip) {
            return Some(HitTarget::DismissNotification);
        }
    }
    if state == IslandVisualState::VolumeHud
        && let Some(&pill) = layout.rects.first()
    {
        let mute_r = DipRect::from_xywh(pill.left + 8.0, pill.top + 4.0, 32.0, pill.height() - 8.0);
        if mute_r.contains(x_dip, y_dip) {
            return Some(HitTarget::VolumeMute);
        }
        let bar_r = DipRect::from_xywh(pill.left + 40.0, pill.top + 4.0, (pill.width() - 84.0).max(40.0), pill.height() - 8.0);
        if bar_r.contains(x_dip, y_dip) {
            return Some(HitTarget::VolumeBar);
        }
    }
    if layout.rects.iter().any(|r| r.contains(x_dip, y_dip)) {
        Some(HitTarget::PillBody)
    } else {
        None
    }
}

pub struct RenderFrameData<'a> {
    pub visual_state: IslandVisualState,
    pub layout: &'a PillLayout,
    pub expand_t: f32,
    pub vol_expand_t: f32,
    pub vol_level_t: f32,
    pub vol_waves: [f32; 3],
    pub active_tab: IslandTab,
    pub dock_position: DockPosition,
    pub drag_locked: bool,
    pub pinned: bool,
    pub snap_preview: Option<DockPosition>,
    pub idle_show_clock: bool,
    pub idle_show_seconds: bool,
    pub auto_hide_fullscreen: bool,
    pub autostart_enabled: bool,
    pub monitor_label: &'a str,
    pub clock_hh_mm: &'a str,
    pub clock_ss: &'a str,
    pub date_label: &'a str,
    pub media: &'a MediaSnapshot,
    pub media_visible: bool,
    pub eq_bands: [f32; 6],
    pub eq_color_mode: EqColorMode,
    pub audio: &'a AudioSnapshot,
    pub app_sessions: &'a [AppAudioSession],
    pub mixer_open: bool,
    pub batteries: &'a [DeviceBattery],
    pub focus: &'a FocusTimer,
    pub shelf: &'a [ShelfItem],
    pub shelf_drag_over: bool,
    pub quick_apps: &'a [QuickAppEntry],
    pub notes: &'a [NoteItem],
    pub note_draft: &'a str,
    pub note_input_focused: bool,
    pub clips: &'a [ClipEntry],
    pub notification: Option<&'a ToastNotification>,
    pub toast_msg: Option<&'a str>,
    pub now_ms: u64,
    pub hover_target: Option<HitTarget>,
}

struct GdiDibSurface {
    mem_dc: HDC,
    dib_bmp: HBITMAP,
    old_obj: HGDIOBJ,
    bits_ptr: *mut u8,
    width_px: u32,
    height_px: u32,
}

impl GdiDibSurface {
    fn alloc_dib(mem_dc: HDC, w: u32, h: u32) -> Result<(HBITMAP, HGDIOBJ, *mut u8), String> {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w.max(1) as i32,
                biHeight: -(h.max(1) as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bmp = unsafe { CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }
            .map_err(|e| format!("CreateDIBSection failed: {}", e))?;
        let old = unsafe { SelectObject(mem_dc, HGDIOBJ(bmp.0)) };
        Ok((bmp, old, bits as *mut u8))
    }

    fn new(width_px: u32, height_px: u32) -> Result<Self, String> {
        unsafe {
            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            let _ = ReleaseDC(None, screen_dc);
            if mem_dc.is_invalid() {
                return Err("CreateCompatibleDC failed".into());
            }
            let w = width_px.max(1);
            let h = height_px.max(1);
            match Self::alloc_dib(mem_dc, w, h) {
                Ok((dib_bmp, old_obj, bits_ptr)) => Ok(Self {
                    mem_dc,
                    dib_bmp,
                    old_obj,
                    bits_ptr,
                    width_px: w,
                    height_px: h,
                }),
                Err(e) => {
                    let _ = DeleteDC(mem_dc);
                    Err(e)
                }
            }
        }
    }

    fn resize(&mut self, width_px: u32, height_px: u32) -> Result<(), String> {
        let w = width_px.max(1);
        let h = height_px.max(1);
        if w == self.width_px && h == self.height_px {
            return Ok(());
        }
        let (new_bmp, _, new_bits) = Self::alloc_dib(self.mem_dc, w, h)?;
        unsafe {
            let _ = DeleteObject(self.dib_bmp.into());
        }
        self.dib_bmp = new_bmp;
        self.bits_ptr = new_bits;
        self.width_px = w;
        self.height_px = h;
        Ok(())
    }
}

impl Drop for GdiDibSurface {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.mem_dc, self.old_obj);
            let _ = DeleteObject(self.dib_bmp.into());
            let _ = DeleteDC(self.mem_dc);
        }
    }
}

fn sk_rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_rgba8(r, g, b, (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn rounded_rect_path(rect: DipRect, r_in: f32) -> Option<Path> {
    let w = rect.width();
    let h = rect.height();
    if w <= 0.1 || h <= 0.1 {
        return None;
    }
    let r = r_in.clamp(0.0, (w * 0.5).min(h * 0.5));
    let mut pb = PathBuilder::new();
    if r <= 0.2 {
        pb.move_to(rect.left, rect.top);
        pb.line_to(rect.right, rect.top);
        pb.line_to(rect.right, rect.bottom);
        pb.line_to(rect.left, rect.bottom);
        pb.close();
        return pb.finish();
    }
    // Smooth continuous squircle approximation
    let k = 0.55228475_f32 * r;
    let (l, t, ri, b) = (rect.left, rect.top, rect.right, rect.bottom);
    pb.move_to(l + r, t);
    pb.line_to(ri - r, t);
    pb.cubic_to(ri - r + k, t, ri, t + r - k, ri, t + r);
    pb.line_to(ri, b - r);
    pb.cubic_to(ri, b - r + k, ri - r + k, b, ri - r, b);
    pb.line_to(l + r, b);
    pb.cubic_to(l + r - k, b, l, b - r + k, l, b - r);
    pb.line_to(l, t + r);
    pb.cubic_to(l, t + r - k, l + r - k, t, l + r, t);
    pb.close();
    pb.finish()
}

fn cmds_to_sk_path(cmds: &[PathCmd]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    for cmd in cmds {
        match *cmd {
            PathCmd::MoveTo(x, y) => pb.move_to(x, y),
            PathCmd::LineTo(x, y) => pb.line_to(x, y),
            PathCmd::CubicTo { x1, y1, x2, y2, x, y } => pb.cubic_to(x1, y1, x2, y2, x, y),
            PathCmd::Close => pb.close(),
        }
    }
    pb.finish()
}

fn build_pixmap_from_rgba(w: u32, h: u32, rgba_premul: &[u8]) -> Option<Pixmap> {
    if w == 0 || h == 0 || rgba_premul.len() != (w as usize * h as usize * 4) {
        return None;
    }
    Pixmap::from_vec(
        rgba_premul.to_vec(),
        tiny_skia::IntSize::from_wh(w, h)?,
    )
}

fn bgra_to_rgba_pixmap(w: u32, h: u32, bgra_premul: &[u8]) -> Option<Pixmap> {
    if w == 0 || h == 0 || bgra_premul.len() != (w as usize * h as usize * 4) {
        return None;
    }
    let mut rgba = Vec::with_capacity(bgra_premul.len());
    for px in bgra_premul.chunks_exact(4) {
        rgba.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
    }
    Pixmap::from_vec(rgba, tiny_skia::IntSize::from_wh(w, h)?)
}

fn blend_alpha_mask_into_pixmap(
    pixmap: &mut PixmapMut<'_>,
    alpha_buf: &[u8],
    buf_w: u32,
    buf_h: u32,
    dst_x: i32,
    dst_y: i32,
    clip_px: [i32; 4],
    r: u8,
    g: u8,
    b: u8,
    color_alpha: f32,
) {
    let pm_w = pixmap.width() as i32;
    let pm_h = pixmap.height() as i32;
    let x_min = dst_x.max(clip_px[0]).max(0);
    let y_min = dst_y.max(clip_px[1]).max(0);
    let x_max = (dst_x + buf_w as i32).min(clip_px[2]).min(pm_w);
    let y_max = (dst_y + buf_h as i32).min(clip_px[3]).min(pm_h);
    if x_min >= x_max || y_min >= y_max {
        return;
    }

    let ca = (color_alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    if ca == 0 {
        return;
    }
    let data = pixmap.data_mut();
    let stride = (pm_w as usize) * 4;
    for y in y_min..y_max {
        let sy = (y - dst_y) as usize;
        let src_row = sy * (buf_w as usize);
        let dst_row = (y as usize) * stride;
        for x in x_min..x_max {
            let sx = (x - dst_x) as usize;
            let cov = alpha_buf[src_row + sx] as u32;
            if cov == 0 {
                continue;
            }
            let a = (cov * ca + 127) / 255;
            if a == 0 {
                continue;
            }
            let sr = (r as u32 * a + 127) / 255;
            let sg = (g as u32 * a + 127) / 255;
            let sb = (b as u32 * a + 127) / 255;
            let inv = 255 - a;
            let off = dst_row + (x as usize) * 4;
            data[off] = (sr + (data[off] as u32 * inv + 127) / 255).min(255) as u8;
            data[off + 1] = (sg + (data[off + 1] as u32 * inv + 127) / 255).min(255) as u8;
            data[off + 2] = (sb + (data[off + 2] as u32 * inv + 127) / 255).min(255) as u8;
            data[off + 3] = (a + (data[off + 3] as u32 * inv + 127) / 255).min(255) as u8;
        }
    }
}

enum CachedIconPrim {
    Path {
        path: Path,
        fill_opacity: Option<f32>,
        stroke_opacity: Option<f32>,
        stroke_width: f32,
        round: bool,
    },
    Rect {
        path: Path,
        fill_opacity: Option<f32>,
        stroke_opacity: Option<f32>,
        stroke_width: f32,
    },
    Circle {
        path: Path,
        fill_opacity: Option<f32>,
        stroke_opacity: Option<f32>,
        stroke_width: f32,
    },
}

fn build_icon_cache() -> HashMap<IconId, Vec<CachedIconPrim>> {
    let mut map = HashMap::with_capacity(IconId::ALL.len());
    for &id in IconId::ALL {
        let mut out = Vec::new();
        for prim in icon_shapes(id) {
            match *prim {
                ShapePrim::Path { d, fill_opacity, stroke_opacity, stroke_width, round } => {
                    if let Ok(cmds) = parse_svg_path(d)
                        && let Some(path) = cmds_to_sk_path(&cmds)
                    {
                        out.push(CachedIconPrim::Path {
                            path,
                            fill_opacity,
                            stroke_opacity,
                            stroke_width,
                            round,
                        });
                    }
                }
                ShapePrim::Rect { x, y, w, h, rx, fill_opacity, stroke_opacity, stroke_width } => {
                    if let Some(path) = rounded_rect_path(DipRect::from_xywh(x, y, w, h), rx) {
                        out.push(CachedIconPrim::Rect {
                            path,
                            fill_opacity,
                            stroke_opacity,
                            stroke_width,
                        });
                    }
                }
                ShapePrim::Circle { cx, cy, r, fill_opacity, stroke_opacity, stroke_width } => {
                    if let Some(path) = PathBuilder::from_circle(cx, cy, r) {
                        out.push(CachedIconPrim::Circle {
                            path,
                            fill_opacity,
                            stroke_opacity,
                            stroke_width,
                        });
                    }
                }
            }
        }
        map.insert(id, out);
    }
    map
}

#[derive(Clone)]
struct RasterizedIcon {
    size_px: u32,
    alpha: Vec<u8>,
}

#[inline(always)]
fn blend_premul_pixel(dst: &mut [u8], sr: u32, sg: u32, sb: u32, sa: u32) {
    if sa == 0 {
        return;
    }
    if sa >= 255 {
        dst[0] = sr as u8;
        dst[1] = sg as u8;
        dst[2] = sb as u8;
        dst[3] = 255;
        return;
    }
    let inv = 255 - sa;
    dst[0] = (sr + (dst[0] as u32 * inv + 127) / 255).min(255) as u8;
    dst[1] = (sg + (dst[1] as u32 * inv + 127) / 255).min(255) as u8;
    dst[2] = (sb + (dst[2] as u32 * inv + 127) / 255).min(255) as u8;
    dst[3] = (sa + (dst[3] as u32 * inv + 127) / 255).min(255) as u8;
}

fn fill_rr_fast(pixmap: &mut PixmapMut<'_>, scale: f32, rect: DipRect, radius: f32, r: u8, g: u8, b: u8, alpha: f32) {
    let ca = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    if ca == 0 {
        return;
    }
    let l = rect.left * scale;
    let t = rect.top * scale;
    let ri = rect.right * scale;
    let bt = rect.bottom * scale;
    let hw = (ri - l) * 0.5;
    let hh = (bt - t) * 0.5;
    if hw <= 0.05 || hh <= 0.05 {
        return;
    }
    let rad = (radius.clamp(0.0, rect.width().min(rect.height()) * 0.5) * scale).min(hw).min(hh);
    let mx = (l + ri) * 0.5;
    let my = (t + bt) * 0.5;
    let ix = (hw - rad).max(0.0);
    let iy = (hh - rad).max(0.0);

    let pm_w = pixmap.width() as i32;
    let pm_h = pixmap.height() as i32;
    let x_min = l.floor().max(0.0) as i32;
    let x_max = ri.ceil().min(pm_w as f32) as i32;
    let y_min = t.floor().max(0.0) as i32;
    let y_max = bt.ceil().min(pm_h as f32) as i32;
    if x_min >= x_max || y_min >= y_max {
        return;
    }

    let sr_full = (r as u32 * ca + 127) / 255;
    let sg_full = (g as u32 * ca + 127) / 255;
    let sb_full = (b as u32 * ca + 127) / 255;
    let solid_px = [sr_full as u8, sg_full as u8, sb_full as u8, ca as u8];
    let stride = (pm_w as usize) * 4;
    let data = pixmap.data_mut();

    for py in y_min..y_max {
        let pfy = (py as f32) + 0.5;
        let row_off = (py as usize) * stride;
        let (sx0, sx1) = if pfy >= t + rad + 0.5 && pfy <= bt - rad - 0.5 {
            ((l + 1.0).ceil() as i32, (ri - 1.0).floor() as i32)
        } else if pfy >= t + 1.0 && pfy <= bt - 1.0 {
            ((l + rad + 0.5).ceil() as i32, (ri - rad - 0.5).floor() as i32)
        } else {
            (x_max, x_min)
        };
        let sx0 = sx0.clamp(x_min, x_max);
        let sx1 = sx1.clamp(sx0, x_max);

        for px in x_min..sx0 {
            let pfx = (px as f32) + 0.5;
            let dx = (pfx - mx).abs() - ix;
            let dy = (pfy - my).abs() - iy;
            let sd = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - rad;
            let cov = (0.5 - sd).clamp(0.0, 1.0);
            if cov > 0.004 {
                let a = ((cov * ca as f32).round() as u32).min(255);
                let sr = (r as u32 * a + 127) / 255;
                let sg = (g as u32 * a + 127) / 255;
                let sb = (b as u32 * a + 127) / 255;
                let off = row_off + (px as usize) * 4;
                blend_premul_pixel(&mut data[off..off + 4], sr, sg, sb, a);
            }
        }
        if sx1 > sx0 {
            if ca == 255 {
                let start = row_off + (sx0 as usize) * 4;
                let end = row_off + (sx1 as usize) * 4;
                for px_bytes in data[start..end].chunks_exact_mut(4) {
                    px_bytes.copy_from_slice(&solid_px);
                }
            } else {
                let inv = 255 - ca;
                for px in sx0..sx1 {
                    let off = row_off + (px as usize) * 4;
                    data[off] = (sr_full + (data[off] as u32 * inv + 127) / 255).min(255) as u8;
                    data[off + 1] = (sg_full + (data[off + 1] as u32 * inv + 127) / 255).min(255) as u8;
                    data[off + 2] = (sb_full + (data[off + 2] as u32 * inv + 127) / 255).min(255) as u8;
                    data[off + 3] = (ca + (data[off + 3] as u32 * inv + 127) / 255).min(255) as u8;
                }
            }
        }
        for px in sx1..x_max {
            let pfx = (px as f32) + 0.5;
            let dx = (pfx - mx).abs() - ix;
            let dy = (pfy - my).abs() - iy;
            let sd = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - rad;
            let cov = (0.5 - sd).clamp(0.0, 1.0);
            if cov > 0.004 {
                let a = ((cov * ca as f32).round() as u32).min(255);
                let sr = (r as u32 * a + 127) / 255;
                let sg = (g as u32 * a + 127) / 255;
                let sb = (b as u32 * a + 127) / 255;
                let off = row_off + (px as usize) * 4;
                blend_premul_pixel(&mut data[off..off + 4], sr, sg, sb, a);
            }
        }
    }
}

fn fill_circle_fast(pixmap: &mut PixmapMut<'_>, scale: f32, cx_dip: f32, cy_dip: f32, r_dip: f32, r: u8, g: u8, b: u8, alpha: f32) {
    let rect = DipRect::from_xywh(cx_dip - r_dip, cy_dip - r_dip, r_dip * 2.0, r_dip * 2.0);
    fill_rr_fast(pixmap, scale, rect, r_dip, r, g, b, alpha);
}

fn blit_premul_pixmap(pixmap: &mut PixmapMut<'_>, src: &Pixmap, dst_x: i32, dst_y: i32, alpha: f32) {
    let ca = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    if ca == 0 {
        return;
    }
    let pm_w = pixmap.width() as i32;
    let pm_h = pixmap.height() as i32;
    let sw = src.width() as i32;
    let sh = src.height() as i32;
    let x_min = dst_x.max(0);
    let y_min = dst_y.max(0);
    let x_max = (dst_x + sw).min(pm_w);
    let y_max = (dst_y + sh).min(pm_h);
    if x_min >= x_max || y_min >= y_max {
        return;
    }
    let src_data = src.data();
    let dst_data = pixmap.data_mut();
    let src_stride = (sw as usize) * 4;
    let dst_stride = (pm_w as usize) * 4;
    for y in y_min..y_max {
        let sy = (y - dst_y) as usize;
        let srow = sy * src_stride;
        let drow = (y as usize) * dst_stride;
        for x in x_min..x_max {
            let sx = (x - dst_x) as usize;
            let soff = srow + sx * 4;
            let a0 = src_data[soff + 3] as u32;
            if a0 == 0 {
                continue;
            }
            let doff = drow + (x as usize) * 4;
            if ca == 255 {
                blend_premul_pixel(
                    &mut dst_data[doff..doff + 4],
                    src_data[soff] as u32,
                    src_data[soff + 1] as u32,
                    src_data[soff + 2] as u32,
                    a0,
                );
            } else {
                let sa = (a0 * ca + 127) / 255;
                let sr = (src_data[soff] as u32 * ca + 127) / 255;
                let sg = (src_data[soff + 1] as u32 * ca + 127) / 255;
                let sb = (src_data[soff + 2] as u32 * ca + 127) / 255;
                blend_premul_pixel(&mut dst_data[doff..doff + 4], sr, sg, sb, sa);
            }
        }
    }
}

fn apply_pill_sdf_clip(pixmap: &mut PixmapMut<'_>, scale: f32, pill: DipRect, radius: f32) {
    let l = pill.left * scale;
    let t = pill.top * scale;
    let r = pill.right * scale;
    let b = pill.bottom * scale;
    let hw = (r - l) * 0.5;
    let hh = (b - t) * 0.5;
    if hw < 1.0 || hh < 1.0 {
        return;
    }
    let rad = (radius.clamp(2.0, pill.width().min(pill.height()) * 0.5) * scale).max(1.0);
    let mx = (l + r) * 0.5;
    let my = (t + b) * 0.5;
    let ix = (hw - rad).max(0.0);
    let iy = (hh - rad).max(0.0);
    let pm_w = pixmap.width() as i32;
    let pm_h = pixmap.height() as i32;
    let stride = (pm_w as usize) * 4;
    let data = pixmap.data_mut();

    let x0 = (l - 1.0).floor().max(0.0) as i32;
    let x1 = (r + 1.0).ceil().min(pm_w as f32) as i32;
    let y0 = (t - 1.0).floor().max(0.0) as i32;
    let y1 = (b + 1.0).ceil().min(pm_h as f32) as i32;

    // Clear content pixels strictly outside pill perimeter while preserving shell shadow (`<= 0.36` alpha).
    for py in 0..pm_h {
        let row_off = (py as usize) * stride;
        if py < y0 || py >= y1 {
            continue;
        }
        let pfy = (py as f32) + 0.5;
        let (sx0, sx1) = if pfy >= t + rad + 1.0 && pfy <= b - rad - 1.0 {
            ((l + 1.0).ceil() as i32, (r - 1.0).floor() as i32)
        } else {
            (x1, x0)
        };
        let sx0 = sx0.clamp(x0, x1);
        let sx1 = sx1.clamp(sx0, x1);
        for px in (x0..sx0).chain(sx1..x1) {
            let pfx = (px as f32) + 0.5;
            let dx = (pfx - mx).abs() - ix;
            let dy = (pfy - my).abs() - iy;
            let sd = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - rad;
            if sd > 0.7 {
                let off = row_off + (px as usize) * 4;
                // Keep subtle shadow only, clamp any stray interior bleed
                if data[off] > 0 || data[off + 1] > 0 || data[off + 2] > 0 {
                    data[off] = 0;
                    data[off + 1] = 0;
                    data[off + 2] = 0;
                    data[off + 3] = data[off + 3].min(88);
                }
            }
        }
    }
}

pub struct RenderAssets {
    fonts: FontSystem,
    scale: f32,
    app_icons: HashMap<String, Pixmap>,
    app_icons_scaled: HashMap<(String, u32), Pixmap>,
    icon_cache: HashMap<IconId, Vec<CachedIconPrim>>,
    icon_raster_cache: HashMap<(IconId, u16, u16), RasterizedIcon>,
    cover_rgba: Option<(String, Pixmap)>,
    cover_palette: Option<([u8; 3], [u8; 3])>,
}

pub struct Renderer {
    hwnd: HWND,
    surface: Option<GdiDibSurface>,
    headless: Option<Pixmap>,
    assets: RenderAssets,
}

impl Renderer {
    pub fn new_headless(width_px: u32, height_px: u32, dpi: u32) -> Result<Self, String> {
        let w = width_px.max(1);
        let h = height_px.max(1);
        let headless = Some(Pixmap::new(w, h).ok_or("Pixmap::new failed")?);
        let fonts = FontSystem::new()?;
        let icon_cache = build_icon_cache();
        Ok(Self {
            hwnd: HWND::default(),
            surface: None,
            headless,
            assets: RenderAssets {
                fonts,
                scale: (dpi.max(48) as f32) / 96.0,
                app_icons: HashMap::new(),
                app_icons_scaled: HashMap::new(),
                icon_cache,
                icon_raster_cache: HashMap::with_capacity(64),
                cover_rgba: None,
                cover_palette: None,
            },
        })
    }

    pub fn new(hwnd: HWND, width_px: u32, height_px: u32, dpi: u32) -> Result<Self, String> {
        let surface = GdiDibSurface::new(width_px, height_px)?;
        let fonts = FontSystem::new()?;
        let icon_cache = build_icon_cache();
        Ok(Self {
            hwnd,
            surface: Some(surface),
            headless: None,
            assets: RenderAssets {
                fonts,
                scale: (dpi.max(48) as f32) / 96.0,
                app_icons: HashMap::new(),
                app_icons_scaled: HashMap::new(),
                icon_cache,
                icon_raster_cache: HashMap::with_capacity(64),
                cover_rgba: None,
                cover_palette: None,
            },
        })
    }

    pub fn resize(&mut self, width_px: u32, height_px: u32, dpi: u32) -> Result<(), String> {
        let w = width_px.max(1);
        let h = height_px.max(1);
        let new_scale = (dpi.max(48) as f32) / 96.0;
        if (new_scale - self.assets.scale).abs() > 0.01 {
            self.assets.app_icons_scaled.clear();
            self.assets.icon_raster_cache.clear();
        }
        self.assets.scale = new_scale;
        if let Some(ref mut s) = self.surface {
            s.resize(w, h)?;
        }
        if let Some(ref mut pm) = self.headless
            && (pm.width() != w || pm.height() != h)
        {
            *pm = Pixmap::new(w, h).ok_or("Pixmap resize failed")?;
        }
        Ok(())
    }

    pub fn register_app_icons(&mut self, apps: &[QuickAppEntry]) {
        self.assets.register_app_icons(apps);
    }

    pub fn render_to_pixmap(&mut self, frame: &RenderFrameData<'_>) -> &[u8] {
        let hpm = self.headless.get_or_insert_with(|| {
            let (w, h) = self
                .surface
                .as_ref()
                .map(|s| (s.width_px, s.height_px))
                .unwrap_or((1, 1));
            Pixmap::new(w.max(1), h.max(1)).expect("Pixmap::new")
        });
        let mut pm = hpm.as_mut();
        self.assets.draw_frame(&mut pm, frame);
        hpm.data()
    }

    #[cfg(test)]
    fn profile_phases(&mut self, frame: &RenderFrameData<'_>) -> (f64, f64, f64, f64) {
        let hpm = self.headless.as_mut().expect("headless pixmap");
        let mut pm = hpm.as_mut();
        self.assets.profile_phases(&mut pm, frame)
    }

    pub fn render(&mut self, frame: &RenderFrameData<'_>, dst_x_px: i32, dst_y_px: i32) -> Result<(), String> {
        let Some(ref surface) = self.surface else {
            return Ok(());
        };
        let w = surface.width_px;
        let h = surface.height_px;
        let dib_len = (w as usize) * (h as usize) * 4;
        if surface.bits_ptr.is_null() {
            return Err("DIB surface null bits_ptr".into());
        }

        let dib = unsafe { std::slice::from_raw_parts_mut(surface.bits_ptr, dib_len) };
        {
            let mut pm = PixmapMut::from_bytes(dib, w, h).ok_or("PixmapMut::from_bytes failed")?;
            self.assets.draw_frame(&mut pm, frame);
        }

        // Convert premultiplied RGBA -> BGRA strictly inside active dirty region (zero extra copy!)
        let scale = self.assets.scale;
        let pad = (14.0 * scale).ceil() as i32;
        if !frame.layout.rects.is_empty() {
            let mut x0 = w as i32;
            let mut y0 = h as i32;
            let mut x1 = 0i32;
            let mut y1 = 0i32;
            for r in &frame.layout.rects {
                x0 = x0.min((r.left * scale).floor() as i32 - pad);
                y0 = y0.min((r.top * scale).floor() as i32 - pad);
                x1 = x1.max((r.right * scale).ceil() as i32 + pad);
                y1 = y1.max((r.bottom * scale).ceil() as i32 + pad);
            }
            let cx0 = x0.clamp(0, w as i32) as usize;
            let cy0 = y0.clamp(0, h as i32) as usize;
            let cx1 = x1.clamp(cx0 as i32, w as i32) as usize;
            let cy1 = y1.clamp(cy0 as i32, h as i32) as usize;
            let stride = (w as usize) * 4;
            for py in cy0..cy1 {
                let row = &mut dib[py * stride + cx0 * 4..py * stride + cx1 * 4];
                for px in row.chunks_exact_mut(4) {
                    if px[3] != 0 {
                        px.swap(0, 2);
                    }
                }
            }
        }

        unsafe {
            let screen_dc = GetDC(None);
            let pt_dst = POINT { x: dst_x_px, y: dst_y_px };
            let pt_src = POINT { x: 0, y: 0 };
            let sz = SIZE { cx: w as i32, cy: h as i32 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let ulw_res = UpdateLayeredWindow(
                self.hwnd,
                Some(screen_dc),
                Some(&pt_dst),
                Some(&sz),
                Some(surface.mem_dc),
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            let _ = ReleaseDC(None, screen_dc);
            ulw_res.map_err(|e| format!("UpdateLayeredWindow failed: {}", e))?;
        }
        Ok(())
    }
}

pub fn hsv_to_rgb(h_deg: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let h = ((h_deg % 360.0) + 360.0) % 360.0;
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    (
        ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

/// Extracts two vibrant cover-art colors from premultiplied BGRA artwork for iPhone-style adaptive waveforms.
pub fn extract_cover_palette(art: &CoverArt) -> ([u8; 3], [u8; 3]) {
    const FALLBACK: ([u8; 3], [u8; 3]) = ([56, 189, 248], [129, 140, 248]);
    if art.bgra_premul.len() < 4 {
        return FALLBACK;
    }
    let mut hue_weights = [0.0_f32; 12];
    let mut hue_r = [0.0_f32; 12];
    let mut hue_g = [0.0_f32; 12];
    let mut hue_b = [0.0_f32; 12];
    let step = if art.width * art.height > 4096 { 3 } else { 1 };

    for px in art.bgra_premul.chunks_exact(4).step_by(step) {
        let a = px[3];
        if a < 32 {
            continue;
        }
        let inv_a = 255.0 / (a as f32);
        let b = (px[0] as f32 * inv_a).min(255.0) / 255.0;
        let g = (px[1] as f32 * inv_a).min(255.0) / 255.0;
        let r = (px[2] as f32 * inv_a).min(255.0) / 255.0;
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        let delta = max_c - min_c;
        if max_c < 0.14 || delta < 0.08 {
            continue;
        }
        let sat = delta / max_c;
        let mut h = if (max_c - r).abs() < 1e-6 {
            60.0 * (((g - b) / delta) % 6.0)
        } else if (max_c - g).abs() < 1e-6 {
            60.0 * ((b - r) / delta + 2.0)
        } else {
            60.0 * ((r - g) / delta + 4.0)
        };
        if h < 0.0 {
            h += 360.0;
        }
        let bucket = ((h / 30.0).floor() as usize).min(11);
        let weight = sat * sat * max_c;
        hue_weights[bucket] += weight;
        hue_r[bucket] += r * weight;
        hue_g[bucket] += g * weight;
        hue_b[bucket] += b * weight;
    }

    let mut ranked: [(usize, f32); 12] = std::array::from_fn(|i| (i, hue_weights[i]));
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    if ranked[0].1 <= 0.001 {
        return FALLBACK;
    }

    let boost_rgb = |bucket: usize| -> [u8; 3] {
        let w = hue_weights[bucket].max(1e-5);
        let r = (hue_r[bucket] / w).clamp(0.0, 1.0);
        let g = (hue_g[bucket] / w).clamp(0.0, 1.0);
        let b = (hue_b[bucket] / w).clamp(0.0, 1.0);
        let max_c = r.max(g).max(b).max(0.01);
        // Lift dark cover tones (e.g. deep navy) so bars glow cleanly on pure #000000 black.
        let lift = (0.90 / max_c).clamp(1.0, 2.2);
        [
            ((r * lift) * 255.0).round().clamp(30.0, 255.0) as u8,
            ((g * lift) * 255.0).round().clamp(30.0, 255.0) as u8,
            ((b * lift) * 255.0).round().clamp(30.0, 255.0) as u8,
        ]
    };

    let c1 = boost_rgb(ranked[0].0);
    let c2 = if ranked[1].1 > ranked[0].1 * 0.25 {
        boost_rgb(ranked[1].0)
    } else {
        [
            c1[0].saturating_add(36).min(255),
            c1[1].saturating_add(42).min(255),
            c1[2].saturating_add(48).min(255),
        ]
    };
    (c1, c2)
}

fn resample_eq_band(bands: &[f32; 6], idx: usize, count: usize) -> f32 {
    if count <= 1 {
        return bands.iter().copied().sum::<f32>() / 6.0;
    }
    if count == 6 {
        return bands[idx].clamp(0.0, 1.0);
    }
    let pos = (idx as f32) * 5.0 / ((count - 1) as f32);
    let lo = (pos.floor() as usize).min(5);
    let hi = (lo + 1).min(5);
    let frac = pos - (lo as f32);
    lerp(bands[lo], bands[hi], frac).clamp(0.0, 1.0)
}

pub fn eq_bar_color(
    mode: EqColorMode,
    idx: usize,
    count: usize,
    amp: f32,
    playing: bool,
    now_ms: u64,
    palette: Option<([u8; 3], [u8; 3])>,
) -> (u8, u8, u8) {
    match mode {
        EqColorMode::Rgb => {
            let base_hue = ((now_ms as f32) * 0.055) % 360.0;
            let spread = 300.0 / (count.max(2) as f32);
            let hue = (base_hue + (idx as f32) * spread) % 360.0;
            let val = if playing {
                0.82 + 0.18 * amp.clamp(0.0, 1.0)
            } else {
                0.52
            };
            hsv_to_rgb(hue, 0.88, val)
        }
        EqColorMode::Adaptive => {
            let (c1, c2) = palette.unwrap_or(([56, 189, 248], [129, 140, 248]));
            let t = (idx as f32) / ((count.max(2) - 1) as f32);
            let boost = if playing { 0.88 + 0.12 * amp.clamp(0.0, 1.0) } else { 0.58 };
            let r = (lerp(c1[0] as f32, c2[0] as f32, t) * boost).round().clamp(0.0, 255.0) as u8;
            let g = (lerp(c1[1] as f32, c2[1] as f32, t) * boost).round().clamp(0.0, 255.0) as u8;
            let b = (lerp(c1[2] as f32, c2[2] as f32, t) * boost).round().clamp(0.0, 255.0) as u8;
            (r, g, b)
        }
    }
}

impl RenderAssets {

    pub fn register_app_icons(&mut self, apps: &[QuickAppEntry]) {
        for app in apps {
            if self.app_icons.contains_key(&app.id) {
                continue;
            }
            if matches!(app.kind, QuickAppKind::Exe | QuickAppKind::ShortcutAltSpace)
                && let Some(ExtractedIcon { width, height, rgba_premul }) =
                    extract_app_icon(&app.target, 64)
                && let Some(pm) = build_pixmap_from_rgba(width, height, &rgba_premul)
            {
                self.app_icons.insert(app.id.clone(), pm);
            }
        }
    }

    fn sync_cover(&mut self, key: &str, art_opt: Option<&CoverArt>) {
        let Some(art) = art_opt else {
            self.cover_rgba = None;
            self.cover_palette = None;
            return;
        };
        if self.cover_rgba.as_ref().is_some_and(|(k, _)| k == key) {
            return;
        }
        if let Some(pm) = bgra_to_rgba_pixmap(art.width, art.height, &art.bgra_premul) {
            self.cover_rgba = Some((key.to_string(), pm));
            self.cover_palette = Some(extract_cover_palette(art));
        } else {
            self.cover_rgba = None;
            self.cover_palette = None;
        }
    }

    fn get_or_build_app_icon_scaled(&mut self, id: &str, size_dip: f32, radius_dip: f32) -> Option<Pixmap> {
        let size_px = (size_dip * self.scale).round().max(8.0) as u32;
        let key = (id.to_string(), size_px);
        if let Some(cached) = self.app_icons_scaled.get(&key) {
            return Some(cached.clone());
        }
        let src = self.app_icons.get(id)?;
        let mut out = Pixmap::new(size_px, size_px)?;
        let mut out_mut = out.as_mut();
        Self::draw_rounded_pixmap(
            &mut out_mut,
            1.0,
            src,
            DipRect::from_xywh(0.0, 0.0, size_px as f32, size_px as f32),
            radius_dip * self.scale,
            1.0,
        );
        self.app_icons_scaled.insert(key, out.clone());
        Some(out)
    }

    fn get_or_rasterize_icon(&mut self, id: IconId, size_dip: f32) -> Option<RasterizedIcon> {
        let size_tenths = (size_dip.clamp(6.0, 64.0) * 10.0).round() as u16;
        let scale_pct = (self.scale.clamp(0.5, 4.0) * 100.0).round() as u16;
        let key = (id, size_tenths, scale_pct);
        if let Some(cached) = self.icon_raster_cache.get(&key) {
            return Some(cached.clone());
        }
        let prims = self.icon_cache.get(&id)?;
        let px_dim = ((size_dip * self.scale).ceil().max(4.0) as u32) + 2;
        let mut tmp = Pixmap::new(px_dim, px_dim)?;
        let s = (size_dip / 24.0) * self.scale;
        let xf = Transform::from_row(s, 0.0, 0.0, s, self.scale * 0.0 + 1.0, 1.0);
        let mut paint = Paint::default();
        paint.anti_alias = true;
        for prim in prims {
            match prim {
                CachedIconPrim::Path { path, fill_opacity, stroke_opacity, stroke_width, round } => {
                    if let Some(op) = fill_opacity {
                        paint.set_color(sk_rgba(255, 255, 255, *op));
                        tmp.fill_path(path, &paint, FillRule::Winding, xf, None);
                    }
                    if let Some(op) = stroke_opacity {
                        paint.set_color(sk_rgba(255, 255, 255, *op));
                        let stroke = Stroke {
                            width: (*stroke_width).max(0.6),
                            line_cap: if *round { tiny_skia::LineCap::Round } else { tiny_skia::LineCap::Butt },
                            line_join: if *round { tiny_skia::LineJoin::Round } else { tiny_skia::LineJoin::Miter },
                            ..Stroke::default()
                        };
                        tmp.stroke_path(path, &paint, &stroke, xf, None);
                    }
                }
                CachedIconPrim::Rect { path, fill_opacity, stroke_opacity, stroke_width }
                | CachedIconPrim::Circle { path, fill_opacity, stroke_opacity, stroke_width } => {
                    if let Some(op) = fill_opacity {
                        paint.set_color(sk_rgba(255, 255, 255, *op));
                        tmp.fill_path(path, &paint, FillRule::Winding, xf, None);
                    }
                    if let Some(op) = stroke_opacity {
                        paint.set_color(sk_rgba(255, 255, 255, *op));
                        let stroke = Stroke {
                            width: (*stroke_width).max(0.6),
                            line_cap: tiny_skia::LineCap::Round,
                            line_join: tiny_skia::LineJoin::Round,
                            ..Stroke::default()
                        };
                        tmp.stroke_path(path, &paint, &stroke, xf, None);
                    }
                }
            }
        }
        let alpha: Vec<u8> = tmp.data().chunks_exact(4).map(|p| p[3]).collect();
        let entry = RasterizedIcon { size_px: px_dim, alpha };
        if self.icon_raster_cache.len() >= 128 {
            self.icon_raster_cache.clear();
        }
        self.icon_raster_cache.insert(key, entry.clone());
        Some(entry)
    }

    fn stroke_rr(
        pixmap: &mut PixmapMut<'_>,
        scale: f32,
        rect: DipRect,
        radius: f32,
        width_dip: f32,
        color: Color,
    ) {
        let Some(path) = rounded_rect_path(rect, radius) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let stroke = Stroke {
            width: width_dip,
            ..Stroke::default()
        };
        pixmap.stroke_path(
            &path,
            &paint,
            &stroke,
            Transform::from_scale(scale, scale),
            None,
        );
    }

    fn draw_squircle_shell(
        pixmap: &mut PixmapMut<'_>,
        scale: f32,
        rect: DipRect,
        radius: f32,
        snap_active: bool,
    ) {
        let l = rect.left * scale;
        let t = rect.top * scale;
        let r = rect.right * scale;
        let b = rect.bottom * scale;
        let hw = (r - l) * 0.5;
        let hh = (b - t) * 0.5;
        if hw < 1.0 || hh < 1.0 {
            return;
        }
        let rad = (radius.clamp(2.0, rect.width().min(rect.height()) * 0.5) * scale).max(1.0);
        let mx = (l + r) * 0.5;
        let my = (t + b) * 0.5;
        let ix = (hw - rad).max(0.0);
        let iy = (hh - rad).max(0.0);

        let sh_dy = 2.0 * scale;
        let sh_spread = 7.0 * scale;
        let pm_w = pixmap.width() as i32;
        let pm_h = pixmap.height() as i32;
        let x_min = (l - sh_spread - 2.0).floor().max(0.0) as i32;
        let x_max = (r + sh_spread + 2.0).ceil().min(pm_w as f32) as i32;
        let y_min = (t - sh_spread - 2.0).floor().max(0.0) as i32;
        let y_max = (b + sh_dy + sh_spread + 2.0).ceil().min(pm_h as f32) as i32;
        if x_min >= x_max || y_min >= y_max {
            return;
        }

        let border_pad = 1.8 * scale;
        let stride = (pm_w as usize) * 4;
        let data = pixmap.data_mut();

        #[inline(always)]
        fn shade_edge_pixel(
            px: i32,
            pfy: f32,
            mx: f32,
            my: f32,
            t: f32,
            hw: f32,
            ix: f32,
            iy: f32,
            rad: f32,
            scale: f32,
            sh_dy: f32,
            sh_spread: f32,
            snap_active: bool,
            dst: &mut [u8],
        ) {
            let pfx = (px as f32) + 0.5;
            let dx = (pfx - mx).abs() - ix;
            let dy_body = (pfy - my).abs() - iy;
            let ox = dx.max(0.0);
            let oy_b = dy_body.max(0.0);
            let sd = (ox * ox + oy_b * oy_b).sqrt() + dx.max(dy_body).min(0.0) - rad;

            let dy_sh = (pfy - (my + sh_dy)).abs() - iy;
            let oy_s = dy_sh.max(0.0);
            let sd_sh = (ox * ox + oy_s * oy_s).sqrt() + dx.max(dy_sh).min(0.0) - rad;

            if sd > 2.0 * scale && sd_sh >= sh_spread {
                return;
            }

            let sh_cov = if sd_sh <= 0.0 {
                0.34
            } else if sd_sh < sh_spread {
                let u = 1.0 - sd_sh / sh_spread;
                0.34 * u * u * u
            } else {
                0.0
            };
            let body_a = (0.5 - sd).clamp(0.0, 1.0);
            let dark_a = body_a + sh_cov * (1.0 - body_a);

            let (br, bg, bb, ba) = if snap_active {
                let bw = (1.05 * scale + 0.45 - (sd + 0.25 * scale).abs()).clamp(0.0, 1.0) * 0.94;
                (78.0_f32, 161.0_f32, 255.0_f32, bw)
            } else {
                let base_line =
                    (0.45 * scale + 0.45 - (sd + 0.30 * scale).abs()).clamp(0.0, 1.0) * 0.11;
                let spec = if pfy < t + rad * 0.65 {
                    let tf = (1.0 - (pfy - t) / (rad * 0.65).max(2.0)).clamp(0.0, 1.0);
                    let hx = ((pfx - mx).abs() / (hw - rad * 0.3).max(2.0)).min(1.0);
                    let hf = 1.0 - hx * hx;
                    (0.55 * scale + 0.45 - (sd + 0.40 * scale).abs()).clamp(0.0, 1.0)
                        * tf
                        * hf
                        * 0.17
                } else {
                    0.0
                };
                (255.0_f32, 255.0_f32, 255.0_f32, (base_line + spec).min(1.0))
            };

            let src_a = ba + dark_a * (1.0 - ba);
            if src_a <= 0.002 {
                return;
            }
            let src_r = (br * ba).round().min(255.0) as u8;
            let src_g = (bg * ba).round().min(255.0) as u8;
            let src_b = (bb * ba).round().min(255.0) as u8;
            let src_au8 = (src_a * 255.0).round().min(255.0) as u8;

            if dst[3] == 0 {
                dst[0] = src_r;
                dst[1] = src_g;
                dst[2] = src_b;
                dst[3] = src_au8;
            } else {
                let inv = 255_u32.saturating_sub(src_au8 as u32);
                dst[0] = (src_r as u32 + (dst[0] as u32 * inv + 127) / 255).min(255) as u8;
                dst[1] = (src_g as u32 + (dst[1] as u32 * inv + 127) / 255).min(255) as u8;
                dst[2] = (src_b as u32 + (dst[2] as u32 * inv + 127) / 255).min(255) as u8;
                dst[3] = (src_au8 as u32 + (dst[3] as u32 * inv + 127) / 255).min(255) as u8;
            }
        }

        for py in y_min..y_max {
            let pfy = (py as f32) + 0.5;
            let (solid_x0, solid_x1) = if pfy >= t + rad && pfy <= b - rad {
                (
                    (l + border_pad).ceil() as i32,
                    (r - border_pad).floor() as i32,
                )
            } else if pfy >= t + border_pad && pfy <= b - border_pad {
                ((l + rad).ceil() as i32, (r - rad).floor() as i32)
            } else {
                (x_max, x_min)
            };
            let sx0 = solid_x0.clamp(x_min, x_max);
            let sx1 = solid_x1.clamp(sx0, x_max);
            let row_off = (py as usize) * stride;

            for px in x_min..sx0 {
                let off = row_off + (px as usize) * 4;
                shade_edge_pixel(
                    px, pfy, mx, my, t, hw, ix, iy, rad, scale, sh_dy, sh_spread, snap_active,
                    &mut data[off..off + 4],
                );
            }
            if sx1 > sx0 {
                let start = row_off + (sx0 as usize) * 4;
                let end = row_off + (sx1 as usize) * 4;
                for px_bytes in data[start..end].chunks_exact_mut(4) {
                    px_bytes.copy_from_slice(&[0, 0, 0, 255]);
                }
            }
            for px in sx1..x_max {
                let off = row_off + (px as usize) * 4;
                shade_edge_pixel(
                    px, pfy, mx, my, t, hw, ix, iy, rad, scale, sh_dy, sh_spread, snap_active,
                    &mut data[off..off + 4],
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_sf_icon(
        icon_cache: &HashMap<IconId, Vec<CachedIconPrim>>,
        scale: f32,
        pixmap: &mut PixmapMut<'_>,
        id: IconId,
        x_dip: f32,
        y_dip: f32,
        size_dip: f32,
        r: u8,
        g: u8,
        b: u8,
        alpha: f32,
    ) {
        let Some(prims) = icon_cache.get(&id) else {
            return;
        };
        let s = (size_dip / 24.0) * scale;
        let xf = Transform::from_row(s, 0.0, 0.0, s, x_dip * scale, y_dip * scale);
        let mut paint = Paint::default();
        paint.anti_alias = true;
        for prim in prims {
            match prim {
                CachedIconPrim::Path { path, fill_opacity, stroke_opacity, stroke_width, round } => {
                    if let Some(op) = fill_opacity {
                        paint.set_color(sk_rgba(r, g, b, op * alpha));
                        pixmap.fill_path(path, &paint, FillRule::Winding, xf, None);
                    }
                    if let Some(op) = stroke_opacity {
                        paint.set_color(sk_rgba(r, g, b, op * alpha));
                        let stroke = Stroke {
                            width: (*stroke_width).max(0.6),
                            line_cap: if *round { tiny_skia::LineCap::Round } else { tiny_skia::LineCap::Butt },
                            line_join: if *round { tiny_skia::LineJoin::Round } else { tiny_skia::LineJoin::Miter },
                            ..Stroke::default()
                        };
                        pixmap.stroke_path(path, &paint, &stroke, xf, None);
                    }
                }
                CachedIconPrim::Rect { path, fill_opacity, stroke_opacity, stroke_width }
                | CachedIconPrim::Circle { path, fill_opacity, stroke_opacity, stroke_width } => {
                    if let Some(op) = fill_opacity {
                        paint.set_color(sk_rgba(r, g, b, op * alpha));
                        pixmap.fill_path(path, &paint, FillRule::Winding, xf, None);
                    }
                    if let Some(op) = stroke_opacity {
                        paint.set_color(sk_rgba(r, g, b, op * alpha));
                        let stroke = Stroke {
                            width: (*stroke_width).max(0.6),
                            line_cap: tiny_skia::LineCap::Round,
                            line_join: tiny_skia::LineJoin::Round,
                            ..Stroke::default()
                        };
                        pixmap.stroke_path(path, &paint, &stroke, xf, None);
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_reactive_speaker(
        icon_cache: &HashMap<IconId, Vec<CachedIconPrim>>,
        scale: f32,
        pixmap: &mut PixmapMut<'_>,
        x_dip: f32,
        y_dip: f32,
        size_dip: f32,
        muted: bool,
        waves: [f32; 3],
        alpha: f32,
    ) {
        if muted {
            Self::draw_sf_icon(icon_cache, scale, pixmap, IconId::VolumeMute, x_dip, y_dip, size_dip, 255, 255, 255, 0.90 * alpha);
            return;
        }
        Self::draw_sf_icon(icon_cache, scale, pixmap, IconId::SpeakerBase, x_dip, y_dip, size_dip, 255, 255, 255, 0.96 * alpha);
        Self::draw_sf_icon(icon_cache, scale, pixmap, IconId::SpeakerWave1, x_dip, y_dip, size_dip, 255, 255, 255, waves[0].clamp(0.18, 1.0) * alpha);
        Self::draw_sf_icon(icon_cache, scale, pixmap, IconId::SpeakerWave2, x_dip, y_dip, size_dip, 255, 255, 255, waves[1].clamp(0.18, 1.0) * alpha);
        Self::draw_sf_icon(icon_cache, scale, pixmap, IconId::SpeakerWave3, x_dip, y_dip, size_dip, 255, 255, 255, waves[2].clamp(0.18, 1.0) * alpha);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &mut self,
        pm: &mut PixmapMut<'_>,
        text: &str,
        rect: DipRect,
        clip_dip: DipRect,
        size_dip: f32,
        role: FontRole,
        align_x: AlignX,
        center_y: bool,
        r: u8,
        g: u8,
        b: u8,
        alpha: f32,
    ) {
        let Some(rt) = self.fonts.rasterize_text(
            text,
            size_dip,
            role,
            align_x,
            center_y,
            rect.width(),
            rect.height(),
            self.scale,
        ) else {
            return;
        };
        let clip_px = [
            (clip_dip.left * self.scale).floor() as i32,
            (clip_dip.top * self.scale).floor() as i32,
            (clip_dip.right * self.scale).ceil() as i32,
            (clip_dip.bottom * self.scale).ceil() as i32,
        ];
        blend_alpha_mask_into_pixmap(
            pm,
            &rt.alpha,
            rt.width_px,
            rt.height_px,
            (rect.left * self.scale).round() as i32,
            (rect.top * self.scale).round() as i32,
            clip_px,
            r,
            g,
            b,
            alpha,
        );
    }

    fn draw_rounded_pixmap(
        pixmap: &mut PixmapMut<'_>,
        scale: f32,
        src: &Pixmap,
        rect: DipRect,
        radius: f32,
        alpha: f32,
    ) {
        let px_rect = DipRect::from_xywh(
            rect.left * scale,
            rect.top * scale,
            rect.width() * scale,
            rect.height() * scale,
        );
        let Some(path) = rounded_rect_path(px_rect, radius * scale) else {
            return;
        };
        let sx = px_rect.width() / (src.width() as f32).max(1.0);
        let sy = px_rect.height() / (src.height() as f32).max(1.0);
        let uniform = sx.max(sy);
        let tx = px_rect.left + (px_rect.width() - (src.width() as f32) * uniform) * 0.5;
        let ty = px_rect.top + (px_rect.height() - (src.height() as f32) * uniform) * 0.5;
        let paint_xf = Transform::from_row(uniform, 0.0, 0.0, uniform, tx, ty);
        let mut paint = Paint::default();
        paint.shader = tiny_skia::Pattern::new(
            src.as_ref(),
            SpreadMode::Pad,
            tiny_skia::FilterQuality::Bilinear,
            alpha.clamp(0.0, 1.0),
            paint_xf,
        );
        paint.anti_alias = true;
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_waveform_bars(
        pixmap: &mut PixmapMut<'_>,
        scale: f32,
        x_dip: f32,
        y_center: f32,
        count: usize,
        bar_w: f32,
        pitch: f32,
        max_h: f32,
        bands: &[f32; 6],
        playing: bool,
        mode: EqColorMode,
        palette: Option<([u8; 3], [u8; 3])>,
        now_ms: u64,
        alpha: f32,
    ) {
        let min_h = 3.0_f32;
        let n = count.clamp(1, 6);
        for i in 0..n {
            let amp = resample_eq_band(bands, i, n);
            let h = if playing || amp > 0.01 {
                min_h + (max_h - min_h) * amp
            } else {
                min_h
            };
            let (r, g, b) = eq_bar_color(mode, i, n, amp, playing, now_ms, palette);
            let bx = x_dip + (i as f32) * pitch;
            let bar = DipRect::from_xywh(bx, y_center - h * 0.5, bar_w, h);
            fill_rr_fast(
                pixmap,
                scale,
                bar,
                bar_w * 0.5,
                r,
                g,
                b,
                (if playing { 0.96 } else { 0.45 }) * alpha,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_arc_ring(
        pixmap: &mut PixmapMut<'_>,
        scale: f32,
        cx: f32,
        cy: f32,
        radius: f32,
        stroke_w: f32,
        frac: f32,
        r: u8,
        g: u8,
        b: u8,
        alpha: f32,
    ) {
        if let Some(bg_circle) = PathBuilder::from_circle(cx, cy, radius) {
            let mut paint = Paint::default();
            paint.set_color(sk_rgba(255, 255, 255, 0.13 * alpha));
            paint.anti_alias = true;
            let stroke = Stroke { width: stroke_w, ..Stroke::default() };
            pixmap.stroke_path(&bg_circle, &paint, &stroke, Transform::from_scale(scale, scale), None);
        }
        let f = frac.clamp(0.0, 1.0);
        if f <= 0.01 {
            return;
        }
        let start = -std::f32::consts::FRAC_PI_2;
        let total = std::f32::consts::TAU * f.min(0.999);
        let steps = ((total / 0.16).ceil() as usize).clamp(4, 48);
        let mut pb = PathBuilder::new();
        pb.move_to(cx + radius * start.cos(), cy + radius * start.sin());
        for i in 1..=steps {
            let a = start + total * ((i as f32) / (steps as f32));
            pb.line_to(cx + radius * a.cos(), cy + radius * a.sin());
        }
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(sk_rgba(r, g, b, alpha));
            paint.anti_alias = true;
            let stroke = Stroke {
                width: stroke_w,
                line_cap: tiny_skia::LineCap::Round,
                line_join: tiny_skia::LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&path, &paint, &stroke, Transform::from_scale(scale, scale), None);
        }
    }

    fn draw_frame(&mut self, pm: &mut PixmapMut<'_>, frame: &RenderFrameData<'_>) {
        let key = frame.media.cover_key.clone();
        let art_owned = frame.media.cover.clone();
        self.sync_cover(&key, art_owned.as_ref());

        pm.fill(Color::TRANSPARENT);
        let scale = self.scale;
        let snap_active = frame.snap_preview.is_some();

        for rect in &frame.layout.rects {
            Self::draw_squircle_shell(pm, scale, *rect, frame.layout.radius_dip, snap_active);
        }

        if let Some(&main_pill) = frame.layout.rects.first()
            && main_pill.width() > 2.0
            && main_pill.height() > 2.0
        {
            self.render_body(pm, main_pill, frame);
            let need_clip = frame.expand_t > 0.02
                && (!matches!(frame.visual_state, IslandVisualState::Expanded) || frame.expand_t < 0.985);
            if need_clip {
                apply_pill_sdf_clip(pm, scale, main_pill, frame.layout.radius_dip);
            }
        }
    }

    #[cfg(test)]
    fn profile_phases(&mut self, pm: &mut PixmapMut<'_>, frame: &RenderFrameData<'_>) -> (f64, f64, f64, f64) {
        let t0 = std::time::Instant::now();
        pm.fill(Color::TRANSPARENT);
        let d_clear = t0.elapsed().as_secs_f64() * 1000.0;
        let t1 = std::time::Instant::now();
        let scale = self.scale;
        let snap_active = frame.snap_preview.is_some();
        for rect in &frame.layout.rects {
            Self::draw_squircle_shell(pm, scale, *rect, frame.layout.radius_dip, snap_active);
        }
        let d_shell = t1.elapsed().as_secs_f64() * 1000.0;
        let mut d_mask = 0.0;
        let mut d_body = 0.0;
        if let Some(&main_pill) = frame.layout.rects.first()
            && main_pill.width() > 2.0
            && main_pill.height() > 2.0
        {
            let t3 = std::time::Instant::now();
            self.render_body(pm, main_pill, frame);
            d_body = t3.elapsed().as_secs_f64() * 1000.0;
            let t2 = std::time::Instant::now();
            let need_clip = frame.expand_t > 0.02
                && (!matches!(frame.visual_state, IslandVisualState::Expanded) || frame.expand_t < 0.985);
            if need_clip {
                apply_pill_sdf_clip(pm, scale, main_pill, frame.layout.radius_dip);
            }
            d_mask = t2.elapsed().as_secs_f64() * 1000.0;
        }
        (d_clear, d_shell, d_mask, d_body)
    }

    fn render_body(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>) {
        if frame.visual_state == IslandVisualState::Hidden {
            return;
        }
        let exp_t = frame.expand_t.clamp(0.0, 1.1);
        let collapsed_alpha = if frame.visual_state == IslandVisualState::Expanded {
            0.0
        } else {
            (1.0 - exp_t / 0.14).clamp(0.0, 1.0)
        };

        if collapsed_alpha > 0.02 {
            match frame.visual_state {
                IslandVisualState::Idle => self.render_idle(pm, pill, frame, collapsed_alpha),
                IslandVisualState::Compact => self.render_compact(pm, pill, frame, collapsed_alpha),
                IslandVisualState::Split => self.render_split(pm, frame, collapsed_alpha),
                IslandVisualState::VolumeHud => self.render_volume_hud(pm, pill, frame, collapsed_alpha),
                IslandVisualState::Notification => self.render_notification(pm, pill, frame, collapsed_alpha),
                IslandVisualState::Expanded | IslandVisualState::Hidden => {}
            }
        }

        let exp_alpha = if frame.visual_state == IslandVisualState::Expanded || exp_t > 0.08 {
            smoothstep((exp_t - 0.08) / 0.55)
        } else {
            0.0
        };
        if exp_alpha > 0.01 && pill.width() > 160.0 && pill.height() > 64.0 {
            self.render_expanded_contents(pm, pill, frame, exp_alpha);
        }
    }

    fn render_idle(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let lx = pill.left + 17.0;
        let ly = pill.center_y();
        fill_circle_fast(pm, self.scale, lx, ly, 5.2, 24, 24, 30, 0.95 * alpha);
        fill_circle_fast(pm, self.scale, lx + 1.2, ly - 1.2, 1.8, 48, 209, 88, 0.85 * alpha);

        let label = if !frame.idle_show_clock {
            "Light".to_string()
        } else if frame.idle_show_seconds {
            format!("{}:{}", frame.clock_hh_mm, frame.clock_ss)
        } else {
            frame.clock_hh_mm.to_string()
        };
        self.draw_text(
            pm,
            &label,
            DipRect::from_xywh(pill.left + 26.0, pill.top, pill.width() - 40.0, pill.height()),
            pill,
            13.0,
            FontRole::Medium,
            AlignX::Center,
            true,
            255,
            255,
            255,
            0.94 * alpha,
        );
    }

    fn render_notification(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let Some(notif) = frame.notification else {
            self.render_idle(pm, pill, frame, alpha);
            return;
        };
        let av_r = DipRect::from_xywh(pill.left + 12.0, pill.center_y() - 18.0, 36.0, 36.0);
        if let Some(ref av) = notif.avatar
            && let Some(av_pm) = bgra_to_rgba_pixmap(av.width, av.height, &av.bgra_premul)
        {
            Self::draw_rounded_pixmap(pm, self.scale, &av_pm, av_r, 18.0, alpha);
        } else {
            fill_rr_fast(pm, self.scale, av_r, 12.0, 10, 132, 255, 0.22 * alpha);
            self.draw_icon_clipped(pm, IconId::Bell, av_r.left + 9.0, av_r.top + 9.0, 18.0, 110, 185, 255, 0.96 * alpha);
        }

        let text_x = av_r.right + 12.0;
        let text_w = (pill.right - 40.0 - text_x).max(60.0);
        let title = if notif.title.is_empty() { "Notification" } else { &notif.title };
        if notif.body.trim().is_empty() {
            self.draw_text(
                pm,
                title,
                DipRect::from_xywh(text_x, pill.top + 8.0, text_w, pill.height() - 16.0),
                pill,
                13.0,
                FontRole::SemiBold,
                AlignX::Leading,
                true,
                255,
                255,
                255,
                0.96 * alpha,
            );
        } else {
            self.draw_text(
                pm,
                title,
                DipRect::from_xywh(text_x, pill.top + 7.0, text_w, 18.0),
                pill,
                12.5,
                FontRole::SemiBold,
                AlignX::Leading,
                true,
                255,
                255,
                255,
                0.96 * alpha,
            );
            self.draw_text(
                pm,
                &notif.body,
                DipRect::from_xywh(text_x, pill.top + 25.0, text_w, 18.0),
                pill,
                11.5,
                FontRole::Regular,
                AlignX::Leading,
                true,
                255,
                255,
                255,
                0.66 * alpha,
            );
        }

        let dis = DipRect::from_xywh(pill.right - 34.0, pill.center_y() - 12.0, 24.0, 24.0);
        if frame.hover_target == Some(HitTarget::DismissNotification) {
            fill_rr_fast(pm, self.scale, dis, 12.0, 255, 255, 255, 0.14 * alpha);
        }
        self.draw_icon_clipped(pm, IconId::Close, dis.left + 5.0, dis.top + 5.0, 14.0, 255, 255, 255, 0.72 * alpha);
    }

    fn render_compact_media(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let art_box = DipRect::from_xywh(pill.left + 9.0, pill.top + 7.0, 22.0, 22.0);
        if let Some((_, ref cov)) = self.cover_rgba {
            Self::draw_rounded_pixmap(pm, self.scale, cov, art_box, 6.0, alpha);
        } else {
            Self::draw_sf_icon(
                &self.icon_cache,
                self.scale,
                pm,
                IconId::Waveform,
                pill.left + 12.0,
                pill.top + 10.0,
                16.0,
                255,
                255,
                255,
                0.86 * alpha,
            );
        }

        let right_reserve = if frame.batteries.is_empty() { 40.0 } else { 62.0 };
        let label = if frame.media.title.is_empty() { "Playing" } else { &frame.media.title };
        self.draw_text(
            pm,
            label,
            DipRect::from_xywh(pill.left + 37.0, pill.top, (pill.width() - 37.0 - right_reserve).max(40.0), pill.height()),
            pill,
            12.5,
            FontRole::Medium,
            AlignX::Leading,
            true,
            255,
            255,
            255,
            0.95 * alpha,
        );

        if let Some(bat) = frame.batteries.first() {
            let cx = pill.right - 46.0;
            let cy = pill.center_y();
            let pct = bat.percent;
            let (cr, cg, cb) = if pct <= 10 { (255, 69, 58) } else if pct <= 20 { (255, 214, 10) } else { (48, 209, 88) };
            Self::draw_arc_ring(pm, self.scale, cx, cy, 7.0, 2.1, (pct as f32) / 100.0, cr, cg, cb, alpha);
        }

        Self::draw_waveform_bars(
            pm,
            self.scale,
            pill.right - 32.0,
            pill.center_y(),
            6,
            2.2,
            3.8,
            19.0,
            &frame.eq_bands,
            frame.media.is_playing,
            frame.eq_color_mode,
            self.cover_palette,
            frame.now_ms,
            alpha,
        );
    }

    fn render_compact(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        if frame.media_visible {
            self.render_compact_media(pm, pill, frame, alpha);
        } else if matches!(frame.focus.phase, FocusPhase::Running | FocusPhase::Paused | FocusPhase::Completed) {
            Self::draw_arc_ring(
                pm,
                self.scale,
                pill.left + 19.0,
                pill.center_y(),
                7.5,
                2.2,
                frame.focus.progress(),
                255,
                159,
                10,
                alpha,
            );
            let mode_lbl = if frame.focus.mode == TimerMode::Stopwatch { "Stopwatch" } else { "Focus" };
            self.draw_text(
                pm,
                &format!("{mode_lbl}  {}", frame.focus.formatted_remaining()),
                DipRect::from_xywh(pill.left + 34.0, pill.top, pill.width() - 48.0, pill.height()),
                pill,
                12.5,
                FontRole::SemiBold,
                AlignX::Leading,
                true,
                255,
                255,
                255,
                0.96 * alpha,
            );
        } else {
            let msg = format!("Shelf · {} files", frame.shelf.len());
            self.draw_text(
                pm,
                &msg,
                DipRect::from_xywh(pill.left + 14.0, pill.top, pill.width() - 28.0, pill.height()),
                pill,
                12.5,
                FontRole::Medium,
                AlignX::Center,
                true,
                255,
                255,
                255,
                0.94 * alpha,
            );
        }
    }

    fn render_split(&mut self, pm: &mut PixmapMut<'_>, frame: &RenderFrameData<'_>, alpha: f32) {
        if let Some(&main_pill) = frame.layout.rects.first() {
            self.render_compact_media(pm, main_pill, frame, alpha);
        }
        if let Some(&badge) = frame.layout.rects.get(1) {
            Self::draw_arc_ring(
                pm,
                self.scale,
                badge.left + 16.0,
                badge.center_y(),
                7.0,
                2.0,
                frame.focus.progress(),
                255,
                159,
                10,
                alpha,
            );
            self.draw_text(
                pm,
                &frame.focus.formatted_remaining(),
                DipRect::from_xywh(badge.left + 26.0, badge.top, badge.width() - 32.0, badge.height()),
                badge,
                11.5,
                FontRole::SemiBold,
                AlignX::Center,
                true,
                255,
                255,
                255,
                0.96 * alpha,
            );
        }
    }

    fn render_volume_hud(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let lvl = if frame.audio.muted { 0.0 } else { frame.vol_level_t.clamp(0.0, 1.0) };
        let icon_shift = lvl * 5.0;
        let muted = frame.audio.muted || frame.audio.volume_pct == 0;
        Self::draw_reactive_speaker(
            &self.icon_cache,
            self.scale,
            pm,
            pill.left + 12.0 + icon_shift,
            pill.center_y() - 10.0,
            20.0,
            muted,
            frame.vol_waves,
            alpha,
        );

        let bar_x = pill.left + 44.0;
        let bar_w = (pill.width() - 92.0).max(40.0);
        let bar_y = pill.center_y() - 3.0;
        fill_rr_fast(pm, self.scale, DipRect::from_xywh(bar_x, bar_y, bar_w, 6.0), 3.0, 255, 255, 255, 0.16 * alpha);
        if lvl > 0.01 {
            fill_rr_fast(pm, self.scale, DipRect::from_xywh(bar_x, bar_y, bar_w * lvl, 6.0), 3.0, 255, 255, 255, 0.94 * alpha);
        }
        self.draw_text(
            pm,
            &format!("{}%", frame.audio.volume_pct),
            DipRect::from_xywh(pill.right - 46.0, pill.top, 36.0, pill.height()),
            pill,
            12.0,
            FontRole::SemiBold,
            AlignX::Trailing,
            true,
            255,
            255,
            255,
            0.94 * alpha,
        );
    }

    fn draw_icon_clipped(&mut self, pm: &mut PixmapMut<'_>, id: IconId, x: f32, y: f32, size: f32, r: u8, g: u8, b: u8, alpha: f32) {
        let Some(ri) = self.get_or_rasterize_icon(id, size) else {
            return;
        };
        let clip_px = [0, 0, pm.width() as i32, pm.height() as i32];
        blend_alpha_mask_into_pixmap(
            pm,
            &ri.alpha,
            ri.size_px,
            ri.size_px,
            (x * self.scale).round() as i32 - 1,
            (y * self.scale).round() as i32 - 1,
            clip_px,
            r,
            g,
            b,
            alpha,
        );
    }

    fn render_expanded_contents(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        self.render_expanded_header(pm, pill, frame, alpha);
        match frame.active_tab {
            IslandTab::Home => self.render_expanded_home(pm, pill, frame, alpha),
            IslandTab::NowPlaying => self.render_expanded_media(pm, pill, frame, alpha),
            IslandTab::Devices => self.render_expanded_devices(pm, pill, frame, alpha),
            IslandTab::Focus => self.render_expanded_focus(pm, pill, frame, alpha),
            IslandTab::Shelf => self.render_expanded_shelf(pm, pill, frame, alpha),
            IslandTab::Notes => self.render_expanded_notes(pm, pill, frame, alpha),
            IslandTab::Settings => self.render_expanded_settings(pm, pill, frame, alpha),
        }

        if let Some(toast) = frame.toast_msg {
            let tw = 172.0;
            let tr = DipRect::from_xywh(pill.center_x() - tw * 0.5, pill.bottom - 20.0, tw, 17.0);
            fill_rr_fast(pm, self.scale, tr, 8.5, 255, 255, 255, 0.94 * alpha);
            self.draw_text(pm, toast, tr, pill, 10.5, FontRole::SemiBold, AlignX::Center, true, 0, 0, 0, 0.95 * alpha);
        }
    }

    fn render_expanded_header(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let tabs = [
            (IslandTab::Home, IconId::Home),
            (IslandTab::NowPlaying, IconId::Waveform),
            (IslandTab::Devices, IconId::Headphones),
            (IslandTab::Focus, IconId::Timer),
            (IslandTab::Shelf, IconId::Shelf),
            (IslandTab::Notes, IconId::Notes),
        ];
        for (i, (tab, icon)) in tabs.iter().enumerate() {
            let r = DipRect::from_xywh(pill.left + 18.0 + (i as f32) * 33.0, pill.top + 12.0, 28.0, 26.0);
            let active = *tab == frame.active_tab;
            let hovered = frame.hover_target == Some(HitTarget::Tab(*tab));
            if active || hovered {
                fill_rr_fast(
                    pm,
                    self.scale,
                    r,
                    12.0,
                    255,
                    255,
                    255,
                    if active { 0.16 * alpha } else { 0.08 * alpha },
                );
            }
            self.draw_icon_clipped(
                pm,
                *icon,
                r.left + 6.0,
                r.top + 5.0,
                16.0,
                255,
                255,
                255,
                (if active { 0.98 } else { 0.62 }) * alpha,
            );
            let dot_col = if *tab == IslandTab::NowPlaying && frame.media.is_playing {
                Some(eq_bar_color(
                    frame.eq_color_mode,
                    2,
                    6,
                    0.95,
                    true,
                    frame.now_ms,
                    self.cover_palette,
                ))
            } else if *tab == IslandTab::Focus && frame.focus.phase == FocusPhase::Running {
                Some((255, 159, 10))
            } else if *tab == IslandTab::Shelf && !frame.shelf.is_empty() {
                Some((10, 132, 255))
            } else {
                None
            };
            if let Some((dr, dg, db)) = dot_col {
                fill_circle_fast(pm, self.scale, r.right - 5.0, r.top + 5.0, 2.1, dr, dg, db, 0.95 * alpha);
            }
        }

        for d in 0..3 {
            let dx = pill.left + 249.5 + (d as f32) * 6.0;
            fill_circle_fast(
                pm,
                self.scale,
                dx,
                pill.top + 25.0,
                1.4,
                255,
                255,
                255,
                (if frame.drag_locked { 0.14 } else { 0.30 }) * alpha,
            );
        }

        let right_btns = [
            (HitTarget::ScreenshotTrigger, IconId::Screenshot, false),
            (HitTarget::CycleMonitor, IconId::Display, false),
            (HitTarget::PinToggle, IconId::Pin, frame.pinned),
            (HitTarget::Tab(IslandTab::Settings), IconId::Sliders, frame.active_tab == IslandTab::Settings),
            (HitTarget::HideOverlay, IconId::Close, false),
        ];
        for (i, (tgt, icon, active)) in right_btns.iter().enumerate() {
            let r = DipRect::from_xywh(pill.left + 300.0 + (i as f32) * 31.0, pill.top + 12.0, 26.0, 26.0);
            let hovered = frame.hover_target == Some(*tgt);
            if *active || hovered {
                let (cr, cg, cb, ca) = if *active { (10, 132, 255, 0.24) } else { (255, 255, 255, 0.10) };
                fill_rr_fast(pm, self.scale, r, 11.0, cr, cg, cb, ca * alpha);
            }
            let (ir, ig, ib, ia) = if *active { (90, 180, 255, 0.98) } else { (255, 255, 255, 0.78) };
            self.draw_icon_clipped(pm, *icon, r.left + 5.0, r.top + 5.0, 16.0, ir, ig, ib, ia * alpha);
        }

        fill_rr_fast(
            pm,
            self.scale,
            DipRect::from_xywh(pill.left + 18.0, pill.top + 42.0, pill.width() - 36.0, 0.75),
            0.0,
            255,
            255,
            255,
            0.08 * alpha,
        );
    }

    fn render_expanded_home(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        self.draw_text(
            pm,
            frame.clock_hh_mm,
            DipRect::from_xywh(x0 + 20.0, y0 + 48.0, 106.0, 46.0),
            pill,
            35.0,
            FontRole::SemiBold,
            AlignX::Leading,
            true,
            255,
            255,
            255,
            0.98 * alpha,
        );
        if frame.idle_show_seconds {
            self.draw_text(
                pm,
                &format!(":{}", frame.clock_ss),
                DipRect::from_xywh(x0 + 130.0, y0 + 51.0, 44.0, 22.0),
                pill,
                14.5,
                FontRole::Medium,
                AlignX::Leading,
                true,
                255,
                255,
                255,
                0.56 * alpha,
            );
        }
        self.draw_text(
            pm,
            frame.date_label,
            DipRect::from_xywh(x0 + 130.0, y0 + 73.0, 122.0, 18.0),
            pill,
            11.5,
            FontRole::Medium,
            AlignX::Leading,
            true,
            255,
            255,
            255,
            0.58 * alpha,
        );

        let chip = DipRect::from_xywh(x0 + 258.0, y0 + 50.0, 194.0, 46.0);
        let chip_hov = frame.hover_target == Some(HitTarget::Tab(IslandTab::NowPlaying));
        fill_rr_fast(
            pm,
            self.scale,
            chip,
            15.0,
            255,
            255,
            255,
            if chip_hov { 0.12 * alpha } else { 0.065 * alpha },
        );
        if !frame.media.title.is_empty() || frame.media.is_playing {
            let art_r = DipRect::from_xywh(chip.left + 9.0, chip.top + 9.0, 28.0, 28.0);
            if let Some((_, ref cov)) = self.cover_rgba {
                Self::draw_rounded_pixmap(pm, self.scale, cov, art_r, 7.0, alpha);
            } else {
                let (ir, ig, ib) = eq_bar_color(
                    frame.eq_color_mode,
                    1,
                    6,
                    0.85,
                    frame.media.is_playing,
                    frame.now_ms,
                    self.cover_palette,
                );
                self.draw_icon_clipped(pm, IconId::Waveform, art_r.left + 5.0, art_r.top + 5.0, 18.0, ir, ig, ib, 0.92 * alpha);
            }
            self.draw_text(
                pm,
                &frame.media.title,
                DipRect::from_xywh(chip.left + 44.0, chip.top + 6.0, 118.0, 18.0),
                pill,
                11.5,
                FontRole::SemiBold,
                AlignX::Leading,
                true,
                255,
                255,
                255,
                0.95 * alpha,
            );
            let sub = if frame.media.artist.is_empty() {
                if frame.media.is_playing { "Playing" } else { "Paused" }
            } else {
                &frame.media.artist
            };
            self.draw_text(
                pm,
                sub,
                DipRect::from_xywh(chip.left + 44.0, chip.top + 23.0, 118.0, 16.0),
                pill,
                10.5,
                FontRole::Regular,
                AlignX::Leading,
                true,
                255,
                255,
                255,
                0.54 * alpha,
            );
            Self::draw_waveform_bars(
                pm,
                self.scale,
                chip.right - 25.0,
                chip.center_y(),
                5,
                2.2,
                3.7,
                16.0,
                &frame.eq_bands,
                frame.media.is_playing,
                frame.eq_color_mode,
                self.cover_palette,
                frame.now_ms,
                alpha,
            );
        } else if let Some(bat) = frame.batteries.first() {
            let cx = chip.left + 24.0;
            let cy = chip.center_y();
            let pct = bat.percent;
            let (cr, cg, cb) = if pct <= 10 { (255, 69, 58) } else if pct <= 20 { (255, 214, 10) } else { (48, 209, 88) };
            Self::draw_arc_ring(pm, self.scale, cx, cy, 12.0, 2.6, (pct as f32) / 100.0, cr, cg, cb, alpha);
            self.draw_icon_clipped(pm, bat.kind.icon(), cx - 7.0, cy - 7.0, 14.0, 255, 255, 255, 0.92 * alpha);
            self.draw_text(pm, &bat.name, DipRect::from_xywh(chip.left + 44.0, chip.top + 6.0, 140.0, 16.0), pill, 11.5, FontRole::SemiBold, AlignX::Leading, true, 255, 255, 255, 0.92 * alpha);
            self.draw_text(pm, &format!("{}% · Vol {}%", bat.percent, frame.audio.volume_pct), DipRect::from_xywh(chip.left + 44.0, chip.top + 23.0, 140.0, 16.0), pill, 10.5, FontRole::Regular, AlignX::Leading, true, 255, 255, 255, 0.56 * alpha);
        } else {
            self.draw_icon_clipped(pm, IconId::Apps, chip.left + 12.0, chip.center_y() - 9.0, 18.0, 255, 255, 255, 0.68 * alpha);
            self.draw_text(pm, "Light Island", DipRect::from_xywh(chip.left + 38.0, chip.top + 6.0, 146.0, 16.0), pill, 12.0, FontRole::SemiBold, AlignX::Leading, true, 255, 255, 255, 0.94 * alpha);
            self.draw_text(pm, &format!("Vol {}% · {}", frame.audio.volume_pct, frame.monitor_label), DipRect::from_xywh(chip.left + 38.0, chip.top + 23.0, 146.0, 16.0), pill, 10.5, FontRole::Regular, AlignX::Leading, true, 255, 255, 255, 0.52 * alpha);
        }

        for (i, app) in frame.quick_apps.iter().take(8).enumerate() {
            let col = (i % 4) as f32;
            let row = (i / 4) as f32;
            let card = DipRect::from_xywh(x0 + 18.0 + col * 112.0, y0 + 110.0 + row * 72.0, 104.0, 64.0);
            let hovered = frame.hover_target == Some(HitTarget::QuickApp(i));
            fill_rr_fast(
                pm,
                self.scale,
                card,
                15.0,
                255,
                255,
                255,
                if hovered { 0.14 * alpha } else { 0.058 * alpha },
            );
            if hovered {
                Self::stroke_rr(pm, self.scale, card, 15.0, 0.85, sk_rgba(255, 255, 255, 0.16 * alpha));
            }
            let icon_box = DipRect::from_xywh(card.center_x() - 14.0, card.top + 8.0, 28.0, 28.0);
            if let Some(scaled_pm) = self.get_or_build_app_icon_scaled(&app.id, 28.0, 7.0) {
                blit_premul_pixmap(
                    pm,
                    &scaled_pm,
                    (icon_box.left * self.scale).round() as i32,
                    (icon_box.top * self.scale).round() as i32,
                    alpha,
                );
            } else {
                let (vid, br, bg, bb, ir, ig, ib) = match app.id.as_str() {
                    "gemini" => (IconId::Gemini, 66, 133, 244, 150, 200, 255),
                    "chatgpt" => (IconId::ChatGpt, 16, 163, 127, 110, 245, 200),
                    "screenshot" => (IconId::Screenshot, 255, 159, 10, 255, 195, 90),
                    _ => (IconId::Apps, 255, 255, 255, 255, 255, 255),
                };
                fill_rr_fast(pm, self.scale, icon_box, 8.0, br, bg, bb, 0.18 * alpha);
                self.draw_icon_clipped(pm, vid, icon_box.left + 4.0, icon_box.top + 4.0, 20.0, ir, ig, ib, 0.96 * alpha);
            }
            self.draw_text(
                pm,
                &app.label,
                DipRect::from_xywh(card.left + 4.0, card.top + 41.0, card.width() - 8.0, 17.0),
                pill,
                11.0,
                FontRole::Medium,
                AlignX::Center,
                true,
                255,
                255,
                255,
                0.92 * alpha,
            );
        }
    }

    fn render_expanded_media(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        let art_rect = DipRect::from_xywh(x0 + 22.0, y0 + 52.0, 56.0, 56.0);
        fill_rr_fast(pm, self.scale, art_rect, 14.0, 255, 255, 255, 0.08 * alpha);
        if let Some((_, ref cov)) = self.cover_rgba {
            Self::draw_rounded_pixmap(pm, self.scale, cov, art_rect, 14.0, alpha);
        } else {
            self.draw_icon_clipped(pm, IconId::Waveform, art_rect.left + 14.0, art_rect.top + 14.0, 28.0, 255, 255, 255, 0.68 * alpha);
        }

        let title = if frame.media.title.is_empty() { "Nothing Playing" } else { &frame.media.title };
        let artist = if frame.media.artist.is_empty() { "Spotifast, browser, or local audio" } else { &frame.media.artist };
        self.draw_text(pm, title, DipRect::from_xywh(x0 + 90.0, y0 + 54.0, 282.0, 22.0), pill, 15.0, FontRole::SemiBold, AlignX::Leading, true, 255, 255, 255, 0.98 * alpha);
        self.draw_text(pm, artist, DipRect::from_xywh(x0 + 90.0, y0 + 77.0, 282.0, 18.0), pill, 12.5, FontRole::Regular, AlignX::Leading, true, 255, 255, 255, 0.56 * alpha);

        let eq_r = DipRect::from_xywh(x0 + 380.0, y0 + 52.0, 38.0, 34.0);
        if frame.hover_target == Some(HitTarget::ToggleEqColor) {
            fill_rr_fast(pm, self.scale, eq_r, 11.0, 255, 255, 255, 0.10 * alpha);
        }
        Self::draw_waveform_bars(
            pm,
            self.scale,
            x0 + 386.0,
            y0 + 69.0,
            6,
            2.8,
            4.6,
            22.0,
            &frame.eq_bands,
            frame.media.is_playing,
            frame.eq_color_mode,
            self.cover_palette,
            frame.now_ms,
            alpha,
        );
        let dis_r = DipRect::from_xywh(x0 + 424.0, y0 + 54.0, 26.0, 26.0);
        if frame.hover_target == Some(HitTarget::DismissMedia) {
            fill_rr_fast(pm, self.scale, dis_r, 13.0, 255, 69, 58, 0.24 * alpha);
        }
        self.draw_icon_clipped(pm, IconId::Dismiss, dis_r.left + 4.0, dis_r.top + 4.0, 18.0, 255, 255, 255, 0.80 * alpha);

        let pos_secs = frame.media.effective_position_secs(frame.now_ms);
        let frac = if frame.media.is_live {
            1.0
        } else if frame.media.duration_secs > 0 {
            (pos_secs as f32 / frame.media.duration_secs as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let seek_y = y0 + 126.0;
        fill_rr_fast(pm, self.scale, DipRect::from_xywh(x0 + SEEK_X_DIP, seek_y, SEEK_W_DIP, 5.0), 2.5, 255, 255, 255, 0.16 * alpha);
        if frac > 0.0 {
            let (fr, fg, fb) = if frame.media.is_live { (255, 69, 58) } else { (255, 255, 255) };
            fill_rr_fast(pm, self.scale, DipRect::from_xywh(x0 + SEEK_X_DIP, seek_y, SEEK_W_DIP * frac, 5.0), 2.5, fr, fg, fb, 0.92 * alpha);
        }
        if frame.hover_target == Some(HitTarget::SeekBar) {
            let kx = x0 + SEEK_X_DIP + SEEK_W_DIP * frac;
            fill_circle_fast(pm, self.scale, kx, seek_y + 2.5, 5.2, 255, 255, 255, 0.98 * alpha);
        }
        self.draw_text(pm, &format_duration(pos_secs), DipRect::from_xywh(x0 + SEEK_X_DIP, y0 + 137.0, 80.0, 16.0), pill, 11.0, FontRole::Medium, AlignX::Leading, true, 255, 255, 255, 0.54 * alpha);
        let right_lbl = if frame.media.is_live { "LIVE".to_string() } else {
            let rem = frame.media.duration_secs.saturating_sub(pos_secs);
            format!("-{}", format_duration(rem))
        };
        let (rr, rg, rb, ra) = if frame.media.is_live { (255, 69, 58, 0.96) } else { (255, 255, 255, 0.54) };
        self.draw_text(pm, &right_lbl, DipRect::from_xywh(x0 + SEEK_X_DIP + SEEK_W_DIP - 80.0, y0 + 137.0, 80.0, 16.0), pill, 11.0, FontRole::SemiBold, AlignX::Trailing, true, rr, rg, rb, ra * alpha);

        if frame.mixer_open {
            self.draw_text(pm, "App Mixer", DipRect::from_xywh(x0 + 22.0, y0 + 155.0, 140.0, 20.0), pill, 12.0, FontRole::SemiBold, AlignX::Leading, true, 255, 255, 255, 0.88 * alpha);
            let back_r = DipRect::from_xywh(x0 + 382.0, y0 + 154.0, 68.0, 22.0);
            fill_rr_fast(pm, self.scale, back_r, 11.0, 255, 255, 255, 0.12 * alpha);
            self.draw_text(pm, "Controls", back_r, pill, 11.0, FontRole::Medium, AlignX::Center, true, 255, 255, 255, 0.94 * alpha);

            if frame.app_sessions.is_empty() {
                self.draw_text(pm, "No active per-app audio streams", DipRect::from_xywh(x0 + 22.0, y0 + 194.0, 428.0, 24.0), pill, 12.0, FontRole::Regular, AlignX::Center, true, 255, 255, 255, 0.52 * alpha);
            } else {
                for (i, sess) in frame.app_sessions.iter().take(3).enumerate() {
                    let ry = y0 + 182.0 + (i as f32) * 24.0;
                    self.draw_icon_clipped(
                        pm,
                        if sess.muted || sess.volume_pct == 0 { IconId::VolumeMute } else { IconId::SpeakerBase },
                        x0 + 24.0,
                        ry + 2.0,
                        15.0,
                        255,
                        255,
                        255,
                        0.88 * alpha,
                    );
                    self.draw_text(pm, &sess.name, DipRect::from_xywh(x0 + 48.0, ry, 108.0, 20.0), pill, 11.5, FontRole::Medium, AlignX::Leading, true, 255, 255, 255, 0.90 * alpha);
                    let track = DipRect::from_xywh(x0 + 162.0, ry + 7.5, 246.0, 5.0);
                    fill_rr_fast(pm, self.scale, track, 2.5, 255, 255, 255, 0.16 * alpha);
                    let sf = if sess.muted { 0.0 } else { (sess.volume_pct as f32) / 100.0 };
                    if sf > 0.01 {
                        fill_rr_fast(pm, self.scale, DipRect::from_xywh(track.left, track.top, track.width() * sf, 5.0), 2.5, 255, 255, 255, 0.92 * alpha);
                    }
                    self.draw_text(pm, &format!("{}%", sess.volume_pct), DipRect::from_xywh(x0 + 412.0, ry, 38.0, 20.0), pill, 11.0, FontRole::Medium, AlignX::Trailing, true, 255, 255, 255, 0.74 * alpha);
                }
            }
            return;
        }

        let dev_pill = DipRect::from_xywh(x0 + 22.0, y0 + 174.0, 72.0, 34.0);
        if frame.hover_target == Some(HitTarget::Tab(IslandTab::Devices)) {
            fill_rr_fast(pm, self.scale, dev_pill, 17.0, 255, 255, 255, 0.12 * alpha);
        }
        if let Some(bat) = frame.batteries.first() {
            let pct = bat.percent;
            let (cr, cg, cb) = if pct <= 10 { (255, 69, 58) } else if pct <= 20 { (255, 214, 10) } else { (48, 209, 88) };
            Self::draw_arc_ring(pm, self.scale, dev_pill.left + 16.0, dev_pill.center_y(), 9.0, 2.3, (pct as f32) / 100.0, cr, cg, cb, alpha);
            self.draw_icon_clipped(pm, bat.kind.icon(), dev_pill.left + 10.5, dev_pill.center_y() - 5.5, 11.0, 255, 255, 255, 0.92 * alpha);
            self.draw_text(pm, &format!("{}%", pct), DipRect::from_xywh(dev_pill.left + 29.0, dev_pill.top, 39.0, 34.0), pill, 11.5, FontRole::Medium, AlignX::Leading, true, 255, 255, 255, 0.74 * alpha);
        } else {
            self.draw_icon_clipped(pm, IconId::Headphones, dev_pill.left + 10.0, dev_pill.center_y() - 8.0, 16.0, 255, 255, 255, 0.75 * alpha);
            self.draw_text(pm, "Gear", DipRect::from_xywh(dev_pill.left + 30.0, dev_pill.top, 38.0, 34.0), pill, 11.0, FontRole::Medium, AlignX::Leading, true, 255, 255, 255, 0.70 * alpha);
        }

        let mix_r = DipRect::from_xywh(x0 + 100.0, y0 + 174.0, 34.0, 34.0);
        if frame.hover_target == Some(HitTarget::ToggleMixer) {
            fill_rr_fast(pm, self.scale, mix_r, 17.0, 255, 255, 255, 0.12 * alpha);
        }
        self.draw_icon_clipped(pm, IconId::Sliders, mix_r.left + 8.0, mix_r.top + 8.0, 18.0, 255, 255, 255, 0.78 * alpha);

        if frame.hover_target == Some(HitTarget::PrevTrack) {
            fill_rr_fast(pm, self.scale, DipRect::from_xywh(x0 + 170.0, y0 + 172.0, 36.0, 36.0), 18.0, 255, 255, 255, 0.12 * alpha);
        }
        self.draw_icon_clipped(pm, IconId::Prev, x0 + 178.0, y0 + 180.0, 20.0, 255, 255, 255, 0.94 * alpha);

        let play_bg = if frame.hover_target == Some(HitTarget::PlayPause) { 0.22 } else { 0.13 };
        fill_rr_fast(pm, self.scale, DipRect::from_xywh(x0 + 214.0, y0 + 168.0, 44.0, 44.0), 22.0, 255, 255, 255, play_bg * alpha);
        self.draw_icon_clipped(pm, if frame.media.is_playing { IconId::Pause } else { IconId::Play }, x0 + 225.0, y0 + 179.0, 22.0, 255, 255, 255, 0.98 * alpha);

        if frame.hover_target == Some(HitTarget::NextTrack) {
            fill_rr_fast(pm, self.scale, DipRect::from_xywh(x0 + 266.0, y0 + 172.0, 36.0, 36.0), 18.0, 255, 255, 255, 0.12 * alpha);
        }
        self.draw_icon_clipped(pm, IconId::Next, x0 + 274.0, y0 + 180.0, 20.0, 255, 255, 255, 0.94 * alpha);

        let ve = frame.vol_expand_t.clamp(0.0, 1.0);
        let cap_w = lerp(42.0, 138.0, ve);
        let cap_x = x0 + 450.0 - cap_w;
        let cap_r = DipRect::from_xywh(cap_x, y0 + 172.0, cap_w, 36.0);
        if ve > 0.04 || matches!(frame.hover_target, Some(HitTarget::VolumeMute | HitTarget::VolumeBar)) {
            fill_rr_fast(pm, self.scale, cap_r, 18.0, 255, 255, 255, lerp(0.08, 0.13, ve) * alpha);
        }
        let vf = if frame.audio.muted { 0.0 } else { frame.vol_level_t.clamp(0.0, 1.0) };
        let muted = frame.audio.muted || frame.audio.volume_pct == 0;
        let spk_shift = if ve > 0.25 { vf * 2.5 } else { 0.0 };
        Self::draw_reactive_speaker(&self.icon_cache, self.scale, pm, cap_x + 9.0 + spk_shift, y0 + 180.0, 20.0, muted, frame.vol_waves, alpha);

        if ve > 0.12 && cap_w > 64.0 {
            let track_w = (cap_w - 48.0).max(16.0);
            let track_x = cap_x + 38.0;
            let track_y = y0 + 187.5;
            let va = smoothstep((ve - 0.12) / 0.6) * alpha;
            fill_rr_fast(pm, self.scale, DipRect::from_xywh(track_x, track_y, track_w, 5.0), 2.5, 255, 255, 255, 0.22 * va);
            if vf > 0.0 {
                fill_rr_fast(pm, self.scale, DipRect::from_xywh(track_x, track_y, track_w * vf, 5.0), 2.5, 255, 255, 255, 0.94 * va);
            }
            fill_circle_fast(pm, self.scale, track_x + track_w * vf, track_y + 2.5, 5.0, 255, 255, 255, 0.98 * va);
        }
    }

    fn render_expanded_devices(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        self.draw_text(pm, "Wireless Devices", DipRect::from_xywh(x0 + 18.0, y0 + 52.0, 220.0, 24.0), pill, 13.5, FontRole::SemiBold, AlignX::Leading, true, 255, 255, 255, 0.92 * alpha);
        let ref_r = DipRect::from_xywh(x0 + 384.0, y0 + 52.0, 68.0, 24.0);
        if frame.hover_target == Some(HitTarget::RefreshDevices) {
            fill_rr_fast(pm, self.scale, ref_r, 12.0, 10, 132, 255, 0.22 * alpha);
        } else {
            fill_rr_fast(pm, self.scale, ref_r, 12.0, 255, 255, 255, 0.06 * alpha);
        }
        self.draw_text(pm, "Refresh", ref_r, pill, 11.5, FontRole::Medium, AlignX::Center, true, 100, 180, 255, 0.96 * alpha);

        if frame.batteries.is_empty() {
            self.draw_icon_clipped(pm, IconId::AirPods, pill.center_x() - 18.0, y0 + 110.0, 36.0, 255, 255, 255, 0.36 * alpha);
            self.draw_text(pm, "No Bluetooth / Xbox wireless batteries detected", DipRect::from_xywh(x0 + 24.0, y0 + 158.0, 424.0, 24.0), pill, 12.5, FontRole::Regular, AlignX::Center, true, 255, 255, 255, 0.56 * alpha);
            return;
        }

        for (i, dev) in frame.batteries.iter().take(4).enumerate() {
            let card = DipRect::from_xywh(x0 + 18.0 + (i as f32) * 111.0, y0 + 88.0, 103.0, 148.0);
            fill_rr_fast(pm, self.scale, card, 18.0, 255, 255, 255, 0.058 * alpha);
            let cx = card.center_x();
            let cy = card.top + 46.0;
            let (cr, cg, cb) = if dev.percent <= 10 { (255, 69, 58) } else if dev.percent <= 20 { (255, 214, 10) } else { (48, 209, 88) };
            Self::draw_arc_ring(pm, self.scale, cx, cy, 24.0, 4.2, (dev.percent as f32) / 100.0, cr, cg, cb, alpha);
            self.draw_icon_clipped(pm, dev.kind.icon(), cx - 10.0, cy - 10.0, 20.0, 255, 255, 255, 0.95 * alpha);
            self.draw_text(pm, &format!("{}%", dev.percent), DipRect::from_xywh(card.left + 4.0, card.top + 86.0, card.width() - 8.0, 24.0), pill, 16.0, FontRole::SemiBold, AlignX::Center, true, 255, 255, 255, 0.96 * alpha);
            self.draw_text(pm, &dev.name, DipRect::from_xywh(card.left + 6.0, card.top + 114.0, card.width() - 12.0, 18.0), pill, 11.0, FontRole::Regular, AlignX::Center, true, 255, 255, 255, 0.56 * alpha);
        }
    }

    fn render_expanded_focus(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        let cx = x0 + 112.0;
        let cy = y0 + 150.0;
        let ring_r = 62.0;
        let frac = frame.focus.progress().clamp(0.0, 1.0);
        let (ar, ag, ab) = match frame.focus.phase {
            FocusPhase::Completed => (48, 209, 88),
            _ if frame.focus.mode == TimerMode::Stopwatch => (10, 132, 255),
            _ => (255, 159, 10),
        };

        fill_circle_fast(pm, self.scale, cx, cy, ring_r + 6.0, 255, 255, 255, 0.03 * alpha);
        let mut pb_dim = PathBuilder::new();
        let mut pb_lit = PathBuilder::new();
        for tick in 0..60 {
            let ang = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * ((tick as f32) / 60.0);
            let major = tick % 5 == 0;
            let r_in = ring_r - if major { 14.5 } else { 11.0 };
            let r_out = ring_r - 7.5;
            let lit = frac > 0.005 && ((tick as f32) / 60.0) <= frac;
            let pb = if lit { &mut pb_lit } else { &mut pb_dim };
            pb.move_to(cx + r_in * ang.cos(), cy + r_in * ang.sin());
            pb.line_to(cx + r_out * ang.cos(), cy + r_out * ang.sin());
        }
        let xf_ticks = Transform::from_scale(self.scale, self.scale);
        let mut tick_paint = Paint::default();
        tick_paint.anti_alias = true;
        let tick_stroke = Stroke { width: 1.15, line_cap: tiny_skia::LineCap::Round, ..Stroke::default() };
        if let Some(dim_p) = pb_dim.finish() {
            tick_paint.set_color(sk_rgba(255, 255, 255, 0.16 * alpha));
            pm.stroke_path(&dim_p, &tick_paint, &tick_stroke, xf_ticks, None);
        }
        if let Some(lit_p) = pb_lit.finish() {
            tick_paint.set_color(sk_rgba(ar, ag, ab, 0.72 * alpha));
            pm.stroke_path(&lit_p, &tick_paint, &tick_stroke, xf_ticks, None);
        }

        Self::draw_arc_ring(pm, self.scale, cx, cy, ring_r, 5.5, frac, ar, ag, ab, alpha);
        if frac > 0.01 {
            let tip_a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * frac.min(0.999);
            fill_circle_fast(
                pm,
                self.scale,
                cx + ring_r * tip_a.cos(),
                cy + ring_r * tip_a.sin(),
                3.6,
                255,
                255,
                255,
                0.96 * alpha,
            );
        }

        self.draw_text(pm, &frame.focus.formatted_remaining(), DipRect::from_xywh(cx - 52.0, cy - 22.0, 104.0, 34.0), pill, 27.0, FontRole::SemiBold, AlignX::Center, true, 255, 255, 255, 0.98 * alpha);
        let sub = match frame.focus.phase {
            FocusPhase::Idle if frame.focus.mode == TimerMode::Stopwatch => "Stopwatch",
            FocusPhase::Idle => "Ready",
            FocusPhase::Running => "Running",
            FocusPhase::Paused => "Paused",
            FocusPhase::Completed => "Complete!",
        };
        let badge_r = DipRect::from_xywh(cx - 34.0, cy + 12.0, 68.0, 18.0);
        fill_rr_fast(pm, self.scale, badge_r, 9.0, ar, ag, ab, 0.16 * alpha);
        self.draw_text(pm, sub, badge_r, pill, 10.5, FontRole::SemiBold, AlignX::Center, true, ar, ag, ab, 0.96 * alpha);

        let mode_r = DipRect::from_xywh(x0 + 210.0, y0 + 54.0, 242.0, 32.0);
        fill_rr_fast(pm, self.scale, mode_r, 15.0, 255, 255, 255, 0.065 * alpha);
        let half_w = 117.0;
        let active_r = if frame.focus.mode == TimerMode::Countdown {
            DipRect::from_xywh(mode_r.left + 3.0, mode_r.top + 3.0, half_w, 26.0)
        } else {
            DipRect::from_xywh(mode_r.left + 122.0, mode_r.top + 3.0, half_w, 26.0)
        };
        fill_rr_fast(pm, self.scale, active_r, 12.0, 255, 255, 255, 0.16 * alpha);
        self.draw_text(pm, "Timer", DipRect::from_xywh(mode_r.left + 3.0, mode_r.top + 3.0, half_w, 26.0), pill, 11.5, FontRole::SemiBold, AlignX::Center, true, 255, 255, 255, (if frame.focus.mode == TimerMode::Countdown { 0.98 } else { 0.56 }) * alpha);
        self.draw_text(pm, "Stopwatch", DipRect::from_xywh(mode_r.left + 122.0, mode_r.top + 3.0, half_w, 26.0), pill, 11.5, FontRole::SemiBold, AlignX::Center, true, 255, 255, 255, (if frame.focus.mode == TimerMode::Stopwatch { 0.98 } else { 0.56 }) * alpha);

        for (i, &mins) in [5u32, 15, 25, 45].iter().enumerate() {
            let chip = DipRect::from_xywh(x0 + 210.0 + (i as f32) * 62.0, y0 + 96.0, 56.0, 32.0);
            let act = frame.focus.mode == TimerMode::Countdown && frame.focus.duration_secs == mins * 60;
            let hov = frame.hover_target == Some(HitTarget::TimerPreset(mins));
            fill_rr_fast(pm, self.scale, chip, 12.0, 255, 255, 255, if act { 0.22 * alpha } else if hov { 0.14 * alpha } else { 0.08 * alpha });
            self.draw_text(pm, &format!("{mins}m"), chip, pill, 12.0, FontRole::SemiBold, AlignX::Center, true, 255, 255, 255, 0.95 * alpha);
        }
        for (x_off, lbl, delta) in [(210.0, "-1m", -1i32), (335.0, "+1m", 1i32)] {
            let adj = DipRect::from_xywh(x0 + x_off, y0 + 136.0, 117.0, 30.0);
            let hov = frame.hover_target == Some(HitTarget::TimerAdjust(delta));
            fill_rr_fast(pm, self.scale, adj, 12.0, 255, 255, 255, if hov { 0.13 * alpha } else { 0.07 * alpha });
            self.draw_text(pm, lbl, adj, pill, 12.0, FontRole::Medium, AlignX::Center, true, 255, 255, 255, 0.86 * alpha);
        }

        let btn_t = DipRect::from_xywh(x0 + 210.0, y0 + 180.0, 152.0, 42.0);
        fill_rr_fast(pm, self.scale, btn_t, 19.0, ar, ag, ab, if frame.hover_target == Some(HitTarget::TimerToggle) { 1.0 * alpha } else { 0.90 * alpha });
        let t_lbl = match frame.focus.phase {
            FocusPhase::Running => "Pause",
            FocusPhase::Paused => "Resume",
            _ => "Start",
        };
        self.draw_text(pm, t_lbl, btn_t, pill, 13.5, FontRole::SemiBold, AlignX::Center, true, 0, 0, 0, 0.95 * alpha);

        let btn_r = DipRect::from_xywh(x0 + 370.0, y0 + 180.0, 82.0, 42.0);
        fill_rr_fast(pm, self.scale, btn_r, 19.0, 255, 255, 255, if frame.hover_target == Some(HitTarget::TimerReset) { 0.16 * alpha } else { 0.10 * alpha });
        self.draw_text(pm, "Reset", btn_r, pill, 12.5, FontRole::Medium, AlignX::Center, true, 255, 255, 255, 0.92 * alpha);
    }

    fn render_expanded_shelf(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        self.draw_text(pm, &format!("File Shelf ({})", frame.shelf.len()), DipRect::from_xywh(x0 + 18.0, y0 + 52.0, 220.0, 24.0), pill, 13.5, FontRole::SemiBold, AlignX::Leading, true, 255, 255, 255, 0.92 * alpha);
        if !frame.shelf.is_empty() {
            let clr = DipRect::from_xywh(x0 + 384.0, y0 + 52.0, 68.0, 24.0);
            fill_rr_fast(pm, self.scale, clr, 12.0, 255, 69, 58, if frame.hover_target == Some(HitTarget::ShelfClear) { 0.24 * alpha } else { 0.16 * alpha });
            self.draw_text(pm, "Clear", clr, pill, 11.5, FontRole::Medium, AlignX::Center, true, 255, 69, 58, 0.96 * alpha);
        }
        if frame.shelf.is_empty() {
            let zone = DipRect::from_xywh(x0 + 20.0, y0 + 88.0, 432.0, 150.0);
            fill_rr_fast(pm, self.scale, zone, 20.0, 10, 132, 255, if frame.shelf_drag_over { 0.18 * alpha } else { 0.04 * alpha });
            Self::stroke_rr(pm, self.scale, zone, 20.0, 1.2, sk_rgba(255, 255, 255, if frame.shelf_drag_over { 0.45 * alpha } else { 0.12 * alpha }));
            self.draw_icon_clipped(pm, IconId::Shelf, pill.center_x() - 17.0, y0 + 118.0, 34.0, 255, 255, 255, 0.72 * alpha);
            self.draw_text(
                pm,
                if frame.shelf_drag_over { "Release to drop onto Shelf" } else { "Drag & drop files onto the pill to stash & drag out" },
                DipRect::from_xywh(x0 + 28.0, y0 + 164.0, 416.0, 24.0),
                pill,
                12.5,
                FontRole::Regular,
                AlignX::Center,
                true,
                255,
                255,
                255,
                0.64 * alpha,
            );
            return;
        }
        for (i, item) in frame.shelf.iter().take(5).enumerate() {
            let ry = y0 + 86.0 + (i as f32) * 32.0;
            let row = DipRect::from_xywh(x0 + 18.0, ry, 400.0, 28.0);
            let row_hov = frame.hover_target == Some(HitTarget::ShelfOpen(i));
            fill_rr_fast(pm, self.scale, row, 10.0, 255, 255, 255, if row_hov { 0.11 * alpha } else { 0.06 * alpha });
            self.draw_text(pm, &item.display_name, DipRect::from_xywh(row.left + 10.0, row.top, 294.0, 28.0), pill, 12.0, FontRole::Medium, AlignX::Leading, true, 255, 255, 255, 0.94 * alpha);
            self.draw_text(pm, &item.size_label, DipRect::from_xywh(row.left + 310.0, row.top, 80.0, 28.0), pill, 11.0, FontRole::Regular, AlignX::Trailing, true, 255, 255, 255, 0.56 * alpha);
            let rem_r = DipRect::from_xywh(x0 + 424.0, ry, 28.0, 28.0);
            if frame.hover_target == Some(HitTarget::ShelfRemove(i)) {
                fill_rr_fast(pm, self.scale, rem_r, 10.0, 255, 69, 58, 0.20 * alpha);
            }
            self.draw_icon_clipped(pm, IconId::Close, rem_r.left + 6.0, rem_r.top + 6.0, 16.0, 255, 255, 255, 0.68 * alpha);
        }
    }

    fn render_expanded_notes(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        let inp = DipRect::from_xywh(x0 + 18.0, y0 + 54.0, 200.0, 32.0);
        fill_rr_fast(pm, self.scale, inp, 12.0, 255, 255, 255, if frame.note_input_focused { 0.14 * alpha } else { 0.07 * alpha });
        if frame.note_input_focused {
            Self::stroke_rr(pm, self.scale, inp, 12.0, 1.2, sk_rgba(10, 132, 255, 0.90 * alpha));
        }
        let cursor = if frame.note_input_focused && (frame.now_ms / 500).is_multiple_of(2) { "|" } else { "" };
        let draft_disp = format!("{}{}", frame.note_draft, cursor);
        let disp_txt = if frame.note_draft.is_empty() && !frame.note_input_focused {
            "+ Add task or note..."
        } else if frame.note_draft.is_empty() && frame.note_input_focused {
            if cursor.is_empty() { "Type note & press Enter..." } else { "|" }
        } else {
            &draft_disp
        };
        let txt_alpha = if frame.note_draft.is_empty() && !frame.note_input_focused { 0.46 } else { 0.96 };
        self.draw_text(pm, disp_txt, DipRect::from_xywh(inp.left + 10.0, inp.top, inp.width() - 18.0, inp.height()), pill, 11.5, FontRole::Regular, AlignX::Leading, true, 255, 255, 255, txt_alpha * alpha);

        let add_btn = DipRect::from_xywh(x0 + 222.0, y0 + 54.0, 32.0, 32.0);
        fill_rr_fast(pm, self.scale, add_btn, 12.0, 10, 132, 255, if frame.hover_target == Some(HitTarget::NoteAddSubmit) { 0.98 * alpha } else { 0.84 * alpha });
        self.draw_icon_clipped(pm, IconId::Plus, add_btn.left + 8.0, add_btn.top + 8.0, 16.0, 255, 255, 255, 0.98 * alpha);

        if frame.notes.is_empty() {
            self.draw_text(pm, "No tasks yet — click above to add", DipRect::from_xywh(x0 + 18.0, y0 + 132.0, 236.0, 24.0), pill, 11.5, FontRole::Regular, AlignX::Center, true, 255, 255, 255, 0.46 * alpha);
        } else {
            for (i, n) in frame.notes.iter().take(4).enumerate() {
                let ry = y0 + 94.0 + (i as f32) * 38.0;
                let row = DipRect::from_xywh(x0 + 18.0, ry, 204.0, 32.0);
                let row_hov = frame.hover_target == Some(HitTarget::NoteToggle(i));
                fill_rr_fast(pm, self.scale, row, 10.0, 255, 255, 255, if row_hov { 0.10 * alpha } else { 0.055 * alpha });
                let chk = DipRect::from_xywh(row.left + 8.0, row.top + 8.0, 16.0, 16.0);
                fill_rr_fast(pm, self.scale, chk, 8.0, 48, 209, 88, if n.done { 0.92 * alpha } else { 0.14 * alpha });
                if n.done {
                    self.draw_icon_clipped(pm, IconId::Check, chk.left + 2.0, chk.top + 2.0, 12.0, 0, 0, 0, 0.95 * alpha);
                }
                self.draw_text(pm, &n.text, DipRect::from_xywh(row.left + 32.0, row.top, 164.0, 32.0), pill, 11.5, FontRole::Medium, AlignX::Leading, true, 255, 255, 255, (if n.done { 0.42 } else { 0.92 }) * alpha);
                let del_r = DipRect::from_xywh(x0 + 226.0, ry, 28.0, 32.0);
                if frame.hover_target == Some(HitTarget::NoteDelete(i)) {
                    fill_rr_fast(pm, self.scale, del_r, 10.0, 255, 69, 58, 0.18 * alpha);
                }
                self.draw_icon_clipped(pm, IconId::Close, del_r.left + 7.0, del_r.top + 9.0, 14.0, 255, 255, 255, 0.58 * alpha);
            }
        }

        fill_rr_fast(pm, self.scale, DipRect::from_xywh(x0 + 259.0, y0 + 54.0, 0.75, 192.0), 0.0, 255, 255, 255, 0.08 * alpha);
        self.draw_text(pm, "Clipboard", DipRect::from_xywh(x0 + 266.0, y0 + 54.0, 128.0, 24.0), pill, 12.5, FontRole::SemiBold, AlignX::Leading, true, 255, 255, 255, 0.90 * alpha);
        let c_clr = DipRect::from_xywh(x0 + 404.0, y0 + 54.0, 48.0, 24.0);
        if frame.hover_target == Some(HitTarget::ClipClear) {
            fill_rr_fast(pm, self.scale, c_clr, 10.0, 255, 69, 58, 0.18 * alpha);
        }
        self.draw_text(pm, "Clear", c_clr, pill, 11.0, FontRole::Medium, AlignX::Center, true, 255, 69, 58, 0.92 * alpha);

        if frame.clips.is_empty() {
            self.draw_text(pm, "Copy text anywhere to capture", DipRect::from_xywh(x0 + 266.0, y0 + 132.0, 186.0, 24.0), pill, 11.0, FontRole::Regular, AlignX::Center, true, 255, 255, 255, 0.45 * alpha);
        } else {
            for (i, c) in frame.clips.iter().take(4).enumerate() {
                let ry = y0 + 88.0 + (i as f32) * 40.0;
                let row = DipRect::from_xywh(x0 + 266.0, ry, 186.0, 34.0);
                let hov = frame.hover_target == Some(HitTarget::ClipCopy(i));
                fill_rr_fast(pm, self.scale, row, 10.0, 255, 255, 255, if hov { 0.12 * alpha } else { 0.058 * alpha });
                self.draw_text(pm, &c.preview, DipRect::from_xywh(row.left + 8.0, row.top, row.width() - 16.0, 34.0), pill, 11.0, FontRole::Regular, AlignX::Leading, true, 255, 255, 255, 0.90 * alpha);
            }
        }
    }

    fn render_expanded_settings(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        self.draw_text(pm, "Dock & Behavior", DipRect::from_xywh(x0 + 18.0, y0 + 48.0, 200.0, 18.0), pill, 12.0, FontRole::SemiBold, AlignX::Leading, true, 255, 255, 255, 0.88 * alpha);

        let docks = [
            (0u8, "Top", matches!(frame.dock_position, DockPosition::TopCenter)),
            (1u8, "Left", matches!(frame.dock_position, DockPosition::Left)),
            (2u8, "Right", matches!(frame.dock_position, DockPosition::Right)),
            (3u8, "Bottom", matches!(frame.dock_position, DockPosition::Bottom)),
        ];
        for (i, lbl, active) in docks {
            let btn = DipRect::from_xywh(x0 + 18.0 + (i as f32) * 80.0, y0 + 70.0, 74.0, 28.0);
            let hov = frame.hover_target == Some(HitTarget::SetDock(i));
            fill_rr_fast(pm, self.scale, btn, 12.0, 255, 255, 255, if active { 0.22 * alpha } else if hov { 0.13 * alpha } else { 0.07 * alpha });
            self.draw_text(pm, lbl, btn, pill, 11.5, FontRole::SemiBold, AlignX::Center, true, 255, 255, 255, 0.95 * alpha);
        }
        let rst = DipRect::from_xywh(x0 + 342.0, y0 + 70.0, 110.0, 28.0);
        fill_rr_fast(pm, self.scale, rst, 12.0, 10, 132, 255, if frame.hover_target == Some(HitTarget::ResetPosition) { 0.30 * alpha } else { 0.22 * alpha });
        self.draw_text(pm, "Center Reset", rst, pill, 11.5, FontRole::SemiBold, AlignX::Center, true, 120, 190, 255, 0.96 * alpha);

        let rows = [
            ("Lock Position", frame.drag_locked, HitTarget::ToggleDragLock),
            ("Idle Clock", frame.idle_show_clock, HitTarget::ToggleIdleClock),
            ("Home Seconds", frame.idle_show_seconds, HitTarget::ToggleIdleSeconds),
            ("Fullscreen Hide", frame.auto_hide_fullscreen, HitTarget::ToggleAutoHide),
            ("Run at Startup", frame.autostart_enabled, HitTarget::ToggleAutostart),
            ("RGB Equalizer", frame.eq_color_mode == EqColorMode::Rgb, HitTarget::ToggleEqColor),
        ];
        for (idx, (lbl, on, tgt)) in rows.iter().enumerate() {
            let col = (idx % 2) as f32;
            let row = (idx / 2) as f32;
            let card = DipRect::from_xywh(x0 + 18.0 + col * 221.0, y0 + 106.0 + row * 35.0, 213.0, 30.0);
            let hov = frame.hover_target == Some(*tgt);
            fill_rr_fast(pm, self.scale, card, 12.0, 255, 255, 255, if hov { 0.12 * alpha } else { 0.06 * alpha });
            self.draw_text(pm, lbl, DipRect::from_xywh(card.left + 12.0, card.top, 146.0, 30.0), pill, 11.5, FontRole::Medium, AlignX::Leading, true, 255, 255, 255, 0.92 * alpha);
            let sw_track = DipRect::from_xywh(card.right - 42.0, card.top + 6.0, 32.0, 18.0);
            if *on {
                fill_rr_fast(pm, self.scale, sw_track, 9.0, 48, 209, 88, 0.92 * alpha);
            } else {
                fill_rr_fast(pm, self.scale, sw_track, 9.0, 255, 255, 255, 0.18 * alpha);
            }
            let thumb_cx = if *on { sw_track.right - 9.0 } else { sw_track.left + 9.0 };
            fill_circle_fast(pm, self.scale, thumb_cx, sw_track.center_y(), 6.6, 255, 255, 255, 0.98 * alpha);
        }

        let mon_card = DipRect::from_xywh(x0 + 18.0, y0 + 211.0, 434.0, 30.0);
        let mon_hov = frame.hover_target == Some(HitTarget::CycleMonitor);
        fill_rr_fast(pm, self.scale, mon_card, 12.0, 255, 255, 255, if mon_hov { 0.12 * alpha } else { 0.06 * alpha });
        self.draw_text(pm, &format!("Monitor: {}", frame.monitor_label), DipRect::from_xywh(mon_card.left + 12.0, mon_card.top, 380.0, 30.0), pill, 11.5, FontRole::Medium, AlignX::Leading, true, 255, 255, 255, 0.92 * alpha);
        self.draw_icon_clipped(pm, IconId::Display, mon_card.right - 28.0, mon_card.top + 7.0, 16.0, 255, 255, 255, 0.86 * alpha);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::default_quick_apps;

    #[test]
    fn dock_directions_expand_upward_from_bottom_and_inward_from_sides() {
        let (idle_bot, _) = compute_target_rect(IslandVisualState::Idle, DockPosition::Bottom, HOST_W_DIP, HOST_H_DIP);
        let (exp_bot, _) = compute_target_rect(IslandVisualState::Expanded, DockPosition::Bottom, HOST_W_DIP, HOST_H_DIP);
        assert!((idle_bot.bottom - exp_bot.bottom).abs() < 0.5, "bottom dock must stay anchored at bottom");
        assert!(exp_bot.top < idle_bot.top - 100.0, "bottom dock must expand UPWARD");

        let (idle_left, _) = compute_target_rect(IslandVisualState::Idle, DockPosition::Left, HOST_W_DIP, HOST_H_DIP);
        let (exp_left, _) = compute_target_rect(IslandVisualState::Expanded, DockPosition::Left, HOST_W_DIP, HOST_H_DIP);
        assert!((idle_left.left - exp_left.left).abs() < 0.5);
        assert!(exp_left.right > idle_left.right + 150.0, "left dock must expand rightward");

        let (idle_right, _) = compute_target_rect(IslandVisualState::Idle, DockPosition::Right, HOST_W_DIP, HOST_H_DIP);
        let (exp_right, _) = compute_target_rect(IslandVisualState::Expanded, DockPosition::Right, HOST_W_DIP, HOST_H_DIP);
        assert!((idle_right.right - exp_right.right).abs() < 0.5);
        assert!(exp_right.left < idle_right.left - 150.0, "right dock must expand leftward");
    }

    #[test]
    fn expanded_hit_regions_cover_all_7_tabs_without_overlap() {
        let (pill, _) = compute_target_rect(IslandVisualState::Expanded, DockPosition::TopCenter, HOST_W_DIP, HOST_H_DIP);
        for (tab, mixer, vol_t) in [
            (IslandTab::Home, false, 0.0),
            (IslandTab::NowPlaying, false, 1.0),
            (IslandTab::NowPlaying, true, 0.0),
            (IslandTab::Devices, false, 0.0),
            (IslandTab::Focus, false, 0.0),
            (IslandTab::Shelf, false, 0.0),
            (IslandTab::Notes, false, 0.0),
            (IslandTab::Settings, false, 0.0),
        ] {
            let regions = expanded_hit_regions(pill, tab, 4, 8, 4, 4, mixer, 3, vol_t);
            assert!(!regions.is_empty(), "empty hit regions for {:?}", tab);
            for (i, a) in regions.iter().enumerate() {
                assert!(
                    a.rect.left >= pill.left - 0.1
                        && a.rect.right <= pill.right + 0.1
                        && a.rect.top >= pill.top - 0.1
                        && a.rect.bottom <= pill.bottom + 0.1,
                    "hit target {:?} outside expanded pill on {:?}",
                    a.target,
                    tab
                );
                for b in &regions[i + 1..] {
                    assert!(
                        !a.rect.overlaps(b.rect),
                        "overlapping hit regions {:?} and {:?} on {:?}",
                        a.target,
                        b.target,
                        tab
                    );
                }
            }
        }
    }

    #[test]
    fn headless_tiny_skia_renderer_draws_and_meets_144hz_budget() {
        let w_px = (HOST_W_DIP * 1.25).round() as u32;
        let h_px = (HOST_H_DIP * 1.25).round() as u32;
        let mut r = Renderer::new_headless(w_px, h_px, 120).expect("headless renderer init");
        let apps = default_quick_apps();
        let layout = compute_pill_layout(IslandVisualState::Expanded, 1.0, 0.0, HOST_W_DIP);
        let mid_layout = compute_pill_layout(IslandVisualState::Expanded, 0.55, 0.0, HOST_W_DIP);
        let media = MediaSnapshot {
            app_id: "spotifast.exe".into(),
            title: "Midnight City".into(),
            artist: "M83".into(),
            is_playing: true,
            position_secs: 64,
            duration_secs: 243,
            ..Default::default()
        };
        let audio = AudioSnapshot { volume_pct: 72, muted: false, available: true };
        let focus = FocusTimer::new(25);
        let frame = RenderFrameData {
            visual_state: IslandVisualState::Expanded,
            layout: &layout,
            expand_t: 1.0,
            vol_expand_t: 0.7,
            vol_level_t: 0.72,
            vol_waves: [1.0, 0.85, 0.72],
            active_tab: IslandTab::Home,
            dock_position: DockPosition::TopCenter,
            drag_locked: false,
            pinned: false,
            snap_preview: None,
            idle_show_clock: true,
            idle_show_seconds: true,
            auto_hide_fullscreen: true,
            autostart_enabled: false,
            monitor_label: "DISPLAY1",
            clock_hh_mm: "22:15",
            clock_ss: "08",
            date_label: "Sun · Nov 29",
            media: &media,
            media_visible: true,
            eq_bands: [0.85, 0.72, 0.95, 0.64, 0.48, 0.35],
            eq_color_mode: EqColorMode::Rgb,
            audio: &audio,
            app_sessions: &[],
            mixer_open: false,
            batteries: &[],
            focus: &focus,
            shelf: &[],
            shelf_drag_over: false,
            quick_apps: &apps,
            notes: &[],
            note_draft: "",
            note_input_focused: false,
            clips: &[],
            notification: None,
            toast_msg: None,
            now_ms: 12_345,
            hover_target: None,
        };
        let mid_frame = RenderFrameData {
            visual_state: IslandVisualState::Expanded,
            layout: &mid_layout,
            expand_t: 0.55,
            ..frame
        };
        // Warmup text cache once, then measure steady-state 144Hz frame time across 30 frames
        let _ = r.render_to_pixmap(&frame);
        let _ = r.render_to_pixmap(&mid_frame);
        let (dc, ds, dm, db) = r.profile_phases(&frame);
        let t0 = std::time::Instant::now();
        for _ in 0..30 {
            let _ = r.render_to_pixmap(&frame);
        }
        let avg_ms = (t0.elapsed().as_secs_f64() * 1000.0) / 30.0;
        let t1 = std::time::Instant::now();
        for _ in 0..30 {
            let _ = r.render_to_pixmap(&mid_frame);
        }
        let mid_avg_ms = (t1.elapsed().as_secs_f64() * 1000.0) / 30.0;
        let px = r.render_to_pixmap(&frame);
        eprintln!(
            "tiny-skia warm Expanded avg={avg_ms:.3} ms, mid-transition(0.55) avg={mid_avg_ms:.3} ms (clear={dc:.3}, shell={ds:.3}, clip={dm:.3}, body={db:.3}; 144Hz budget = 6.944 ms)"
        );
        assert_eq!(px.len(), (w_px * h_px * 4) as usize);
        assert!(px.chunks_exact(4).any(|p| p[3] == 255 && p[0] == 0 && p[1] == 0 && p[2] == 0), "must contain pure #000000 shell pixels");
        assert!(px.chunks_exact(4).any(|p| p[3] > 200 && p[0] > 180 && p[1] > 180), "must contain bright crisp text/icon pixels");
        let budget_ms = if cfg!(debug_assertions) { 150.0 } else { 5.0 };
        assert!(avg_ms < budget_ms, "warm render avg exceeded budget ({budget_ms} ms): {avg_ms:.3} ms");
        assert!(mid_avg_ms < budget_ms, "mid-transition render avg exceeded budget ({budget_ms} ms): {mid_avg_ms:.3} ms");
    }

    #[test]
    fn adaptive_palette_extracts_vibrant_blue_and_rgb_bars_stay_vivid_non_pink() {
        // Blue album art like iPhone reference image (BGRA premul)
        let mut bgra = Vec::with_capacity(16 * 16 * 4);
        for _ in 0..(16 * 16) {
            bgra.extend_from_slice(&[190, 82, 24, 255]); // deep cobalt blue
        }
        let art = CoverArt { width: 16, height: 16, bgra_premul: bgra };
        let (c1, c2) = extract_cover_palette(&art);
        assert!(c1[2] > c1[0] + 60 && c2[2] > c2[0] + 40, "expected blue adaptive palette, got {:?}/{:?}", c1, c2);

        // RGB mode yields multi-hue spread across the 6 bars (not uniform pink)
        let colors: Vec<(u8, u8, u8)> = (0..6)
            .map(|i| eq_bar_color(EqColorMode::Rgb, i, 6, 0.8, true, 1_000, None))
            .collect();
        let distinct_greens = colors.iter().any(|&(_, g, _)| g > 160);
        let distinct_blues = colors.iter().any(|&(_, _, b)| b > 180);
        let distinct_reds = colors.iter().any(|&(r, _, _)| r > 180);
        assert!(distinct_greens && distinct_blues && distinct_reds, "RGB bars must span full RGB spectrum: {colors:?}");
    }

    #[test]
    fn equalizer_bars_scale_with_real_bands_and_reset_on_silence() {
        let w_px = (HOST_W_DIP * 1.0).round() as u32;
        let h_px = (HOST_H_DIP * 1.0).round() as u32;
        let mut r = Renderer::new_headless(w_px, h_px, 96).expect("headless renderer init");
        let apps = default_quick_apps();
        let layout = compute_pill_layout(IslandVisualState::Compact, 0.0, 0.0, HOST_W_DIP);
        let media = MediaSnapshot {
            app_id: "spotifast.exe".into(),
            title: "Test Track".into(),
            is_playing: true,
            ..Default::default()
        };
        let audio = AudioSnapshot { volume_pct: 60, muted: false, available: true };
        let focus = FocusTimer::new(25);
        let silent_frame = RenderFrameData {
            visual_state: IslandVisualState::Compact,
            layout: &layout,
            expand_t: 0.0,
            vol_expand_t: 0.0,
            vol_level_t: 0.6,
            vol_waves: [1.0, 0.9, 0.24],
            active_tab: IslandTab::NowPlaying,
            dock_position: DockPosition::TopCenter,
            drag_locked: false,
            pinned: false,
            snap_preview: None,
            idle_show_clock: true,
            idle_show_seconds: false,
            auto_hide_fullscreen: true,
            autostart_enabled: false,
            monitor_label: "DISPLAY1",
            clock_hh_mm: "12:00",
            clock_ss: "00",
            date_label: "Mon, Nov 30",
            media: &media,
            media_visible: true,
            eq_bands: [0.0; 6],
            eq_color_mode: EqColorMode::Rgb,
            audio: &audio,
            app_sessions: &[],
            mixer_open: false,
            batteries: &[],
            focus: &focus,
            shelf: &[],
            shelf_drag_over: false,
            quick_apps: &apps,
            notes: &[],
            note_draft: "",
            note_input_focused: false,
            clips: &[],
            notification: None,
            toast_msg: None,
            now_ms: 5_000,
            hover_target: None,
        };
        let silent_lit = r.render_to_pixmap(&silent_frame)
            .chunks_exact(4)
            .filter(|p| p[3] > 180 && (p[0] > 80 || p[1] > 80 || p[2] > 80))
            .count();

        let loud_frame = RenderFrameData {
            eq_bands: [0.95, 0.85, 1.0, 0.9, 0.8, 0.7],
            ..silent_frame
        };
        let loud_lit = r.render_to_pixmap(&loud_frame)
            .chunks_exact(4)
            .filter(|p| p[3] > 180 && (p[0] > 80 || p[1] > 80 || p[2] > 80))
            .count();

        assert!(loud_lit > silent_lit + 30, "active bands must light significantly more bar pixels ({loud_lit} vs {silent_lit})");
    }

    #[test]
    fn hit_test_mid_expand_spring_treats_pill_as_body_not_moving_tabs() {
        let mid = compute_pill_layout(IslandVisualState::Expanded, 0.35, 0.0, HOST_W_DIP);
        let hit = hit_test(
            HOST_W_DIP * 0.5,
            TOP_MARGIN_DIP + 16.0,
            IslandVisualState::Expanded,
            &mid,
            IslandTab::Home,
            0,
            8,
            0,
            0,
            false,
            0,
            0.0,
        );
        assert_eq!(hit, Some(HitTarget::PillBody));
    }
}
