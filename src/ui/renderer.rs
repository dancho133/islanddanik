use crate::config::{DockPosition, EqColorMode, FontPreset, QuickAppEntry};
use crate::sensors::audio::{AppAudioSession, AudioSnapshot};
use crate::sensors::battery::DeviceBattery;
use crate::sensors::media::{CoverArt, MediaSnapshot};
use crate::sensors::notifications::ToastNotification;
use crate::services::arbiter::{Arbiter, IslandTab, IslandVisualState};
use crate::services::calendar::{CalendarSnapshot, day_label};
use crate::services::clipboard::ClipEntry;
use crate::services::notes::NoteItem;
use crate::services::shelf::ShelfItem;
use crate::services::timer::{FocusPhase, FocusTimer, TimerMode, format_duration};
use crate::ui::fonts::{AlignX, FontRole, FontSystem};
use crate::ui::icons::{IconId, PathCmd, ShapePrim, parse_svg_path, quick_app_icon_id};
use crate::ui::icons_data::icon_shapes;
use std::collections::HashMap;
use std::mem::size_of;
use tiny_skia::{
    Color, FillRule, Paint, Path, PathBuilder, Pixmap, PixmapMut, SpreadMode, Stroke, Transform,
};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
    HBITMAP, HDC, HGDIOBJ, ReleaseDC, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ULW_ALPHA, UPDATELAYEREDWINDOWINFO, UpdateLayeredWindow, UpdateLayeredWindowIndirect,
};

pub const HOST_W_DIP: f32 = 584.0;
pub const HOST_H_DIP: f32 = 360.0;
pub const TOP_MARGIN_DIP: f32 = 8.0;
pub const SPLIT_GAP_DIP: f32 = 12.0;

pub const EXPANDED_W_DIP: f32 = 552.0;
pub const EXPANDED_H_DIP: f32 = 328.0;
pub const EXPANDED_R_DIP: f32 = 36.0;
pub const EXPANDED_RIGHT_EDGE_DIP: f32 = EXPANDED_W_DIP - 22.0;
pub const SEEK_X_DIP: f32 = 22.0;
pub const SEEK_W_DIP: f32 = 508.0;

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
    CycleFontPreset,
    HomeCalendarToggle,
    HomeMonthNav(i32),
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
    note_input_focused: bool,
    home_calendar_open: bool,
) -> Vec<HitRegion> {
    let x0 = pill.left;
    let y0 = pill.top;
    let mut regions = Vec::new();

    // Header Left: 6 Monochrome Tabs (28x26, gap 5 -> x0+18 .. x0+211)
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

    // Header Right: Screenshot, Display, Pin, Settings, Hide/Close (26x26, gap 5 -> x0+384 .. x0+534)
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
            rect: DipRect::from_xywh(x0 + 384.0 + (i as f32) * 31.0, y0 + 12.0, 26.0, 26.0),
            target: *tgt,
        });
    }

    match tab {
        IslandTab::Home => {
            // Top Date Header Pill toggles inline 7x6 Month Calendar grid
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 162.0, y0 + 48.0, 176.0, 22.0),
                target: HitTarget::HomeCalendarToggle,
            });
            // Top-Right Compact Media / Status Chip
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 346.0, y0 + 48.0, 188.0, 64.0),
                target: HitTarget::Tab(IslandTab::NowPlaying),
            });

            if home_calendar_open {
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 232.0, y0 + 124.0, 24.0, 24.0),
                    target: HitTarget::HomeMonthNav(-1),
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 260.0, y0 + 124.0, 46.0, 24.0),
                    target: HitTarget::HomeMonthNav(0),
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 310.0, y0 + 124.0, 24.0, 24.0),
                    target: HitTarget::HomeMonthNav(1),
                });
                for i in 0..notes_len.min(3) {
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(
                            x0 + 346.0,
                            y0 + 152.0 + (i as f32) * 40.0,
                            188.0,
                            34.0,
                        ),
                        target: HitTarget::NoteToggle(i),
                    });
                }
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 346.0, y0 + 278.0, 188.0, 28.0),
                    target: HitTarget::HomeCalendarToggle,
                });
            } else {
                // Left column: inline To-Do checklist + quick-add button
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 244.0, y0 + 125.0, 22.0, 22.0),
                    target: HitTarget::NoteAddSubmit,
                });
                let max_visible = if note_input_focused {
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 18.0, y0 + 150.0, 248.0, 32.0),
                        target: HitTarget::NoteInputFocus,
                    });
                    3
                } else if notes_len == 0 {
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 18.0, y0 + 150.0, 248.0, 36.0),
                        target: HitTarget::NoteInputFocus,
                    });
                    0
                } else {
                    4
                };
                let start_y = if note_input_focused { y0 + 188.0 } else { y0 + 150.0 };
                for i in 0..notes_len.min(max_visible) {
                    let ry = start_y + (i as f32) * 39.0;
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 18.0, ry, 220.0, 35.0),
                        target: HitTarget::NoteToggle(i),
                    });
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 242.0, ry, 24.0, 35.0),
                        target: HitTarget::NoteDelete(i),
                    });
                }

                // Right column: 2x4 Monochrome Brand Keycaps Grid
                for i in 0..quick_apps_len.min(8) {
                    let col = (i % 2) as f32;
                    let row = (i / 2) as f32;
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(
                            x0 + 278.0 + col * 132.0,
                            y0 + 150.0 + row * 40.0,
                            124.0,
                            36.0,
                        ),
                        target: HitTarget::QuickApp(i),
                    });
                }
            }
        }
        IslandTab::NowPlaying => {
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 456.0, y0 + 54.0, 42.0, 34.0),
                target: HitTarget::ToggleEqColor,
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 504.0, y0 + 56.0, 28.0, 28.0),
                target: HitTarget::DismissMedia,
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + SEEK_X_DIP, y0 + 130.0, SEEK_W_DIP, 18.0),
                target: HitTarget::SeekBar,
            });

            if mixer_open {
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 456.0, y0 + 162.0, 74.0, 24.0),
                    target: HitTarget::ToggleMixer,
                });
                for i in 0..app_sessions_len.min(4) {
                    let ry = y0 + 194.0 + (i as f32) * 28.0;
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 22.0, ry, 26.0, 22.0),
                        target: HitTarget::AppVolMute(i as u32),
                    });
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 178.0, ry, 306.0, 22.0),
                        target: HitTarget::AppVolSlider(i as u32),
                    });
                }
            } else {
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 22.0, y0 + 216.0, 82.0, 38.0),
                    target: HitTarget::Tab(IslandTab::Devices),
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 112.0, y0 + 216.0, 38.0, 38.0),
                    target: HitTarget::ToggleMixer,
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 206.0, y0 + 214.0, 40.0, 40.0),
                    target: HitTarget::PrevTrack,
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 252.0, y0 + 210.0, 48.0, 48.0),
                    target: HitTarget::PlayPause,
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 306.0, y0 + 214.0, 40.0, 40.0),
                    target: HitTarget::NextTrack,
                });
                let cap_w = lerp(42.0, 154.0, vol_expand_t.clamp(0.0, 1.0));
                let cap_x = x0 + EXPANDED_RIGHT_EDGE_DIP - cap_w;
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(cap_x, y0 + 214.0, 36.0, 40.0),
                    target: HitTarget::VolumeMute,
                });
                if vol_expand_t > 0.20 && cap_w > 64.0 {
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(cap_x + 38.0, y0 + 216.0, (cap_w - 44.0).max(20.0), 36.0),
                        target: HitTarget::VolumeBar,
                    });
                }
            }
        }
        IslandTab::Devices => {
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 456.0, y0 + 52.0, 78.0, 26.0),
                target: HitTarget::RefreshDevices,
            });
        }
        IslandTab::Focus => {
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 244.0, y0 + 56.0, 290.0, 34.0),
                target: HitTarget::TimerModeToggle,
            });
            for (i, &mins) in [5u32, 15, 25, 45].iter().enumerate() {
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 244.0 + (i as f32) * 74.0, y0 + 102.0, 68.0, 34.0),
                    target: HitTarget::TimerPreset(mins),
                });
            }
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 244.0, y0 + 148.0, 141.0, 34.0),
                target: HitTarget::TimerAdjust(-1),
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 393.0, y0 + 148.0, 141.0, 34.0),
                target: HitTarget::TimerAdjust(1),
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 244.0, y0 + 200.0, 184.0, 46.0),
                target: HitTarget::TimerToggle,
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 436.0, y0 + 200.0, 98.0, 46.0),
                target: HitTarget::TimerReset,
            });
        }
        IslandTab::Shelf => {
            if shelf_count > 0 {
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 456.0, y0 + 52.0, 78.0, 26.0),
                    target: HitTarget::ShelfClear,
                });
            }
            for i in 0..shelf_count.min(5) {
                let ry = y0 + 92.0 + (i as f32) * 40.0;
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 18.0, ry, 478.0, 34.0),
                    target: HitTarget::ShelfOpen(i),
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 502.0, ry, 32.0, 34.0),
                    target: HitTarget::ShelfRemove(i),
                });
            }
        }
        IslandTab::Notes => {
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 18.0, y0 + 54.0, 228.0, 34.0),
                target: HitTarget::NoteInputFocus,
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 252.0, y0 + 54.0, 34.0, 34.0),
                target: HitTarget::NoteAddSubmit,
            });
            for i in 0..notes_len.min(5) {
                let ry = y0 + 98.0 + (i as f32) * 40.0;
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 18.0, ry, 234.0, 34.0),
                    target: HitTarget::NoteToggle(i),
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 256.0, ry, 30.0, 34.0),
                    target: HitTarget::NoteDelete(i),
                });
            }
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 476.0, y0 + 54.0, 58.0, 26.0),
                target: HitTarget::ClipClear,
            });
            for i in 0..clips_len.min(5) {
                let ry = y0 + 98.0 + (i as f32) * 40.0;
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 300.0, ry, 234.0, 34.0),
                    target: HitTarget::ClipCopy(i),
                });
            }
        }
        IslandTab::Settings => {
            for i in 0..4u8 {
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 18.0 + (i as f32) * 94.0, y0 + 72.0, 86.0, 30.0),
                    target: HitTarget::SetDock(i),
                });
            }
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 402.0, y0 + 72.0, 132.0, 30.0),
                target: HitTarget::ResetPosition,
            });

            let rows = [
                HitTarget::ToggleDragLock,
                HitTarget::ToggleIdleClock,
                HitTarget::ToggleIdleSeconds,
                HitTarget::ToggleAutoHide,
                HitTarget::ToggleAutostart,
                HitTarget::ToggleEqColor,
                HitTarget::CycleFontPreset,
                HitTarget::CycleMonitor,
            ];
            for (idx, tgt) in rows.iter().enumerate() {
                let col = (idx % 2) as f32;
                let row = (idx / 2) as f32;
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(
                        x0 + 18.0 + col * 262.0,
                        y0 + 114.0 + row * 40.0,
                        254.0,
                        34.0,
                    ),
                    target: *tgt,
                });
            }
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
    note_input_focused: bool,
    home_calendar_open: bool,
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
            note_input_focused,
            home_calendar_open,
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
    pub font_preset: FontPreset,
    pub calendar: &'a CalendarSnapshot,
    pub home_calendar_open: bool,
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

#[inline(always)]
fn order_rgb(is_bgra: bool, r: u8, g: u8, b: u8) -> (u8, u8, u8) {
    if is_bgra { (b, g, r) } else { (r, g, b) }
}

fn sk_rgba(is_bgra: bool, r: u8, g: u8, b: u8, a: f32) -> Color {
    let (c0, c1, c2) = order_rgb(is_bgra, r, g, b);
    Color::from_rgba8(c0, c1, c2, (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

const BAYER_4X4: [[i32; 4]; 4] = [
    [0, 8, 2, 10],
    [12, 4, 14, 6],
    [3, 11, 1, 9],
    [15, 7, 13, 5],
];

fn union_dirty_rects(a: Option<[i32; 4]>, b: Option<[i32; 4]>) -> Option<[i32; 4]> {
    match (a, b) {
        (Some(ra), Some(rb)) => Some([
            ra[0].min(rb[0]),
            ra[1].min(rb[1]),
            ra[2].max(rb[2]),
            ra[3].max(rb[3]),
        ]),
        (Some(r), None) | (None, Some(r)) => Some(r),
        (None, None) => None,
    }
}

fn dirty_bounds_for_layout(layout: &PillLayout, scale: f32, w_px: u32, h_px: u32) -> Option<[i32; 4]> {
    if layout.rects.is_empty() {
        return None;
    }
    let pad = (12.0 * scale).ceil() as i32;
    let mut x0 = w_px as i32;
    let mut y0 = h_px as i32;
    let mut x1 = 0i32;
    let mut y1 = 0i32;
    for r in &layout.rects {
        x0 = x0.min((r.left * scale).floor() as i32 - pad);
        y0 = y0.min((r.top * scale).floor() as i32 - pad);
        x1 = x1.max((r.right * scale).ceil() as i32 + pad);
        y1 = y1.max((r.bottom * scale).ceil() as i32 + pad);
    }
    let cx0 = x0.clamp(0, w_px as i32);
    let cy0 = y0.clamp(0, h_px as i32);
    let cx1 = x1.clamp(cx0, w_px as i32);
    let cy1 = y1.clamp(cy0, h_px as i32);
    (cx1 > cx0 && cy1 > cy0).then_some([cx0, cy0, cx1, cy1])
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

#[inline(always)]
fn fast_div255(x: u32) -> u32 {
    let t = x + 128;
    (t + (t >> 8)) >> 8
}

fn bgra_pixmap_for_order(w: u32, h: u32, bgra_premul: &[u8], dst_is_bgra: bool) -> Option<Pixmap> {
    if w == 0 || h == 0 || bgra_premul.len() != (w as usize * h as usize * 4) {
        return None;
    }
    if dst_is_bgra {
        return Pixmap::from_vec(bgra_premul.to_vec(), tiny_skia::IntSize::from_wh(w, h)?);
    }
    let mut rgba = Vec::with_capacity(bgra_premul.len());
    for px in bgra_premul.chunks_exact(4) {
        rgba.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
    }
    Pixmap::from_vec(rgba, tiny_skia::IntSize::from_wh(w, h)?)
}

#[allow(clippy::too_many_arguments)]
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
    is_bgra: bool,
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
    let (c0, c1, c2) = order_rgb(is_bgra, r, g, b);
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
            let a = fast_div255(cov * ca);
            if a == 0 {
                continue;
            }
            let s0 = fast_div255(c0 as u32 * a);
            let s1 = fast_div255(c1 as u32 * a);
            let s2 = fast_div255(c2 as u32 * a);
            let inv = 255 - a;
            let off = dst_row + (x as usize) * 4;
            data[off] = (s0 + fast_div255(data[off] as u32 * inv)).min(255) as u8;
            data[off + 1] = (s1 + fast_div255(data[off + 1] as u32 * inv)).min(255) as u8;
            data[off + 2] = (s2 + fast_div255(data[off + 2] as u32 * inv)).min(255) as u8;
            data[off + 3] = (a + fast_div255(data[off + 3] as u32 * inv)).min(255) as u8;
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
    dst[0] = (sr + fast_div255(dst[0] as u32 * inv)).min(255) as u8;
    dst[1] = (sg + fast_div255(dst[1] as u32 * inv)).min(255) as u8;
    dst[2] = (sb + fast_div255(dst[2] as u32 * inv)).min(255) as u8;
    dst[3] = (sa + fast_div255(dst[3] as u32 * inv)).min(255) as u8;
}

/// Unified single-pass analytic SDF rounded-rect fill + optional crisp hairline border.
/// Eliminates all PathBuilder heap allocations and tiny_skia border tessellation per frame.
#[allow(clippy::too_many_arguments)]
fn fill_rr_bordered_fast(
    pixmap: &mut PixmapMut<'_>,
    scale: f32,
    rect: DipRect,
    radius: f32,
    r: u8,
    g: u8,
    b: u8,
    alpha: f32,
    border: Option<(u8, u8, u8, f32, f32)>,
    clip_px: [i32; 4],
    is_bgra: bool,
) {
    let ca = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    let border_u8 = border
        .map(|(br, bg, bb, ba, bw)| {
            let bau = (ba.clamp(0.0, 1.0) * 255.0).round() as u32;
            (br, bg, bb, bau, (bw.max(0.4) * scale * 0.5).max(0.35))
        })
        .filter(|b| b.3 > 0);
    if ca == 0 && border_u8.is_none() {
        return;
    }
    let (c0, c1, c2) = order_rgb(is_bgra, r, g, b);
    let (bc0, bc1, bc2, bca, b_half) = match border_u8 {
        Some((br, bg, bb, bau, bh)) => {
            let (o0, o1, o2) = order_rgb(is_bgra, br, bg, bb);
            (o0, o1, o2, bau, bh)
        }
        None => (0, 0, 0, 0, 0.0),
    };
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

    let border_pad = if bca > 0 { (b_half * 2.0 + 1.0).ceil() } else { 0.0 };
    let pm_w = pixmap.width() as i32;
    let pm_h = pixmap.height() as i32;
    let clip_x0 = clip_px[0].clamp(0, pm_w);
    let clip_y0 = clip_px[1].clamp(0, pm_h);
    let clip_x1 = clip_px[2].clamp(clip_x0, pm_w);
    let clip_y1 = clip_px[3].clamp(clip_y0, pm_h);
    let x_min = ((l - border_pad).floor() as i32).max(clip_x0);
    let x_max = ((ri + border_pad).ceil() as i32).min(clip_x1);
    let y_min = ((t - border_pad).floor() as i32).max(clip_y0);
    let y_max = ((bt + border_pad).ceil() as i32).min(clip_y1);
    if x_min >= x_max || y_min >= y_max {
        return;
    }

    let s0_full = fast_div255(c0 as u32 * ca);
    let s1_full = fast_div255(c1 as u32 * ca);
    let s2_full = fast_div255(c2 as u32 * ca);
    let solid_px = [s0_full as u8, s1_full as u8, s2_full as u8, ca as u8];
    let stride = (pm_w as usize) * 4;
    let data = pixmap.data_mut();
    let side_inset = if bca > 0 { 1.0 + b_half * 2.0 } else { 1.0 };

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn shade_rr_pixel(
        dst: &mut [u8],
        sd: f32,
        ca: u32,
        c0: u8,
        c1: u8,
        c2: u8,
        bca: u32,
        b_half: f32,
        bc0: u8,
        bc1: u8,
        bc2: u8,
    ) {
        let fill_cov = (0.5 - sd).clamp(0.0, 1.0);
        let fa = ((fill_cov * ca as f32).round() as u32).min(255);
        let rim_cov = if bca > 0 {
            ((b_half + 0.45) - (sd + b_half).abs()).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let ra = ((rim_cov * bca as f32).round() as u32).min(255);
        if fa == 0 && ra == 0 {
            return;
        }
        let inv_r = 255 - ra;
        let out_a = (ra + fast_div255(fa * inv_r)).min(255);
        let f0 = fast_div255(c0 as u32 * fa);
        let f1 = fast_div255(c1 as u32 * fa);
        let f2 = fast_div255(c2 as u32 * fa);
        let s0 = (fast_div255(bc0 as u32 * ra) + fast_div255(f0 * inv_r)).min(255);
        let s1 = (fast_div255(bc1 as u32 * ra) + fast_div255(f1 * inv_r)).min(255);
        let s2 = (fast_div255(bc2 as u32 * ra) + fast_div255(f2 * inv_r)).min(255);
        blend_premul_pixel(dst, s0, s1, s2, out_a);
    }

    for py in y_min..y_max {
        let pfy = (py as f32) + 0.5;
        let dy = (pfy - my).abs() - iy;
        let oy = dy.max(0.0);
        let row_off = (py as usize) * stride;
        let (sx0, sx1) = if ca > 0 && pfy >= t + rad + side_inset && pfy <= bt - rad - side_inset {
            ((l + side_inset).ceil() as i32, (ri - side_inset).floor() as i32)
        } else if ca > 0 && pfy >= t + side_inset && pfy <= bt - side_inset {
            ((l + rad + side_inset).ceil() as i32, (ri - rad - side_inset).floor() as i32)
        } else {
            (x_max, x_min)
        };
        let sx0 = sx0.clamp(x_min, x_max);
        let sx1 = sx1.clamp(sx0, x_max);

        for px in x_min..sx0 {
            let pfx = (px as f32) + 0.5;
            let dx = (pfx - mx).abs() - ix;
            let sd = if dx <= 0.0 || oy == 0.0 {
                dx.max(dy) - rad
            } else {
                (dx * dx + oy * oy).sqrt() - rad
            };
            let off = row_off + (px as usize) * 4;
            shade_rr_pixel(&mut data[off..off + 4], sd, ca, c0, c1, c2, bca, b_half, bc0, bc1, bc2);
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
                    data[off] = (s0_full + fast_div255(data[off] as u32 * inv)).min(255) as u8;
                    data[off + 1] = (s1_full + fast_div255(data[off + 1] as u32 * inv)).min(255) as u8;
                    data[off + 2] = (s2_full + fast_div255(data[off + 2] as u32 * inv)).min(255) as u8;
                    data[off + 3] = (ca + fast_div255(data[off + 3] as u32 * inv)).min(255) as u8;
                }
            }
        }
        for px in sx1..x_max {
            let pfx = (px as f32) + 0.5;
            let dx = (pfx - mx).abs() - ix;
            let sd = if dx <= 0.0 || oy == 0.0 {
                dx.max(dy) - rad
            } else {
                (dx * dx + oy * oy).sqrt() - rad
            };
            let off = row_off + (px as usize) * 4;
            shade_rr_pixel(&mut data[off..off + 4], sd, ca, c0, c1, c2, bca, b_half, bc0, bc1, bc2);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fill_rr_fast(
    pixmap: &mut PixmapMut<'_>,
    scale: f32,
    rect: DipRect,
    radius: f32,
    r: u8,
    g: u8,
    b: u8,
    alpha: f32,
    clip_px: [i32; 4],
    is_bgra: bool,
) {
    fill_rr_bordered_fast(pixmap, scale, rect, radius, r, g, b, alpha, None, clip_px, is_bgra);
}

#[allow(clippy::too_many_arguments)]
fn fill_circle_fast(
    pixmap: &mut PixmapMut<'_>,
    scale: f32,
    cx_dip: f32,
    cy_dip: f32,
    r_dip: f32,
    r: u8,
    g: u8,
    b: u8,
    alpha: f32,
    clip_px: [i32; 4],
    is_bgra: bool,
) {
    let rect = DipRect::from_xywh(cx_dip - r_dip, cy_dip - r_dip, r_dip * 2.0, r_dip * 2.0);
    fill_rr_bordered_fast(pixmap, scale, rect, r_dip, r, g, b, alpha, None, clip_px, is_bgra);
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
    let sh_dy = 2.0 * scale;
    let sh_spread = 7.0 * scale;
    let sx_sh_min = (l - sh_spread - 2.0).floor().max(0.0) as i32;
    let sx_sh_max = (r + sh_spread + 2.0).ceil().min(pm_w as f32) as i32;
    let sy_min = (t - sh_spread - 2.0).floor().max(0.0) as i32;
    let sy_max = (b + sh_dy + sh_spread + 2.0).ceil().min(pm_h as f32) as i32;

    #[inline(always)]
    fn exact_shadow_alpha(
        pfx: f32,
        pfy: f32,
        mx: f32,
        my: f32,
        ix: f32,
        iy: f32,
        rad: f32,
        sh_dy: f32,
        sh_spread: f32,
    ) -> u8 {
        let ox = ((pfx - mx).abs() - ix).max(0.0);
        let dy_sh = (pfy - (my + sh_dy)).abs() - iy;
        let oy_s = dy_sh.max(0.0);
        let sd_sh = if ox <= 0.0 || oy_s <= 0.0 {
            ((pfx - mx).abs() - ix).max(dy_sh) - rad
        } else {
            (ox * ox + oy_s * oy_s).sqrt() - rad
        };
        if sd_sh <= 0.0 {
            87
        } else if sd_sh < sh_spread {
            let u = 1.0 - sd_sh / sh_spread;
            ((0.34 * u * u * u) * 255.0).round().clamp(0.0, 87.0) as u8
        } else {
            0
        }
    }

    // Clear content strictly outside pill perimeter; never preserve stale `A>0` past outer shadow.
    for py in 0..pm_h {
        let row_off = (py as usize) * stride;
        if py < sy_min || py >= sy_max {
            let row = &mut data[row_off..row_off + stride];
            if row.iter().any(|&v| v != 0) {
                row.fill(0);
            }
            continue;
        }
        let pfy = (py as f32) + 0.5;
        if py < y0 || py >= y1 {
            for px in 0..sx_sh_min {
                let off = row_off + (px as usize) * 4;
                data[off..off + 4].fill(0);
            }
            for px in sx_sh_max..pm_w {
                let off = row_off + (px as usize) * 4;
                data[off..off + 4].fill(0);
            }
            for px in sx_sh_min..sx_sh_max {
                let off = row_off + (px as usize) * 4;
                let sh_a = exact_shadow_alpha((px as f32) + 0.5, pfy, mx, my, ix, iy, rad, sh_dy, sh_spread);
                if data[off] > 0 || data[off + 1] > 0 || data[off + 2] > 0 {
                    data[off] = 0;
                    data[off + 1] = 0;
                    data[off + 2] = 0;
                    data[off + 3] = sh_a;
                } else if data[off + 3] > sh_a {
                    data[off + 3] = sh_a;
                }
            }
            continue;
        }
        let (sx0, sx1) = if pfy >= t + rad + 1.0 && pfy <= b - rad - 1.0 {
            ((l + 1.0).ceil() as i32, (r - 1.0).floor() as i32)
        } else {
            (x1, x0)
        };
        let sx0 = sx0.clamp(x0, x1);
        let sx1 = sx1.clamp(sx0, x1);
        for px in (0..sx0).chain(sx1..pm_w) {
            let off = row_off + (px as usize) * 4;
            if px < sx_sh_min || px >= sx_sh_max {
                if data[off] != 0 || data[off + 1] != 0 || data[off + 2] != 0 || data[off + 3] != 0 {
                    data[off..off + 4].fill(0);
                }
                continue;
            }
            let pfx = (px as f32) + 0.5;
            let dx = (pfx - mx).abs() - ix;
            let dy = (pfy - my).abs() - iy;
            let sd = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - rad;
            if sd > 0.7 {
                let sh_a = exact_shadow_alpha(pfx, pfy, mx, my, ix, iy, rad, sh_dy, sh_spread);
                if data[off] > 0 || data[off + 1] > 0 || data[off + 2] > 0 {
                    data[off] = 0;
                    data[off + 1] = 0;
                    data[off + 2] = 0;
                    data[off + 3] = sh_a;
                } else if data[off + 3] > sh_a {
                    data[off + 3] = sh_a;
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct CornerStripKey {
    w_px16: i32,
    h_px16: i32,
    x_sub16: i16,
    y_sub16: i16,
    rad_tenths: i32,
    scale_pct: u16,
    snap_active: bool,
    is_bgra: bool,
}

#[derive(Clone)]
struct CachedCornerStrips {
    key: CornerStripKey,
    cw: usize,
    ch: usize,
    // 4 cropped perimeter corner strips [tl, tr, bl, br], each cw * ch * 4 bytes (<= ~50 KB total per slot).
    tl: Vec<u8>,
    tr: Vec<u8>,
    bl: Vec<u8>,
    br: Vec<u8>,
}

pub struct RenderAssets {
    fonts: FontSystem,
    scale: f32,
    is_bgra: bool,
    icon_cache: HashMap<IconId, Vec<CachedIconPrim>>,
    icon_raster_cache: HashMap<(IconId, u16, u16), RasterizedIcon>,
    corner_cache: Vec<CachedCornerStrips>,
    cover_pixmap: Option<(String, Pixmap)>,
    cover_palette: Option<([u8; 3], [u8; 3])>,
    notif_avatar_pixmap: Option<(u64, u32, u32, usize, Pixmap)>,
    active_clip_px: [i32; 4],
}

pub struct Renderer {
    hwnd: HWND,
    surface: Option<GdiDibSurface>,
    headless: Option<Pixmap>,
    prev_dirty_px: Option<[i32; 4]>,
    layered_ready: bool,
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
            prev_dirty_px: None,
            layered_ready: false,
            assets: RenderAssets {
                fonts,
                scale: (dpi.max(48) as f32) / 96.0,
                is_bgra: false,
                icon_cache,
                icon_raster_cache: HashMap::with_capacity(64),
                corner_cache: Vec::with_capacity(2),
                cover_pixmap: None,
                cover_palette: None,
                notif_avatar_pixmap: None,
                active_clip_px: [0, 0, i32::MAX, i32::MAX],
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
            prev_dirty_px: None,
            layered_ready: false,
            assets: RenderAssets {
                fonts,
                scale: (dpi.max(48) as f32) / 96.0,
                is_bgra: true,
                icon_cache,
                icon_raster_cache: HashMap::with_capacity(64),
                corner_cache: Vec::with_capacity(2),
                cover_pixmap: None,
                cover_palette: None,
                notif_avatar_pixmap: None,
                active_clip_px: [0, 0, i32::MAX, i32::MAX],
            },
        })
    }

    pub fn set_font_preset(&mut self, preset: FontPreset) {
        self.assets.fonts.set_preset(preset);
    }

    pub fn resize(&mut self, width_px: u32, height_px: u32, dpi: u32) -> Result<(), String> {
        let w = width_px.max(1);
        let h = height_px.max(1);
        let new_scale = (dpi.max(48) as f32) / 96.0;
        if (new_scale - self.assets.scale).abs() > 0.01 {
            self.assets.icon_raster_cache.clear();
            self.assets.corner_cache.clear();
        }
        self.assets.scale = new_scale;
        if let Some(ref mut s) = self.surface {
            let size_changed = w != s.width_px || h != s.height_px;
            s.resize(w, h)?;
            if size_changed {
                self.prev_dirty_px = None;
                self.layered_ready = false;
                if !s.bits_ptr.is_null() {
                    let len = (w as usize) * (h as usize) * 4;
                    unsafe {
                        std::slice::from_raw_parts_mut(s.bits_ptr, len).fill(0);
                    }
                }
            }
        }
        if let Some(ref mut pm) = self.headless
            && (pm.width() != w || pm.height() != h)
        {
            *pm = Pixmap::new(w, h).ok_or("Pixmap resize failed")?;
        }
        Ok(())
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
        self.assets.fonts.set_preset(frame.font_preset);
        let mut pm = hpm.as_mut();
        self.assets.draw_frame(&mut pm, frame, true);
        hpm.data()
    }

    #[cfg(test)]
    fn profile_phases(&mut self, frame: &RenderFrameData<'_>) -> (f64, f64, f64, f64) {
        self.assets.fonts.set_preset(frame.font_preset);
        let hpm = self.headless.as_mut().expect("headless pixmap");
        let mut pm = hpm.as_mut();
        self.assets.profile_phases(&mut pm, frame)
    }

    pub fn invalidate_surface(&mut self) {
        self.layered_ready = false;
        self.prev_dirty_px = None;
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

        self.assets.fonts.set_preset(frame.font_preset);
        let curr_dirty = dirty_bounds_for_layout(frame.layout, self.assets.scale, w, h);
        let dib = unsafe { std::slice::from_raw_parts_mut(surface.bits_ptr, dib_len) };
        dib.fill(0);

        {
            let mut pm = PixmapMut::from_bytes(dib, w, h).ok_or("PixmapMut::from_bytes failed")?;
            // Surface is cleanly pre-zeroed; write directly in premultiplied BGRA strictly inside active_clip_px.
            self.assets.draw_frame(&mut pm, frame, false);
        }

        let union_dirty = union_dirty_rects(self.prev_dirty_px, curr_dirty);
        // When collapsing settles cleanly onto Idle/Compact, flush once across the whole layered window so DWM drops any prior tiles.
        let force_full_ulw = frame.expand_t <= 0.005
            && self.prev_dirty_px.is_some_and(|p| {
                curr_dirty.is_none_or(|c| {
                    (p[2] - p[0]) > (c[2] - c[0]) + 4 || (p[3] - p[1]) > (c[3] - c[1]) + 4
                })
            });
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
            let ulw_res = if self.layered_ready && !force_full_ulw && let Some(u) = union_dirty {
                let dirty_win = RECT {
                    left: u[0],
                    top: u[1],
                    right: u[2],
                    bottom: u[3],
                };
                let info = UPDATELAYEREDWINDOWINFO {
                    cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                    hdcDst: screen_dc,
                    pptDst: &pt_dst,
                    psize: &sz,
                    hdcSrc: surface.mem_dc,
                    pptSrc: &pt_src,
                    crKey: COLORREF(0),
                    pblend: &blend,
                    dwFlags: ULW_ALPHA,
                    prcDirty: &dirty_win,
                };
                if UpdateLayeredWindowIndirect(self.hwnd, &info).as_bool() {
                    Ok(())
                } else {
                    UpdateLayeredWindow(
                        self.hwnd,
                        Some(screen_dc),
                        Some(&pt_dst),
                        Some(&sz),
                        Some(surface.mem_dc),
                        Some(&pt_src),
                        COLORREF(0),
                        Some(&blend),
                        ULW_ALPHA,
                    )
                }
            } else {
                UpdateLayeredWindow(
                    self.hwnd,
                    Some(screen_dc),
                    Some(&pt_dst),
                    Some(&sz),
                    Some(surface.mem_dc),
                    Some(&pt_src),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                )
            };
            let _ = ReleaseDC(None, screen_dc);
            ulw_res.map_err(|e| format!("UpdateLayeredWindow failed: {}", e))?;
        }
        self.prev_dirty_px = curr_dirty;
        self.layered_ready = true;
        Ok(())
    }

    /// Commits a pure screen-coordinate translation for the layered window without redrawing or re-uploading pixels.
    pub fn render_position_only(&self, dst_x_px: i32, dst_y_px: i32) -> Result<(), String> {
        if self.surface.is_none() || self.hwnd.0.is_null() {
            return Ok(());
        }
        unsafe {
            let pt_dst = POINT { x: dst_x_px, y: dst_y_px };
            let res = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&pt_dst),
                None,
                None,
                None,
                COLORREF(0),
                None,
                ULW_ALPHA,
            );
            res.map_err(|e| format!("UpdateLayeredWindow position commit failed: {}", e))?;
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
        EqColorMode::Silver => {
            // Monochrome brushed steel (#4E525C) -> bright silver-white (#F4F6FA) across frequency + amplitude.
            let t = ((idx as f32) / ((count.max(2) - 1) as f32) * 0.55
                + amp.clamp(0.0, 1.0) * 0.45)
                .clamp(0.0, 1.0);
            let boost = if playing { 0.86 + 0.14 * amp.clamp(0.0, 1.0) } else { 0.58 };
            let r = (lerp(136.0, 244.0, t) * boost).round().clamp(0.0, 255.0) as u8;
            let g = (lerp(142.0, 246.0, t) * boost).round().clamp(0.0, 255.0) as u8;
            let b = (lerp(154.0, 250.0, t) * boost).round().clamp(0.0, 255.0) as u8;
            (r, g, b)
        }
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
    fn sync_cover(&mut self, key: &str, art_opt: Option<&CoverArt>) {
        let Some(art) = art_opt else {
            self.cover_pixmap = None;
            self.cover_palette = None;
            return;
        };
        if self.cover_pixmap.as_ref().is_some_and(|(k, _)| k == key) {
            return;
        }
        if let Some(pm) = bgra_pixmap_for_order(art.width, art.height, &art.bgra_premul, self.is_bgra) {
            self.cover_pixmap = Some((key.to_string(), pm));
            self.cover_palette = Some(extract_cover_palette(art));
        } else {
            self.cover_pixmap = None;
            self.cover_palette = None;
        }
    }

    fn sync_notif_avatar(&mut self, arrived_ms: u64, art_opt: Option<&CoverArt>) {
        let Some(art) = art_opt else {
            self.notif_avatar_pixmap = None;
            return;
        };
        let ptr_id = art.bgra_premul.as_ptr() as usize;
        if self.notif_avatar_pixmap.as_ref().is_some_and(|(ms, w, h, p, _)| {
            *ms == arrived_ms && *w == art.width && *h == art.height && *p == ptr_id
        }) {
            return;
        }
        if let Some(pm) = bgra_pixmap_for_order(art.width, art.height, &art.bgra_premul, self.is_bgra) {
            self.notif_avatar_pixmap = Some((arrived_ms, art.width, art.height, ptr_id, pm));
        } else {
            self.notif_avatar_pixmap = None;
        }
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
        let xf = Transform::from_row(s, 0.0, 0.0, s, 1.0, 1.0);
        let mut paint = Paint::default();
        paint.anti_alias = true;
        for prim in prims {
            match prim {
                CachedIconPrim::Path { path, fill_opacity, stroke_opacity, stroke_width, round } => {
                    if let Some(op) = fill_opacity {
                        paint.set_color(sk_rgba(false, 255, 255, 255, *op));
                        tmp.fill_path(path, &paint, FillRule::Winding, xf, None);
                    }
                    if let Some(op) = stroke_opacity {
                        paint.set_color(sk_rgba(false, 255, 255, 255, *op));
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
                        paint.set_color(sk_rgba(false, 255, 255, 255, *op));
                        tmp.fill_path(path, &paint, FillRule::Winding, xf, None);
                    }
                    if let Some(op) = stroke_opacity {
                        paint.set_color(sk_rgba(false, 255, 255, 255, *op));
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

    #[inline(always)]
    fn fill_rr(
        &self,
        pm: &mut PixmapMut<'_>,
        rect: DipRect,
        radius: f32,
        r: u8,
        g: u8,
        b: u8,
        alpha: f32,
    ) {
        fill_rr_fast(pm, self.scale, rect, radius, r, g, b, alpha, self.active_clip_px, self.is_bgra);
    }

    #[inline(always)]
    fn fill_circle(
        &self,
        pm: &mut PixmapMut<'_>,
        cx: f32,
        cy: f32,
        r_dip: f32,
        r: u8,
        g: u8,
        b: u8,
        alpha: f32,
    ) {
        fill_circle_fast(pm, self.scale, cx, cy, r_dip, r, g, b, alpha, self.active_clip_px, self.is_bgra);
    }

    #[allow(clippy::too_many_arguments)]
    fn stroke_rr_rect(
        &self,
        pm: &mut PixmapMut<'_>,
        rect: DipRect,
        radius: f32,
        width_dip: f32,
        r: u8,
        g: u8,
        b: u8,
        alpha: f32,
    ) {
        fill_rr_bordered_fast(
            pm,
            self.scale,
            rect,
            radius,
            0,
            0,
            0,
            0.0,
            Some((r, g, b, alpha, width_dip)),
            self.active_clip_px,
            self.is_bgra,
        );
    }

    /// Unified monochrome Tier-1/2/3 surface card rendered in a single zero-allocation SDF pass.
    #[allow(clippy::too_many_arguments)]
    fn draw_surface_card(
        &self,
        pm: &mut PixmapMut<'_>,
        rect: DipRect,
        radius: f32,
        hovered: bool,
        active: bool,
        recessed: bool,
        alpha: f32,
    ) {
        if active {
            fill_rr_bordered_fast(
                pm,
                self.scale,
                rect,
                radius,
                232,
                234,
                238,
                0.96 * alpha,
                Some((255, 255, 255, 0.55 * alpha, 0.85)),
                self.active_clip_px,
                self.is_bgra,
            );
            return;
        }
        let (r, g, b, fill_a, border_a) = if recessed {
            (16, 17, 20, if hovered { 0.86 } else { 0.72 }, if hovered { 0.24 } else { 0.08 })
        } else if hovered {
            (46, 49, 58, 0.94, 0.34)
        } else {
            (36, 38, 45, 0.88, 0.11)
        };
        fill_rr_bordered_fast(
            pm,
            self.scale,
            rect,
            radius,
            r,
            g,
            b,
            fill_a * alpha,
            Some((255, 255, 255, border_a * alpha, 0.85)),
            self.active_clip_px,
            self.is_bgra,
        );
    }

    fn draw_squircle_shell(
        &mut self,
        pixmap: &mut PixmapMut<'_>,
        rect: DipRect,
        radius: f32,
        snap_active: bool,
    ) {
        let scale = self.scale;
        let is_bgra = self.is_bgra;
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
        let h_span = (b - t).max(1.0);
        let stride = (pm_w as usize) * 4;
        let box_w = (x_max - x_min) as usize;
        let box_h = (y_max - y_min) as usize;

        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        fn shade_edge_pixel(
            px: i32,
            pfy: f32,
            mx: f32,
            my: f32,
            t: f32,
            h_span: f32,
            hw: f32,
            ix: f32,
            iy: f32,
            rad: f32,
            scale: f32,
            sh_dy: f32,
            sh_spread: f32,
            snap_active: bool,
            is_bgra: bool,
            dst: &mut [u8],
        ) {
            let pfx = (px as f32) + 0.5;
            let dx = (pfx - mx).abs() - ix;
            let dy_body = (pfy - my).abs() - iy;
            let ox = dx.max(0.0);
            let oy_b = dy_body.max(0.0);
            let sd = if ox <= 0.0 || oy_b <= 0.0 {
                dx.max(dy_body) - rad
            } else {
                (ox * ox + oy_b * oy_b).sqrt() - rad
            };

            let dy_sh = (pfy - (my + sh_dy)).abs() - iy;
            let oy_s = dy_sh.max(0.0);
            let sd_sh = if ox <= 0.0 || oy_s <= 0.0 {
                dx.max(dy_sh) - rad
            } else {
                (ox * ox + oy_s * oy_s).sqrt() - rad
            };

            if sd > 2.2 * scale && sd_sh >= sh_spread {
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
            let body_cov = (0.5 - sd).clamp(0.0, 1.0);
            let body_a = body_cov * 0.945;

            let y_frac = ((pfy - t) / h_span).clamp(0.0, 1.0);
            let dark_a = body_a + sh_cov * (1.0 - body_cov);
            let (base_pre_r, base_pre_g, base_pre_b) = if body_a > 0.001 {
                (
                    lerp(30.0, 19.0, y_frac) * body_a,
                    lerp(32.0, 20.0, y_frac) * body_a,
                    lerp(37.0, 24.0, y_frac) * body_a,
                )
            } else {
                (0.0, 0.0, 0.0)
            };

            let (rim_r, rim_g, rim_b, rim_a) = if snap_active {
                let outer = (1.10 * scale + 0.45 - (sd + 0.20 * scale).abs()).clamp(0.0, 1.0) * 0.92;
                let inner = (0.85 * scale + 0.45 - (sd + 2.4 * scale).abs()).clamp(0.0, 1.0) * 0.34;
                (238.0_f32, 241.0_f32, 246.0_f32, (outer + inner).min(1.0))
            } else {
                let base_line =
                    (0.45 * scale + 0.45 - (sd + 0.25 * scale).abs()).clamp(0.0, 1.0) * 0.12;
                let spec = if pfy < t + rad * 0.72 {
                    let tf = (1.0 - (pfy - t) / (rad * 0.72).max(2.0)).clamp(0.0, 1.0);
                    let hx = ((pfx - mx).abs() / (hw - rad * 0.25).max(2.0)).min(1.0);
                    let hf = 1.0 - hx * hx;
                    (0.55 * scale + 0.45 - (sd + 0.35 * scale).abs()).clamp(0.0, 1.0)
                        * tf
                        * hf
                        * 0.24
                } else {
                    0.0
                };
                (230.0_f32, 233.0_f32, 240.0_f32, (base_line + spec).min(1.0))
            };

            let src_a = (rim_a + dark_a * (1.0 - rim_a)).clamp(0.0, 1.0);
            if src_a <= 0.002 {
                return;
            }
            let out_r = (rim_r * rim_a + base_pre_r * (1.0 - rim_a)).round().min(255.0) as u8;
            let out_g = (rim_g * rim_a + base_pre_g * (1.0 - rim_a)).round().min(255.0) as u8;
            let out_b = (rim_b * rim_a + base_pre_b * (1.0 - rim_a)).round().min(255.0) as u8;
            let (c0, c1, c2) = order_rgb(is_bgra, out_r, out_g, out_b);
            let au8 = (src_a * 255.0).round().min(255.0) as u8;

            if dst[3] == 0 {
                dst[0] = c0;
                dst[1] = c1;
                dst[2] = c2;
                dst[3] = au8;
            } else {
                let inv = 255_u32.saturating_sub(au8 as u32);
                dst[0] = (c0 as u32 + fast_div255(dst[0] as u32 * inv)).min(255) as u8;
                dst[1] = (c1 as u32 + fast_div255(dst[1] as u32 * inv)).min(255) as u8;
                dst[2] = (c2 as u32 + fast_div255(dst[2] as u32 * inv)).min(255) as u8;
                dst[3] = (au8 as u32 + fast_div255(dst[3] as u32 * inv)).min(255) as u8;
            }
        }

        let cw = ((rad + sh_spread + 3.0).ceil() as usize).min(box_w / 2);
        let ch = ((rad + sh_dy + sh_spread + 3.0).ceil() as usize).min(box_h / 2);
        let can_use_corners = cw >= 4 && ch >= 4 && (r - l - hw * 2.0).abs() < 0.01 && (hw - ix - rad).abs() < 0.05;
        let corner_key = CornerStripKey {
            w_px16: ((r - l) * 16.0).round() as i32,
            h_px16: ((b - t) * 16.0).round() as i32,
            x_sub16: ((l - x_min as f32) * 16.0).round() as i16,
            y_sub16: ((t - y_min as f32) * 16.0).round() as i16,
            rad_tenths: (rad * 10.0).round() as i32,
            scale_pct: (scale * 100.0).round() as u16,
            snap_active,
            is_bgra,
        };
        let cached_idx = if can_use_corners {
            self.corner_cache.iter().position(|c| c.key == corner_key && c.cw == cw && c.ch == ch)
        } else {
            None
        };

        let data = pixmap.data_mut();
        if let Some(ci) = cached_idx {
            let cs = &self.corner_cache[ci];
            let copy_strip = |dst: &mut [u8], sx: i32, sy: i32, strip: &[u8]| {
                for ly in 0..ch {
                    let dy = (sy + ly as i32) as usize;
                    let src_off = ly * cw * 4;
                    let dst_off = dy * stride + (sx as usize) * 4;
                    if dst[dst_off..dst_off + cw * 4].iter().all(|&b| b == 0) {
                        dst[dst_off..dst_off + cw * 4].copy_from_slice(&strip[src_off..src_off + cw * 4]);
                    } else {
                        for lx in 0..cw {
                            let s = src_off + lx * 4;
                            let sa = strip[s + 3] as u32;
                            if sa > 0 {
                                let d = dst_off + lx * 4;
                                blend_premul_pixel(&mut dst[d..d + 4], strip[s] as u32, strip[s + 1] as u32, strip[s + 2] as u32, sa);
                            }
                        }
                    }
                }
            };
            copy_strip(data, x_min, y_min, &cs.tl);
            copy_strip(data, x_max - cw as i32, y_min, &cs.tr);
            copy_strip(data, x_min, y_max - ch as i32, &cs.bl);
            copy_strip(data, x_max - cw as i32, y_max - ch as i32, &cs.br);
        } else if can_use_corners {
            let strip_bytes = cw * ch * 4;
            let mut tl = vec![0u8; strip_bytes];
            let mut tr = vec![0u8; strip_bytes];
            let mut bl = vec![0u8; strip_bytes];
            let mut br = vec![0u8; strip_bytes];
            let mut bake_quadrant = |dst_buf: &mut [u8], base_x: i32, base_y: i32| {
                for ly in 0..ch {
                    let py = base_y + ly as i32;
                    let pfy = (py as f32) + 0.5;
                    for lx in 0..cw {
                        let px = base_x + lx as i32;
                        let off = (ly * cw + lx) * 4;
                        shade_edge_pixel(
                            px, pfy, mx, my, t, h_span, hw, ix, iy, rad, scale, sh_dy, sh_spread,
                            snap_active, is_bgra, &mut dst_buf[off..off + 4],
                        );
                        let sp = [dst_buf[off], dst_buf[off + 1], dst_buf[off + 2], dst_buf[off + 3]];
                        if sp[3] > 0 {
                            let doff = (py as usize) * stride + (px as usize) * 4;
                            if data[doff + 3] == 0 {
                                data[doff..doff + 4].copy_from_slice(&sp);
                            } else {
                                blend_premul_pixel(&mut data[doff..doff + 4], sp[0] as u32, sp[1] as u32, sp[2] as u32, sp[3] as u32);
                            }
                        }
                    }
                }
            };
            bake_quadrant(&mut tl, x_min, y_min);
            bake_quadrant(&mut tr, x_max - cw as i32, y_min);
            bake_quadrant(&mut bl, x_min, y_max - ch as i32);
            bake_quadrant(&mut br, x_max - cw as i32, y_max - ch as i32);
            if self.corner_cache.len() >= 2 {
                self.corner_cache.remove(0);
            }
            self.corner_cache.push(CachedCornerStrips { key: corner_key, cw, ch, tl, tr, bl, br });
        }

        let mid_c_start = x_min + cw as i32;
        let mid_c_end = x_max - cw as i32;
        for py in y_min..y_max {
            let pfy = (py as f32) + 0.5;
            let in_cap = can_use_corners && (py < y_min + ch as i32 || py >= y_max - ch as i32);
            let row_off = (py as usize) * stride;

            let (solid_x0, solid_x1) = if pfy >= t + rad && pfy <= b - rad {
                ((l + border_pad).ceil() as i32, (r - border_pad).floor() as i32)
            } else if pfy >= t + border_pad && pfy <= b - border_pad {
                ((l + rad).ceil() as i32, (r - rad).floor() as i32)
            } else {
                (x_max, x_min)
            };
            let sx0 = solid_x0.clamp(x_min, x_max);
            let sx1 = solid_x1.clamp(sx0, x_max);

            if sx1 > sx0 {
                let lx_start = if in_cap { mid_c_start } else { x_min };
                let lx_end = if in_cap { mid_c_end.min(sx0) } else { sx0 };
                for px in lx_start..lx_end {
                    let off = row_off + (px as usize) * 4;
                    shade_edge_pixel(
                        px, pfy, mx, my, t, h_span, hw, ix, iy, rad, scale, sh_dy, sh_spread,
                        snap_active, is_bgra, &mut data[off..off + 4],
                    );
                }

                // Fast row-pattern Bayer dithered fill for straight interior smoked charcoal (#1E2025 -> #131418)
                let yf = ((pfy - t) / h_span).clamp(0.0, 1.0);
                let base_r = lerp(30.0, 19.0, yf) * 0.945;
                let base_g = lerp(32.0, 20.0, yf) * 0.945;
                let base_b = lerp(37.0, 24.0, yf) * 0.945;
                let bayer_row = &BAYER_4X4[(py & 3) as usize];
                let mut pat16 = [0u8; 16];
                for phase in 0..4 {
                    let d = ((bayer_row[phase] as f32) / 16.0 - 0.5) * 0.85;
                    let rr = (base_r + d).round().clamp(0.0, 255.0) as u8;
                    let gg = (base_g + d).round().clamp(0.0, 255.0) as u8;
                    let bb = (base_b + d).round().clamp(0.0, 255.0) as u8;
                    let (c0, c1, c2) = order_rgb(is_bgra, rr, gg, bb);
                    pat16[phase * 4] = c0;
                    pat16[phase * 4 + 1] = c1;
                    pat16[phase * 4 + 2] = c2;
                    pat16[phase * 4 + 3] = 241;
                }
                let mut cur_x = sx0;
                while cur_x < sx1 && (cur_x & 3) != 0 {
                    let ph = (cur_x & 3) as usize;
                    let off = row_off + (cur_x as usize) * 4;
                    data[off..off + 4].copy_from_slice(&pat16[ph * 4..ph * 4 + 4]);
                    cur_x += 1;
                }
                let chunks_end = cur_x + ((sx1 - cur_x) & !3);
                while cur_x < chunks_end {
                    let off = row_off + (cur_x as usize) * 4;
                    data[off..off + 16].copy_from_slice(&pat16);
                    cur_x += 4;
                }
                while cur_x < sx1 {
                    let ph = (cur_x & 3) as usize;
                    let off = row_off + (cur_x as usize) * 4;
                    data[off..off + 4].copy_from_slice(&pat16[ph * 4..ph * 4 + 4]);
                    cur_x += 1;
                }

                let rx_start = if in_cap { mid_c_start.max(sx1) } else { sx1 };
                let rx_end = if in_cap { mid_c_end } else { x_max };
                for px in rx_start..rx_end {
                    let off = row_off + (px as usize) * 4;
                    shade_edge_pixel(
                        px, pfy, mx, my, t, h_span, hw, ix, iy, rad, scale, sh_dy, sh_spread,
                        snap_active, is_bgra, &mut data[off..off + 4],
                    );
                }
            } else {
                // Cap rim row outside interior height: skip already-cached corner bands cleanly
                let ex0 = if in_cap { mid_c_start } else { x_min };
                let ex1 = if in_cap { mid_c_end } else { x_max };
                for px in ex0..ex1 {
                    let off = row_off + (px as usize) * 4;
                    shade_edge_pixel(
                        px, pfy, mx, my, t, h_span, hw, ix, iy, rad, scale, sh_dy, sh_spread,
                        snap_active, is_bgra, &mut data[off..off + 4],
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_sf_icon(
        &self,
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
        let Some(prims) = self.icon_cache.get(&id) else {
            return;
        };
        let scale = self.scale;
        let is_bgra = self.is_bgra;
        let s = (size_dip / 24.0) * scale;
        let xf = Transform::from_row(s, 0.0, 0.0, s, x_dip * scale, y_dip * scale);
        let mut paint = Paint::default();
        paint.anti_alias = true;
        for prim in prims {
            match prim {
                CachedIconPrim::Path { path, fill_opacity, stroke_opacity, stroke_width, round } => {
                    if let Some(op) = fill_opacity {
                        paint.set_color(sk_rgba(is_bgra, r, g, b, op * alpha));
                        pixmap.fill_path(path, &paint, FillRule::Winding, xf, None);
                    }
                    if let Some(op) = stroke_opacity {
                        paint.set_color(sk_rgba(is_bgra, r, g, b, op * alpha));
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
                        paint.set_color(sk_rgba(is_bgra, r, g, b, op * alpha));
                        pixmap.fill_path(path, &paint, FillRule::Winding, xf, None);
                    }
                    if let Some(op) = stroke_opacity {
                        paint.set_color(sk_rgba(is_bgra, r, g, b, op * alpha));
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
        &self,
        pixmap: &mut PixmapMut<'_>,
        x_dip: f32,
        y_dip: f32,
        size_dip: f32,
        muted: bool,
        waves: [f32; 3],
        alpha: f32,
    ) {
        if muted {
            self.draw_sf_icon(pixmap, IconId::VolumeMute, x_dip, y_dip, size_dip, 255, 255, 255, 0.90 * alpha);
            return;
        }
        self.draw_sf_icon(pixmap, IconId::SpeakerBase, x_dip, y_dip, size_dip, 255, 255, 255, 0.96 * alpha);
        self.draw_sf_icon(pixmap, IconId::SpeakerWave1, x_dip, y_dip, size_dip, 255, 255, 255, waves[0].clamp(0.18, 1.0) * alpha);
        self.draw_sf_icon(pixmap, IconId::SpeakerWave2, x_dip, y_dip, size_dip, 255, 255, 255, waves[1].clamp(0.18, 1.0) * alpha);
        self.draw_sf_icon(pixmap, IconId::SpeakerWave3, x_dip, y_dip, size_dip, 255, 255, 255, waves[2].clamp(0.18, 1.0) * alpha);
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
        self.draw_text_tracked(
            pm,
            text,
            rect,
            clip_dip,
            size_dip,
            role,
            align_x,
            center_y,
            r,
            g,
            b,
            alpha,
            0.0,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text_tracked(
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
        tracking_em: f32,
    ) {
        let Some(rt) = self.fonts.rasterize_tracked(
            text,
            size_dip,
            role,
            align_x,
            center_y,
            rect.width(),
            rect.height(),
            self.scale,
            tracking_em,
        ) else {
            return;
        };
        let clip_px = [
            ((clip_dip.left * self.scale).floor() as i32).max(self.active_clip_px[0]),
            ((clip_dip.top * self.scale).floor() as i32).max(self.active_clip_px[1]),
            ((clip_dip.right * self.scale).ceil() as i32).min(self.active_clip_px[2]),
            ((clip_dip.bottom * self.scale).ceil() as i32).min(self.active_clip_px[3]),
        ];
        if clip_px[0] >= clip_px[2] || clip_px[1] >= clip_px[3] {
            return;
        }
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
            self.is_bgra,
        );
    }

    fn draw_rounded_pixmap(
        pixmap: &mut PixmapMut<'_>,
        scale: f32,
        src: &Pixmap,
        rect: DipRect,
        radius: f32,
        alpha: f32,
        clip_px: [i32; 4],
    ) {
        let px_rect = DipRect::from_xywh(
            rect.left * scale,
            rect.top * scale,
            rect.width() * scale,
            rect.height() * scale,
        );
        if (px_rect.right.floor() as i32) <= clip_px[0]
            || (px_rect.left.ceil() as i32) >= clip_px[2]
            || (px_rect.bottom.floor() as i32) <= clip_px[1]
            || (px_rect.top.ceil() as i32) >= clip_px[3]
        {
            return;
        }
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
        &self,
        pixmap: &mut PixmapMut<'_>,
        x_dip: f32,
        y_center: f32,
        count: usize,
        bar_w: f32,
        pitch: f32,
        max_h: f32,
        bands: &[f32; 6],
        playing: bool,
        mode: EqColorMode,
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
            let (r, g, b) = eq_bar_color(mode, i, n, amp, playing, now_ms, self.cover_palette);
            let bx = x_dip + (i as f32) * pitch;
            let bar = DipRect::from_xywh(bx, y_center - h * 0.5, bar_w, h);
            self.fill_rr(
                pixmap,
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
        &self,
        pixmap: &mut PixmapMut<'_>,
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
        let scale = self.scale;
        let is_bgra = self.is_bgra;
        let px_bounds = [
            ((cx - radius - stroke_w) * scale).floor() as i32,
            ((cy - radius - stroke_w) * scale).floor() as i32,
            ((cx + radius + stroke_w) * scale).ceil() as i32,
            ((cy + radius + stroke_w) * scale).ceil() as i32,
        ];
        if px_bounds[2] <= self.active_clip_px[0]
            || px_bounds[0] >= self.active_clip_px[2]
            || px_bounds[3] <= self.active_clip_px[1]
            || px_bounds[1] >= self.active_clip_px[3]
        {
            return;
        }
        if let Some(bg_circle) = PathBuilder::from_circle(cx, cy, radius) {
            let mut paint = Paint::default();
            paint.set_color(sk_rgba(is_bgra, 255, 255, 255, 0.14 * alpha));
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
            paint.set_color(sk_rgba(is_bgra, r, g, b, alpha));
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

    fn draw_frame(&mut self, pm: &mut PixmapMut<'_>, frame: &RenderFrameData<'_>, clear_bg: bool) {
        self.sync_cover(&frame.media.cover_key, frame.media.cover.as_deref());
        if let Some(notif) = frame.notification {
            self.sync_notif_avatar(notif.arrived_ms, notif.avatar.as_ref());
        } else {
            self.notif_avatar_pixmap = None;
        }
        self.active_clip_px = [0, 0, pm.width() as i32, pm.height() as i32];

        if clear_bg {
            pm.fill(Color::TRANSPARENT);
        }
        let scale = self.scale;
        let snap_active = frame.snap_preview.is_some();

        for rect in &frame.layout.rects {
            self.draw_squircle_shell(pm, *rect, frame.layout.radius_dip, snap_active);
        }

        if let Some(&main_pill) = frame.layout.rects.first()
            && main_pill.width() > 2.0
            && main_pill.height() > 2.0
        {
            if !matches!(frame.visual_state, IslandVisualState::Split) {
                self.active_clip_px = [
                    (main_pill.left * scale).ceil().max(0.0) as i32,
                    (main_pill.top * scale).ceil().max(0.0) as i32,
                    (main_pill.right * scale).floor().min(pm.width() as f32) as i32,
                    (main_pill.bottom * scale).floor().min(pm.height() as f32) as i32,
                ];
            }
            self.render_body(pm, main_pill, frame);
            self.active_clip_px = [0, 0, pm.width() as i32, pm.height() as i32];
            let need_clip = frame.expand_t > 0.01
                && (frame.expand_t < 0.995
                    || !matches!(frame.visual_state, IslandVisualState::Expanded)
                    || main_pill.width() < EXPANDED_W_DIP - 1.0
                    || main_pill.height() < EXPANDED_H_DIP - 1.0);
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
        self.active_clip_px = [0, 0, pm.width() as i32, pm.height() as i32];
        for rect in &frame.layout.rects {
            self.draw_squircle_shell(pm, *rect, frame.layout.radius_dip, snap_active);
        }
        let d_shell = t1.elapsed().as_secs_f64() * 1000.0;
        let mut d_mask = 0.0;
        let mut d_body = 0.0;
        if let Some(&main_pill) = frame.layout.rects.first()
            && main_pill.width() > 2.0
            && main_pill.height() > 2.0
        {
            let t3 = std::time::Instant::now();
            if !matches!(frame.visual_state, IslandVisualState::Split) {
                self.active_clip_px = [
                    (main_pill.left * scale).ceil().max(0.0) as i32,
                    (main_pill.top * scale).ceil().max(0.0) as i32,
                    (main_pill.right * scale).floor().min(pm.width() as f32) as i32,
                    (main_pill.bottom * scale).floor().min(pm.height() as f32) as i32,
                ];
            }
            self.render_body(pm, main_pill, frame);
            self.active_clip_px = [0, 0, pm.width() as i32, pm.height() as i32];
            d_body = t3.elapsed().as_secs_f64() * 1000.0;
            let t2 = std::time::Instant::now();
            let need_clip = frame.expand_t > 0.01
                && (frame.expand_t < 0.995
                    || !matches!(frame.visual_state, IslandVisualState::Expanded)
                    || main_pill.width() < EXPANDED_W_DIP - 1.0
                    || main_pill.height() < EXPANDED_H_DIP - 1.0);
            if need_clip {
                apply_pill_sdf_clip(pm, scale, main_pill, frame.layout.radius_dip);
            }
            d_mask = t2.elapsed().as_secs_f64() * 1000.0;
        }
        (d_clear, d_shell, d_mask, d_body)
    }

    fn draw_snap_reticle(&self, pm: &mut PixmapMut<'_>, pill: DipRect, dock: DockPosition) {
        let reticle = match dock {
            DockPosition::TopCenter => DipRect::from_xywh(pill.center_x() - 16.0, pill.top + 3.0, 32.0, 3.0),
            DockPosition::Bottom => DipRect::from_xywh(pill.center_x() - 16.0, pill.bottom - 6.0, 32.0, 3.0),
            DockPosition::Left => DipRect::from_xywh(pill.left + 3.0, pill.center_y() - 12.0, 3.0, 24.0),
            DockPosition::Right => DipRect::from_xywh(pill.right - 6.0, pill.center_y() - 12.0, 3.0, 24.0),
            DockPosition::Custom { .. } => return,
        };
        self.fill_rr(pm, reticle, 1.5, 240, 243, 248, 0.92);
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
        if let Some(snap_dock) = frame.snap_preview {
            self.draw_snap_reticle(pm, pill, snap_dock);
        }
    }

    fn render_idle(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let label = if !frame.idle_show_clock {
            "Light".to_string()
        } else if frame.idle_show_seconds {
            format!("{}:{}", frame.clock_hh_mm, frame.clock_ss)
        } else {
            frame.clock_hh_mm.to_string()
        };
        let font_sz = if !frame.idle_show_clock {
            13.5
        } else if frame.idle_show_seconds {
            13.8
        } else {
            15.5
        };
        self.draw_text_tracked(
            pm,
            &label,
            DipRect::from_xywh(pill.left + 10.0, pill.top - 0.5, (pill.width() - 20.0).max(20.0), pill.height()),
            pill,
            font_sz,
            FontRole::SemiBold,
            AlignX::Center,
            true,
            244,
            246,
            250,
            0.96 * alpha,
            -0.020,
        );
    }

    fn render_notification(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let Some(notif) = frame.notification else {
            self.render_idle(pm, pill, frame, alpha);
            return;
        };
        let av_r = DipRect::from_xywh(pill.left + 12.0, pill.center_y() - 18.0, 36.0, 36.0);
        if let Some((_, _, _, _, ref av_pm)) = self.notif_avatar_pixmap {
            Self::draw_rounded_pixmap(pm, self.scale, av_pm, av_r, 18.0, alpha, self.active_clip_px);
        } else {
            self.fill_rr(pm, av_r, 12.0, 232, 234, 238, 0.14 * alpha);
            self.draw_icon_clipped(pm, IconId::Bell, av_r.left + 9.0, av_r.top + 9.0, 18.0, 240, 242, 246, 0.94 * alpha);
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
                244,
                246,
                250,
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
                244,
                246,
                250,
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
                182,
                188,
                198,
                0.86 * alpha,
            );
        }

        let dis = DipRect::from_xywh(pill.right - 34.0, pill.center_y() - 12.0, 24.0, 24.0);
        if frame.hover_target == Some(HitTarget::DismissNotification) {
            self.fill_rr(pm, dis, 12.0, 255, 255, 255, 0.14 * alpha);
        }
        self.draw_icon_clipped(pm, IconId::Close, dis.left + 5.0, dis.top + 5.0, 14.0, 232, 234, 238, 0.78 * alpha);
    }

    fn render_compact_media(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let art_box = DipRect::from_xywh(pill.left + 9.0, pill.top + 7.0, 22.0, 22.0);
        if let Some((_, ref cov)) = self.cover_pixmap {
            Self::draw_rounded_pixmap(pm, self.scale, cov, art_box, 6.0, alpha, self.active_clip_px);
        } else {
            self.draw_sf_icon(pm, IconId::Waveform, pill.left + 12.0, pill.top + 10.0, 16.0, 240, 242, 246, 0.88 * alpha);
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
            244,
            246,
            250,
            0.95 * alpha,
        );

        if let Some(bat) = frame.batteries.first() {
            let cx = pill.right - 46.0;
            let cy = pill.center_y();
            let pct = bat.percent;
            let (cr, cg, cb) = if pct <= 10 { (229, 72, 77) } else { (220, 224, 232) };
            self.draw_arc_ring(pm, cx, cy, 7.0, 2.1, (pct as f32) / 100.0, cr, cg, cb, alpha);
        }

        self.draw_waveform_bars(
            pm,
            pill.right - 32.0,
            pill.center_y(),
            6,
            2.2,
            3.8,
            19.0,
            &frame.eq_bands,
            frame.media.is_playing,
            frame.eq_color_mode,
            frame.now_ms,
            alpha,
        );
    }

    fn render_compact(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        if frame.media_visible {
            self.render_compact_media(pm, pill, frame, alpha);
        } else if matches!(frame.focus.phase, FocusPhase::Running | FocusPhase::Paused | FocusPhase::Completed) {
            self.draw_arc_ring(
                pm,
                pill.left + 19.0,
                pill.center_y(),
                7.5,
                2.2,
                frame.focus.progress(),
                232,
                234,
                238,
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
                244,
                246,
                250,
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
                244,
                246,
                250,
                0.94 * alpha,
            );
        }
    }

    fn render_split(&mut self, pm: &mut PixmapMut<'_>, frame: &RenderFrameData<'_>, alpha: f32) {
        if let Some(&main_pill) = frame.layout.rects.first() {
            self.render_compact_media(pm, main_pill, frame, alpha);
        }
        if let Some(&badge) = frame.layout.rects.get(1) {
            self.draw_arc_ring(
                pm,
                badge.left + 16.0,
                badge.center_y(),
                7.0,
                2.0,
                frame.focus.progress(),
                232,
                234,
                238,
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
                244,
                246,
                250,
                0.96 * alpha,
            );
        }
    }

    fn render_volume_hud(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let lvl = if frame.audio.muted { 0.0 } else { frame.vol_level_t.clamp(0.0, 1.0) };
        let icon_shift = lvl * 5.0;
        let muted = frame.audio.muted || frame.audio.volume_pct == 0;
        self.draw_reactive_speaker(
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
        self.fill_rr(pm, DipRect::from_xywh(bar_x, bar_y, bar_w, 6.0), 3.0, 255, 255, 255, 0.16 * alpha);
        if lvl > 0.01 {
            self.fill_rr(pm, DipRect::from_xywh(bar_x, bar_y, bar_w * lvl, 6.0), 3.0, 232, 234, 238, 0.94 * alpha);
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
            244,
            246,
            250,
            0.94 * alpha,
        );
    }

    fn draw_icon_clipped(&mut self, pm: &mut PixmapMut<'_>, id: IconId, x: f32, y: f32, size: f32, r: u8, g: u8, b: u8, alpha: f32) {
        let Some(ri) = self.get_or_rasterize_icon(id, size) else {
            return;
        };
        let clip_px = [
            self.active_clip_px[0].max(0),
            self.active_clip_px[1].max(0),
            self.active_clip_px[2].min(pm.width() as i32),
            self.active_clip_px[3].min(pm.height() as i32),
        ];
        if clip_px[0] >= clip_px[2] || clip_px[1] >= clip_px[3] {
            return;
        }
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
            self.is_bgra,
        );
    }

    /// Reusable To-Do item row shared between inline Home checklist and expanded Notes tab.
    #[allow(clippy::too_many_arguments)]
    fn draw_task_row(
        &mut self,
        pm: &mut PixmapMut<'_>,
        pill: DipRect,
        row: DipRect,
        del_r: Option<DipRect>,
        item: &NoteItem,
        hov_toggle: bool,
        hov_del: bool,
        alpha: f32,
    ) {
        self.draw_surface_card(pm, row, 10.0, hov_toggle, false, false, alpha);
        let chk = DipRect::from_xywh(row.left + 8.0, row.center_y() - 8.5, 17.0, 17.0);
        if item.done {
            self.fill_rr(pm, chk, 6.0, 232, 234, 238, 0.94 * alpha);
            self.draw_icon_clipped(pm, IconId::Check, chk.left + 2.5, chk.top + 2.5, 12.0, 19, 20, 24, 0.96 * alpha);
        } else {
            self.fill_rr(pm, chk, 6.0, 16, 17, 20, 0.85 * alpha);
            self.stroke_rr_rect(pm, chk, 6.0, 0.9, 220, 224, 232, 0.34 * alpha);
        }
        let (tr, tg, tb, ta) = if item.done {
            (154, 160, 172, 0.90)
        } else {
            (242, 244, 248, 0.94)
        };
        self.draw_text(
            pm,
            &item.text,
            DipRect::from_xywh(row.left + 32.0, row.top, (row.width() - 38.0).max(40.0), row.height()),
            pill,
            11.8,
            FontRole::Medium,
            AlignX::Leading,
            true,
            tr,
            tg,
            tb,
            ta * alpha,
        );
        if let Some(dr) = del_r {
            if hov_del {
                self.fill_rr(pm, dr, 9.0, 229, 72, 77, 0.22 * alpha);
            }
            self.draw_icon_clipped(
                pm,
                IconId::Close,
                dr.center_x() - 6.5,
                dr.center_y() - 6.5,
                13.0,
                if hov_del { 244 } else { 170 },
                if hov_del { 180 } else { 176 },
                if hov_del { 182 } else { 188 },
                0.84 * alpha,
            );
        }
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
            let tw = 192.0;
            let tr = DipRect::from_xywh(pill.center_x() - tw * 0.5, pill.bottom - 21.0, tw, 18.0);
            self.fill_rr(pm, tr, 9.0, 234, 236, 240, 0.94 * alpha);
            self.draw_text(pm, toast, tr, pill, 10.5, FontRole::SemiBold, AlignX::Center, true, 18, 19, 23, 0.96 * alpha);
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
                self.fill_rr(
                    pm,
                    r,
                    11.0,
                    255,
                    255,
                    255,
                    if active { 0.16 * alpha } else { 0.09 * alpha },
                );
                if active {
                    self.stroke_rr_rect(pm, r, 11.0, 0.75, 255, 255, 255, 0.22 * alpha);
                }
            }
            self.draw_icon_clipped(
                pm,
                *icon,
                r.left + 6.0,
                r.top + 5.0,
                16.0,
                244,
                246,
                250,
                (if active { 0.98 } else { 0.68 }) * alpha,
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
                Some((230, 224, 212))
            } else if *tab == IslandTab::Shelf && !frame.shelf.is_empty() {
                Some((216, 220, 228))
            } else {
                None
            };
            if let Some((dr, dg, db)) = dot_col {
                self.fill_circle(pm, r.right - 5.0, r.top + 5.0, 2.0, dr, dg, db, 0.95 * alpha);
            }
        }

        // Center drag grip handle (exact 552 midpoint = x0 + 276)
        for d in 0..3 {
            let dx = pill.center_x() - 6.0 + (d as f32) * 6.0;
            self.fill_circle(
                pm,
                dx,
                pill.top + 25.0,
                1.4,
                230,
                233,
                240,
                (if frame.drag_locked { 0.14 } else { 0.32 }) * alpha,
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
            let r = DipRect::from_xywh(pill.left + 384.0 + (i as f32) * 31.0, pill.top + 12.0, 26.0, 26.0);
            let hovered = frame.hover_target == Some(*tgt);
            if *active {
                self.fill_rr(pm, r, 10.0, 232, 234, 238, 0.94 * alpha);
            } else if hovered {
                self.fill_rr(pm, r, 10.0, 255, 255, 255, 0.12 * alpha);
                self.stroke_rr_rect(pm, r, 10.0, 0.75, 255, 255, 255, 0.22 * alpha);
            }
            let (ir, ig, ib, ia) = if *active {
                (18, 19, 23, 0.96)
            } else {
                (236, 238, 242, 0.82)
            };
            self.draw_icon_clipped(pm, *icon, r.left + 5.0, r.top + 5.0, 16.0, ir, ig, ib, ia * alpha);
        }

        self.fill_rr(
            pm,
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

        // Top-Left Hero Optical Clock (38 DIP, -0.025em display tracking, tabular numerals)
        self.draw_text_tracked(
            pm,
            frame.clock_hh_mm,
            DipRect::from_xywh(x0 + 18.0, y0 + 50.0, 118.0, 56.0),
            pill,
            38.0,
            FontRole::SemiBold,
            AlignX::Leading,
            true,
            244,
            246,
            250,
            0.98 * alpha,
            -0.025,
        );
        if frame.idle_show_seconds {
            self.draw_text(
                pm,
                &format!(":{}", frame.clock_ss),
                DipRect::from_xywh(x0 + 128.0, y0 + 56.0, 32.0, 20.0),
                pill,
                13.5,
                FontRole::Medium,
                AlignX::Leading,
                true,
                168,
                174,
                184,
                0.88 * alpha,
            );
        }

        // Top-Center Date Header Pill + 7-Day Monday-First Week Strip
        let cal_btn = DipRect::from_xywh(x0 + 162.0, y0 + 48.0, 176.0, 22.0);
        let cal_hov = frame.hover_target == Some(HitTarget::HomeCalendarToggle);
        self.draw_surface_card(pm, cal_btn, 8.0, cal_hov || frame.home_calendar_open, false, false, alpha);
        self.draw_icon_clipped(
            pm,
            IconId::Calendar,
            cal_btn.left + 6.0,
            cal_btn.center_y() - 5.5,
            11.5,
            232,
            234,
            238,
            0.90 * alpha,
        );
        self.draw_text(
            pm,
            &frame.calendar.header_label,
            DipRect::from_xywh(cal_btn.left + 21.0, cal_btn.top, cal_btn.width() - 25.0, cal_btn.height()),
            pill,
            11.2,
            FontRole::SemiBold,
            AlignX::Leading,
            true,
            238,
            240,
            245,
            0.95 * alpha,
        );

        let col_w = 24.0;
        let col_gap = 1.3;
        for (i, wd) in frame.calendar.week_strip.iter().enumerate() {
            let cell = DipRect::from_xywh(x0 + 162.0 + (i as f32) * (col_w + col_gap), y0 + 74.0, col_w, 38.0);
            if wd.is_today {
                self.fill_rr(pm, cell, 8.0, 232, 234, 238, 0.96 * alpha);
            } else {
                self.fill_rr(pm, cell, 8.0, 26, 28, 34, 0.55 * alpha);
            }
            let (dow_r, dow_g, dow_b, day_r, day_g, day_b) = if wd.is_today {
                (38, 42, 49, 18, 19, 23)
            } else {
                (148, 154, 165, 222, 225, 232)
            };
            self.draw_text(
                pm,
                wd.short_label,
                DipRect::from_xywh(cell.left, cell.top + 3.0, cell.width(), 14.0),
                pill,
                8.8,
                FontRole::SemiBold,
                AlignX::Center,
                true,
                dow_r,
                dow_g,
                dow_b,
                alpha,
            );
            self.draw_text(
                pm,
                day_label(wd.day),
                DipRect::from_xywh(cell.left, cell.top + 17.0, cell.width(), 18.0),
                pill,
                11.5,
                if wd.is_today { FontRole::Bold } else { FontRole::Medium },
                AlignX::Center,
                true,
                day_r,
                day_g,
                day_b,
                alpha,
            );
        }

        // Top-Right Compact Media / Status Card (188 x 64)
        let chip = DipRect::from_xywh(x0 + 346.0, y0 + 48.0, 188.0, 64.0);
        let chip_hov = frame.hover_target == Some(HitTarget::Tab(IslandTab::NowPlaying));
        self.draw_surface_card(pm, chip, 14.0, chip_hov, false, true, alpha);
        if !frame.media.title.is_empty() || frame.media.is_playing {
            let art_r = DipRect::from_xywh(chip.left + 9.0, chip.top + 10.0, 44.0, 44.0);
            if let Some((_, ref cov)) = self.cover_pixmap {
                Self::draw_rounded_pixmap(pm, self.scale, cov, art_r, 9.0, alpha, self.active_clip_px);
            } else {
                self.fill_rr(pm, art_r, 9.0, 32, 34, 41, 0.90 * alpha);
                self.draw_icon_clipped(pm, IconId::Waveform, art_r.left + 12.0, art_r.top + 12.0, 20.0, 228, 231, 238, 0.90 * alpha);
            }
            self.draw_text(
                pm,
                &frame.media.title,
                DipRect::from_xywh(chip.left + 60.0, chip.top + 9.0, 118.0, 18.0),
                pill,
                11.8,
                FontRole::SemiBold,
                AlignX::Leading,
                true,
                244,
                246,
                250,
                0.96 * alpha,
            );
            let sub = if frame.media.artist.is_empty() {
                if frame.media.is_playing { "Playing" } else { "Paused" }
            } else {
                &frame.media.artist
            };
            self.draw_text(
                pm,
                sub,
                DipRect::from_xywh(chip.left + 60.0, chip.top + 27.0, 92.0, 15.0),
                pill,
                10.5,
                FontRole::Regular,
                AlignX::Leading,
                true,
                164,
                170,
                181,
                0.90 * alpha,
            );
            self.draw_waveform_bars(
                pm,
                chip.right - 30.0,
                chip.bottom - 14.0,
                5,
                2.2,
                3.8,
                15.0,
                &frame.eq_bands,
                frame.media.is_playing,
                frame.eq_color_mode,
                frame.now_ms,
                alpha,
            );
        } else if let Some(bat) = frame.batteries.first() {
            let cx = chip.left + 26.0;
            let cy = chip.center_y();
            let pct = bat.percent;
            let (cr, cg, cb) = if pct <= 10 { (229, 72, 77) } else { (232, 234, 238) };
            self.draw_arc_ring(pm, cx, cy, 13.0, 2.5, (pct as f32) / 100.0, cr, cg, cb, alpha);
            self.draw_icon_clipped(pm, bat.kind.icon(), cx - 7.0, cy - 7.0, 14.0, 236, 238, 244, 0.94 * alpha);
            self.draw_text(pm, &bat.name, DipRect::from_xywh(chip.left + 48.0, chip.top + 12.0, 132.0, 18.0), pill, 11.8, FontRole::SemiBold, AlignX::Leading, true, 242, 244, 248, 0.94 * alpha);
            self.draw_text(pm, &format!("{}% · Vol {}%", bat.percent, frame.audio.volume_pct), DipRect::from_xywh(chip.left + 48.0, chip.top + 32.0, 132.0, 16.0), pill, 10.5, FontRole::Regular, AlignX::Leading, true, 164, 170, 181, 0.90 * alpha);
        } else {
            self.draw_icon_clipped(pm, IconId::Waveform, chip.left + 14.0, chip.center_y() - 9.0, 18.0, 224, 228, 235, 0.80 * alpha);
            self.draw_text(pm, "Audio Ready", DipRect::from_xywh(chip.left + 40.0, chip.top + 12.0, 138.0, 18.0), pill, 12.0, FontRole::SemiBold, AlignX::Leading, true, 242, 244, 248, 0.94 * alpha);
            self.draw_text(pm, &format!("Vol {}% · {}", frame.audio.volume_pct, frame.monitor_label), DipRect::from_xywh(chip.left + 40.0, chip.top + 32.0, 138.0, 16.0), pill, 10.5, FontRole::Regular, AlignX::Leading, true, 164, 170, 181, 0.90 * alpha);
        }

        // Subtle horizontal divider above lower workspace
        self.fill_rr(
            pm,
            DipRect::from_xywh(x0 + 18.0, y0 + 118.0, 516.0, 0.75),
            0.0,
            255,
            255,
            255,
            0.07 * alpha,
        );

        if frame.home_calendar_open {
            self.render_expanded_home_calendar(pm, pill, frame, alpha);
            return;
        }

        // Bottom-Left: Inline Interactive To-Do Checklist (shared with NotesStore)
        let done_cnt = frame.notes.iter().filter(|n| n.done).count();
        self.draw_text(
            pm,
            &format!("Tasks  {}/{}", done_cnt, frame.notes.len()),
            DipRect::from_xywh(x0 + 18.0, y0 + 125.0, 180.0, 22.0),
            pill,
            11.8,
            FontRole::SemiBold,
            AlignX::Leading,
            true,
            228,
            231,
            238,
            0.94 * alpha,
        );
        let add_r = DipRect::from_xywh(x0 + 244.0, y0 + 125.0, 22.0, 22.0);
        let add_hov = frame.hover_target == Some(HitTarget::NoteAddSubmit);
        self.draw_surface_card(pm, add_r, 7.0, add_hov, frame.note_input_focused, false, alpha);
        let (pr, pg, pb) = if frame.note_input_focused { (18, 19, 23) } else { (236, 238, 242) };
        self.draw_icon_clipped(pm, IconId::Plus, add_r.left + 4.5, add_r.top + 4.5, 13.0, pr, pg, pb, 0.95 * alpha);

        let max_rows = if frame.note_input_focused {
            let inp = DipRect::from_xywh(x0 + 18.0, y0 + 150.0, 248.0, 32.0);
            self.fill_rr(pm, inp, 10.0, 16, 17, 20, 0.90 * alpha);
            self.stroke_rr_rect(pm, inp, 10.0, 1.1, 232, 234, 238, 0.45 * alpha);
            let cursor = if (frame.now_ms / 500).is_multiple_of(2) { "|" } else { "" };
            let disp = if frame.note_draft.is_empty() {
                format!("{cursor}Type task & Enter...")
            } else {
                format!("{}{cursor}", frame.note_draft)
            };
            self.draw_text(
                pm,
                &disp,
                DipRect::from_xywh(inp.left + 10.0, inp.top, inp.width() - 18.0, inp.height()),
                pill,
                11.5,
                FontRole::Regular,
                AlignX::Leading,
                true,
                238,
                240,
                245,
                if frame.note_draft.is_empty() { 0.62 * alpha } else { 0.96 * alpha },
            );
            3
        } else if frame.notes.is_empty() {
            let empty_r = DipRect::from_xywh(x0 + 18.0, y0 + 150.0, 248.0, 36.0);
            let emp_hov = frame.hover_target == Some(HitTarget::NoteInputFocus);
            self.draw_surface_card(pm, empty_r, 10.0, emp_hov, false, true, alpha);
            self.draw_text(
                pm,
                "+ Add your first task...",
                DipRect::from_xywh(empty_r.left + 12.0, empty_r.top, empty_r.width() - 24.0, empty_r.height()),
                pill,
                11.5,
                FontRole::Regular,
                AlignX::Leading,
                true,
                168,
                174,
                184,
                0.88 * alpha,
            );
            0
        } else {
            4
        };

        let list_y = if frame.note_input_focused { y0 + 188.0 } else { y0 + 150.0 };
        for (i, item) in frame.notes.iter().take(max_rows).enumerate() {
            let ry = list_y + (i as f32) * 39.0;
            let row_r = DipRect::from_xywh(x0 + 18.0, ry, 220.0, 35.0);
            let del_r = DipRect::from_xywh(x0 + 242.0, ry, 24.0, 35.0);
            let hov_t = frame.hover_target == Some(HitTarget::NoteToggle(i));
            let hov_d = frame.hover_target == Some(HitTarget::NoteDelete(i));
            self.draw_task_row(pm, pill, row_r, Some(del_r), item, hov_t, hov_d, alpha);
        }

        // Bottom-Right: 2x4 Monochrome Brand Keycaps Grid
        self.draw_text(
            pm,
            "Quick Launch",
            DipRect::from_xywh(x0 + 278.0, y0 + 125.0, 180.0, 22.0),
            pill,
            11.8,
            FontRole::SemiBold,
            AlignX::Leading,
            true,
            182,
            188,
            198,
            0.94 * alpha,
        );
        for (i, app) in frame.quick_apps.iter().take(8).enumerate() {
            let col = (i % 2) as f32;
            let row = (i / 2) as f32;
            let card = DipRect::from_xywh(x0 + 278.0 + col * 132.0, y0 + 150.0 + row * 40.0, 124.0, 36.0);
            let hovered = frame.hover_target == Some(HitTarget::QuickApp(i));
            self.draw_surface_card(pm, card, 10.5, hovered, false, false, alpha);
            // Delicate top keycap bevel highlight
            self.fill_rr(
                pm,
                DipRect::from_xywh(card.left + 8.0, card.top + 1.0, card.width() - 16.0, 0.75),
                0.0,
                255,
                255,
                255,
                (if hovered { 0.24 } else { 0.11 }) * alpha,
            );
            let vid = quick_app_icon_id(&app.id);
            let (ir, ig, ib, ia) = if hovered {
                (255, 255, 255, 0.98)
            } else {
                (232, 235, 242, 0.92)
            };
            self.draw_icon_clipped(pm, vid, card.left + 10.0, card.center_y() - 9.0, 18.0, ir, ig, ib, ia * alpha);
            self.draw_text(
                pm,
                &app.label,
                DipRect::from_xywh(card.left + 34.0, card.top, card.width() - 40.0, card.height()),
                pill,
                11.8,
                FontRole::Medium,
                AlignX::Leading,
                true,
                240,
                242,
                247,
                (if hovered { 0.99 } else { 0.92 }) * alpha,
            );
        }
    }

    fn render_expanded_home_calendar(
        &mut self,
        pm: &mut PixmapMut<'_>,
        pill: DipRect,
        frame: &RenderFrameData<'_>,
        alpha: f32,
    ) {
        let (x0, y0) = (pill.left, pill.top);
        self.draw_text(
            pm,
            &frame.calendar.month_year_label,
            DipRect::from_xywh(x0 + 18.0, y0 + 124.0, 200.0, 24.0),
            pill,
            13.0,
            FontRole::SemiBold,
            AlignX::Leading,
            true,
            244,
            246,
            250,
            0.96 * alpha,
        );

        let navs = [
            (DipRect::from_xywh(x0 + 232.0, y0 + 124.0, 24.0, 24.0), HitTarget::HomeMonthNav(-1), Some(IconId::ChevronLeft), ""),
            (DipRect::from_xywh(x0 + 260.0, y0 + 124.0, 46.0, 24.0), HitTarget::HomeMonthNav(0), None, "Today"),
            (DipRect::from_xywh(x0 + 310.0, y0 + 124.0, 24.0, 24.0), HitTarget::HomeMonthNav(1), Some(IconId::ChevronRight), ""),
        ];
        for (btn, tgt, ic, lbl) in navs {
            let hov = frame.hover_target == Some(tgt);
            self.draw_surface_card(pm, btn, 7.0, hov, false, false, alpha);
            if let Some(id) = ic {
                self.draw_icon_clipped(pm, id, btn.center_x() - 6.0, btn.center_y() - 6.0, 12.0, 232, 234, 238, 0.94 * alpha);
            } else {
                self.draw_text(pm, lbl, btn, pill, 10.5, FontRole::SemiBold, AlignX::Center, true, 232, 234, 238, 0.94 * alpha);
            }
        }

        let col_w = 45.0;
        for (c, dow) in crate::services::calendar::SHORT_DOW.iter().enumerate() {
            self.draw_text(
                pm,
                dow,
                DipRect::from_xywh(x0 + 18.0 + (c as f32) * col_w, y0 + 150.0, col_w, 16.0),
                pill,
                9.8,
                FontRole::SemiBold,
                AlignX::Center,
                true,
                148,
                154,
                165,
                0.92 * alpha,
            );
        }

        let row_h = 23.0;
        for (idx, cell) in frame.calendar.grid.iter().enumerate() {
            let col = (idx % 7) as f32;
            let row = (idx / 7) as f32;
            let cr = DipRect::from_xywh(x0 + 18.0 + col * col_w, y0 + 168.0 + row * row_h, col_w - 2.0, row_h - 2.0);
            if cell.is_today {
                self.fill_rr(pm, cr, 7.0, 232, 234, 238, 0.96 * alpha);
                self.draw_text(pm, day_label(cell.day), cr, pill, 10.8, FontRole::Bold, AlignX::Center, true, 18, 19, 23, alpha);
            } else if cell.in_month {
                self.draw_text(pm, day_label(cell.day), cr, pill, 10.8, FontRole::Medium, AlignX::Center, true, 232, 234, 238, 0.92 * alpha);
            } else {
                self.draw_text(pm, day_label(cell.day), cr, pill, 10.5, FontRole::Regular, AlignX::Center, true, 150, 156, 166, 0.90 * alpha);
            }
        }

        // Right column in calendar view: top 3 tasks + Back to Apps toggle
        self.fill_rr(pm, DipRect::from_xywh(x0 + 339.0, y0 + 124.0, 0.75, 182.0), 0.0, 255, 255, 255, 0.08 * alpha);
        self.draw_text(
            pm,
            "Tasks Today",
            DipRect::from_xywh(x0 + 346.0, y0 + 124.0, 188.0, 22.0),
            pill,
            11.8,
            FontRole::SemiBold,
            AlignX::Leading,
            true,
            232,
            234,
            238,
            0.94 * alpha,
        );
        if frame.notes.is_empty() {
            self.draw_text(
                pm,
                "All clear today",
                DipRect::from_xywh(x0 + 346.0, y0 + 186.0, 188.0, 22.0),
                pill,
                11.0,
                FontRole::Regular,
                AlignX::Center,
                true,
                156,
                162,
                173,
                0.80 * alpha,
            );
        } else {
            for (i, item) in frame.notes.iter().take(3).enumerate() {
                let rr = DipRect::from_xywh(x0 + 346.0, y0 + 152.0 + (i as f32) * 40.0, 188.0, 34.0);
                let hov = frame.hover_target == Some(HitTarget::NoteToggle(i));
                self.draw_task_row(pm, pill, rr, None, item, hov, false, alpha);
            }
        }
        let back_r = DipRect::from_xywh(x0 + 346.0, y0 + 278.0, 188.0, 28.0);
        let back_hov = frame.hover_target == Some(HitTarget::HomeCalendarToggle);
        self.draw_surface_card(pm, back_r, 9.0, back_hov, true, false, alpha);
        self.draw_text(pm, "Back to Apps", back_r, pill, 11.2, FontRole::SemiBold, AlignX::Center, true, 18, 19, 23, 0.96 * alpha);
    }

    fn render_expanded_media(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        let art_rect = DipRect::from_xywh(x0 + 22.0, y0 + 52.0, 64.0, 64.0);
        self.fill_rr(pm, art_rect, 14.0, 255, 255, 255, 0.08 * alpha);
        if let Some((_, ref cov)) = self.cover_pixmap {
            Self::draw_rounded_pixmap(pm, self.scale, cov, art_rect, 14.0, alpha, self.active_clip_px);
        } else {
            self.draw_icon_clipped(pm, IconId::Waveform, art_rect.left + 18.0, art_rect.top + 18.0, 28.0, 240, 242, 246, 0.72 * alpha);
        }

        let title = if frame.media.title.is_empty() { "Nothing Playing" } else { &frame.media.title };
        let artist = if frame.media.artist.is_empty() { "Spotifast, browser, or local audio" } else { &frame.media.artist };
        self.draw_text(pm, title, DipRect::from_xywh(x0 + 98.0, y0 + 56.0, 350.0, 24.0), pill, 16.0, FontRole::SemiBold, AlignX::Leading, true, 244, 246, 250, 0.98 * alpha);
        self.draw_text(pm, artist, DipRect::from_xywh(x0 + 98.0, y0 + 82.0, 350.0, 20.0), pill, 13.0, FontRole::Regular, AlignX::Leading, true, 174, 180, 190, 0.92 * alpha);

        let eq_r = DipRect::from_xywh(x0 + 456.0, y0 + 54.0, 42.0, 34.0);
        if frame.hover_target == Some(HitTarget::ToggleEqColor) {
            self.draw_surface_card(pm, eq_r, 11.0, true, false, false, alpha);
        }
        self.draw_waveform_bars(
            pm,
            x0 + 464.0,
            y0 + 71.0,
            6,
            2.8,
            4.6,
            22.0,
            &frame.eq_bands,
            frame.media.is_playing,
            frame.eq_color_mode,
            frame.now_ms,
            alpha,
        );
        let dis_r = DipRect::from_xywh(x0 + 504.0, y0 + 56.0, 28.0, 28.0);
        if frame.hover_target == Some(HitTarget::DismissMedia) {
            self.fill_rr(pm, dis_r, 14.0, 229, 72, 77, 0.24 * alpha);
        }
        self.draw_icon_clipped(pm, IconId::Close, dis_r.left + 6.0, dis_r.top + 6.0, 16.0, 232, 234, 238, 0.84 * alpha);

        let pos_secs = frame.media.effective_position_secs(frame.now_ms);
        let frac = if frame.media.is_live {
            1.0
        } else if frame.media.duration_secs > 0 {
            (pos_secs as f32 / frame.media.duration_secs as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let seek_y = y0 + 136.0;
        self.fill_rr(pm, DipRect::from_xywh(x0 + SEEK_X_DIP, seek_y, SEEK_W_DIP, 5.5), 2.75, 255, 255, 255, 0.16 * alpha);
        if frac > 0.0 {
            let (fr, fg, fb) = if frame.media.is_live { (229, 72, 77) } else { (232, 234, 238) };
            self.fill_rr(pm, DipRect::from_xywh(x0 + SEEK_X_DIP, seek_y, SEEK_W_DIP * frac, 5.5), 2.75, fr, fg, fb, 0.94 * alpha);
        }
        if frame.hover_target == Some(HitTarget::SeekBar) {
            let kx = x0 + SEEK_X_DIP + SEEK_W_DIP * frac;
            self.fill_circle(pm, kx, seek_y + 2.75, 5.5, 244, 246, 250, 0.98 * alpha);
        }
        self.draw_text(pm, &format_duration(pos_secs), DipRect::from_xywh(x0 + SEEK_X_DIP, y0 + 148.0, 80.0, 16.0), pill, 11.0, FontRole::Medium, AlignX::Leading, true, 168, 174, 184, 0.90 * alpha);
        let right_lbl = if frame.media.is_live { "LIVE".to_string() } else {
            let rem = frame.media.duration_secs.saturating_sub(pos_secs);
            format!("-{}", format_duration(rem))
        };
        let (rr, rg, rb, ra) = if frame.media.is_live { (229, 72, 77, 0.96) } else { (168, 174, 184, 0.90) };
        self.draw_text(pm, &right_lbl, DipRect::from_xywh(x0 + SEEK_X_DIP + SEEK_W_DIP - 80.0, y0 + 148.0, 80.0, 16.0), pill, 11.0, FontRole::SemiBold, AlignX::Trailing, true, rr, rg, rb, ra * alpha);

        if frame.mixer_open {
            self.draw_text(pm, "App Mixer", DipRect::from_xywh(x0 + 22.0, y0 + 163.0, 160.0, 22.0), pill, 12.5, FontRole::SemiBold, AlignX::Leading, true, 242, 244, 248, 0.92 * alpha);
            let back_r = DipRect::from_xywh(x0 + 456.0, y0 + 162.0, 74.0, 24.0);
            self.draw_surface_card(pm, back_r, 11.0, frame.hover_target == Some(HitTarget::ToggleMixer), false, false, alpha);
            self.draw_text(pm, "Controls", back_r, pill, 11.0, FontRole::Medium, AlignX::Center, true, 236, 238, 242, 0.94 * alpha);

            if frame.app_sessions.is_empty() {
                self.draw_text(pm, "No active per-app audio streams", DipRect::from_xywh(x0 + 22.0, y0 + 226.0, 508.0, 24.0), pill, 12.0, FontRole::Regular, AlignX::Center, true, 164, 170, 181, 0.85 * alpha);
            } else {
                for (i, sess) in frame.app_sessions.iter().take(4).enumerate() {
                    let ry = y0 + 194.0 + (i as f32) * 28.0;
                    self.draw_icon_clipped(
                        pm,
                        if sess.muted || sess.volume_pct == 0 { IconId::VolumeMute } else { IconId::SpeakerBase },
                        x0 + 24.0,
                        ry + 3.0,
                        15.0,
                        232,
                        234,
                        238,
                        0.90 * alpha,
                    );
                    self.draw_text(pm, &sess.name, DipRect::from_xywh(x0 + 50.0, ry, 122.0, 22.0), pill, 11.5, FontRole::Medium, AlignX::Leading, true, 240, 242, 246, 0.92 * alpha);
                    let track = DipRect::from_xywh(x0 + 178.0, ry + 8.5, 306.0, 5.0);
                    self.fill_rr(pm, track, 2.5, 255, 255, 255, 0.16 * alpha);
                    let sf = if sess.muted { 0.0 } else { (sess.volume_pct as f32) / 100.0 };
                    if sf > 0.01 {
                        self.fill_rr(pm, DipRect::from_xywh(track.left, track.top, track.width() * sf, 5.0), 2.5, 232, 234, 238, 0.94 * alpha);
                    }
                    self.draw_text(pm, &format!("{}%", sess.volume_pct), DipRect::from_xywh(x0 + 490.0, ry, 40.0, 22.0), pill, 11.0, FontRole::Medium, AlignX::Trailing, true, 186, 192, 202, 0.92 * alpha);
                }
            }
            return;
        }

        let dev_pill = DipRect::from_xywh(x0 + 22.0, y0 + 216.0, 82.0, 38.0);
        self.draw_surface_card(pm, dev_pill, 19.0, frame.hover_target == Some(HitTarget::Tab(IslandTab::Devices)), false, false, alpha);
        if let Some(bat) = frame.batteries.first() {
            let pct = bat.percent;
            let (cr, cg, cb) = if pct <= 10 { (229, 72, 77) } else { (232, 234, 238) };
            self.draw_arc_ring(pm, dev_pill.left + 18.0, dev_pill.center_y(), 9.5, 2.3, (pct as f32) / 100.0, cr, cg, cb, alpha);
            self.draw_icon_clipped(pm, bat.kind.icon(), dev_pill.left + 12.5, dev_pill.center_y() - 5.5, 11.0, 236, 238, 242, 0.94 * alpha);
            self.draw_text(pm, &format!("{}%", pct), DipRect::from_xywh(dev_pill.left + 32.0, dev_pill.top, 44.0, 38.0), pill, 11.8, FontRole::Medium, AlignX::Leading, true, 232, 234, 238, 0.92 * alpha);
        } else {
            self.draw_icon_clipped(pm, IconId::Headphones, dev_pill.left + 12.0, dev_pill.center_y() - 8.0, 16.0, 232, 234, 238, 0.84 * alpha);
            self.draw_text(pm, "Gear", DipRect::from_xywh(dev_pill.left + 34.0, dev_pill.top, 42.0, 38.0), pill, 11.5, FontRole::Medium, AlignX::Leading, true, 224, 228, 234, 0.88 * alpha);
        }

        let mix_r = DipRect::from_xywh(x0 + 112.0, y0 + 216.0, 38.0, 38.0);
        self.draw_surface_card(pm, mix_r, 19.0, frame.hover_target == Some(HitTarget::ToggleMixer), false, false, alpha);
        self.draw_icon_clipped(pm, IconId::Sliders, mix_r.left + 10.0, mix_r.top + 10.0, 18.0, 232, 234, 238, 0.88 * alpha);

        let prev_r = DipRect::from_xywh(x0 + 206.0, y0 + 214.0, 40.0, 40.0);
        if frame.hover_target == Some(HitTarget::PrevTrack) {
            self.draw_surface_card(pm, prev_r, 20.0, true, false, false, alpha);
        }
        self.draw_icon_clipped(pm, IconId::Prev, prev_r.left + 10.0, prev_r.top + 10.0, 20.0, 244, 246, 250, 0.94 * alpha);

        let play_r = DipRect::from_xywh(x0 + 252.0, y0 + 210.0, 48.0, 48.0);
        let play_hov = frame.hover_target == Some(HitTarget::PlayPause);
        self.draw_surface_card(pm, play_r, 24.0, play_hov, true, false, alpha);
        self.draw_icon_clipped(pm, if frame.media.is_playing { IconId::Pause } else { IconId::Play }, play_r.left + 13.0, play_r.top + 13.0, 22.0, 18, 19, 23, 0.98 * alpha);

        let next_r = DipRect::from_xywh(x0 + 306.0, y0 + 214.0, 40.0, 40.0);
        if frame.hover_target == Some(HitTarget::NextTrack) {
            self.draw_surface_card(pm, next_r, 20.0, true, false, false, alpha);
        }
        self.draw_icon_clipped(pm, IconId::Next, next_r.left + 10.0, next_r.top + 10.0, 20.0, 244, 246, 250, 0.94 * alpha);

        let ve = frame.vol_expand_t.clamp(0.0, 1.0);
        let cap_w = lerp(42.0, 154.0, ve);
        let cap_x = x0 + EXPANDED_RIGHT_EDGE_DIP - cap_w;
        let cap_r = DipRect::from_xywh(cap_x, y0 + 214.0, cap_w, 40.0);
        if ve > 0.04 || matches!(frame.hover_target, Some(HitTarget::VolumeMute | HitTarget::VolumeBar)) {
            self.fill_rr(pm, cap_r, 20.0, 255, 255, 255, lerp(0.09, 0.14, ve) * alpha);
        }
        let vf = if frame.audio.muted { 0.0 } else { frame.vol_level_t.clamp(0.0, 1.0) };
        let muted = frame.audio.muted || frame.audio.volume_pct == 0;
        let spk_shift = if ve > 0.25 { vf * 2.5 } else { 0.0 };
        self.draw_reactive_speaker(pm, cap_x + 9.0 + spk_shift, y0 + 224.0, 20.0, muted, frame.vol_waves, alpha);

        if ve > 0.12 && cap_w > 64.0 {
            let track_w = (cap_w - 48.0).max(16.0);
            let track_x = cap_x + 38.0;
            let track_y = y0 + 231.5;
            let va = smoothstep((ve - 0.12) / 0.6) * alpha;
            self.fill_rr(pm, DipRect::from_xywh(track_x, track_y, track_w, 5.0), 2.5, 255, 255, 255, 0.22 * va);
            if vf > 0.0 {
                self.fill_rr(pm, DipRect::from_xywh(track_x, track_y, track_w * vf, 5.0), 2.5, 232, 234, 238, 0.96 * va);
            }
            self.fill_circle(pm, track_x + track_w * vf, track_y + 2.5, 5.0, 244, 246, 250, 0.98 * va);
        }
    }

    fn render_expanded_devices(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        self.draw_text(pm, "Wireless Devices", DipRect::from_xywh(x0 + 18.0, y0 + 52.0, 260.0, 26.0), pill, 14.0, FontRole::SemiBold, AlignX::Leading, true, 244, 246, 250, 0.94 * alpha);
        let ref_r = DipRect::from_xywh(x0 + 456.0, y0 + 52.0, 78.0, 26.0);
        self.draw_surface_card(pm, ref_r, 11.0, frame.hover_target == Some(HitTarget::RefreshDevices), false, false, alpha);
        self.draw_text(pm, "Refresh", ref_r, pill, 11.5, FontRole::Medium, AlignX::Center, true, 236, 238, 242, 0.95 * alpha);

        if frame.batteries.is_empty() {
            self.draw_icon_clipped(pm, IconId::AirPods, pill.center_x() - 20.0, y0 + 132.0, 40.0, 224, 228, 235, 0.44 * alpha);
            self.draw_text(pm, "No Bluetooth / Xbox wireless batteries detected", DipRect::from_xywh(x0 + 24.0, y0 + 186.0, 504.0, 24.0), pill, 13.0, FontRole::Regular, AlignX::Center, true, 168, 174, 184, 0.85 * alpha);
            return;
        }

        for (i, dev) in frame.batteries.iter().take(4).enumerate() {
            let card = DipRect::from_xywh(x0 + 18.0 + (i as f32) * 131.0, y0 + 92.0, 123.0, 206.0);
            self.draw_surface_card(pm, card, 16.0, false, false, false, alpha);
            let cx = card.center_x();
            let cy = card.top + 64.0;
            let (cr, cg, cb) = if dev.percent <= 10 { (229, 72, 77) } else { (232, 234, 238) };
            self.draw_arc_ring(pm, cx, cy, 28.0, 4.4, (dev.percent as f32) / 100.0, cr, cg, cb, alpha);
            self.draw_icon_clipped(pm, dev.kind.icon(), cx - 12.0, cy - 12.0, 24.0, 240, 242, 246, 0.95 * alpha);
            self.draw_text(pm, &format!("{}%", dev.percent), DipRect::from_xywh(card.left + 6.0, card.top + 116.0, card.width() - 12.0, 28.0), pill, 18.0, FontRole::SemiBold, AlignX::Center, true, 244, 246, 250, 0.96 * alpha);
            self.draw_text(pm, &dev.name, DipRect::from_xywh(card.left + 8.0, card.top + 150.0, card.width() - 16.0, 20.0), pill, 11.5, FontRole::Regular, AlignX::Center, true, 168, 174, 184, 0.90 * alpha);
        }
    }

    fn render_expanded_focus(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        let cx = x0 + 132.0;
        let cy = y0 + 182.0;
        let ring_r = 74.0;
        let frac = frame.focus.progress().clamp(0.0, 1.0);
        let (ar, ag, ab) = match frame.focus.phase {
            FocusPhase::Completed => (244, 246, 250),
            _ if frame.focus.mode == TimerMode::Stopwatch => (208, 214, 224),
            _ => (232, 228, 218),
        };

        self.fill_circle(pm, cx, cy, ring_r + 6.0, 255, 255, 255, 0.03 * alpha);
        let mut pb_dim = PathBuilder::new();
        let mut pb_lit = PathBuilder::new();
        for tick in 0..60 {
            let ang = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * ((tick as f32) / 60.0);
            let major = tick % 5 == 0;
            let r_in = ring_r - if major { 15.5 } else { 11.5 };
            let r_out = ring_r - 7.5;
            let lit = frac > 0.005 && ((tick as f32) / 60.0) <= frac;
            let pb = if lit { &mut pb_lit } else { &mut pb_dim };
            pb.move_to(cx + r_in * ang.cos(), cy + r_in * ang.sin());
            pb.line_to(cx + r_out * ang.cos(), cy + r_out * ang.sin());
        }
        let xf_ticks = Transform::from_scale(self.scale, self.scale);
        let mut tick_paint = Paint::default();
        tick_paint.anti_alias = true;
        let tick_stroke = Stroke { width: 1.2, line_cap: tiny_skia::LineCap::Round, ..Stroke::default() };
        if let Some(dim_p) = pb_dim.finish() {
            tick_paint.set_color(sk_rgba(self.is_bgra, 255, 255, 255, 0.16 * alpha));
            pm.stroke_path(&dim_p, &tick_paint, &tick_stroke, xf_ticks, None);
        }
        if let Some(lit_p) = pb_lit.finish() {
            tick_paint.set_color(sk_rgba(self.is_bgra, ar, ag, ab, 0.78 * alpha));
            pm.stroke_path(&lit_p, &tick_paint, &tick_stroke, xf_ticks, None);
        }

        self.draw_arc_ring(pm, cx, cy, ring_r, 5.8, frac, ar, ag, ab, alpha);
        if frac > 0.01 {
            let tip_a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * frac.min(0.999);
            self.fill_circle(pm, cx + ring_r * tip_a.cos(), cy + ring_r * tip_a.sin(), 3.8, 244, 246, 250, 0.96 * alpha);
        }

        self.draw_text(pm, &frame.focus.formatted_remaining(), DipRect::from_xywh(cx - 56.0, cy - 24.0, 112.0, 38.0), pill, 30.0, FontRole::SemiBold, AlignX::Center, true, 244, 246, 250, 0.98 * alpha);
        let sub = match frame.focus.phase {
            FocusPhase::Idle if frame.focus.mode == TimerMode::Stopwatch => "Stopwatch",
            FocusPhase::Idle => "Ready",
            FocusPhase::Running => "Running",
            FocusPhase::Paused => "Paused",
            FocusPhase::Completed => "Complete!",
        };
        let badge_r = DipRect::from_xywh(cx - 38.0, cy + 16.0, 76.0, 20.0);
        self.fill_rr(pm, badge_r, 10.0, ar, ag, ab, 0.18 * alpha);
        self.draw_text(pm, sub, badge_r, pill, 10.8, FontRole::SemiBold, AlignX::Center, true, ar, ag, ab, 0.96 * alpha);

        let mode_r = DipRect::from_xywh(x0 + 244.0, y0 + 56.0, 290.0, 34.0);
        self.draw_surface_card(pm, mode_r, 14.0, false, false, true, alpha);
        let half_w = 141.0;
        let active_r = if frame.focus.mode == TimerMode::Countdown {
            DipRect::from_xywh(mode_r.left + 3.0, mode_r.top + 3.0, half_w, 28.0)
        } else {
            DipRect::from_xywh(mode_r.left + 146.0, mode_r.top + 3.0, half_w, 28.0)
        };
        self.fill_rr(pm, active_r, 11.0, 232, 234, 238, 0.94 * alpha);
        self.draw_text(pm, "Timer", DipRect::from_xywh(mode_r.left + 3.0, mode_r.top + 3.0, half_w, 28.0), pill, 11.8, FontRole::SemiBold, AlignX::Center, true, if frame.focus.mode == TimerMode::Countdown { 18 } else { 220 }, if frame.focus.mode == TimerMode::Countdown { 19 } else { 224 }, if frame.focus.mode == TimerMode::Countdown { 23 } else { 232 }, alpha);
        self.draw_text(pm, "Stopwatch", DipRect::from_xywh(mode_r.left + 146.0, mode_r.top + 3.0, half_w, 28.0), pill, 11.8, FontRole::SemiBold, AlignX::Center, true, if frame.focus.mode == TimerMode::Stopwatch { 18 } else { 220 }, if frame.focus.mode == TimerMode::Stopwatch { 19 } else { 224 }, if frame.focus.mode == TimerMode::Stopwatch { 23 } else { 232 }, alpha);

        for (i, &mins) in [5u32, 15, 25, 45].iter().enumerate() {
            let chip = DipRect::from_xywh(x0 + 244.0 + (i as f32) * 74.0, y0 + 102.0, 68.0, 34.0);
            let act = frame.focus.mode == TimerMode::Countdown && frame.focus.duration_secs == mins * 60;
            let hov = frame.hover_target == Some(HitTarget::TimerPreset(mins));
            self.draw_surface_card(pm, chip, 11.0, hov, act, false, alpha);
            let (tr, tg, tb) = if act { (18, 19, 23) } else { (236, 238, 242) };
            self.draw_text(pm, &format!("{mins}m"), chip, pill, 12.2, FontRole::SemiBold, AlignX::Center, true, tr, tg, tb, 0.96 * alpha);
        }
        for (x_off, lbl, delta) in [(244.0, "-1m", -1i32), (393.0, "+1m", 1i32)] {
            let adj = DipRect::from_xywh(x0 + x_off, y0 + 148.0, 141.0, 34.0);
            let hov = frame.hover_target == Some(HitTarget::TimerAdjust(delta));
            self.draw_surface_card(pm, adj, 11.0, hov, false, false, alpha);
            self.draw_text(pm, lbl, adj, pill, 12.2, FontRole::Medium, AlignX::Center, true, 232, 234, 238, 0.92 * alpha);
        }

        let btn_t = DipRect::from_xywh(x0 + 244.0, y0 + 200.0, 184.0, 46.0);
        self.draw_surface_card(pm, btn_t, 16.0, frame.hover_target == Some(HitTarget::TimerToggle), true, false, alpha);
        let t_lbl = match frame.focus.phase {
            FocusPhase::Running => "Pause",
            FocusPhase::Paused => "Resume",
            _ => "Start",
        };
        self.draw_text(pm, t_lbl, btn_t, pill, 14.0, FontRole::SemiBold, AlignX::Center, true, 18, 19, 23, 0.96 * alpha);

        let btn_r = DipRect::from_xywh(x0 + 436.0, y0 + 200.0, 98.0, 46.0);
        self.draw_surface_card(pm, btn_r, 16.0, frame.hover_target == Some(HitTarget::TimerReset), false, false, alpha);
        self.draw_text(pm, "Reset", btn_r, pill, 12.8, FontRole::Medium, AlignX::Center, true, 236, 238, 242, 0.94 * alpha);
    }

    fn render_expanded_shelf(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        self.draw_text(pm, &format!("File Shelf ({})", frame.shelf.len()), DipRect::from_xywh(x0 + 18.0, y0 + 52.0, 240.0, 26.0), pill, 14.0, FontRole::SemiBold, AlignX::Leading, true, 244, 246, 250, 0.94 * alpha);
        if !frame.shelf.is_empty() {
            let clr = DipRect::from_xywh(x0 + 456.0, y0 + 52.0, 78.0, 26.0);
            let hov = frame.hover_target == Some(HitTarget::ShelfClear);
            self.fill_rr(pm, clr, 11.0, 229, 72, 77, if hov { 0.24 * alpha } else { 0.14 * alpha });
            self.draw_text(pm, "Clear", clr, pill, 11.5, FontRole::Medium, AlignX::Center, true, 244, 180, 182, 0.96 * alpha);
        }
        if frame.shelf.is_empty() {
            let zone = DipRect::from_xywh(x0 + 18.0, y0 + 92.0, 516.0, 204.0);
            self.fill_rr(pm, zone, 20.0, 232, 234, 238, if frame.shelf_drag_over { 0.14 * alpha } else { 0.04 * alpha });
            self.stroke_rr_rect(pm, zone, 20.0, 1.2, 232, 234, 238, if frame.shelf_drag_over { 0.45 * alpha } else { 0.14 * alpha });
            self.draw_icon_clipped(pm, IconId::Shelf, pill.center_x() - 18.0, y0 + 148.0, 36.0, 232, 234, 238, 0.72 * alpha);
            self.draw_text(
                pm,
                if frame.shelf_drag_over { "Release to drop onto Shelf" } else { "Drag & drop files onto the pill to stash & drag out" },
                DipRect::from_xywh(x0 + 28.0, y0 + 196.0, 496.0, 24.0),
                pill,
                13.0,
                FontRole::Regular,
                AlignX::Center,
                true,
                172,
                178,
                189,
                0.88 * alpha,
            );
            return;
        }
        for (i, item) in frame.shelf.iter().take(5).enumerate() {
            let ry = y0 + 92.0 + (i as f32) * 40.0;
            let row = DipRect::from_xywh(x0 + 18.0, ry, 478.0, 34.0);
            let row_hov = frame.hover_target == Some(HitTarget::ShelfOpen(i));
            self.draw_surface_card(pm, row, 10.0, row_hov, false, false, alpha);
            self.draw_text(pm, &item.display_name, DipRect::from_xywh(row.left + 12.0, row.top, 356.0, 34.0), pill, 12.0, FontRole::Medium, AlignX::Leading, true, 242, 244, 248, 0.94 * alpha);
            self.draw_text(pm, &item.size_label, DipRect::from_xywh(row.left + 378.0, row.top, 88.0, 34.0), pill, 11.0, FontRole::Regular, AlignX::Trailing, true, 168, 174, 184, 0.90 * alpha);
            let rem_r = DipRect::from_xywh(x0 + 502.0, ry, 32.0, 34.0);
            if frame.hover_target == Some(HitTarget::ShelfRemove(i)) {
                self.fill_rr(pm, rem_r, 10.0, 229, 72, 77, 0.22 * alpha);
            }
            self.draw_icon_clipped(pm, IconId::Close, rem_r.left + 8.0, rem_r.top + 9.0, 16.0, 220, 224, 232, 0.78 * alpha);
        }
    }

    fn render_expanded_notes(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        let inp = DipRect::from_xywh(x0 + 18.0, y0 + 54.0, 228.0, 34.0);
        self.fill_rr(pm, inp, 11.0, 16, 17, 20, if frame.note_input_focused { 0.90 * alpha } else { 0.72 * alpha });
        self.stroke_rr_rect(pm, inp, 11.0, if frame.note_input_focused { 1.1 } else { 0.8 }, 232, 234, 238, if frame.note_input_focused { 0.45 * alpha } else { 0.12 * alpha });
        let cursor = if frame.note_input_focused && (frame.now_ms / 500).is_multiple_of(2) { "|" } else { "" };
        let draft_disp = format!("{}{}", frame.note_draft, cursor);
        let disp_txt = if frame.note_draft.is_empty() && !frame.note_input_focused {
            "+ Add task or note..."
        } else if frame.note_draft.is_empty() && frame.note_input_focused {
            if cursor.is_empty() { "Type note & press Enter..." } else { "|" }
        } else {
            &draft_disp
        };
        let txt_alpha = if frame.note_draft.is_empty() && !frame.note_input_focused { 0.62 } else { 0.96 };
        self.draw_text(pm, disp_txt, DipRect::from_xywh(inp.left + 10.0, inp.top, inp.width() - 18.0, inp.height()), pill, 11.5, FontRole::Regular, AlignX::Leading, true, 238, 240, 245, txt_alpha * alpha);

        let add_btn = DipRect::from_xywh(x0 + 252.0, y0 + 54.0, 34.0, 34.0);
        self.draw_surface_card(pm, add_btn, 11.0, frame.hover_target == Some(HitTarget::NoteAddSubmit), true, false, alpha);
        self.draw_icon_clipped(pm, IconId::Plus, add_btn.left + 9.0, add_btn.top + 9.0, 16.0, 18, 19, 23, 0.96 * alpha);

        if frame.notes.is_empty() {
            self.draw_text(pm, "No tasks yet — click above to add", DipRect::from_xywh(x0 + 18.0, y0 + 168.0, 268.0, 24.0), pill, 11.5, FontRole::Regular, AlignX::Center, true, 164, 170, 181, 0.85 * alpha);
        } else {
            for (i, n) in frame.notes.iter().take(5).enumerate() {
                let ry = y0 + 98.0 + (i as f32) * 40.0;
                let row = DipRect::from_xywh(x0 + 18.0, ry, 234.0, 34.0);
                let del_r = DipRect::from_xywh(x0 + 256.0, ry, 30.0, 34.0);
                let row_hov = frame.hover_target == Some(HitTarget::NoteToggle(i));
                let del_hov = frame.hover_target == Some(HitTarget::NoteDelete(i));
                self.draw_task_row(pm, pill, row, Some(del_r), n, row_hov, del_hov, alpha);
            }
        }

        self.fill_rr(pm, DipRect::from_xywh(x0 + 293.0, y0 + 54.0, 0.75, 250.0), 0.0, 255, 255, 255, 0.08 * alpha);
        self.draw_text(pm, "Clipboard", DipRect::from_xywh(x0 + 300.0, y0 + 54.0, 160.0, 26.0), pill, 13.0, FontRole::SemiBold, AlignX::Leading, true, 242, 244, 248, 0.92 * alpha);
        let c_clr = DipRect::from_xywh(x0 + 476.0, y0 + 54.0, 58.0, 26.0);
        if frame.hover_target == Some(HitTarget::ClipClear) {
            self.fill_rr(pm, c_clr, 9.0, 229, 72, 77, 0.22 * alpha);
        } else {
            self.draw_surface_card(pm, c_clr, 9.0, false, false, false, alpha);
        }
        self.draw_text(pm, "Clear", c_clr, pill, 11.0, FontRole::Medium, AlignX::Center, true, 236, 238, 242, 0.92 * alpha);

        if frame.clips.is_empty() {
            self.draw_text(pm, "Copy text anywhere to capture", DipRect::from_xywh(x0 + 300.0, y0 + 168.0, 234.0, 24.0), pill, 11.5, FontRole::Regular, AlignX::Center, true, 164, 170, 181, 0.85 * alpha);
        } else {
            for (i, c) in frame.clips.iter().take(5).enumerate() {
                let ry = y0 + 98.0 + (i as f32) * 40.0;
                let row = DipRect::from_xywh(x0 + 300.0, ry, 234.0, 34.0);
                let hov = frame.hover_target == Some(HitTarget::ClipCopy(i));
                self.draw_surface_card(pm, row, 10.0, hov, false, false, alpha);
                self.draw_text(pm, &c.preview, DipRect::from_xywh(row.left + 10.0, row.top, row.width() - 20.0, 34.0), pill, 11.2, FontRole::Regular, AlignX::Leading, true, 236, 238, 242, 0.92 * alpha);
            }
        }
    }

    fn draw_toggle_pill(
        &mut self,
        pm: &mut PixmapMut<'_>,
        pill: DipRect,
        card: DipRect,
        label: &str,
        on: bool,
        hovered: bool,
        alpha: f32,
    ) {
        self.draw_surface_card(pm, card, 11.0, hovered, false, false, alpha);
        self.draw_text(pm, label, DipRect::from_xywh(card.left + 12.0, card.top, 182.0, card.height()), pill, 11.8, FontRole::Medium, AlignX::Leading, true, 240, 242, 247, 0.94 * alpha);
        let sw_track = DipRect::from_xywh(card.right - 44.0, card.center_y() - 9.0, 34.0, 18.0);
        if on {
            self.fill_rr(pm, sw_track, 9.0, 232, 234, 238, 0.95 * alpha);
        } else {
            self.fill_rr(pm, sw_track, 9.0, 42, 45, 52, 0.90 * alpha);
        }
        let thumb_cx = if on { sw_track.right - 9.0 } else { sw_track.left + 9.0 };
        let (tr, tg, tb) = if on { (19, 20, 24) } else { (168, 174, 184) };
        self.fill_circle(pm, thumb_cx, sw_track.center_y(), 6.5, tr, tg, tb, 0.98 * alpha);
    }

    fn render_expanded_settings(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        self.draw_text(pm, "Dock & Behavior", DipRect::from_xywh(x0 + 18.0, y0 + 48.0, 240.0, 18.0), pill, 12.5, FontRole::SemiBold, AlignX::Leading, true, 236, 238, 242, 0.92 * alpha);

        let docks = [
            (0u8, "Top", matches!(frame.dock_position, DockPosition::TopCenter)),
            (1u8, "Left", matches!(frame.dock_position, DockPosition::Left)),
            (2u8, "Right", matches!(frame.dock_position, DockPosition::Right)),
            (3u8, "Bottom", matches!(frame.dock_position, DockPosition::Bottom)),
        ];
        for (i, lbl, active) in docks {
            let btn = DipRect::from_xywh(x0 + 18.0 + (i as f32) * 94.0, y0 + 72.0, 86.0, 30.0);
            let hov = frame.hover_target == Some(HitTarget::SetDock(i));
            self.draw_surface_card(pm, btn, 10.5, hov, active, false, alpha);
            let (tr, tg, tb) = if active { (18, 19, 23) } else { (236, 238, 242) };
            self.draw_text(pm, lbl, btn, pill, 11.8, FontRole::SemiBold, AlignX::Center, true, tr, tg, tb, 0.96 * alpha);
        }
        let rst = DipRect::from_xywh(x0 + 402.0, y0 + 72.0, 132.0, 30.0);
        self.draw_surface_card(pm, rst, 10.5, frame.hover_target == Some(HitTarget::ResetPosition), false, false, alpha);
        self.draw_text(pm, "Center Reset", rst, pill, 11.8, FontRole::SemiBold, AlignX::Center, true, 236, 238, 242, 0.96 * alpha);

        let toggles = [
            (0usize, "Lock Position", frame.drag_locked, HitTarget::ToggleDragLock),
            (1usize, "Idle Clock", frame.idle_show_clock, HitTarget::ToggleIdleClock),
            (2usize, "Home Seconds", frame.idle_show_seconds, HitTarget::ToggleIdleSeconds),
            (3usize, "Fullscreen Hide", frame.auto_hide_fullscreen, HitTarget::ToggleAutoHide),
            (4usize, "Run at Startup", frame.autostart_enabled, HitTarget::ToggleAutostart),
        ];
        for (idx, lbl, on, tgt) in toggles {
            let col = (idx % 2) as f32;
            let row = (idx / 2) as f32;
            let card = DipRect::from_xywh(x0 + 18.0 + col * 262.0, y0 + 114.0 + row * 40.0, 254.0, 34.0);
            let hov = frame.hover_target == Some(tgt);
            self.draw_toggle_pill(pm, pill, card, lbl, on, hov, alpha);
        }

        // Slot 5: Cycle Equalizer Palette Mode (Silver / Cover / RGB)
        let eq_lbl = match frame.eq_color_mode {
            EqColorMode::Silver => "EQ: Monochrome Silver",
            EqColorMode::Adaptive => "EQ: Cover Art",
            EqColorMode::Rgb => "EQ: RGB Spectrum",
        };
        let eq_card = DipRect::from_xywh(x0 + 18.0 + 262.0, y0 + 114.0 + 2.0 * 40.0, 254.0, 34.0);
        self.draw_surface_card(pm, eq_card, 11.0, frame.hover_target == Some(HitTarget::ToggleEqColor), false, false, alpha);
        self.draw_text(pm, eq_lbl, DipRect::from_xywh(eq_card.left + 12.0, eq_card.top, 200.0, 34.0), pill, 11.8, FontRole::Medium, AlignX::Leading, true, 240, 242, 247, 0.94 * alpha);
        self.draw_icon_clipped(pm, IconId::Waveform, eq_card.right - 28.0, eq_card.top + 9.0, 16.0, 232, 234, 238, 0.90 * alpha);

        // Slot 6: Cycle Typography Preset (Segoe Variable / Inter / Cascadia Mono)
        let font_lbl = match frame.font_preset {
            FontPreset::SegoeVariable => "Font: Segoe Variable",
            FontPreset::Inter => "Font: Inter",
            FontPreset::CascadiaMono => "Font: Cascadia Mono",
        };
        let fnt_card = DipRect::from_xywh(x0 + 18.0, y0 + 114.0 + 3.0 * 40.0, 254.0, 34.0);
        self.draw_surface_card(pm, fnt_card, 11.0, frame.hover_target == Some(HitTarget::CycleFontPreset), false, false, alpha);
        self.draw_text(pm, font_lbl, DipRect::from_xywh(fnt_card.left + 12.0, fnt_card.top, 200.0, 34.0), pill, 11.8, FontRole::Medium, AlignX::Leading, true, 240, 242, 247, 0.94 * alpha);
        self.draw_text(pm, "Aa", DipRect::from_xywh(fnt_card.right - 34.0, fnt_card.top, 24.0, 34.0), pill, 12.0, FontRole::SemiBold, AlignX::Center, true, 232, 234, 238, 0.90 * alpha);

        // Slot 7: Cycle Active Display Monitor
        let mon_card = DipRect::from_xywh(x0 + 18.0 + 262.0, y0 + 114.0 + 3.0 * 40.0, 254.0, 34.0);
        self.draw_surface_card(pm, mon_card, 11.0, frame.hover_target == Some(HitTarget::CycleMonitor), false, false, alpha);
        self.draw_text(pm, &format!("Monitor: {}", frame.monitor_label), DipRect::from_xywh(mon_card.left + 12.0, mon_card.top, 200.0, 34.0), pill, 11.8, FontRole::Medium, AlignX::Leading, true, 240, 242, 247, 0.94 * alpha);
        self.draw_icon_clipped(pm, IconId::Display, mon_card.right - 28.0, mon_card.top + 9.0, 16.0, 232, 234, 238, 0.90 * alpha);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::default_quick_apps;

    use crate::services::calendar::build_calendar_snapshot;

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
        for (tab, mixer, vol_t, note_focus, cal_open) in [
            (IslandTab::Home, false, 0.0, false, false),
            (IslandTab::Home, false, 0.0, true, false),
            (IslandTab::Home, false, 0.0, false, true),
            (IslandTab::NowPlaying, false, 1.0, false, false),
            (IslandTab::NowPlaying, true, 0.0, false, false),
            (IslandTab::Devices, false, 0.0, false, false),
            (IslandTab::Focus, false, 0.0, false, false),
            (IslandTab::Shelf, false, 0.0, false, false),
            (IslandTab::Notes, false, 0.0, false, false),
            (IslandTab::Settings, false, 0.0, false, false),
        ] {
            let regions = expanded_hit_regions(
                pill,
                tab,
                4,
                8,
                4,
                4,
                mixer,
                3,
                vol_t,
                note_focus,
                cal_open,
            );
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
        let cal = build_calendar_snapshot(2026, 11, 30, 0);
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
        let notes = vec![
            NoteItem { id: 1, text: "Finish 144Hz release".into(), done: false, created_ms: 100 },
            NoteItem { id: 2, text: "Check calendar grid".into(), done: true, created_ms: 90 },
        ];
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
            clock_hh_mm: "16:41",
            clock_ss: "08",
            date_label: &cal.header_label,
            font_preset: FontPreset::SegoeVariable,
            calendar: &cal,
            home_calendar_open: false,
            media: &media,
            media_visible: true,
            eq_bands: [0.85, 0.72, 0.95, 0.64, 0.48, 0.35],
            eq_color_mode: EqColorMode::Silver,
            audio: &audio,
            app_sessions: &[],
            mixer_open: false,
            batteries: &[],
            focus: &focus,
            shelf: &[],
            shelf_drag_over: false,
            quick_apps: &apps,
            notes: &notes,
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
        // Warmup text cache & corner strips once, then measure steady-state 144Hz frame time across 30 frames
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
        assert!(
            px.chunks_exact(4)
                .any(|p| p[3] >= 238 && (15..=40).contains(&p[0]) && (15..=40).contains(&p[1]) && p[2] > p[0]),
            "must contain smoked charcoal chassis gradient pixels"
        );
        assert!(px.chunks_exact(4).any(|p| p[3] > 200 && p[0] > 200 && p[1] > 200), "must contain bright crisp text/icon pixels");
        let budget_ms = if cfg!(debug_assertions) { 150.0 } else { 5.0 };
        assert!(avg_ms < budget_ms, "warm render avg exceeded budget ({budget_ms} ms): {avg_ms:.3} ms");
        assert!(mid_avg_ms < budget_ms, "mid-transition render avg exceeded budget ({budget_ms} ms): {mid_avg_ms:.3} ms");
    }

    #[test]
    fn offscreen_monochrome_contrast_and_zero_green_blue_audit() {
        let w_px = (HOST_W_DIP * 1.25).round() as u32;
        let h_px = (HOST_H_DIP * 1.25).round() as u32;
        let mut r = Renderer::new_headless(w_px, h_px, 120).expect("headless renderer init");
        let apps = default_quick_apps();
        let cal = build_calendar_snapshot(2026, 11, 30, 0);
        let idle_layout = compute_pill_layout(IslandVisualState::Idle, 0.0, 0.0, HOST_W_DIP);
        let exp_layout = compute_pill_layout(IslandVisualState::Expanded, 1.0, 0.0, HOST_W_DIP);
        let media = MediaSnapshot {
            app_id: "spotifast.exe".into(),
            title: "Midnight City".into(),
            artist: "M83".into(),
            is_playing: true,
            ..Default::default()
        };
        let audio = AudioSnapshot { volume_pct: 72, muted: false, available: true };
        let focus = FocusTimer::new(25);
        let notes = vec![
            NoteItem { id: 1, text: "Check To-Do".into(), done: false, created_ms: 10 },
            NoteItem { id: 2, text: "Done task".into(), done: true, created_ms: 20 },
        ];
        let base_frame = RenderFrameData {
            visual_state: IslandVisualState::Idle,
            layout: &idle_layout,
            expand_t: 0.0,
            vol_expand_t: 0.0,
            vol_level_t: 0.72,
            vol_waves: [1.0, 0.85, 0.72],
            active_tab: IslandTab::Home,
            dock_position: DockPosition::TopCenter,
            drag_locked: false,
            pinned: false,
            snap_preview: None,
            idle_show_clock: true,
            idle_show_seconds: false,
            auto_hide_fullscreen: true,
            autostart_enabled: false,
            monitor_label: "DISPLAY1",
            clock_hh_mm: "16:41",
            clock_ss: "08",
            date_label: &cal.header_label,
            font_preset: FontPreset::SegoeVariable,
            calendar: &cal,
            home_calendar_open: false,
            media: &media,
            media_visible: false,
            eq_bands: [0.85, 0.72, 0.95, 0.64, 0.48, 0.35],
            eq_color_mode: EqColorMode::Silver,
            audio: &audio,
            app_sessions: &[],
            mixer_open: false,
            batteries: &[],
            focus: &focus,
            shelf: &[],
            shelf_drag_over: false,
            quick_apps: &apps,
            notes: &notes,
            note_draft: "",
            note_input_focused: false,
            clips: &[],
            notification: None,
            toast_msg: None,
            now_ms: 12_345,
            hover_target: None,
        };

        let assert_no_green_blue_or_flat_black = |label: &str, px: &[u8]| {
            let green_px = px
                .chunks_exact(4)
                .filter(|p| p[3] > 60 && p[1] > p[0].saturating_add(35) && p[1] > p[2].saturating_add(35))
                .count();
            let blue_px = px
                .chunks_exact(4)
                .filter(|p| p[3] > 60 && p[2] > p[0].saturating_add(40) && p[2] > p[1].saturating_add(25))
                .count();
            let flat_black_px = px
                .chunks_exact(4)
                .filter(|p| p[3] == 255 && p[0] == 0 && p[1] == 0 && p[2] == 0)
                .count();
            assert_eq!(green_px, 0, "{label}: found forbidden green pixels ({green_px})");
            assert_eq!(blue_px, 0, "{label}: found forbidden blue pixels ({blue_px})");
            assert_eq!(flat_black_px, 0, "{label}: found flat #000000 solid pixels ({flat_black_px})");
        };

        let idle_px = r.render_to_pixmap(&base_frame);
        assert_no_green_blue_or_flat_black("Idle", idle_px);
        // Verify chassis interior alpha uniformity across corner strips & mid fill (no 246 vs 241 seam)
        let idle_p = idle_layout.rects[0];
        let cy_px = (idle_p.center_y() * 1.25).round() as u32;
        let x_left_pad = ((idle_p.left + 8.0) * 1.25).round() as u32;
        let x_mid_band = ((idle_p.center_x() - 36.0) * 1.25).round() as u32;
        let a_corner = idle_px[((cy_px * w_px + x_left_pad) as usize) * 4 + 3];
        let a_center = idle_px[((cy_px * w_px + x_mid_band) as usize) * 4 + 3];
        assert!(
            a_corner == 241 && a_center == 241,
            "expected uniform 241 chassis alpha across corner & interior strips, got corner={a_corner}, center={a_center}"
        );
        let home_apps = RenderFrameData {
            visual_state: IslandVisualState::Expanded,
            layout: &exp_layout,
            expand_t: 1.0,
            pinned: true,
            hover_target: Some(HitTarget::QuickApp(4)),
            ..base_frame
        };
        let home_px = r.render_to_pixmap(&home_apps);
        assert_no_green_blue_or_flat_black("Home+Pin", home_px);

        // WCAG AA (>= 4.5:1) luminance ratio verification on completed To-Do text & out-of-month calendar dates
        let rel_lum = |r: u8, g: u8, b: u8| -> f64 {
            let lin = |c: u8| -> f64 {
                let s = (c as f64) / 255.0;
                if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
        };
        let wcag_ratio = |fg: [u8; 3], bg: [u8; 3]| -> f64 {
            let l1 = rel_lum(fg[0], fg[1], fg[2]);
            let l2 = rel_lum(bg[0], bg[1], bg[2]);
            let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
            (hi + 0.05) / (lo + 0.05)
        };
        let peak_luma_in_dip = |px: &[u8], rect: DipRect| -> [u8; 3] {
            let scale = 1.25_f32;
            let x0 = (rect.left * scale).ceil().max(0.0) as u32;
            let y0 = (rect.top * scale).ceil().max(0.0) as u32;
            let x1 = (rect.right * scale).floor().min(w_px as f32) as u32;
            let y1 = (rect.bottom * scale).floor().min(h_px as f32) as u32;
            let mut best = [0u8; 3];
            let mut best_sum = 0u32;
            for py in y0..y1 {
                for px_x in x0..x1 {
                    let off = ((py * w_px + px_x) as usize) * 4;
                    let a = px[off + 3];
                    if a >= 200 {
                        let sum = px[off] as u32 + px[off + 1] as u32 + px[off + 2] as u32;
                        if sum > best_sum {
                            best_sum = sum;
                            let inv = 255.0 / (a as f32);
                            best = [
                                (px[off] as f32 * inv).min(255.0) as u8,
                                (px[off + 1] as f32 * inv).min(255.0) as u8,
                                (px[off + 2] as f32 * inv).min(255.0) as u8,
                            ];
                        }
                    }
                }
            }
            best
        };

        let exp_p = exp_layout.rects[0];
        let done_row_text_rect = DipRect::from_xywh(exp_p.left + 50.0, exp_p.top + 193.0, 140.0, 26.0);
        let done_fg = peak_luma_in_dip(home_px, done_row_text_rect);
        let done_ratio = wcag_ratio(done_fg, [34, 37, 45]);
        assert!(done_ratio >= 4.5, "completed task text contrast must satisfy WCAG AA >= 4.5:1, got {done_ratio:.2}:1 (fg={done_fg:?})");

        let home_cal = RenderFrameData {
            home_calendar_open: true,
            snap_preview: Some(DockPosition::TopCenter),
            ..home_apps
        };
        let cal_px = r.render_to_pixmap(&home_cal);
        assert_no_green_blue_or_flat_black("HomeCalendar+Snap", cal_px);
        let oom_cell_rect = DipRect::from_xywh(exp_p.left + 18.0, exp_p.top + 168.0, 43.0, 21.0);
        let oom_fg = peak_luma_in_dip(cal_px, oom_cell_rect);
        let oom_ratio = wcag_ratio(oom_fg, [23, 25, 30]);
        assert!(oom_ratio >= 4.5, "out-of-month calendar cell contrast must satisfy WCAG AA >= 4.5:1, got {oom_ratio:.2}:1 (fg={oom_fg:?})");

        // Mid-morph clip integrity: zero non-shadow RGB pixels outside the morphing pill bounding rect
        let mid_layout = compute_pill_layout(IslandVisualState::Expanded, 0.35, 0.0, HOST_W_DIP);
        let mid_pill = mid_layout.rects[0];
        let mid_frame = RenderFrameData {
            layout: &mid_layout,
            expand_t: 0.35,
            pinned: false,
            ..home_apps
        };
        let mid_px = r.render_to_pixmap(&mid_frame);
        let mx0 = (mid_pill.left * 1.25 - 1.5).floor().max(0.0) as u32;
        let mx1 = (mid_pill.right * 1.25 + 1.5).ceil().min(w_px as f32) as u32;
        let my0 = (mid_pill.top * 1.25 - 1.5).floor().max(0.0) as u32;
        let my1 = (mid_pill.bottom * 1.25 + 1.5).ceil().min(h_px as f32) as u32;
        let mut stray_bleed = 0usize;
        for py in 0..h_px {
            for px_x in 0..w_px {
                if py >= my0 && py < my1 && px_x >= mx0 && px_x < mx1 {
                    continue;
                }
                let off = ((py * w_px + px_x) as usize) * 4;
                if mid_px[off] > 0 || mid_px[off + 1] > 0 || mid_px[off + 2] > 0 {
                    stray_bleed += 1;
                }
            }
        }
        assert_eq!(stray_bleed, 0, "mid-morph apply_pill_sdf_clip must leave 0 colored bleed pixels outside morphing pill");

        let settings = RenderFrameData {
            active_tab: IslandTab::Settings,
            drag_locked: true,
            autostart_enabled: true,
            snap_preview: None,
            ..home_apps
        };
        assert_no_green_blue_or_flat_black("Settings", r.render_to_pixmap(&settings));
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
        let cal = build_calendar_snapshot(2026, 11, 30, 0);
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
            date_label: &cal.header_label,
            font_preset: FontPreset::SegoeVariable,
            calendar: &cal,
            home_calendar_open: false,
            media: &media,
            media_visible: true,
            eq_bands: [0.0; 6],
            eq_color_mode: EqColorMode::Silver,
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
            false,
            false,
        );
        assert_eq!(hit, Some(HitTarget::PillBody));
    }

    #[test]
    fn persistent_collapse_sequence_never_leaves_ghost_alpha_outside_curr_dirty() {
        use crate::services::arbiter::ActivitySnapshot;
        let scale = 1.25_f32;
        let w_px = (HOST_W_DIP * scale).round() as u32;
        let h_px = (HOST_H_DIP * scale).round() as u32;
        let mut r = Renderer::new_headless(w_px, h_px, 120).expect("headless renderer init");
        let apps = default_quick_apps();
        let cal = build_calendar_snapshot(2026, 11, 30, 0);
        let art = CoverArt {
            width: 16,
            height: 16,
            bgra_premul: vec![180; 16 * 16 * 4],
        };
        let media = MediaSnapshot {
            app_id: "spotifast.exe".into(),
            cover_key: "test-cover".into(),
            title: "Ghost Check Track".into(),
            artist: "Artist".into(),
            cover: Some(std::sync::Arc::new(art)),
            is_playing: true,
            ..Default::default()
        };
        let audio = AudioSnapshot { volume_pct: 68, muted: false, available: true };
        let focus = FocusTimer::new(25);
        let notes = vec![
            NoteItem { id: 1, text: "Check To-Do".into(), done: false, created_ms: 10 },
            NoteItem { id: 2, text: "Done To-Do".into(), done: true, created_ms: 20 },
        ];
        let mut arb = Arbiter::new(false);
        let snap = ActivitySnapshot::default();
        let mut persistent_dib = vec![0u8; (w_px as usize) * (h_px as usize) * 4];
        let mut now_ms = 1_000u64;

        arb.expand_tab(IslandTab::Home);
        for step_idx in 0..220 {
            if step_idx == 100 {
                arb.collapse();
            }
            now_ms += 7;
            let visual = arb.effective_state(now_ms, &snap);
            let (tr, tr_rad) = compute_target_rect(visual, DockPosition::TopCenter, HOST_W_DIP, HOST_H_DIP);
            arb.sync_geom_targets([tr.left, tr.top, tr.width(), tr.height()], tr_rad);
            arb.tick(now_ms, 1.0 / 144.0, &snap);
            let layout = compute_docked_layout(&arb, visual, DockPosition::TopCenter, HOST_W_DIP, HOST_H_DIP);
            let curr_dirty = dirty_bounds_for_layout(&layout, scale, w_px, h_px).unwrap();

            persistent_dib.fill(0);
            let frame = RenderFrameData {
                visual_state: visual,
                layout: &layout,
                expand_t: arb.expand_spring.value,
                vol_expand_t: arb.vol_expand_spring.value,
                vol_level_t: arb.vol_level_spring.value,
                vol_waves: [1.0, 0.85, 0.72],
                active_tab: arb.active_tab,
                dock_position: DockPosition::TopCenter,
                drag_locked: false,
                pinned: arb.pinned,
                snap_preview: None,
                idle_show_clock: true,
                idle_show_seconds: false,
                auto_hide_fullscreen: true,
                autostart_enabled: true,
                monitor_label: "DISPLAY1",
                clock_hh_mm: "19:09",
                clock_ss: "00",
                date_label: &cal.header_label,
                font_preset: FontPreset::SegoeVariable,
                calendar: &cal,
                home_calendar_open: false,
                media: &media,
                media_visible: true,
                eq_bands: [0.8, 0.6, 0.9, 0.5, 0.4, 0.3],
                eq_color_mode: EqColorMode::Silver,
                audio: &audio,
                app_sessions: &[],
                mixer_open: false,
                batteries: &[],
                focus: &focus,
                shelf: &[],
                shelf_drag_over: false,
                quick_apps: &apps,
                notes: &notes,
                note_draft: "",
                note_input_focused: false,
                clips: &[],
                notification: None,
                toast_msg: None,
                now_ms,
                hover_target: None,
            };
            {
                let mut pm = PixmapMut::from_bytes(&mut persistent_dib, w_px, h_px).unwrap();
                r.assets.draw_frame(&mut pm, &frame, false);
            }

            let mut out_dirty_px = 0usize;
            for py in 0..h_px as i32 {
                for px_x in 0..w_px as i32 {
                    if px_x >= curr_dirty[0] && px_x < curr_dirty[2] && py >= curr_dirty[1] && py < curr_dirty[3] {
                        continue;
                    }
                    let off = ((py as u32 * w_px + px_x as u32) as usize) * 4;
                    if persistent_dib[off] != 0
                        || persistent_dib[off + 1] != 0
                        || persistent_dib[off + 2] != 0
                        || persistent_dib[off + 3] != 0
                    {
                        out_dirty_px += 1;
                    }
                }
            }
            assert_eq!(
                out_dirty_px, 0,
                "step {step_idx} (exp_t={:.3}): found {out_dirty_px} non-zero bytes outside curr_dirty {:?}",
                arb.expand_spring.value, curr_dirty
            );
        }

        // Settled Idle frame over pure white #FFFFFF below the pill must be 100% pure (255, 255, 255)
        let mut stale_on_white = 0usize;
        for py in (58.0 * scale).ceil() as u32..h_px {
            for px_x in 0..w_px {
                let off = ((py * w_px + px_x) as usize) * 4;
                if persistent_dib[off + 3] != 0 {
                    stale_on_white += 1;
                }
            }
        }
        assert_eq!(stale_on_white, 0, "settled Idle must have 0 non-transparent pixels below pill (got {stale_on_white})");
    }
}
