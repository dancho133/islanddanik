use crate::config::{DockPosition, EqColorMode, FontPreset, QuickAppEntry, ThemeStyle, UiLanguage};
use crate::i18n::{format_relative_age, format_shelf_compact, tr};
use crate::sensors::audio::{AppAudioSession, AudioSnapshot};
use crate::sensors::battery::DeviceBattery;
use crate::sensors::media::{CoverArt, MediaSnapshot};
use crate::sensors::notifications::ToastNotification;
use crate::services::arbiter::{Arbiter, IslandTab, IslandVisualState};
use crate::services::calendar::{CalendarSnapshot, date_key, day_label, short_date_label_lang};
use crate::services::clipboard::ClipEntry;
use crate::services::notes::NoteItem;
use crate::services::shelf::ShelfItem;
use crate::services::timer::{FocusPhase, FocusTimer, TimerMode, format_duration};
use crate::ui::fonts::{AlignX, FontRole, FontSystem};
use crate::ui::icons::{IconId, PathCmd, ShapePrim, parse_svg_path, quick_app_icon_id};
use crate::ui::icons_data::icon_shapes;
use std::collections::HashMap;
use std::mem::size_of;
use std::sync::Arc;
use tiny_skia::{
    Color, FillRule, GradientStop, Mask, Paint, Path, PathBuilder, Pixmap, PixmapMut, Point,
    RadialGradient, SpreadMode, Stroke, Transform,
};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
    HBITMAP, HDC, HGDIOBJ, ReleaseDC, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, ULW_ALPHA, UPDATELAYEREDWINDOWINFO,
    UpdateLayeredWindow, UpdateLayeredWindowIndirect,
};

pub const HOST_W_DIP: f32 = 584.0;
pub const HOST_H_DIP: f32 = 364.0;
pub const TOP_MARGIN_DIP: f32 = 12.0;
pub const SPLIT_GAP_DIP: f32 = 12.0;

pub const EXPANDED_W_DIP: f32 = 552.0;
pub const EXPANDED_H_DIP: f32 = 328.0;
pub const EXPANDED_R_DIP: f32 = 36.0;
pub const SEEK_X_DIP: f32 = 22.0;
pub const SEEK_W_DIP: f32 = 508.0;
pub const COVER_SEEK_X_DIP: f32 = 272.0;
pub const COVER_SEEK_W_DIP: f32 = 258.0;

/// Shared seek-bar hitbox geometry for Standard and Spotify Cover-Zoom layouts.
pub fn seek_track_rect(pill: DipRect, media_cover_zoom: bool) -> DipRect {
    if media_cover_zoom {
        DipRect::from_xywh(pill.left + COVER_SEEK_X_DIP, pill.top + 166.0, COVER_SEEK_W_DIP, 22.0)
    } else {
        DipRect::from_xywh(pill.left + SEEK_X_DIP, pill.top + 128.0, SEEK_W_DIP, 22.0)
    }
}

/// Shared track geometry for Volume HUD, Now Playing Two-Row Deck, and Cover-Zoom View.
pub fn volume_track_rect(
    pill: DipRect,
    visual: IslandVisualState,
    mixer_open: bool,
    media_cover_zoom: bool,
) -> Option<DipRect> {
    match visual {
        IslandVisualState::VolumeHud => {
            let bar_w = (pill.width() - 92.0).max(40.0);
            Some(DipRect::from_xywh(pill.left + 44.0, pill.center_y() - 3.0, bar_w, 6.0))
        }
        IslandVisualState::Expanded if !mixer_open && media_cover_zoom => {
            Some(DipRect::from_xywh(pill.left + 316.0, pill.top + 271.0, 166.0, 26.0))
        }
        IslandVisualState::Expanded if !mixer_open => {
            Some(DipRect::from_xywh(pill.left + 78.0, pill.top + 251.0, 390.0, 40.0))
        }
        _ => None,
    }
}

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
    ToggleCoverArtView,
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
    ShelfPage(i32),
    ShelfPreviewCopy(usize),
    ShelfPreviewExternal(usize),
    ShelfPreviewClose,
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
    ToggleCompactClockCycle,
    ToggleAutoHide,
    ToggleAutostart,
    ToggleEqColor,
    SetClockFont(FontPreset),
    SetUiFont(FontPreset),
    CycleThemeStyle,
    ToggleSnowfall,
    ToggleLanguage,
    HomeCalendarToggle,
    HomeMonthNav(i32),
    SelectWeekDay(u8),
    SelectCalCell(u8),
    SelectToday,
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
        let gap = lerp(0.0, SPLIT_GAP_DIP, arbiter.split_spring.value.clamp(0.0, 1.0))
            .min((w - 2.0).max(0.0));
        let avail = (w - gap).max(0.0);
        let badge_w = (avail * 0.27).max(58.0_f32.min(avail * 0.45)).min(avail);
        let main_w = (avail - badge_w).max(0.0);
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

#[allow(clippy::too_many_arguments)]
pub fn expanded_hit_regions(
    pill: DipRect,
    tab: IslandTab,
    shelf_count: usize,
    shelf_page: usize,
    shelf_preview_idx: Option<usize>,
    quick_apps_len: usize,
    notes_len: usize,
    clips_len: usize,
    mixer_open: bool,
    media_cover_zoom: bool,
    app_sessions_len: usize,
    note_input_focused: bool,
    home_calendar_open: bool,
    has_selected_date: bool,
) -> Vec<HitRegion> {
    let x0 = pill.left;
    let y0 = pill.top;
    let mut regions = Vec::new();

    // Header Left: 6 Monochrome Tabs (32x28, gap 4 -> x0+28 .. x0+240)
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
            rect: DipRect::from_xywh(x0 + 28.0 + (i as f32) * 36.0, y0 + 11.0, 32.0, 28.0),
            target: HitTarget::Tab(*t),
        });
    }

    // Header Right: Screenshot, Display, Pin, Settings, Hide/Close (32x28, gap 4 -> x0+348 .. x0+524)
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
            rect: DipRect::from_xywh(x0 + 348.0 + (i as f32) * 36.0, y0 + 11.0, 32.0, 28.0),
            target: *tgt,
        });
    }

    match tab {
        IslandTab::Home => {
            // Top Date Header Pill toggles inline 7x6 Month Calendar grid
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 162.0, y0 + 50.0, 176.0, 22.0),
                target: HitTarget::HomeCalendarToggle,
            });
            // Interactive 7-day Monday-first week strip
            for i in 0..7u8 {
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 162.0 + (i as f32) * 25.3, y0 + 75.0, 24.0, 38.0),
                    target: HitTarget::SelectWeekDay(i),
                });
            }
            // Top-Right Compact Media / Status Chip
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 346.0, y0 + 50.0, 186.0, 63.0),
                target: HitTarget::Tab(IslandTab::NowPlaying),
            });

            if home_calendar_open {
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 224.0, y0 + 125.0, 24.0, 22.0),
                    target: HitTarget::HomeMonthNav(-1),
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 252.0, y0 + 125.0, 56.0, 22.0),
                    target: HitTarget::HomeMonthNav(0),
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 312.0, y0 + 125.0, 24.0, 22.0),
                    target: HitTarget::HomeMonthNav(1),
                });
                // Clickable 7x6 month day grid
                for idx in 0..42u8 {
                    let col = (idx % 7) as f32;
                    let row = (idx / 7) as f32;
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(
                            x0 + 18.0 + col * 45.0,
                            y0 + 168.0 + row * 23.0,
                            43.0,
                            21.0,
                        ),
                        target: HitTarget::SelectCalCell(idx),
                    });
                }
                // Right pane selected-day agenda & quick-add reminder
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 510.0, y0 + 124.0, 24.0, 22.0),
                    target: HitTarget::NoteAddSubmit,
                });
                let max_cal_rows = if note_input_focused {
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 346.0, y0 + 150.0, 188.0, 30.0),
                        target: HitTarget::NoteInputFocus,
                    });
                    2
                } else if notes_len == 0 {
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 346.0, y0 + 152.0, 188.0, 36.0),
                        target: HitTarget::NoteInputFocus,
                    });
                    0
                } else {
                    3
                };
                let start_y = if note_input_focused { y0 + 186.0 } else { y0 + 152.0 };
                for i in 0..notes_len.min(max_cal_rows) {
                    let ry = start_y + (i as f32) * 40.0;
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 346.0, ry, 160.0, 34.0),
                        target: HitTarget::NoteToggle(i),
                    });
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 510.0, ry, 24.0, 34.0),
                        target: HitTarget::NoteDelete(i),
                    });
                }
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 346.0, y0 + 278.0, 188.0, 28.0),
                    target: HitTarget::HomeCalendarToggle,
                });
            } else {
                // Left column: inline date-filtered To-Do checklist + Today reset + quick-add
                if has_selected_date {
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 174.0, y0 + 126.0, 64.0, 22.0),
                        target: HitTarget::SelectToday,
                    });
                }
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 244.0, y0 + 126.0, 22.0, 22.0),
                    target: HitTarget::NoteAddSubmit,
                });
                let max_visible = if note_input_focused {
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 18.0, y0 + 152.0, 248.0, 32.0),
                        target: HitTarget::NoteInputFocus,
                    });
                    3
                } else if notes_len == 0 {
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 18.0, y0 + 152.0, 248.0, 36.0),
                        target: HitTarget::NoteInputFocus,
                    });
                    0
                } else {
                    4
                };
                let start_y = if note_input_focused { y0 + 190.0 } else { y0 + 152.0 };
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

                // Right column: 2x4 Monochrome Glass Keycaps Grid
                for i in 0..quick_apps_len.min(8) {
                    let col = (i % 2) as f32;
                    let row = (i / 2) as f32;
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(
                            x0 + 280.0 + col * 130.0,
                            y0 + 152.0 + row * 39.0,
                            124.0,
                            35.0,
                        ),
                        target: HitTarget::QuickApp(i),
                    });
                }
            }
        }
        IslandTab::NowPlaying => {
            if !mixer_open && media_cover_zoom {
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 22.0, y0 + 54.0, 232.0, 232.0),
                    target: HitTarget::ToggleCoverArtView,
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 272.0, y0 + 54.0, 42.0, 28.0),
                    target: HitTarget::ToggleEqColor,
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 448.0, y0 + 54.0, 82.0, 28.0),
                    target: HitTarget::ToggleCoverArtView,
                });
                regions.push(HitRegion {
                    rect: seek_track_rect(pill, true),
                    target: HitTarget::SeekBar,
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 276.0, y0 + 214.0, 68.0, 44.0),
                    target: HitTarget::PrevTrack,
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 350.0, y0 + 214.0, 102.0, 44.0),
                    target: HitTarget::PlayPause,
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 458.0, y0 + 214.0, 68.0, 44.0),
                    target: HitTarget::NextTrack,
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 276.0, y0 + 271.0, 36.0, 26.0),
                    target: HitTarget::VolumeMute,
                });
                if let Some(track_r) = volume_track_rect(pill, IslandVisualState::Expanded, false, true) {
                    regions.push(HitRegion {
                        rect: track_r,
                        target: HitTarget::VolumeBar,
                    });
                }
            } else {
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 22.0, y0 + 48.0, 76.0, 76.0),
                    target: HitTarget::ToggleCoverArtView,
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 456.0, y0 + 54.0, 42.0, 34.0),
                    target: HitTarget::ToggleEqColor,
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 502.0, y0 + 56.0, 28.0, 28.0),
                    target: HitTarget::DismissMedia,
                });
                regions.push(HitRegion {
                    rect: seek_track_rect(pill, false),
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
                        rect: DipRect::from_xywh(x0 + 24.0, y0 + 184.0, 136.0, 52.0),
                        target: HitTarget::Tab(IslandTab::Devices),
                    });
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 168.0, y0 + 184.0, 56.0, 52.0),
                        target: HitTarget::ToggleMixer,
                    });
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 236.0, y0 + 184.0, 76.0, 52.0),
                        target: HitTarget::PrevTrack,
                    });
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 322.0, y0 + 184.0, 116.0, 52.0),
                        target: HitTarget::PlayPause,
                    });
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 448.0, y0 + 184.0, 76.0, 52.0),
                        target: HitTarget::NextTrack,
                    });
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 28.0, y0 + 251.0, 44.0, 40.0),
                        target: HitTarget::VolumeMute,
                    });
                    if let Some(track_r) = volume_track_rect(pill, IslandVisualState::Expanded, false, false) {
                        regions.push(HitRegion {
                            rect: track_r,
                            target: HitTarget::VolumeBar,
                        });
                    }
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
            if let Some(prev_idx) = shelf_preview_idx
                && prev_idx < shelf_count
            {
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 280.0, y0 + 274.0, 96.0, 30.0),
                    target: HitTarget::ShelfPreviewCopy(prev_idx),
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 382.0, y0 + 274.0, 74.0, 30.0),
                    target: HitTarget::ShelfPreviewExternal(prev_idx),
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 462.0, y0 + 274.0, 72.0, 30.0),
                    target: HitTarget::ShelfPreviewClose,
                });
            } else {
                if shelf_count > 4 {
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 344.0, y0 + 50.0, 26.0, 26.0),
                        target: HitTarget::ShelfPage(-1),
                    });
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 408.0, y0 + 50.0, 26.0, 26.0),
                        target: HitTarget::ShelfPage(1),
                    });
                }
                if shelf_count > 0 {
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(x0 + 456.0, y0 + 50.0, 78.0, 26.0),
                        target: HitTarget::ShelfClear,
                    });
                }
                let total_pages = shelf_count.max(1).div_ceil(4);
                let page = shelf_page.min(total_pages.saturating_sub(1));
                let start = page * 4;
                let end = shelf_count.min(start + 4);
                for (slot, real_idx) in (start..end).enumerate() {
                    let col = (slot % 2) as f32;
                    let row = (slot / 2) as f32;
                    let cx = x0 + 18.0 + col * 262.0;
                    let cy = y0 + 84.0 + row * 116.0;
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(cx, cy, 254.0, 78.0),
                        target: HitTarget::ShelfOpen(real_idx),
                    });
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(cx, cy + 78.0, 224.0, 30.0),
                        target: HitTarget::ShelfOpen(real_idx),
                    });
                    regions.push(HitRegion {
                        rect: DipRect::from_xywh(cx + 226.0, cy + 80.0, 24.0, 24.0),
                        target: HitTarget::ShelfRemove(real_idx),
                    });
                }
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
            if clips_len > 0 {
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 458.0, y0 + 54.0, 76.0, 26.0),
                    target: HitTarget::ClipClear,
                });
            }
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
                    rect: DipRect::from_xywh(x0 + 18.0 + (i as f32) * 51.0, y0 + 48.0, 48.0, 24.0),
                    target: HitTarget::SetDock(i),
                });
            }
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 224.0, y0 + 48.0, 58.0, 24.0),
                target: HitTarget::ResetPosition,
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 287.0, y0 + 48.0, 166.0, 24.0),
                target: HitTarget::CycleMonitor,
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 458.0, y0 + 48.0, 76.0, 24.0),
                target: HitTarget::ToggleLanguage,
            });

            let toggles = [
                HitTarget::ToggleDragLock,
                HitTarget::ToggleIdleClock,
                HitTarget::ToggleIdleSeconds,
                HitTarget::ToggleAutoHide,
                HitTarget::ToggleAutostart,
                HitTarget::ToggleSnowfall,
                HitTarget::ToggleCompactClockCycle,
            ];
            for (idx, tgt) in toggles.iter().enumerate() {
                let col = (idx % 3) as f32;
                let row = (idx / 3) as f32;
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(
                        x0 + 18.0 + col * 174.0,
                        y0 + 76.0 + row * 27.0,
                        168.0,
                        23.0,
                    ),
                    target: *tgt,
                });
            }

            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 18.0, y0 + 157.0, 254.0, 25.0),
                target: HitTarget::CycleThemeStyle,
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 280.0, y0 + 157.0, 254.0, 25.0),
                target: HitTarget::ToggleEqColor,
            });

            // 3x3 Clock Display Font selector grid + 3x3 UI Font selector grid
            for (idx, &preset) in FontPreset::ALL.iter().enumerate() {
                let col = (idx % 3) as f32;
                let row = (idx / 3) as f32;
                let fy = y0 + 210.0 + row * 30.0;
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 24.0 + col * 82.0, fy, 78.0, 26.0),
                    target: HitTarget::SetClockFont(preset),
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 286.0 + col * 82.0, fy, 78.0, 26.0),
                    target: HitTarget::SetUiFont(preset),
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
    shelf_page: usize,
    shelf_preview_idx: Option<usize>,
    quick_apps_len: usize,
    notes_len: usize,
    clips_len: usize,
    mixer_open: bool,
    media_cover_zoom: bool,
    app_sessions_len: usize,
    note_input_focused: bool,
    home_calendar_open: bool,
    has_selected_date: bool,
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
            shelf_page,
            shelf_preview_idx,
            quick_apps_len,
            notes_len,
            clips_len,
            mixer_open,
            media_cover_zoom,
            app_sessions_len,
            note_input_focused,
            home_calendar_open,
            has_selected_date,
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
        if let Some(track) = volume_track_rect(pill, state, false, false) {
            let bar_r = DipRect::from_xywh(
                track.left - 4.0,
                pill.top + 4.0,
                track.width() + 8.0,
                pill.height() - 8.0,
            );
            if bar_r.contains(x_dip, y_dip) {
                return Some(HitTarget::VolumeBar);
            }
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
    pub compact_clock_cycle: bool,
    pub auto_hide_fullscreen: bool,
    pub autostart_enabled: bool,
    pub monitor_label: &'a str,
    pub clock_hh_mm: &'a str,
    pub clock_ss: &'a str,
    pub date_label: &'a str,
    pub font_preset: FontPreset,
    pub clock_font_preset: FontPreset,
    pub theme_style: ThemeStyle,
    pub snowfall_enabled: bool,
    pub language: UiLanguage,
    pub calendar: &'a CalendarSnapshot,
    pub selected_date: Option<(i32, u32, u32)>,
    pub home_calendar_open: bool,
    pub media: &'a MediaSnapshot,
    pub media_visible: bool,
    pub eq_bands: [f32; 6],
    pub eq_color_mode: EqColorMode,
    pub audio: &'a AudioSnapshot,
    pub app_sessions: &'a [AppAudioSession],
    pub mixer_open: bool,
    pub media_cover_zoom: bool,
    pub batteries: &'a [DeviceBattery],
    pub focus: &'a FocusTimer,
    pub shelf: &'a [ShelfItem],
    pub shelf_drag_over: bool,
    pub shelf_page: usize,
    pub shelf_preview_idx: Option<usize>,
    pub quick_apps: &'a [QuickAppEntry],
    pub notes: &'a [NoteItem],
    pub note_draft: &'a str,
    pub note_input_focused: bool,
    pub clips: &'a [ClipEntry],
    pub notification: Option<&'a ToastNotification>,
    pub toast_msg: Option<&'a str>,
    pub now_ms: u64,
    pub now_unix_secs: u64,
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
        if bits.is_null() {
            unsafe {
                let _ = DeleteObject(bmp.into());
            }
            return Err("CreateDIBSection returned null bits".into());
        }
        let old = unsafe { SelectObject(mem_dc, HGDIOBJ(bmp.0)) };
        if old.is_invalid() {
            unsafe {
                let _ = DeleteObject(bmp.into());
            }
            return Err("SelectObject failed".into());
        }
        Ok((bmp, old, bits as *mut u8))
    }

    fn new(width_px: u32, height_px: u32) -> Result<Self, String> {
        unsafe {
            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            if !screen_dc.is_invalid() {
                let _ = ReleaseDC(None, screen_dc);
            }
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
    let k = 0.552_284_8_f32 * r;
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
    for px in bgra_premul.as_chunks::<4>().0 {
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
                for px_bytes in data[start..end].as_chunks_mut::<4>().0 {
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

/// Borderless macOS Control Center / Apple Music frosted glass card:
/// vertical top-to-bottom luminance gradient + delicate upper-edge specular catchlight, zero harsh wireframe border.
#[allow(clippy::too_many_arguments)]
fn fill_glass_surface_fast(
    pixmap: &mut PixmapMut<'_>,
    scale: f32,
    rect: DipRect,
    radius: f32,
    top_rgb: [u8; 3],
    bot_rgb: [u8; 3],
    alpha: f32,
    top_glint_alpha: f32,
    clip_px: [i32; 4],
    is_bgra: bool,
) {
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
    let h_span = (bt - t).max(1.0);

    let pm_w = pixmap.width() as i32;
    let pm_h = pixmap.height() as i32;
    let clip_x0 = clip_px[0].clamp(0, pm_w);
    let clip_y0 = clip_px[1].clamp(0, pm_h);
    let clip_x1 = clip_px[2].clamp(clip_x0, pm_w);
    let clip_y1 = clip_px[3].clamp(clip_y0, pm_h);
    let x_min = (l.floor() as i32).max(clip_x0);
    let x_max = (ri.ceil() as i32).min(clip_x1);
    let y_min = (t.floor() as i32).max(clip_y0);
    let y_max = (bt.ceil() as i32).min(clip_y1);
    if x_min >= x_max || y_min >= y_max {
        return;
    }

    let stride = (pm_w as usize) * 4;
    let data = pixmap.data_mut();
    let top_band = (rad.max(4.0 * scale) * 1.15).min(hh * 1.05).max(2.0);
    let glint_a = top_glint_alpha.clamp(0.0, 0.75);

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn shade_glass_px(
        dst: &mut [u8],
        sd: f32,
        ca: u32,
        r_u8: u8,
        g_u8: u8,
        b_u8: u8,
        glint_f: f32,
        scale: f32,
        is_bgra: bool,
    ) {
        let fill_cov = (0.5 - sd).clamp(0.0, 1.0);
        let fa = ((fill_cov * ca as f32).round() as u32).min(255);
        if fa == 0 {
            return;
        }
        let spec = if glint_f > 0.004 && sd <= 0.45 && sd >= -1.4 * scale {
            let edge_band = (1.0 - (sd + 0.35 * scale).abs() / (0.85 * scale)).clamp(0.0, 1.0);
            edge_band * glint_f * fill_cov
        } else {
            0.0
        };
        let (c0, c1, c2) = order_rgb(is_bgra, r_u8, g_u8, b_u8);
        let sa = ((fa as f32 + spec * (255.0 - fa as f32)).round() as u32).min(255);
        let spec_u = (spec * 255.0).round() as u32;
        let inv_s = 255_u32.saturating_sub(spec_u);
        let s0 = (spec_u + fast_div255(fast_div255(c0 as u32 * fa) * inv_s)).min(255);
        let s1 = (spec_u + fast_div255(fast_div255(c1 as u32 * fa) * inv_s)).min(255);
        let s2 = (spec_u + fast_div255(fast_div255(c2 as u32 * fa) * inv_s)).min(255);
        blend_premul_pixel(dst, s0, s1, s2, sa);
    }

    for py in y_min..y_max {
        let pfy = (py as f32) + 0.5;
        let yf = ((pfy - t) / h_span).clamp(0.0, 1.0);
        let r_row = lerp(top_rgb[0] as f32, bot_rgb[0] as f32, yf).round().clamp(0.0, 255.0) as u8;
        let g_row = lerp(top_rgb[1] as f32, bot_rgb[1] as f32, yf).round().clamp(0.0, 255.0) as u8;
        let b_row = lerp(top_rgb[2] as f32, bot_rgb[2] as f32, yf).round().clamp(0.0, 255.0) as u8;
        let vt = if pfy < my {
            (1.0 - (pfy - t) / top_band).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let glint_f = vt * vt * glint_a;

        let dy = (pfy - my).abs() - iy;
        let oy = dy.max(0.0);
        let row_off = (py as usize) * stride;
        let in_top_glint = pfy <= t + 1.5 * scale && glint_f > 0.004;
        let (sx0, sx1) = if !in_top_glint && pfy >= t + rad + 1.0 && pfy <= bt - rad - 1.0 {
            ((l + 1.0).ceil() as i32, (ri - 1.0).floor() as i32)
        } else if !in_top_glint && pfy >= t + 1.0 && pfy <= bt - 1.0 {
            ((l + rad + 1.0).ceil() as i32, (ri - rad - 1.0).floor() as i32)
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
            shade_glass_px(&mut data[off..off + 4], sd, ca, r_row, g_row, b_row, glint_f, scale, is_bgra);
        }
        if sx1 > sx0 {
            let (c0, c1, c2) = order_rgb(is_bgra, r_row, g_row, b_row);
            let s0 = fast_div255(c0 as u32 * ca);
            let s1 = fast_div255(c1 as u32 * ca);
            let s2 = fast_div255(c2 as u32 * ca);
            let inv = 255 - ca;
            for px in sx0..sx1 {
                let off = row_off + (px as usize) * 4;
                data[off] = (s0 + fast_div255(data[off] as u32 * inv)).min(255) as u8;
                data[off + 1] = (s1 + fast_div255(data[off + 1] as u32 * inv)).min(255) as u8;
                data[off + 2] = (s2 + fast_div255(data[off + 2] as u32 * inv)).min(255) as u8;
                data[off + 3] = (ca + fast_div255(data[off + 3] as u32 * inv)).min(255) as u8;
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
            shade_glass_px(&mut data[off..off + 4], sd, ca, r_row, g_row, b_row, glint_f, scale, is_bgra);
        }
    }
}

fn apply_pill_sdf_clip(pixmap: &mut PixmapMut<'_>, scale: f32, pill: DipRect, radius: f32) {
    if !scale.is_finite()
        || scale <= 0.0
        || !pill.left.is_finite()
        || !pill.top.is_finite()
        || !pill.right.is_finite()
        || !pill.bottom.is_finite()
        || !radius.is_finite()
    {
        return;
    }
    let pm_w = pixmap.width() as i32;
    let pm_h = pixmap.height() as i32;
    if pm_w <= 0 || pm_h <= 0 {
        return;
    }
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
    let stride = (pm_w as usize) * 4;
    let data = pixmap.data_mut();

    let (pm_wf, pm_hf) = (pm_w as f32, pm_h as f32);
    let x0 = (l - 1.0).floor().clamp(0.0, pm_wf) as i32;
    let x1 = (r + 1.0).ceil().clamp(x0 as f32, pm_wf) as i32;
    let y0 = (t - 1.0).floor().clamp(0.0, pm_hf) as i32;
    let y1 = (b + 1.0).ceil().clamp(y0 as f32, pm_hf) as i32;
    let sh_dy = 2.0 * scale;
    let sh_spread = 7.0 * scale;
    let sx_sh_min = (l - sh_spread - 2.0).floor().clamp(0.0, pm_wf) as i32;
    let sx_sh_max = (r + sh_spread + 2.0).ceil().clamp(sx_sh_min as f32, pm_wf) as i32;
    let sy_min = (t - sh_spread - 2.0).floor().clamp(0.0, pm_hf) as i32;
    let sy_max = (b + sh_dy + sh_spread + 2.0).ceil().clamp(sy_min as f32, pm_hf) as i32;

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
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
            (
                (l + 1.0).ceil().clamp(x0 as f32, x1 as f32) as i32,
                (r - 1.0).floor().clamp(x0 as f32, x1 as f32) as i32,
            )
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

/// Returns tasks/reminders visible on the chosen date (`None` = Today, including timeless tasks).
pub fn filter_notes_for_date<'a>(
    notes: &'a [NoteItem],
    calendar: &CalendarSnapshot,
    selected_date: Option<(i32, u32, u32)>,
) -> Vec<&'a NoteItem> {
    let today_k = date_key(calendar.today_year, calendar.today_month, calendar.today_day);
    let sel_k = selected_date.map(|(y, m, d)| date_key(y, m, d));
    let target = sel_k.as_deref().unwrap_or(&today_k);
    let viewing_today = target == today_k;
    notes
        .iter()
        .filter(|n| match n.due_date.as_deref() {
            Some(d) => d == target,
            None => viewing_today,
        })
        .collect()
}

/// True if the calendar day `(year, month, day)` has at least one incomplete task/reminder.
pub fn has_pending_for_ymd(
    notes: &[NoteItem],
    calendar: &CalendarSnapshot,
    year: i32,
    month: u32,
    day: u32,
) -> bool {
    let k = date_key(year, month, day);
    let is_today = year == calendar.today_year && month == calendar.today_month && day == calendar.today_day;
    notes.iter().any(|n| {
        !n.done
            && match n.due_date.as_deref() {
                Some(d) => d == k,
                None => is_today,
            }
    })
}

const SNOW_BINS: usize = 96;
const SNOW_PARTICLES: usize = 36;
const SNOW_PUFFS: usize = 24;

#[derive(Clone, Copy)]
struct SnowParticle {
    u: f32,
    y: f32,
    speed: f32,
    sway_freq: f32,
    sway_amp: f32,
    phase: f32,
    radius_dip: f32,
    alpha: f32,
    depth: u8,
    zone: u8,
}

#[derive(Clone, Copy, Default)]
struct SnowPuff {
    active: bool,
    x_rel: f32,
    y_rel: f32,
    vx: f32,
    vy: f32,
    radius_dip: f32,
    age: f32,
    max_age: f32,
}

#[inline(always)]
fn pill_top_y_dip(x_dip: f32, rect: DipRect, rad_dip: f32) -> f32 {
    if x_dip < rect.left + rad_dip {
        let dx = (rect.left + rad_dip) - x_dip;
        let dy = (rad_dip * rad_dip - dx * dx).max(0.0).sqrt();
        rect.top + rad_dip - dy
    } else if x_dip > rect.right - rad_dip {
        let dx = x_dip - (rect.right - rad_dip);
        let dy = (rad_dip * rad_dip - dx * dx).max(0.0).sqrt();
        rect.top + rad_dip - dy
    } else {
        rect.top
    }
}

struct SnowSimState {
    height: [f32; SNOW_BINS],
    drape: [f32; SNOW_BINS],
    particles: [SnowParticle; SNOW_PARTICLES],
    puffs: [SnowPuff; SNOW_PUFFS],
    last_now_ms: Option<u64>,
    prev_rect: Option<DipRect>,
    prev_hovered: bool,
    wind_phase: f32,
    wind_vel: f32,
    shake_energy: f32,
    hover_impulse_cd: f32,
    puff_spawn_accum: f32,
    rng_state: u32,
    total_landed: u32,
}

impl SnowSimState {
    fn new() -> Self {
        let mut sim = Self {
            height: [0.0; SNOW_BINS],
            drape: [0.0; SNOW_BINS],
            particles: [SnowParticle {
                u: 0.5,
                y: -4.0,
                speed: 8.0,
                sway_freq: 1.2,
                sway_amp: 0.02,
                phase: 0.0,
                radius_dip: 2.0,
                alpha: 0.8,
                depth: 1,
                zone: 0,
            }; SNOW_PARTICLES],
            puffs: [SnowPuff::default(); SNOW_PUFFS],
            last_now_ms: None,
            prev_rect: None,
            prev_hovered: false,
            wind_phase: 0.4,
            wind_vel: 1.5,
            shake_energy: 0.0,
            hover_impulse_cd: 0.0,
            puff_spawn_accum: 0.0,
            rng_state: 0x5EED_C0DE,
            total_landed: 0,
        };

        let denom = (SNOW_BINS - 1) as f32;
        for i in 0..SNOW_BINS {
            let u = (i as f32) / denom;
            let env = (std::f32::consts::PI * u).sin().max(0.0).powf(0.56);
            let mound = 0.56 + 0.44 * (u * 7.2).sin().abs().powf(0.82);
            let ripple = 0.78 + 0.18 * (u * 10.5 + 0.4).sin() + 0.10 * (u * 23.0 + 1.3).cos();
            let h0 = (2.75 * env * mound * ripple).max(0.0);
            sim.height[i] = h0;
            sim.drape[i] = h0 * 0.86;
        }

        for i in 0..SNOW_PARTICLES {
            // Strictly top-landing flakes directly onto the Dynamic Island — zero stray side-edge flakes.
            let zone = 0u8;
            let depth = (i % 3) as u8;
            let r_base = match depth {
                0 => 1.45,
                1 => 2.35,
                _ => 4.25,
            };
            let alpha_base = match depth {
                0 => 0.58,
                1 => 0.82,
                _ => 0.96,
            };
            let u0 = 0.08 + 0.84 * ((i as f32 + 0.5) / (SNOW_PARTICLES as f32));
            let y0 = if zone == 0 {
                lerp(-10.4, -0.4, sim.next_f32())
            } else {
                sim.next_f32()
            };
            let speed = if zone == 0 {
                lerp(4.2, 8.2, (depth as f32) * 0.4 + sim.next_f32() * 0.2)
            } else {
                lerp(0.085, 0.145, (depth as f32) * 0.35 + sim.next_f32() * 0.3)
            };
            sim.particles[i] = SnowParticle {
                u: u0,
                y: y0,
                speed,
                sway_freq: lerp(0.95, 1.45, sim.next_f32()),
                sway_amp: if zone == 0 {
                    lerp(0.014, 0.028, sim.next_f32())
                } else {
                    lerp(0.75, 1.25, sim.next_f32())
                },
                phase: sim.next_f32() * std::f32::consts::TAU,
                radius_dip: r_base + sim.next_f32() * 0.28,
                alpha: alpha_base,
                depth,
                zone,
            };
        }

        sim
    }

    #[inline(always)]
    fn next_u32(&mut self) -> u32 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = x;
        x
    }

    #[inline(always)]
    fn next_f32(&mut self) -> f32 {
        ((self.next_u32() >> 8) as f32) * (1.0 / 16_777_216.0)
    }

    fn step_from_now_ms(&mut self, rect: DipRect, radius: f32, hovered: bool, now_ms: u64) {
        let dt_secs = match self.last_now_ms {
            Some(prev) if now_ms >= prev => ((now_ms - prev) as f32) * 0.001,
            Some(_) => 0.0,
            None => 1.0 / 60.0,
        };
        self.last_now_ms = Some(now_ms);
        self.step(dt_secs, rect, radius, hovered, now_ms);
    }

    fn step(&mut self, dt_secs: f32, rect: DipRect, radius: f32, hovered: bool, now_ms: u64) {
        let dt = dt_secs.clamp(0.0, 0.05);
        if dt <= 1e-6 {
            return;
        }
        let w = rect.width();
        let h = rect.height();
        if w < 12.0 || h < 8.0 {
            return;
        }

        let rad_dip = radius.clamp(2.0, w.min(h) * 0.5);
        let cap_pad_dip = rad_dip * 0.22;
        let x_cap_l = rect.left + cap_pad_dip;
        let x_cap_r = rect.right - cap_pad_dip;
        let span_w_dip = (x_cap_r - x_cap_l).max(8.0);
        let compact_pill = h < 64.0;
        let max_cap_dip = if compact_pill { 4.85 } else { 6.20 };
        let frost_floor_dip = if compact_pill { 1.45 } else { 1.75 };
        let t_secs = ((now_ms % 600_000) as f32) * 0.001;

        self.wind_phase = (self.wind_phase + dt * 0.42).rem_euclid(std::f32::consts::TAU);
        let target_wind = 4.0 * self.wind_phase.sin() + 1.8 * (self.wind_phase * 2.3 + 1.1).cos();
        let wind_alpha = 1.0 - (-dt * 2.5).exp();
        self.wind_vel += (target_wind - self.wind_vel) * wind_alpha;

        if let Some(prev) = self.prev_rect {
            let morph_delta = (rect.width() - prev.width()).abs()
                + (rect.height() - prev.height()).abs()
                + (rect.center_x() - prev.center_x()).abs()
                + (rect.top - prev.top).abs();
            let morph_speed = morph_delta / dt.max(0.004);
            if morph_speed > 26.0 {
                let impulse = ((morph_speed - 26.0) / 340.0).clamp(0.0, 1.0);
                self.shake_energy = (self.shake_energy + impulse * 0.58).min(1.0);
            }
        }
        self.hover_impulse_cd = (self.hover_impulse_cd - dt).max(0.0);
        if hovered && !self.prev_hovered && self.hover_impulse_cd <= 0.0 {
            self.shake_energy = (self.shake_energy + 0.68).min(1.0);
            self.hover_impulse_cd = 0.45;
        }
        self.prev_hovered = hovered;
        self.prev_rect = Some(rect);

        if self.shake_energy > 0.04 {
            let shed_rate = 1.0 - (-dt * (2.6 * self.shake_energy)).exp();
            self.puff_spawn_accum += dt * (18.0 + 42.0 * self.shake_energy);
            let mut spawns_left = (self.puff_spawn_accum.floor() as u32).min(4);
            self.puff_spawn_accum -= spawns_left as f32;

            let denom = (SNOW_BINS - 1) as f32;
            for h_bin in &mut self.height[2..(SNOW_BINS - 2)] {
                let removable = (*h_bin - frost_floor_dip).max(0.0);
                if removable > 0.05 {
                    *h_bin -= removable * shed_rate * 0.85;
                }
            }

            while spawns_left > 0 {
                spawns_left -= 1;
                let bin = 4 + ((self.next_u32() as usize) % (SNOW_BINS - 8));
                let u = (bin as f32) / denom;
                let x_dip = lerp(x_cap_l, x_cap_r, u);
                let top_rel = (pill_top_y_dip(x_dip, rect, rad_dip) - rect.top) - self.height[bin];
                let outward = if u < 0.5 { -1.0 } else { 1.0 };
                let vx = self.wind_vel * 0.45 + outward * lerp(2.0, 7.5, self.next_f32());
                let vy = -lerp(4.0, 13.0, self.next_f32()) * (0.5 + 0.5 * self.shake_energy);
                let r_dip = lerp(1.3, 2.35, self.next_f32());
                let max_age = lerp(0.45, 0.95, self.next_f32());
                self.spawn_puff(x_dip - rect.center_x(), top_rel - 0.6, vx, vy, r_dip, max_age);
            }
            self.shake_energy *= (-dt * 4.4).exp();
        } else {
            self.shake_energy = 0.0;
            self.puff_spawn_accum = 0.0;
        }

        let wind_u_per_sec = (self.wind_vel * 0.55) / span_w_dip;
        for i in 0..SNOW_PARTICLES {
            let p = self.particles[i];
            if p.zone == 0 {
                let flutter = (t_secs * p.sway_freq + p.phase).sin() * p.sway_amp * dt * 2.2;
                let mut u_next = p.u + wind_u_per_sec * dt + flutter;
                if u_next < 0.07 {
                    u_next += 0.86;
                } else if u_next > 0.93 {
                    u_next -= 0.86;
                }
                let y_next = p.y + p.speed * dt;
                let x_dip = lerp(x_cap_l, x_cap_r, u_next);
                let surface_rel = (pill_top_y_dip(x_dip, rect, rad_dip) - rect.top) - self.sample_height(u_next);

                if y_next >= surface_rel {
                    let deposit = 0.16 + 0.09 * (p.radius_dip / 2.85);
                    self.deposit_snow(u_next, deposit, max_cap_dip);
                    self.total_landed = self.total_landed.saturating_add(1);

                    let respawn_u = 0.08 + 0.84 * self.next_f32();
                    let respawn_y = -10.2 - 1.2 * self.next_f32();
                    self.particles[i].u = respawn_u;
                    self.particles[i].y = respawn_y;
                    self.particles[i].phase = self.next_f32() * std::f32::consts::TAU;
                } else {
                    self.particles[i].u = u_next;
                    self.particles[i].y = y_next;
                }
            } else {
                let mut y_next = p.y + p.speed * dt;
                if y_next >= 1.0 {
                    y_next -= 1.0;
                    self.particles[i].u = 0.14 + 0.74 * self.next_f32();
                }
                self.particles[i].y = y_next;
            }
        }

        let denom = (SNOW_BINS - 1) as f32;
        let dx_dip = (span_w_dip / denom).max(1.0);
        let max_dh = dx_dip * 0.48;
        let relax_rate = (dt * 26.0).clamp(0.0, 0.42);
        let mut base_elev = [0.0_f32; SNOW_BINS];
        for (i, elev) in base_elev.iter_mut().enumerate() {
            let u = (i as f32) / denom;
            let x_dip = lerp(x_cap_l, x_cap_r, u);
            *elev = rect.top - pill_top_y_dip(x_dip, rect, rad_dip);
        }

        for _ in 0..2 {
            for i in 0..(SNOW_BINS - 1) {
                let e0 = base_elev[i] + self.height[i];
                let e1 = base_elev[i + 1] + self.height[i + 1];
                let diff = e0 - e1;
                if diff > max_dh {
                    let transfer = ((diff - max_dh) * relax_rate).min(self.height[i] * 0.5);
                    self.height[i] -= transfer;
                    self.height[i + 1] += transfer;
                } else if diff < -max_dh {
                    let transfer = ((-diff - max_dh) * relax_rate).min(self.height[i + 1] * 0.5);
                    self.height[i + 1] -= transfer;
                    self.height[i] += transfer;
                }
            }
        }

        let edge_decay = (-dt * 2.2).exp();
        let drape_alpha = 1.0 - (-dt * 2.0).exp();
        for i in 0..SNOW_BINS {
            let u = (i as f32) / denom;
            let corner_env = smoothstep((u / 0.08).min(1.0)) * smoothstep(((1.0 - u) / 0.08).min(1.0));
            let bin_cap = max_cap_dip * (0.20 + 0.80 * corner_env);
            if !(3..(SNOW_BINS - 3)).contains(&i) {
                self.height[i] *= edge_decay;
            }
            if self.height[i] > bin_cap {
                let excess = self.height[i] - bin_cap;
                self.height[i] -= excess * (1.0 - (-dt * 5.0).exp());
            } else if self.height[i] > bin_cap * 0.84 {
                self.height[i] -= (self.height[i] - bin_cap * 0.84) * dt * 0.07;
            }
            self.height[i] = self.height[i].clamp(0.0, max_cap_dip);

            let target_drape = (self.height[i] * 0.88).min(if compact_pill { 3.1 } else { 4.8 });
            self.drape[i] += (target_drape - self.drape[i]) * drape_alpha;
        }

        let puff_drag = 1.0 - (-dt * 2.8).exp();
        for puff in &mut self.puffs {
            if !puff.active {
                continue;
            }
            puff.age += dt;
            if puff.age >= puff.max_age {
                puff.active = false;
                continue;
            }
            puff.vx += (self.wind_vel * 0.65 - puff.vx) * puff_drag;
            puff.vy = (puff.vy + 28.0 * dt).min(24.0);
            puff.x_rel += puff.vx * dt;
            puff.y_rel += puff.vy * dt;
            if puff.y_rel < -9.5 || puff.y_rel > h + 9.0 || puff.x_rel.abs() > w * 0.5 + 10.5 {
                puff.active = false;
            }
        }
    }

    fn deposit_snow(&mut self, u: f32, amount: f32, max_cap_dip: f32) {
        let f_idx = u.clamp(0.0, 1.0) * ((SNOW_BINS - 1) as f32);
        let c = (f_idx.round() as usize).min(SNOW_BINS - 1);
        let weights: [(isize, f32); 3] = [(-1, 0.22), (0, 0.56), (1, 0.22)];
        for (offset, w) in weights {
            let idx = (c as isize) + offset;
            if idx >= 0 && (idx as usize) < SNOW_BINS {
                let k = idx as usize;
                self.height[k] = (self.height[k] + amount * w).min(max_cap_dip);
            }
        }
    }

    fn spawn_puff(&mut self, x_rel: f32, y_rel: f32, vx: f32, vy: f32, radius_dip: f32, max_age: f32) {
        if let Some(slot) = self.puffs.iter_mut().find(|p| !p.active) {
            *slot = SnowPuff {
                active: true,
                x_rel,
                y_rel,
                vx,
                vy,
                radius_dip,
                age: 0.0,
                max_age,
            };
        }
    }

    #[inline(always)]
    fn sample_array(arr: &[f32; SNOW_BINS], u: f32) -> f32 {
        let f = u.clamp(0.0, 1.0) * ((SNOW_BINS - 1) as f32);
        let i0 = (f.floor() as usize).min(SNOW_BINS - 1);
        let i1 = (i0 + 1).min(SNOW_BINS - 1);
        lerp(arr[i0], arr[i1], f - (i0 as f32))
    }

    #[inline(always)]
    fn sample_height(&self, u: f32) -> f32 {
        Self::sample_array(&self.height, u)
    }

    #[inline(always)]
    fn sample_drape(&self, u: f32) -> f32 {
        Self::sample_array(&self.drape, u)
    }

    #[cfg(test)]
    fn total_height(&self) -> f32 {
        self.height.iter().sum()
    }

    #[cfg(test)]
    fn total_landed(&self) -> u32 {
        self.total_landed
    }

    #[cfg(test)]
    fn active_puff_count(&self) -> usize {
        self.puffs.iter().filter(|p| p.active).count()
    }
}

#[inline(always)]
fn theme_body_endpoints(style: ThemeStyle) -> ([f32; 3], [f32; 3]) {
    match style {
        ThemeStyle::Obsidian => ([4.3, 4.3, 6.4], [7.4, 7.4, 9.6]),
        ThemeStyle::Frost => ([6.0, 7.0, 11.0], [11.0, 13.0, 19.0]),
        ThemeStyle::Aurora => ([4.0, 6.0, 9.0], [8.0, 12.0, 15.0]),
        ThemeStyle::Prism => ([5.0, 5.0, 8.0], [10.0, 11.0, 16.0]),
    }
}

#[inline(always)]
fn theme_rim_rgb(style: ThemeStyle, angle_rad: f32, phase_rad: f32) -> (f32, f32, f32) {
    let t = (angle_rad + phase_rad).rem_euclid(std::f32::consts::TAU);
    match style {
        ThemeStyle::Prism => {
            // Smooth multi-hue Apple-Intelligence-inspired pastel spectrum: cyan -> violet -> rose -> amber -> mint
            let r = (0.56 + 0.42 * (t + 0.0).cos()) * 255.0;
            let g = (0.56 + 0.42 * (t + 2.094_395).cos()) * 255.0;
            let b = (0.62 + 0.36 * (t + 4.188_79).cos()) * 255.0;
            (r.clamp(70.0, 255.0), g.clamp(70.0, 255.0), b.clamp(95.0, 255.0))
        }
        ThemeStyle::Aurora => {
            let s = 0.5 + 0.5 * (t * 2.0).sin();
            let u = 0.5 + 0.5 * (t + 1.4).cos();
            let r = lerp(52.0, 154.0, u);
            let g = lerp(228.0, 185.0, s);
            let b = lerp(188.0, 252.0, u);
            (r, g, b)
        }
        ThemeStyle::Frost => {
            let s = 0.5 + 0.5 * (t * 2.0).cos();
            let r = lerp(168.0, 236.0, s);
            let g = lerp(212.0, 245.0, s);
            let b = lerp(252.0, 255.0, s);
            (r, g, b)
        }
        ThemeStyle::Obsidian => (230.0, 233.0, 240.0),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct CornerStripKey {
    w_px16: i32,
    h_px16: i32,
    x_sub16: i16,
    y_sub16: i16,
    r_clip16: i16,
    b_clip16: i16,
    rad_tenths: i32,
    scale_pct: u16,
    snap_active: bool,
    theme_style: ThemeStyle,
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

fn shelf_thumb_key(path: &std::path::Path, mtime: u64) -> (u64, u64, usize) {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let bytes = path.as_os_str().as_encoded_bytes();
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    (hash, mtime, bytes.len())
}

pub struct RenderAssets {
    fonts: FontSystem,
    scale: f32,
    is_bgra: bool,
    icon_cache: HashMap<IconId, Vec<CachedIconPrim>>,
    icon_raster_cache: HashMap<(IconId, u16, u16), Arc<RasterizedIcon>>,
    corner_cache: Vec<CachedCornerStrips>,
    cover_pixmap: Option<(String, Pixmap)>,
    cover_palette: Option<([u8; 3], [u8; 3])>,
    notif_avatar_pixmap: Option<(u64, u32, u32, usize, Pixmap)>,
    shelf_thumbs: HashMap<(u64, u64, usize), Pixmap>,
    active_clip_px: [i32; 4],
    clip_mask: Option<Mask>,
    clip_mask_rect: [i32; 4],
    snow_sim: SnowSimState,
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
                shelf_thumbs: HashMap::new(),
                active_clip_px: [0, 0, i32::MAX, i32::MAX],
                clip_mask: None,
                clip_mask_rect: [0, 0, 0, 0],
                snow_sim: SnowSimState::new(),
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
                shelf_thumbs: HashMap::new(),
                active_clip_px: [0, 0, i32::MAX, i32::MAX],
                clip_mask: None,
                clip_mask_rect: [0, 0, 0, 0],
                snow_sim: SnowSimState::new(),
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
                self.assets.clip_mask = None;
                self.assets.clip_mask_rect = [0, 0, 0, 0];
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
            if let Err(e) = ulw_res {
                self.layered_ready = false;
                self.prev_dirty_px = None;
                return Err(format!("UpdateLayeredWindow failed: {}", e));
            }
        }
        self.prev_dirty_px = curr_dirty;
        self.layered_ready = true;
        Ok(())
    }

    /// Commits a pure screen-coordinate translation for the layered window without redrawing or re-uploading pixels.
    pub fn render_position_only(&mut self, dst_x_px: i32, dst_y_px: i32) -> Result<(), String> {
        if self.surface.is_none() || self.hwnd.0.is_null() {
            return Ok(());
        }
        unsafe {
            SetWindowPos(
                self.hwnd,
                None,
                dst_x_px,
                dst_y_px,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
            .map_err(|e| format!("SetWindowPos layered move failed: {}", e))?;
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
    const FALLBACK: ([u8; 3], [u8; 3]) = ([168, 174, 186], [238, 240, 246]);
    if art.bgra_premul.len() < 4 {
        return FALLBACK;
    }
    let mut hue_weights = [0.0_f32; 12];
    let mut hue_r = [0.0_f32; 12];
    let mut hue_g = [0.0_f32; 12];
    let mut hue_b = [0.0_f32; 12];
    let step = if art.width * art.height > 4096 { 3 } else { 1 };

    for px in art.bgra_premul.as_chunks::<4>().0.iter().step_by(step) {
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
            c1[0].saturating_add(36),
            c1[1].saturating_add(42),
            c1[2].saturating_add(48),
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
            let base_hue = (((now_ms as f64) * 0.055) % 360.0) as f32;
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
            let (c1, c2) = palette.unwrap_or(([168, 174, 186], [238, 240, 246]));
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

    fn sync_shelf_thumbs(
        &mut self,
        active_tab: IslandTab,
        items: &[ShelfItem],
        shelf_page: usize,
        preview_idx: Option<usize>,
    ) {
        if active_tab != IslandTab::Shelf || items.is_empty() {
            self.shelf_thumbs.clear();
            return;
        }
        let total_pages = items.len().max(1).div_ceil(4);
        let page = shelf_page.min(total_pages.saturating_sub(1));
        let start = page * 4;
        let end = items.len().min(start + 4);
        let mut active_indices: Vec<usize> = (start..end).collect();
        if let Some(pi) = preview_idx
            && pi < items.len()
            && !active_indices.contains(&pi)
        {
            active_indices.push(pi);
        }

        self.shelf_thumbs.retain(|k, _| {
            active_indices.iter().any(|&idx| {
                let i = &items[idx];
                i.thumb.is_some() && shelf_thumb_key(&i.path, i.modified_unix_secs) == *k
            })
        });
        for idx in active_indices {
            let item = &items[idx];
            if let Some(ref thumb) = item.thumb {
                let key = shelf_thumb_key(&item.path, item.modified_unix_secs);
                if !self.shelf_thumbs.contains_key(&key)
                    && let Some(pm) = bgra_pixmap_for_order(thumb.width, thumb.height, &thumb.bgra_premul, self.is_bgra)
                {
                    self.shelf_thumbs.insert(key, pm);
                }
            }
        }
    }

    fn sync_clip_mask(&mut self, pm_w: u32, pm_h: u32) {
        let x0 = self.active_clip_px[0].clamp(0, pm_w as i32);
        let y0 = self.active_clip_px[1].clamp(0, pm_h as i32);
        let x1 = self.active_clip_px[2].clamp(x0, pm_w as i32);
        let y1 = self.active_clip_px[3].clamp(y0, pm_h as i32);
        let clamped = [x0, y0, x1, y1];
        if clamped == [0, 0, pm_w as i32, pm_h as i32] {
            self.clip_mask_rect = clamped;
            return;
        }
        let recreate = self
            .clip_mask
            .as_ref()
            .is_none_or(|m| m.width() != pm_w || m.height() != pm_h);
        if recreate {
            self.clip_mask = Mask::new(pm_w, pm_h);
            self.clip_mask_rect = [0, 0, 0, 0];
        }
        if self.clip_mask_rect == clamped {
            return;
        }
        if let Some(mask) = self.clip_mask.as_mut() {
            mask.clear();
            let stride = pm_w as usize;
            let ux0 = x0 as usize;
            let ux1 = x1 as usize;
            if ux0 < ux1 {
                let data = mask.data_mut();
                for y in (y0 as usize)..(y1 as usize) {
                    let row = y * stride;
                    data[row + ux0..row + ux1].fill(255);
                }
            }
            self.clip_mask_rect = clamped;
        }
    }

    fn active_clip_mask(&self, pm_w: u32, pm_h: u32) -> Option<&Mask> {
        let x0 = self.active_clip_px[0].clamp(0, pm_w as i32);
        let y0 = self.active_clip_px[1].clamp(0, pm_h as i32);
        let x1 = self.active_clip_px[2].clamp(x0, pm_w as i32);
        let y1 = self.active_clip_px[3].clamp(y0, pm_h as i32);
        let clamped = [x0, y0, x1, y1];
        if clamped == [0, 0, pm_w as i32, pm_h as i32] {
            return None;
        }
        self.clip_mask
            .as_ref()
            .filter(|m| m.width() == pm_w && m.height() == pm_h && self.clip_mask_rect == clamped)
    }

    fn get_or_rasterize_icon(&mut self, id: IconId, size_dip: f32) -> Option<Arc<RasterizedIcon>> {
        let size_tenths = (size_dip.clamp(6.0, 64.0) * 10.0).round() as u16;
        let scale_pct = (self.scale.clamp(0.5, 4.0) * 100.0).round() as u16;
        let key = (id, size_tenths, scale_pct);
        if let Some(cached) = self.icon_raster_cache.get(&key) {
            return Some(Arc::clone(cached));
        }
        let prims = self.icon_cache.get(&id)?;
        let px_dim = ((size_dip * self.scale).ceil().max(4.0) as u32) + 2;
        let mut tmp = Pixmap::new(px_dim, px_dim)?;
        let s = (size_dip / 24.0) * self.scale;
        let xf = Transform::from_row(s, 0.0, 0.0, s, 1.0, 1.0);
        let mut paint = Paint { anti_alias: true, ..Paint::default() };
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
        let alpha: Vec<u8> = tmp.data().as_chunks::<4>().0.iter().map(|p| p[3]).collect();
        let entry = Arc::new(RasterizedIcon { size_px: px_dim, alpha });
        if self.icon_raster_cache.len() >= 128 {
            self.icon_raster_cache.clear();
        }
        self.icon_raster_cache.insert(key, Arc::clone(&entry));
        Some(entry)
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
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
    #[allow(clippy::too_many_arguments)]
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

    /// Borderless Apple Control Center / macOS frosted glass card rendered in a single zero-allocation SDF pass.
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
            let (top_rgb, bot_rgb, glint) = if hovered {
                ([252, 253, 255], [226, 230, 238], 0.36)
            } else {
                ([245, 247, 251], [216, 220, 228], 0.30)
            };
            fill_glass_surface_fast(
                pm,
                self.scale,
                rect,
                radius,
                top_rgb,
                bot_rgb,
                0.96 * alpha,
                glint * alpha,
                self.active_clip_px,
                self.is_bgra,
            );
            return;
        }
        let (top_rgb, bot_rgb, fill_a, glint_a) = if recessed {
            if hovered {
                ([25, 27, 34], [17, 18, 24], 0.86, 0.13)
            } else {
                ([15, 16, 21], [10, 11, 15], 0.72, 0.055)
            }
        } else if hovered {
            ([42, 45, 55], [26, 28, 36], 0.94, 0.21)
        } else {
            ([27, 29, 36], [17, 18, 24], 0.88, 0.105)
        };
        fill_glass_surface_fast(
            pm,
            self.scale,
            rect,
            radius,
            top_rgb,
            bot_rgb,
            fill_a * alpha,
            glint_a * alpha,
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
        theme_style: ThemeStyle,
    ) {
        let scale = self.scale;
        let is_bgra = self.is_bgra;
        let (top_rgb, bot_rgb) = theme_body_endpoints(theme_style);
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
            top_rgb: [f32; 3],
            bot_rgb: [f32; 3],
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
                    lerp(top_rgb[0], bot_rgb[0], y_frac) * body_a,
                    lerp(top_rgb[1], bot_rgb[1], y_frac) * body_a,
                    lerp(top_rgb[2], bot_rgb[2], y_frac) * body_a,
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
                    (0.42 * scale + 0.42 - (sd + 0.25 * scale).abs()).clamp(0.0, 1.0) * 0.095;
                let spec = if pfy < t + rad * 0.68 {
                    let tf = (1.0 - (pfy - t) / (rad * 0.68).max(2.0)).clamp(0.0, 1.0);
                    let hx = ((pfx - mx).abs() / (hw - rad * 0.25).max(2.0)).min(1.0);
                    let hf = 1.0 - hx * hx;
                    (0.50 * scale + 0.42 - (sd + 0.32 * scale).abs()).clamp(0.0, 1.0)
                        * tf
                        * hf
                        * 0.16
                } else {
                    0.0
                };
                (234.0_f32, 237.0_f32, 242.0_f32, (base_line + spec).min(1.0))
            };

            let src_a = (rim_a + dark_a * (1.0 - rim_a)).clamp(0.0, 1.0);
            if src_a <= 0.002 {
                return;
            }
            let au8 = (src_a * 255.0).round().clamp(0.0, 255.0) as u8;
            let out_r = ((rim_r * rim_a + base_pre_r * (1.0 - rim_a)).round().clamp(0.0, 255.0) as u8).min(au8);
            let out_g = ((rim_g * rim_a + base_pre_g * (1.0 - rim_a)).round().clamp(0.0, 255.0) as u8).min(au8);
            let out_b = ((rim_b * rim_a + base_pre_b * (1.0 - rim_a)).round().clamp(0.0, 255.0) as u8).min(au8);
            let (c0, c1, c2) = order_rgb(is_bgra, out_r, out_g, out_b);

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
            r_clip16: ((x_max as f32 - r) * 16.0).round() as i16,
            b_clip16: ((y_max as f32 - b) * 16.0).round() as i16,
            rad_tenths: (rad * 10.0).round() as i32,
            scale_pct: (scale * 100.0).round() as u16,
            snap_active,
            theme_style,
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
                            snap_active, top_rgb, bot_rgb, is_bgra, &mut dst_buf[off..off + 4],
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
                        snap_active, top_rgb, bot_rgb, is_bgra, &mut data[off..off + 4],
                    );
                }

                // Fast row-pattern Bayer dithered fill for deep obsidian chassis gradient
                let yf = ((pfy - t) / h_span).clamp(0.0, 1.0);
                let base_r = lerp(top_rgb[0], bot_rgb[0], yf) * 0.945;
                let base_g = lerp(top_rgb[1], bot_rgb[1], yf) * 0.945;
                let base_b = lerp(top_rgb[2], bot_rgb[2], yf) * 0.945;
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
                        snap_active, top_rgb, bot_rgb, is_bgra, &mut data[off..off + 4],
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
                        snap_active, top_rgb, bot_rgb, is_bgra, &mut data[off..off + 4],
                    );
                }
            }
        }
    }

    /// Renders an animated iridescent glass sheen + luminous chromatic perimeter rim inside pill bounds.
    fn draw_theme_iridescence(
        &self,
        pixmap: &mut PixmapMut<'_>,
        rect: DipRect,
        radius: f32,
        theme_style: ThemeStyle,
        now_ms: u64,
    ) {
        if !theme_style.is_animated() {
            return;
        }
        let scale = self.scale;
        let is_bgra = self.is_bgra;
        let l = rect.left * scale;
        let t = rect.top * scale;
        let r = rect.right * scale;
        let b = rect.bottom * scale;
        let hw = (r - l) * 0.5;
        let hh = (b - t) * 0.5;
        if hw < 4.0 || hh < 4.0 {
            return;
        }
        let rad = (radius.clamp(2.0, rect.width().min(rect.height()) * 0.5) * scale).max(1.0);
        let mx = (l + r) * 0.5;
        let my = (t + b) * 0.5;
        let ix = (hw - rad).max(0.0);
        let iy = (hh - rad).max(0.0);
        let pm_w = pixmap.width() as i32;
        let pm_h = pixmap.height() as i32;
        let x0 = l.floor().clamp(0.0, pm_w as f32) as i32;
        let x1 = r.ceil().clamp(x0 as f32, pm_w as f32) as i32;
        let y0 = t.floor().clamp(0.0, pm_h as f32) as i32;
        let y1 = b.ceil().clamp(y0 as f32, pm_h as f32) as i32;
        if x0 >= x1 || y0 >= y1 {
            return;
        }

        // Build 256-entry angular chromatic LUT once per pill (zero trig inside pixel loops).
        let phase = ((now_ms % 120_000) as f32) * 0.001 * 0.58;
        let mut lut = [(0u8, 0u8, 0u8); 256];
        for (idx, slot) in lut.iter_mut().enumerate() {
            let theta = (idx as f32) * (std::f32::consts::TAU / 256.0);
            let (rr, gg, bb) = theme_rim_rgb(theme_style, theta, phase);
            *slot = (rr as u8, gg as u8, bb as u8);
        }

        #[inline(always)]
        fn pseudo_angle_idx(dx: f32, dy: f32) -> usize {
            let ax = dx.abs();
            let ay = dy.abs();
            let sum = ax + ay;
            if sum <= 1e-4 {
                return 0;
            }
            let p = if dx >= 0.0 {
                if dy >= 0.0 { ay / sum } else { 4.0 - ay / sum }
            } else if dy >= 0.0 {
                2.0 - ay / sum
            } else {
                2.0 + ay / sum
            };
            ((p * 64.0) as usize) & 255
        }

        let rim_inner = -2.2 * scale;
        let rim_outer = 0.65 * scale;
        let sheen_h = (b - t) * 0.28;
        let sheen_peak_a = match theme_style {
            ThemeStyle::Prism => 0.070_f32,
            ThemeStyle::Aurora => 0.080_f32,
            ThemeStyle::Frost => 0.060_f32,
            ThemeStyle::Obsidian => 0.0,
        };
        let rim_peak_a = match theme_style {
            ThemeStyle::Prism => 0.44_f32,
            ThemeStyle::Aurora => 0.46_f32,
            ThemeStyle::Frost => 0.38_f32,
            ThemeStyle::Obsidian => 0.0,
        };

        let rim_band = (2.8 * scale).ceil() as i32;
        let cap_lx = ((l + rad + 2.0 * scale).ceil() as i32).clamp(x0, x1);
        let cap_rx = ((r - rad - 2.0 * scale).floor() as i32).clamp(cap_lx, x1);
        let top_rim_y = ((t + 3.0 * scale).ceil() as i32).clamp(y0, y1);
        let bot_rim_y = ((b - 3.0 * scale).floor() as i32).clamp(top_rim_y, y1);
        let top_cap_y = ((t + rad + 2.0 * scale).ceil() as i32).clamp(y0, y1);
        let bot_cap_y = ((b - rad - 2.0 * scale).floor() as i32).clamp(top_cap_y, y1);

        let stride = (pm_w as usize) * 4;
        let data = pixmap.data_mut();
        for py in y0..y1 {
            let pfy = (py as f32) + 0.5;
            let row_off = (py as usize) * stride;
            let top_frac = (1.0 - (pfy - t) / sheen_h.max(2.0)).clamp(0.0, 1.0);
            let sheen_row_a = top_frac * top_frac * sheen_peak_a;

            #[inline(always)]
            #[allow(clippy::too_many_arguments)]
            fn blend_rgb(
                data: &mut [u8],
                row_off: usize,
                px: i32,
                rgb: (u8, u8, u8),
                sa: u32,
                is_bgra: bool,
            ) {
                let (c0, c1, c2) = order_rgb(
                    is_bgra,
                    fast_div255((rgb.0 as u32) * sa) as u8,
                    fast_div255((rgb.1 as u32) * sa) as u8,
                    fast_div255((rgb.2 as u32) * sa) as u8,
                );
                let off = row_off + (px as usize) * 4;
                let inv = 255_u32.saturating_sub(sa);
                data[off] = (c0 as u32 + fast_div255(data[off] as u32 * inv)).min(255) as u8;
                data[off + 1] = (c1 as u32 + fast_div255(data[off + 1] as u32 * inv)).min(255) as u8;
                data[off + 2] = (c2 as u32 + fast_div255(data[off + 2] as u32 * inv)).min(255) as u8;
            }

            let shade_sdf_range = |data: &mut [u8], sx0: i32, sx1: i32| {
                let dy = (pfy - my).abs() - iy;
                let oy = dy.max(0.0);
                for px in sx0..sx1 {
                    let pfx = (px as f32) + 0.5;
                    let dx = (pfx - mx).abs() - ix;
                    let ox = dx.max(0.0);
                    let sd = if ox <= 0.0 || oy <= 0.0 {
                        dx.max(dy) - rad
                    } else {
                        (ox * ox + oy * oy).sqrt() - rad
                    };
                    if sd > rim_outer {
                        continue;
                    }
                    let rim_cov = if sd >= rim_inner {
                        (0.65 * scale - (sd + 0.28 * scale).abs()).clamp(0.0, 1.0) * rim_peak_a
                    } else {
                        0.0
                    };
                    let sheen_cov = if sheen_row_a > 0.002 && sd <= -0.8 * scale {
                        sheen_row_a
                    } else {
                        0.0
                    };
                    let total_a = (rim_cov + sheen_cov * (1.0 - rim_cov)).clamp(0.0, 0.85);
                    if total_a <= 0.004 {
                        continue;
                    }
                    let rgb = lut[pseudo_angle_idx(pfx - mx, pfy - my)];
                    let sa = (total_a * 255.0).round() as u32;
                    if sa > 0 {
                        blend_rgb(data, row_off, px, rgb, sa, is_bgra);
                    }
                }
            };

            if py < top_rim_y || py >= bot_rim_y {
                shade_sdf_range(data, x0, x1);
            } else {
                let is_cap_row = py < top_cap_y || py >= bot_cap_y;
                let lx1 = if is_cap_row { cap_lx } else { (x0 + rim_band).min(x1) };
                let rx0 = if is_cap_row { cap_rx.max(lx1) } else { (x1 - rim_band).max(lx1) };
                shade_sdf_range(data, x0, lx1);
                if sheen_row_a > 0.002 && lx1 < rx0 {
                    let sa = (sheen_row_a * 255.0).round() as u32;
                    if sa > 0 {
                        let dy = pfy - my;
                        for px in lx1..rx0 {
                            let rgb = lut[pseudo_angle_idx((px as f32) + 0.5 - mx, dy)];
                            blend_rgb(data, row_off, px, rgb, sa, is_bgra);
                        }
                    }
                }
                shade_sdf_range(data, rx0, x1);
            }
        }
    }

    /// Real physics-driven volumetric 3D snowdrift along the Dynamic Island top contour +
    /// 3D-shaded falling snowflakes & morph/hover shedding puffs (0 heap allocs/frame,
    /// strictly bounded inside dirty_bounds_for_layout, zero interior text noise).
    fn draw_winter_snow_3d(
        &self,
        pixmap: &mut PixmapMut<'_>,
        rect: DipRect,
        radius: f32,
        now_ms: u64,
        is_primary: bool,
    ) {
        let scale = self.scale;
        let is_bgra = self.is_bgra;
        let l = rect.left * scale;
        let t = rect.top * scale;
        let r = rect.right * scale;
        let b = rect.bottom * scale;
        let hw = (r - l) * 0.5;
        let hh = (b - t) * 0.5;
        if hw < 10.0 || hh < 6.0 {
            return;
        }
        let rad_dip = radius.clamp(2.0, rect.width().min(rect.height()) * 0.5);
        let rad = (rad_dip * scale).max(1.0);
        let mx = (l + r) * 0.5;
        let my = (t + b) * 0.5;
        let ix = (hw - rad).max(0.0);
        let iy = (hh - rad).max(0.0);
        let pm_w = pixmap.width() as i32;
        let pm_h = pixmap.height() as i32;

        let bound_x0 = ((rect.left - 11.0) * scale).floor().clamp(0.0, pm_w as f32) as i32;
        let bound_x1 = ((rect.right + 11.0) * scale).ceil().clamp(bound_x0 as f32, pm_w as f32) as i32;
        let bound_y0 = ((rect.top - 11.5) * scale).floor().clamp(0.0, pm_h as f32) as i32;
        let bound_y1 = ((rect.bottom + 10.0) * scale).ceil().clamp(bound_y0 as f32, pm_h as f32) as i32;
        if bound_x0 >= bound_x1 || bound_y0 >= bound_y1 {
            return;
        }

        let stride = (pm_w as usize) * 4;
        let data = pixmap.data_mut();
        let compact_pill = rect.height() < 64.0;
        let t_secs = ((now_ms % 600_000) as f32) * 0.001;
        let sim = &self.snow_sim;

        let cap_pad = rad * 0.22;
        let x_cap_l = (l + cap_pad).max(bound_x0 as f32);
        let x_cap_r = (r - cap_pad).min(bound_x1 as f32);
        let span_w = x_cap_r - x_cap_l;
        if span_w > 8.0 * scale {
            let px_l = (x_cap_l.floor() as i32).max(bound_x0);
            let px_r = (x_cap_r.ceil() as i32).min(bound_x1);
            let ao_spread = 3.0 * scale;
            let halo_spread = 1.45 * scale;
            let aa_band = (0.75 * scale).max(0.75);
            let du = 1.0 / ((SNOW_BINS - 1) as f32);
            let cap_scale = if is_primary { 1.0 } else { 0.65 };

            for px in px_l..px_r {
                let pfx = (px as f32) + 0.5;
                let u = ((pfx - x_cap_l) / span_w).clamp(0.0, 1.0);
                let edge_fade = smoothstep((u / 0.055).min(1.0)) * smoothstep(((1.0 - u) / 0.055).min(1.0));
                if edge_fade <= 0.01 {
                    continue;
                }

                let h_dip = sim.sample_height(u) * cap_scale;
                let d_dip = sim.sample_drape(u) * cap_scale;
                if h_dip <= 0.06 && d_dip <= 0.06 {
                    continue;
                }

                let h_l = sim.sample_height((u - du).max(0.0));
                let h_r = sim.sample_height((u + du).min(1.0));
                let slope_x = ((h_r - h_l) * 3.4).clamp(-0.72, 0.72);

                let pill_top_y = if pfx < l + rad {
                    let dx = (l + rad) - pfx;
                    let dy = (rad * rad - dx * dx).max(0.0).sqrt();
                    t + rad - dy
                } else if pfx > r - rad {
                    let dx = pfx - (r - rad);
                    let dy = (rad * rad - dx * dx).max(0.0).sqrt();
                    t + rad - dy
                } else {
                    t
                };

                let mound_lobe = 1.0 + 0.16 * (u * 13.0 + 0.4).sin() + 0.09 * (u * 27.0 + 1.1).cos();
                let belly_mod = 0.86 + 0.14 * (u * 15.0 + 1.8).sin() + 0.07 * (u * 31.0).cos();
                let snow_top = pill_top_y - h_dip * mound_lobe * scale;
                let snow_bot = pill_top_y + d_dip * belly_mod * scale;
                let thick = (snow_bot - snow_top).max(1.0);
                let thick_ao = (thick / (4.5 * scale)).clamp(0.40, 1.25);
                let sparkle = (u * 38.0 + t_secs * 0.95).sin().max(0.0).powi(6) * 0.18;

                let col_y0 = ((snow_top - halo_spread - 1.0).floor() as i32).max(bound_y0);
                let col_y1 = ((snow_bot + ao_spread + 1.0).ceil() as i32).min(bound_y1);
                for py in col_y0..col_y1 {
                    let pfy = (py as f32) + 0.5;
                    let off = (py as usize) * stride + (px as usize) * 4;

                    if pfy > snow_bot {
                        let d_ao = pfy - snow_bot;
                        if d_ao < ao_spread && pfy >= pill_top_y - 0.5 {
                            let u_ao = 1.0 - d_ao / ao_spread;
                            let sa = (0.52 * u_ao * u_ao * thick_ao * edge_fade * 255.0).round() as u32;
                            if sa > 0 {
                                blend_premul_pixel(&mut data[off..off + 4], 0, 0, 0, sa);
                            }
                        }
                    }

                    let sd_snow = (snow_top - pfy).max(pfy - snow_bot);
                    if sd_snow > 0.0 && sd_snow < halo_spread && pfy < snow_top {
                        let uh = 1.0 - sd_snow / halo_spread;
                        let ha = (0.18 * uh * uh * edge_fade * 255.0).round() as u32;
                        if ha > 0 {
                            let (h0, h1, h2) = order_rgb(
                                is_bgra,
                                fast_div255(16 * ha) as u8,
                                fast_div255(18 * ha) as u8,
                                fast_div255(22 * ha) as u8,
                            );
                            blend_premul_pixel(&mut data[off..off + 4], h0 as u32, h1 as u32, h2 as u32, ha);
                        }
                    }

                    let cov = ((aa_band * 0.5 - sd_snow) / aa_band).clamp(0.0, 1.0) * edge_fade;
                    if cov <= 0.005 {
                        continue;
                    }
                    let v = ((pfy - snow_top) / thick).clamp(0.0, 1.0);
                    let slope_light = (-slope_x * 0.16).clamp(-0.09, 0.09);
                    let v_lit = (v - slope_light).clamp(0.0, 1.0);
                    // Cool-silver 4-stop gradient: #FFFFFF -> #F0F4FA -> #D2DAE4 -> #B4BECB (preserves blue_px == 0).
                    let (mut sr, mut sg, mut sb) = if v_lit < 0.28 {
                        let k = v_lit / 0.28;
                        (lerp(255.0, 240.0, k), lerp(255.0, 244.0, k), lerp(255.0, 250.0, k))
                    } else if v_lit < 0.68 {
                        let k = (v_lit - 0.28) / 0.40;
                        (lerp(240.0, 210.0, k), lerp(244.0, 218.0, k), lerp(250.0, 228.0, k))
                    } else {
                        let k = (v_lit - 0.68) / 0.32;
                        (lerp(210.0, 180.0, k), lerp(218.0, 190.0, k), lerp(228.0, 203.0, k))
                    };
                    if v < 0.32 && sparkle > 0.0 {
                        let boost = sparkle * (1.0 - v / 0.32);
                        sr = (sr + 16.0 * boost).min(255.0);
                        sg = (sg + 15.0 * boost).min(255.0);
                        sb = (sb + 13.0 * boost).min(255.0);
                    }
                    let fa = (cov * 0.96).clamp(0.0, 0.98);
                    let sa = (fa * 255.0).round() as u32;
                    if sa > 0 {
                        let (c0, c1, c2) = order_rgb(
                            is_bgra,
                            fast_div255((sr as u32) * sa) as u8,
                            fast_div255((sg as u32) * sa) as u8,
                            fast_div255((sb as u32) * sa) as u8,
                        );
                        blend_premul_pixel(&mut data[off..off + 4], c0 as u32, c1 as u32, c2 as u32, sa);
                    }
                }
            }
        }

        if !is_primary {
            return;
        }

        let r_scale = if compact_pill { 0.82 } else { 1.0 };
        let cap_pad_dip = rad_dip * 0.22;
        let x_cap_l_dip = rect.left + cap_pad_dip;
        let x_cap_r_dip = rect.right - cap_pad_dip;

        for (idx, p) in sim.particles.iter().enumerate() {
            if compact_pill && p.zone != 0 && !idx.is_multiple_of(2) {
                continue;
            }
            let sway = (t_secs * p.sway_freq + p.phase).sin() * p.sway_amp;
            let (cx_px, cy_px, edge_fade) = match p.zone {
                0 => {
                    let xf = p.u.clamp(0.03, 0.97);
                    let x_dip = lerp(x_cap_l_dip, x_cap_r_dip, xf);
                    let y_dip = rect.top + p.y;
                    let fade_in = smoothstep(((p.y + 10.6) / 2.4).clamp(0.0, 1.0));
                    (x_dip * scale, y_dip * scale, fade_in)
                }
                1 => {
                    let ef = smoothstep((p.y / 0.18).min(1.0)) * smoothstep(((1.0 - p.y) / 0.20).min(1.0));
                    (
                        (rect.left - lerp(2.2, 7.6, p.u) + sway) * scale,
                        lerp(rect.top - 4.5, rect.bottom + 4.5, p.y) * scale,
                        ef,
                    )
                }
                _ => {
                    let ef = smoothstep((p.y / 0.18).min(1.0)) * smoothstep(((1.0 - p.y) / 0.20).min(1.0));
                    (
                        (rect.right + lerp(2.2, 7.6, p.u) + sway) * scale,
                        lerp(rect.top - 4.5, rect.bottom + 4.5, p.y) * scale,
                        ef,
                    )
                }
            };
            if edge_fade <= 0.02 {
                continue;
            }

            let r_px = (p.radius_dip * r_scale * scale).max(1.25);
            let rot = t_secs * 0.55 + p.phase;
            let (sin_r, cos_r) = rot.sin_cos();
            let crystal_aa = (0.85 / r_px).max(0.11);
            let peak_a = p.alpha * edge_fade * if compact_pill { 0.90 } else { 1.0 };
            let x0 = (cx_px - r_px - 1.0).floor().clamp(bound_x0 as f32, bound_x1 as f32) as i32;
            let x1 = (cx_px + r_px + 1.0).ceil().clamp(x0 as f32, bound_x1 as f32) as i32;
            let y0 = (cy_px - r_px - 1.0).floor().clamp(bound_y0 as f32, bound_y1 as f32) as i32;
            let y1 = (cy_px + r_px + 1.0).ceil().clamp(y0 as f32, bound_y1 as f32) as i32;

            for py in y0..y1 {
                let pfy = (py as f32) + 0.5;
                let dy = pfy - cy_px;
                let sd_y = (pfy - my).abs() - iy;
                let oy = sd_y.max(0.0);
                let row_off = (py as usize) * stride;
                for px in x0..x1 {
                    let pfx = (px as f32) + 0.5;
                    let dx = pfx - cx_px;
                    let nx = dx / r_px;
                    let ny = dy / r_px;
                    let r2 = nx * nx + ny * ny;
                    if r2 >= 1.15 {
                        continue;
                    }

                    if p.zone != 0 {
                        let sd_x = (pfx - mx).abs() - ix;
                        let ox = sd_x.max(0.0);
                        let sd = if ox <= 0.0 || oy <= 0.0 {
                            sd_x.max(sd_y) - rad
                        } else {
                            (ox * ox + oy * oy).sqrt() - rad
                        };
                        if sd < -1.1 * scale {
                            continue;
                        }
                    }

                    let d_norm = if p.depth == 2 {
                        // Analytical 6-branch dendritic crystal SDF (folded into 0..30 deg sector, 0 trig per pixel)
                        let lx = nx * cos_r - ny * sin_r;
                        let ly = nx * sin_r + ny * cos_r;
                        let (ax, ay) = (lx.abs(), ly.abs());
                        let (u, v) = if ay > ax * 0.57735027 {
                            (ax * 0.5 + ay * 0.8660254, (ax * 0.8660254 - ay * 0.5).abs())
                        } else {
                            (ax, ay)
                        };
                        let w_spine = 0.088 * (1.0 - 0.30 * u);
                        let d_spine = (v - w_spine).max(-u).max(u - 0.95);
                        let b1x = u - 0.56;
                        let b1u = b1x * 0.5 + v * 0.8660254;
                        let b1v = (b1x * 0.8660254 - v * 0.5).abs();
                        let d_b1 = (b1v - 0.062).max(-b1u).max(b1u - 0.30);
                        let d_hex = u - 0.22;
                        let sdf = d_spine.min(d_b1).min(d_hex);
                        (0.88 + sdf / crystal_aa).max(0.0)
                    } else if p.depth == 1 {
                        ((nx.abs() + ny.abs()) * 0.78).max(r2.sqrt() * 0.95)
                    } else {
                        r2.sqrt()
                    };

                    let off = row_off + (px as usize) * 4;
                    if d_norm > 0.92 && d_norm < 1.15 {
                        let ha = (0.14 * (1.0 - (d_norm - 0.92) / 0.23) * edge_fade * 255.0).round() as u32;
                        if ha > 0 {
                            blend_premul_pixel(&mut data[off..off + 4], 16, 18, 22, ha);
                        }
                        continue;
                    }
                    if d_norm >= 1.0 {
                        continue;
                    }

                    let cov = ((1.0 - d_norm) * 2.1).clamp(0.0, 1.0);
                    let nz = (1.0 - (d_norm * d_norm).min(1.0)).sqrt();
                    let ndotl = (nx * -0.55 + ny * -0.75 + nz * 0.72).clamp(0.0, 1.0);
                    let (fr, fg, fb) = if ndotl > 0.68 {
                        let k = (ndotl - 0.68) / 0.32;
                        (lerp(240.0, 255.0, k), lerp(244.0, 255.0, k), lerp(250.0, 255.0, k))
                    } else {
                        let k = ndotl / 0.68;
                        (lerp(180.0, 240.0, k), lerp(190.0, 244.0, k), lerp(203.0, 250.0, k))
                    };
                    let fa = (peak_a * cov).clamp(0.0, 0.95);
                    let sa = (fa * 255.0).round() as u32;
                    if sa == 0 {
                        continue;
                    }
                    let (c0, c1, c2) = order_rgb(
                        is_bgra,
                        fast_div255((fr as u32) * sa) as u8,
                        fast_div255((fg as u32) * sa) as u8,
                        fast_div255((fb as u32) * sa) as u8,
                    );
                    blend_premul_pixel(&mut data[off..off + 4], c0 as u32, c1 as u32, c2 as u32, sa);
                }
            }
        }

        for puff in &sim.puffs {
            if !puff.active {
                continue;
            }
            let life = (puff.age / puff.max_age.max(0.05)).clamp(0.0, 1.0);
            let fade = smoothstep((life / 0.15).min(1.0)) * (1.0 - life * life);
            if fade <= 0.02 {
                continue;
            }
            let cx_px = (rect.center_x() + puff.x_rel) * scale;
            let cy_px = (rect.top + puff.y_rel) * scale;
            let r_px = (puff.radius_dip * (1.0 + 0.35 * life) * scale).max(1.2);
            let x0 = (cx_px - r_px - 1.0).floor().clamp(bound_x0 as f32, bound_x1 as f32) as i32;
            let x1 = (cx_px + r_px + 1.0).ceil().clamp(x0 as f32, bound_x1 as f32) as i32;
            let y0 = (cy_px - r_px - 1.0).floor().clamp(bound_y0 as f32, bound_y1 as f32) as i32;
            let y1 = (cy_px + r_px + 1.0).ceil().clamp(y0 as f32, bound_y1 as f32) as i32;
            for py in y0..y1 {
                let pfy = (py as f32) + 0.5;
                let dy = (pfy - cy_px) / r_px;
                let row_off = (py as usize) * stride;
                for px in x0..x1 {
                    let pfx = (px as f32) + 0.5;
                    let dx = (pfx - cx_px) / r_px;
                    let r2 = dx * dx + dy * dy;
                    if r2 >= 1.0 {
                        continue;
                    }
                    let cov = (1.0 - r2) * (1.0 - r2);
                    let sa = (0.72 * fade * cov * 255.0).round() as u32;
                    if sa == 0 {
                        continue;
                    }
                    let off = row_off + (px as usize) * 4;
                    let (c0, c1, c2) = order_rgb(
                        is_bgra,
                        fast_div255(238 * sa) as u8,
                        fast_div255(244 * sa) as u8,
                        fast_div255(250 * sa) as u8,
                    );
                    blend_premul_pixel(&mut data[off..off + 4], c0 as u32, c1 as u32, c2 as u32, sa);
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
        let clip_mask = self.active_clip_mask(pixmap.width(), pixmap.height());
        let mut paint = Paint { anti_alias: true, ..Paint::default() };
        for prim in prims {
            match prim {
                CachedIconPrim::Path { path, fill_opacity, stroke_opacity, stroke_width, round } => {
                    if let Some(op) = fill_opacity {
                        paint.set_color(sk_rgba(is_bgra, r, g, b, op * alpha));
                        pixmap.fill_path(path, &paint, FillRule::Winding, xf, clip_mask);
                    }
                    if let Some(op) = stroke_opacity {
                        paint.set_color(sk_rgba(is_bgra, r, g, b, op * alpha));
                        let stroke = Stroke {
                            width: (*stroke_width).max(0.6),
                            line_cap: if *round { tiny_skia::LineCap::Round } else { tiny_skia::LineCap::Butt },
                            line_join: if *round { tiny_skia::LineJoin::Round } else { tiny_skia::LineJoin::Miter },
                            ..Stroke::default()
                        };
                        pixmap.stroke_path(path, &paint, &stroke, xf, clip_mask);
                    }
                }
                CachedIconPrim::Rect { path, fill_opacity, stroke_opacity, stroke_width }
                | CachedIconPrim::Circle { path, fill_opacity, stroke_opacity, stroke_width } => {
                    if let Some(op) = fill_opacity {
                        paint.set_color(sk_rgba(is_bgra, r, g, b, op * alpha));
                        pixmap.fill_path(path, &paint, FillRule::Winding, xf, clip_mask);
                    }
                    if let Some(op) = stroke_opacity {
                        paint.set_color(sk_rgba(is_bgra, r, g, b, op * alpha));
                        let stroke = Stroke {
                            width: (*stroke_width).max(0.6),
                            line_cap: tiny_skia::LineCap::Round,
                            line_join: tiny_skia::LineJoin::Round,
                            ..Stroke::default()
                        };
                        pixmap.stroke_path(path, &paint, &stroke, xf, clip_mask);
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
    fn draw_text_with_preset(
        &mut self,
        pm: &mut PixmapMut<'_>,
        preset: FontPreset,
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
        self.draw_text_tracked_with_preset(
            pm,
            preset,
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
        let preset = self.fonts.active_preset();
        self.draw_text_tracked_with_preset(
            pm,
            preset,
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
            tracking_em,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text_tracked_with_preset(
        &mut self,
        pm: &mut PixmapMut<'_>,
        preset: FontPreset,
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
        let Some(rt) = self.fonts.rasterize_tracked_with_preset(
            preset,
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

    #[allow(clippy::too_many_arguments)]
    fn draw_rounded_pixmap(
        pixmap: &mut PixmapMut<'_>,
        scale: f32,
        src: &Pixmap,
        rect: DipRect,
        radius: f32,
        alpha: f32,
        clip_px: [i32; 4],
        clip_mask: Option<&Mask>,
    ) {
        Self::draw_rounded_pixmap_fit(pixmap, scale, src, rect, radius, alpha, clip_px, clip_mask, false);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_rounded_pixmap_fit(
        pixmap: &mut PixmapMut<'_>,
        scale: f32,
        src: &Pixmap,
        rect: DipRect,
        radius: f32,
        alpha: f32,
        clip_px: [i32; 4],
        clip_mask: Option<&Mask>,
        contain: bool,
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
        let uniform = if contain { sx.min(sy) } else { sx.max(sy) };
        let tx = px_rect.left + (px_rect.width() - (src.width() as f32) * uniform) * 0.5;
        let ty = px_rect.top + (px_rect.height() - (src.height() as f32) * uniform) * 0.5;
        let paint_xf = Transform::from_row(uniform, 0.0, 0.0, uniform, tx, ty);
        let paint = Paint {
            shader: tiny_skia::Pattern::new(
                src.as_ref(),
                SpreadMode::Pad,
                tiny_skia::FilterQuality::Bilinear,
                alpha.clamp(0.0, 1.0),
                paint_xf,
            ),
            anti_alias: true,
            ..Paint::default()
        };
        if contain {
            let mut bg = Paint::default();
            bg.set_color(Color::from_rgba8(10, 11, 15, (235.0 * alpha.clamp(0.0, 1.0)) as u8));
            bg.anti_alias = true;
            pixmap.fill_path(&path, &bg, FillRule::Winding, Transform::identity(), clip_mask);
            let draw_w = (src.width() as f32) * uniform;
            let draw_h = (src.height() as f32) * uniform;
            let img_rect = DipRect::from_xywh(
                px_rect.left + (px_rect.width() - draw_w) * 0.5,
                px_rect.top + (px_rect.height() - draw_h) * 0.5,
                draw_w,
                draw_h,
            );
            if let Some(img_path) = rounded_rect_path(
                img_rect,
                (radius * scale * 0.7).min(draw_w * 0.5).min(draw_h * 0.5),
            ) {
                pixmap.fill_path(&img_path, &paint, FillRule::Winding, Transform::identity(), clip_mask);
                return;
            }
        }
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            clip_mask,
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
        let clip_mask = self.active_clip_mask(pixmap.width(), pixmap.height());
        if let Some(bg_circle) = PathBuilder::from_circle(cx, cy, radius) {
            let mut paint = Paint::default();
            paint.set_color(sk_rgba(is_bgra, 255, 255, 255, 0.14 * alpha));
            paint.anti_alias = true;
            let stroke = Stroke { width: stroke_w, ..Stroke::default() };
            pixmap.stroke_path(&bg_circle, &paint, &stroke, Transform::from_scale(scale, scale), clip_mask);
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
            pixmap.stroke_path(&path, &paint, &stroke, Transform::from_scale(scale, scale), clip_mask);
        }
    }

    fn draw_frame(&mut self, pm: &mut PixmapMut<'_>, frame: &RenderFrameData<'_>, clear_bg: bool) {
        self.sync_cover(&frame.media.cover_key, frame.media.cover.as_deref());
        self.sync_shelf_thumbs(frame.active_tab, frame.shelf, frame.shelf_page, frame.shelf_preview_idx);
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
            self.draw_squircle_shell(pm, *rect, frame.layout.radius_dip, snap_active, frame.theme_style);
            if !snap_active {
                self.draw_theme_iridescence(pm, *rect, frame.layout.radius_dip, frame.theme_style, frame.now_ms);
            }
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
                self.sync_clip_mask(pm.width(), pm.height());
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
        if frame.snowfall_enabled && !snap_active {
            if let Some(&main_pill) = frame.layout.rects.first() {
                self.snow_sim.step_from_now_ms(
                    main_pill,
                    frame.layout.radius_dip,
                    frame.hover_target.is_some(),
                    frame.now_ms,
                );
            }
            for (idx, rect) in frame.layout.rects.iter().enumerate() {
                self.draw_winter_snow_3d(pm, *rect, frame.layout.radius_dip, frame.now_ms, idx == 0);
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
            self.draw_squircle_shell(pm, *rect, frame.layout.radius_dip, snap_active, frame.theme_style);
            if !snap_active {
                self.draw_theme_iridescence(pm, *rect, frame.layout.radius_dip, frame.theme_style, frame.now_ms);
            }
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
                self.sync_clip_mask(pm.width(), pm.height());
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
        if frame.snowfall_enabled && !snap_active {
            if let Some(&main_pill) = frame.layout.rects.first() {
                self.snow_sim.step_from_now_ms(
                    main_pill,
                    frame.layout.radius_dip,
                    frame.hover_target.is_some(),
                    frame.now_ms,
                );
            }
            for (idx, rect) in frame.layout.rects.iter().enumerate() {
                self.draw_winter_snow_3d(pm, *rect, frame.layout.radius_dip, frame.now_ms, idx == 0);
            }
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
        let rubik_boost = if frame.clock_font_preset == FontPreset::Rubik { 1.0 } else { 0.0 };
        let font_sz = if !frame.idle_show_clock {
            13.5
        } else if frame.idle_show_seconds {
            15.2 + rubik_boost
        } else {
            17.5 + rubik_boost
        };
        let preset = if frame.idle_show_clock {
            frame.clock_font_preset
        } else {
            frame.font_preset
        };
        self.draw_text_tracked_with_preset(
            pm,
            preset,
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
            let clip_mask = self.active_clip_mask(pm.width(), pm.height());
            Self::draw_rounded_pixmap(pm, self.scale, av_pm, av_r, 18.0, alpha, self.active_clip_px, clip_mask);
        } else {
            self.fill_rr(pm, av_r, 12.0, 232, 234, 238, 0.14 * alpha);
            self.draw_icon_clipped(pm, IconId::Bell, av_r.left + 9.0, av_r.top + 9.0, 18.0, 240, 242, 246, 0.94 * alpha);
        }

        let text_x = av_r.right + 12.0;
        let text_w = (pill.right - 40.0 - text_x).max(60.0);
        let title = if notif.title.is_empty() { tr(frame.language).notif_default_title } else { &notif.title };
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
            let clip_mask = self.active_clip_mask(pm.width(), pm.height());
            Self::draw_rounded_pixmap(pm, self.scale, cov, art_box, 6.0, alpha, self.active_clip_px, clip_mask);
        } else {
            self.draw_sf_icon(pm, IconId::Waveform, pill.left + 12.0, pill.top + 10.0, 16.0, 240, 242, 246, 0.88 * alpha);
        }

        let s = tr(frame.language);
        let right_reserve = if frame.batteries.is_empty() { 40.0 } else { 62.0 };
        let label = if frame.media.title.is_empty() { s.media_playing } else { &frame.media.title };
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
            self.draw_arc_ring(pm, cx, cy, 7.0, 2.1, (pct as f32) / 100.0, 236, 238, 244, alpha);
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
            let s = tr(frame.language);
            let mode_lbl = if frame.focus.mode == TimerMode::Stopwatch {
                s.stopwatch_label
            } else {
                s.focus_label
            };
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
            let msg = format_shelf_compact(frame.language, frame.shelf.len());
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
            self.draw_text_with_preset(
                pm,
                frame.clock_font_preset,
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

        if let Some(track) = volume_track_rect(pill, IslandVisualState::VolumeHud, false, false) {
            self.fill_rr(pm, track, 3.0, 255, 255, 255, 0.16 * alpha);
            if lvl > 0.01 {
                self.fill_rr(pm, DipRect::from_xywh(track.left, track.top, track.width() * lvl, track.height()), 3.0, 232, 234, 238, 0.94 * alpha);
            }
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

    #[allow(clippy::too_many_arguments)]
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
            fill_glass_surface_fast(
                pm,
                self.scale,
                chk,
                6.0,
                [36, 39, 48],
                [24, 26, 33],
                0.92 * alpha,
                0.14 * alpha,
                self.active_clip_px,
                self.is_bgra,
            );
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

    fn draw_expanded_cover_ambient_glow(&self, pm: &mut PixmapMut<'_>, pill: DipRect, alpha: f32) {
        let Some((c1, c2)) = self.cover_palette else {
            return;
        };
        let scale = self.scale;
        let px_pill = DipRect::from_xywh(
            pill.left * scale,
            pill.top * scale,
            pill.width() * scale,
            pill.height() * scale,
        );
        let Some(path) = rounded_rect_path(px_pill, EXPANDED_R_DIP * scale) else {
            return;
        };
        let center = Point::from_xy((pill.left + 138.0) * scale, (pill.top + 170.0) * scale);
        let stops = vec![
            GradientStop::new(0.0, sk_rgba(self.is_bgra, c1[0], c1[1], c1[2], 0.19 * alpha)),
            GradientStop::new(0.56, sk_rgba(self.is_bgra, c2[0], c2[1], c2[2], 0.075 * alpha)),
            GradientStop::new(1.0, sk_rgba(self.is_bgra, c2[0], c2[1], c2[2], 0.0)),
        ];
        if let Some(shader) = RadialGradient::new(
            center,
            0.0,
            center,
            275.0 * scale,
            stops,
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            let paint = Paint {
                shader,
                anti_alias: true,
                ..Paint::default()
            };
            pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    fn render_expanded_contents(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        if frame.active_tab == IslandTab::NowPlaying
            && frame.media_cover_zoom
            && !frame.mixer_open
            && frame.theme_style == ThemeStyle::Obsidian
            && frame.expand_t > 0.90
            && self.cover_pixmap.is_some()
        {
            self.draw_expanded_cover_ambient_glow(pm, pill, alpha);
        }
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
            let tr = DipRect::from_xywh(pill.center_x() - tw * 0.5, pill.bottom - 22.0, tw, 16.0);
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
            let r = DipRect::from_xywh(pill.left + 28.0 + (i as f32) * 36.0, pill.top + 11.0, 32.0, 28.0);
            let active = *tab == frame.active_tab;
            let hovered = frame.hover_target == Some(HitTarget::Tab(*tab));
            if active || hovered {
                let (top_rgb, bot_rgb, fa, ga) = if active {
                    ([46, 49, 58], [30, 32, 40], 0.92, 0.24)
                } else {
                    ([32, 34, 42], [22, 23, 30], 0.78, 0.14)
                };
                fill_glass_surface_fast(
                    pm,
                    self.scale,
                    r,
                    10.0,
                    top_rgb,
                    bot_rgb,
                    fa * alpha,
                    ga * alpha,
                    self.active_clip_px,
                    self.is_bgra,
                );
            }
            self.draw_icon_clipped(
                pm,
                *icon,
                r.left + 7.0,
                r.top + 5.0,
                18.0,
                244,
                246,
                250,
                (if active { 0.98 } else { 0.66 }) * alpha,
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
                pill.top + 26.0,
                1.4,
                230,
                233,
                240,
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
            let r = DipRect::from_xywh(pill.left + 348.0 + (i as f32) * 36.0, pill.top + 11.0, 32.0, 28.0);
            let hovered = frame.hover_target == Some(*tgt);
            if *active {
                self.draw_surface_card(pm, r, 10.0, hovered, true, false, alpha);
            } else if hovered {
                self.draw_surface_card(pm, r, 10.0, true, false, false, alpha);
            }
            let (ir, ig, ib, ia) = if *active {
                (16, 17, 21, 0.96)
            } else {
                (236, 238, 242, 0.80)
            };
            self.draw_icon_clipped(pm, *icon, r.left + 7.25, r.top + 5.25, 17.5, ir, ig, ib, ia * alpha);
        }

        self.fill_rr(
            pm,
            DipRect::from_xywh(pill.left + 20.0, pill.top + 44.0, pill.width() - 40.0, 0.75),
            0.0,
            255,
            255,
            255,
            0.08 * alpha,
        );
    }

    fn render_expanded_home(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);

        // Top-Left Hero Optical Clock with balanced horizontal padding & clean weight
        let rubik_boost = if frame.clock_font_preset == FontPreset::Rubik { 1.5 } else { 0.0 };
        let (hh_mm_x, hh_mm_w, clock_sz) = if frame.idle_show_seconds {
            (x0 + 18.0, 112.0, 37.0 + rubik_boost)
        } else {
            (x0 + 18.0, 140.0, 42.0 + rubik_boost)
        };
        self.draw_text_tracked_with_preset(
            pm,
            frame.clock_font_preset,
            frame.clock_hh_mm,
            DipRect::from_xywh(hh_mm_x, y0 + 52.0, hh_mm_w, 56.0),
            pill,
            clock_sz,
            FontRole::SemiBold,
            AlignX::Leading,
            true,
            246,
            248,
            252,
            0.98 * alpha,
            -0.025,
        );
        if frame.idle_show_seconds {
            self.draw_text_with_preset(
                pm,
                frame.clock_font_preset,
                &format!(":{}", frame.clock_ss),
                DipRect::from_xywh(x0 + 132.0, y0 + 60.0, 30.0, 20.0),
                pill,
                13.0,
                FontRole::Medium,
                AlignX::Leading,
                true,
                172,
                178,
                188,
                0.88 * alpha,
            );
        }

        let today_ymd = (
            frame.calendar.today_year,
            frame.calendar.today_month,
            frame.calendar.today_day,
        );
        let sel_ymd = frame.selected_date.unwrap_or(today_ymd);
        let viewing_today = sel_ymd == today_ymd;

        // Top-Center Date Header Pill + Interactive 7-Day Week Strip
        let cal_btn = DipRect::from_xywh(x0 + 162.0, y0 + 50.0, 176.0, 22.0);
        let cal_hov = frame.hover_target == Some(HitTarget::HomeCalendarToggle);
        self.draw_surface_card(pm, cal_btn, 8.0, cal_hov || frame.home_calendar_open, false, false, alpha);
        self.draw_icon_clipped(
            pm,
            if viewing_today { IconId::Calendar } else { IconId::CalendarPlus },
            cal_btn.left + 6.0,
            cal_btn.center_y() - 5.5,
            11.5,
            234,
            236,
            242,
            0.92 * alpha,
        );
        let s = tr(frame.language);
        let cal_title = if viewing_today {
            frame.calendar.header_label.clone()
        } else {
            format!(
                "{} · {}",
                s.home_selected_prefix,
                short_date_label_lang(sel_ymd.0, sel_ymd.1, sel_ymd.2, frame.language)
            )
        };
        self.draw_text(
            pm,
            &cal_title,
            DipRect::from_xywh(cal_btn.left + 21.0, cal_btn.top, cal_btn.width() - 25.0, cal_btn.height()),
            pill,
            11.0,
            FontRole::SemiBold,
            AlignX::Leading,
            true,
            240,
            242,
            246,
            0.96 * alpha,
        );

        let col_w = 24.0;
        let col_gap = 1.3;
        for (i, wd) in frame.calendar.week_strip.iter().enumerate() {
            let cell = DipRect::from_xywh(x0 + 162.0 + (i as f32) * (col_w + col_gap), y0 + 75.0, col_w, 38.0);
            let is_sel = (wd.year, wd.month, wd.day) == sel_ymd;
            let hov = frame.hover_target == Some(HitTarget::SelectWeekDay(i as u8));
            if is_sel {
                self.draw_surface_card(pm, cell, 8.5, hov, true, false, alpha);
            } else if wd.is_today || hov {
                let (top_rgb, bot_rgb, fa, ga) = if wd.is_today {
                    ([48, 52, 64], [30, 33, 41], 0.90, 0.24)
                } else {
                    ([32, 35, 44], [21, 23, 29], 0.85, 0.14)
                };
                fill_glass_surface_fast(
                    pm,
                    self.scale,
                    cell,
                    8.5,
                    top_rgb,
                    bot_rgb,
                    fa * alpha,
                    ga * alpha,
                    self.active_clip_px,
                    self.is_bgra,
                );
            } else {
                self.fill_rr(pm, cell, 8.5, 19, 21, 27, 0.64 * alpha);
            }
            let (dow_r, dow_g, dow_b, day_r, day_g, day_b) = if is_sel {
                (36, 40, 48, 16, 17, 21)
            } else {
                (152, 158, 170, 228, 232, 238)
            };
            self.draw_text(
                pm,
                wd.short_label,
                DipRect::from_xywh(cell.left, cell.top + 3.0, cell.width(), 13.0),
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
                DipRect::from_xywh(cell.left, cell.top + 16.0, cell.width(), 17.0),
                pill,
                11.4,
                if is_sel || wd.is_today { FontRole::Bold } else { FontRole::Medium },
                AlignX::Center,
                true,
                day_r,
                day_g,
                day_b,
                alpha,
            );
            if has_pending_for_ymd(frame.notes, frame.calendar, wd.year, wd.month, wd.day) {
                let (dr, dg, db) = if is_sel { (24, 26, 32) } else { (236, 240, 248) };
                self.fill_circle(pm, cell.center_x(), cell.bottom - 3.0, 1.35, dr, dg, db, 0.86 * alpha);
            }
        }

        // Top-Right Compact Media / Status Card (186 x 63)
        let chip = DipRect::from_xywh(x0 + 346.0, y0 + 50.0, 186.0, 63.0);
        let chip_hov = frame.hover_target == Some(HitTarget::Tab(IslandTab::NowPlaying));
        self.draw_surface_card(pm, chip, 14.0, chip_hov, false, true, alpha);
        if !frame.media.title.is_empty() || frame.media.is_playing {
            let art_r = DipRect::from_xywh(chip.left + 9.0, chip.top + 10.0, 44.0, 44.0);
            if let Some((_, ref cov)) = self.cover_pixmap {
                let clip_mask = self.active_clip_mask(pm.width(), pm.height());
                Self::draw_rounded_pixmap(pm, self.scale, cov, art_r, 9.0, alpha, self.active_clip_px, clip_mask);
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
                if frame.media.is_playing { s.media_playing } else { s.media_paused }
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
            self.draw_arc_ring(pm, cx, cy, 13.0, 2.5, (pct as f32) / 100.0, 236, 238, 244, alpha);
            self.draw_icon_clipped(pm, bat.kind.icon(), cx - 7.0, cy - 7.0, 14.0, 236, 238, 244, 0.94 * alpha);
            self.draw_text(pm, &bat.name, DipRect::from_xywh(chip.left + 48.0, chip.top + 12.0, 132.0, 18.0), pill, 11.8, FontRole::SemiBold, AlignX::Leading, true, 242, 244, 248, 0.94 * alpha);
            self.draw_text(pm, &format!("{}% · {} {}%", bat.percent, s.home_vol_prefix, frame.audio.volume_pct), DipRect::from_xywh(chip.left + 48.0, chip.top + 32.0, 132.0, 16.0), pill, 10.5, FontRole::Regular, AlignX::Leading, true, 164, 170, 181, 0.90 * alpha);
        } else {
            self.draw_icon_clipped(pm, IconId::Waveform, chip.left + 14.0, chip.center_y() - 9.0, 18.0, 224, 228, 235, 0.80 * alpha);
            self.draw_text(pm, s.home_audio_ready, DipRect::from_xywh(chip.left + 40.0, chip.top + 12.0, 138.0, 18.0), pill, 12.0, FontRole::SemiBold, AlignX::Leading, true, 242, 244, 248, 0.94 * alpha);
            self.draw_text(pm, &format!("{} {}% · {}", s.home_vol_prefix, frame.audio.volume_pct, frame.monitor_label), DipRect::from_xywh(chip.left + 40.0, chip.top + 32.0, 138.0, 16.0), pill, 10.5, FontRole::Regular, AlignX::Leading, true, 164, 170, 181, 0.90 * alpha);
        }

        // Subtle horizontal divider above lower workspace
        self.fill_rr(
            pm,
            DipRect::from_xywh(x0 + 20.0, y0 + 120.0, 512.0, 0.75),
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

        let visible_notes = filter_notes_for_date(frame.notes, frame.calendar, frame.selected_date);

        // Bottom-Left: Date-Filtered Inline To-Do & Reminders Checklist
        let done_cnt = visible_notes.iter().filter(|n| n.done).count();
        let task_hdr = if viewing_today {
            format!("{}  {}/{}", s.home_tasks_title, done_cnt, visible_notes.len())
        } else {
            format!(
                "{}  {}/{}",
                short_date_label_lang(sel_ymd.0, sel_ymd.1, sel_ymd.2, frame.language),
                done_cnt,
                visible_notes.len()
            )
        };
        self.draw_text(
            pm,
            &task_hdr,
            DipRect::from_xywh(x0 + 18.0, y0 + 126.0, 160.0, 22.0),
            pill,
            11.8,
            FontRole::SemiBold,
            AlignX::Leading,
            true,
            234,
            236,
            242,
            0.95 * alpha,
        );
        if !viewing_today {
            let today_pill = DipRect::from_xywh(x0 + 174.0, y0 + 126.0, 64.0, 22.0);
            let thov = frame.hover_target == Some(HitTarget::SelectToday);
            self.draw_surface_card(pm, today_pill, 7.0, thov, false, false, alpha);
            self.draw_text(
                pm,
                s.cal_today,
                today_pill,
                pill,
                10.2,
                FontRole::SemiBold,
                AlignX::Center,
                true,
                232,
                236,
                244,
                0.94 * alpha,
            );
        }
        let add_r = DipRect::from_xywh(x0 + 244.0, y0 + 126.0, 22.0, 22.0);
        let add_hov = frame.hover_target == Some(HitTarget::NoteAddSubmit);
        self.draw_surface_card(pm, add_r, 7.0, add_hov, frame.note_input_focused, false, alpha);
        let (pr, pg, pb) = if frame.note_input_focused { (16, 17, 21) } else { (236, 238, 242) };
        self.draw_icon_clipped(pm, IconId::Plus, add_r.left + 4.5, add_r.top + 4.5, 13.0, pr, pg, pb, 0.95 * alpha);

        let max_rows = if frame.note_input_focused {
            let inp = DipRect::from_xywh(x0 + 18.0, y0 + 152.0, 248.0, 32.0);
            self.fill_rr(pm, inp, 10.0, 12, 13, 17, 0.92 * alpha);
            self.stroke_rr_rect(pm, inp, 10.0, 1.1, 232, 234, 238, 0.48 * alpha);
            let cursor = if (frame.now_ms / 500).is_multiple_of(2) { "|" } else { "" };
            let disp = if frame.note_draft.is_empty() {
                if viewing_today {
                    format!("{cursor}{}", s.home_input_today_placeholder)
                } else {
                    format!(
                        "{cursor}{} {}...",
                        s.home_input_date_prefix,
                        short_date_label_lang(sel_ymd.0, sel_ymd.1, sel_ymd.2, frame.language)
                    )
                }
            } else {
                format!("{}{cursor}", frame.note_draft)
            };
            self.draw_text(
                pm,
                &disp,
                DipRect::from_xywh(inp.left + 10.0, inp.top, inp.width() - 18.0, inp.height()),
                pill,
                11.4,
                FontRole::Regular,
                AlignX::Leading,
                true,
                238,
                240,
                245,
                if frame.note_draft.is_empty() { 0.65 * alpha } else { 0.96 * alpha },
            );
            3
        } else if visible_notes.is_empty() {
            let empty_r = DipRect::from_xywh(x0 + 18.0, y0 + 152.0, 248.0, 36.0);
            let emp_hov = frame.hover_target == Some(HitTarget::NoteInputFocus);
            self.draw_surface_card(pm, empty_r, 10.0, emp_hov, false, true, alpha);
            let prompt = if viewing_today {
                s.home_empty_today
            } else {
                s.home_empty_date
            };
            self.draw_text(
                pm,
                prompt,
                DipRect::from_xywh(empty_r.left + 12.0, empty_r.top, empty_r.width() - 24.0, empty_r.height()),
                pill,
                11.4,
                FontRole::Regular,
                AlignX::Leading,
                true,
                172,
                178,
                190,
                0.90 * alpha,
            );
            0
        } else {
            4
        };

        let list_y = if frame.note_input_focused { y0 + 190.0 } else { y0 + 152.0 };
        for (i, item) in visible_notes.iter().take(max_rows).enumerate() {
            let ry = list_y + (i as f32) * 39.0;
            let row_r = DipRect::from_xywh(x0 + 18.0, ry, 220.0, 35.0);
            let del_r = DipRect::from_xywh(x0 + 242.0, ry, 24.0, 35.0);
            let hov_t = frame.hover_target == Some(HitTarget::NoteToggle(i));
            let hov_d = frame.hover_target == Some(HitTarget::NoteDelete(i));
            self.draw_task_row(pm, pill, row_r, Some(del_r), item, hov_t, hov_d, alpha);
        }

        // Bottom-Right: Refined 2x4 Obsidian Glass Keycaps Grid
        self.draw_text(
            pm,
            s.home_quick_launch,
            DipRect::from_xywh(x0 + 280.0, y0 + 126.0, 254.0, 22.0),
            pill,
            12.0,
            FontRole::SemiBold,
            AlignX::Center,
            true,
            190,
            196,
            208,
            0.94 * alpha,
        );
        for (i, app) in frame.quick_apps.iter().take(8).enumerate() {
            let col = (i % 2) as f32;
            let row = (i / 2) as f32;
            let card = DipRect::from_xywh(x0 + 280.0 + col * 130.0, y0 + 152.0 + row * 39.0, 124.0, 35.0);
            let hovered = frame.hover_target == Some(HitTarget::QuickApp(i));
            self.draw_surface_card(pm, card, 11.0, hovered, false, false, alpha);
            let badge_r = DipRect::from_xywh(card.left + 6.0, card.center_y() - 12.0, 24.0, 24.0);
            fill_glass_surface_fast(
                pm,
                self.scale,
                badge_r,
                7.5,
                if hovered { [60, 64, 76] } else { [40, 43, 52] },
                if hovered { [42, 45, 54] } else { [28, 30, 37] },
                0.85 * alpha,
                if hovered { 0.22 * alpha } else { 0.10 * alpha },
                self.active_clip_px,
                self.is_bgra,
            );
            let vid = quick_app_icon_id(&app.id);
            let (ir, ig, ib, ia) = if hovered {
                (255, 255, 255, 0.99)
            } else {
                (234, 238, 246, 0.92)
            };
            self.draw_icon_clipped(pm, vid, badge_r.left + 5.0, badge_r.top + 5.0, 14.0, ir, ig, ib, ia * alpha);
            self.draw_text(
                pm,
                &app.label,
                DipRect::from_xywh(card.left + 35.0, card.top, card.width() - 41.0, card.height()),
                pill,
                11.4,
                FontRole::Medium,
                AlignX::Leading,
                true,
                242,
                244,
                248,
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
        let today_ymd = (
            frame.calendar.today_year,
            frame.calendar.today_month,
            frame.calendar.today_day,
        );
        let sel_ymd = frame.selected_date.unwrap_or(today_ymd);
        let viewing_today = sel_ymd == today_ymd;
        let visible_notes = filter_notes_for_date(frame.notes, frame.calendar, frame.selected_date);

        self.draw_text(
            pm,
            &frame.calendar.month_year_label,
            DipRect::from_xywh(x0 + 18.0, y0 + 125.0, 200.0, 22.0),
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

        let s = tr(frame.language);
        let navs = [
            (DipRect::from_xywh(x0 + 224.0, y0 + 125.0, 24.0, 22.0), HitTarget::HomeMonthNav(-1), Some(IconId::ChevronLeft), ""),
            (DipRect::from_xywh(x0 + 252.0, y0 + 125.0, 56.0, 22.0), HitTarget::HomeMonthNav(0), None, s.cal_today),
            (DipRect::from_xywh(x0 + 312.0, y0 + 125.0, 24.0, 22.0), HitTarget::HomeMonthNav(1), Some(IconId::ChevronRight), ""),
        ];
        for (btn, tgt, ic, lbl) in navs {
            let hov = frame.hover_target == Some(tgt);
            self.draw_surface_card(pm, btn, 7.0, hov, false, false, alpha);
            if let Some(id) = ic {
                self.draw_icon_clipped(pm, id, btn.center_x() - 6.0, btn.center_y() - 6.0, 12.0, 232, 234, 238, 0.94 * alpha);
            } else {
                self.draw_text(pm, lbl, btn, pill, 10.2, FontRole::SemiBold, AlignX::Center, true, 232, 234, 238, 0.94 * alpha);
            }
        }

        let col_w = 45.0;
        for (c, dow) in crate::services::calendar::short_dow_lang(frame.language).iter().enumerate() {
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
            let is_sel = (cell.year, cell.month, cell.day) == sel_ymd;
            let hov = frame.hover_target == Some(HitTarget::SelectCalCell(idx as u8));
            if is_sel {
                self.draw_surface_card(pm, cr, 7.0, hov, true, false, alpha);
                self.draw_text(pm, day_label(cell.day), cr, pill, 10.8, FontRole::Bold, AlignX::Center, true, 16, 17, 21, alpha);
            } else {
                if cell.is_today {
                    fill_glass_surface_fast(
                        pm,
                        self.scale,
                        cr,
                        7.0,
                        [48, 52, 64],
                        [32, 35, 44],
                        0.88 * alpha,
                        0.22 * alpha,
                        self.active_clip_px,
                        self.is_bgra,
                    );
                } else if hov {
                    self.fill_rr(pm, cr, 7.0, 255, 255, 255, 0.12 * alpha);
                }
                if cell.in_month {
                    self.draw_text(pm, day_label(cell.day), cr, pill, 10.8, if cell.is_today { FontRole::Bold } else { FontRole::Medium }, AlignX::Center, true, 234, 236, 242, 0.94 * alpha);
                } else {
                    self.draw_text(pm, day_label(cell.day), cr, pill, 10.5, FontRole::Regular, AlignX::Center, true, 150, 156, 166, 0.90 * alpha);
                }
            }
            if has_pending_for_ymd(frame.notes, frame.calendar, cell.year, cell.month, cell.day) {
                let (dr, dg, db) = if is_sel { (24, 26, 32) } else { (236, 240, 248) };
                self.fill_circle(pm, cr.right - 6.0, cr.center_y(), 1.4, dr, dg, db, 0.88 * alpha);
            }
        }

        // Right column in calendar view: Selected Date Agenda + Inline Reminder Add + Back to Apps
        self.fill_rr(pm, DipRect::from_xywh(x0 + 339.0, y0 + 124.0, 0.75, 182.0), 0.0, 255, 255, 255, 0.08 * alpha);
        let cal_task_title = if viewing_today {
            s.cal_todays_tasks.to_string()
        } else {
            short_date_label_lang(sel_ymd.0, sel_ymd.1, sel_ymd.2, frame.language)
        };
        self.draw_text(
            pm,
            &cal_task_title,
            DipRect::from_xywh(x0 + 346.0, y0 + 124.0, 158.0, 22.0),
            pill,
            11.8,
            FontRole::SemiBold,
            AlignX::Leading,
            true,
            234,
            236,
            242,
            0.95 * alpha,
        );
        let cal_add_r = DipRect::from_xywh(x0 + 510.0, y0 + 124.0, 24.0, 22.0);
        let cal_add_hov = frame.hover_target == Some(HitTarget::NoteAddSubmit);
        self.draw_surface_card(pm, cal_add_r, 7.0, cal_add_hov, frame.note_input_focused, false, alpha);
        let (cpr, cpg, cpb) = if frame.note_input_focused { (16, 17, 21) } else { (236, 238, 242) };
        self.draw_icon_clipped(pm, IconId::Plus, cal_add_r.left + 5.5, cal_add_r.top + 4.5, 13.0, cpr, cpg, cpb, 0.96 * alpha);

        let cal_max_rows = if frame.note_input_focused {
            let inp = DipRect::from_xywh(x0 + 346.0, y0 + 150.0, 188.0, 30.0);
            self.fill_rr(pm, inp, 9.0, 12, 13, 17, 0.92 * alpha);
            self.stroke_rr_rect(pm, inp, 9.0, 1.0, 232, 234, 238, 0.45 * alpha);
            let cursor = if (frame.now_ms / 500).is_multiple_of(2) { "|" } else { "" };
            let disp = if frame.note_draft.is_empty() {
                format!("{cursor}{}", s.cal_add_reminder_placeholder)
            } else {
                format!("{}{cursor}", frame.note_draft)
            };
            self.draw_text(
                pm,
                &disp,
                DipRect::from_xywh(inp.left + 8.0, inp.top, inp.width() - 16.0, inp.height()),
                pill,
                11.0,
                FontRole::Regular,
                AlignX::Leading,
                true,
                238,
                240,
                245,
                if frame.note_draft.is_empty() { 0.65 * alpha } else { 0.96 * alpha },
            );
            2
        } else if visible_notes.is_empty() {
            let empty_r = DipRect::from_xywh(x0 + 346.0, y0 + 152.0, 188.0, 36.0);
            let ehov = frame.hover_target == Some(HitTarget::NoteInputFocus);
            self.draw_surface_card(pm, empty_r, 9.0, ehov, false, true, alpha);
            self.draw_text(
                pm,
                s.cal_add_reminder,
                empty_r,
                pill,
                11.0,
                FontRole::Regular,
                AlignX::Center,
                true,
                168,
                174,
                186,
                0.88 * alpha,
            );
            0
        } else {
            3
        };
        let cal_list_y = if frame.note_input_focused { y0 + 186.0 } else { y0 + 152.0 };
        for (i, item) in visible_notes.iter().take(cal_max_rows).enumerate() {
            let ry = cal_list_y + (i as f32) * 40.0;
            let rr = DipRect::from_xywh(x0 + 346.0, ry, 160.0, 34.0);
            let dr = DipRect::from_xywh(x0 + 510.0, ry, 24.0, 34.0);
            let hov_t = frame.hover_target == Some(HitTarget::NoteToggle(i));
            let hov_d = frame.hover_target == Some(HitTarget::NoteDelete(i));
            self.draw_task_row(pm, pill, rr, Some(dr), item, hov_t, hov_d, alpha);
        }
        let back_r = DipRect::from_xywh(x0 + 346.0, y0 + 278.0, 188.0, 28.0);
        let back_hov = frame.hover_target == Some(HitTarget::HomeCalendarToggle);
        self.draw_surface_card(pm, back_r, 9.0, back_hov, true, false, alpha);
        self.draw_text(pm, s.home_back_to_apps, back_r, pill, 11.2, FontRole::SemiBold, AlignX::Center, true, 16, 17, 21, 0.96 * alpha);
    }

    fn render_expanded_media(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        if !frame.mixer_open && frame.media_cover_zoom {
            self.render_expanded_media_cover_zoom(pm, pill, frame, alpha);
            return;
        }
        let (x0, y0) = (pill.left, pill.top);
        let art_rect = DipRect::from_xywh(x0 + 22.0, y0 + 48.0, 76.0, 76.0);
        let art_hov = frame.hover_target == Some(HitTarget::ToggleCoverArtView);
        self.fill_rr(pm, art_rect, 16.0, 255, 255, 255, 0.09 * alpha);
        if let Some((_, ref cov)) = self.cover_pixmap {
            let clip_mask = self.active_clip_mask(pm.width(), pm.height());
            Self::draw_rounded_pixmap(pm, self.scale, cov, art_rect, 16.0, alpha, self.active_clip_px, clip_mask);
        } else {
            self.draw_icon_clipped(pm, IconId::Waveform, art_rect.left + 22.0, art_rect.top + 22.0, 32.0, 240, 242, 246, 0.74 * alpha);
        }
        if art_hov {
            self.fill_rr(pm, art_rect, 16.0, 12, 13, 18, 0.34 * alpha);
            let badge = DipRect::from_xywh(art_rect.right - 24.0, art_rect.bottom - 24.0, 20.0, 20.0);
            self.fill_rr(pm, badge, 7.0, 240, 242, 246, 0.90 * alpha);
            self.draw_icon_clipped(pm, IconId::ChevronRight, badge.left + 4.0, badge.top + 4.0, 12.0, 16, 17, 21, 0.96 * alpha);
        }

        let s = tr(frame.language);
        let title = if frame.media.title.is_empty() { s.media_nothing_playing } else { &frame.media.title };
        let artist = if frame.media.artist.is_empty() { s.media_source_hint } else { &frame.media.artist };
        self.draw_text(pm, title, DipRect::from_xywh(x0 + 112.0, y0 + 54.0, 334.0, 26.0), pill, 18.0, FontRole::SemiBold, AlignX::Leading, true, 248, 250, 254, 0.98 * alpha);
        self.draw_text(pm, artist, DipRect::from_xywh(x0 + 112.0, y0 + 84.0, 334.0, 20.0), pill, 13.5, FontRole::Medium, AlignX::Leading, true, 190, 196, 208, 0.94 * alpha);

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
        let dis_r = DipRect::from_xywh(x0 + 502.0, y0 + 56.0, 28.0, 28.0);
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
        let seek_hov = frame.hover_target == Some(HitTarget::SeekBar);
        let seek_h = if seek_hov { 8.0 } else { 6.0 };
        let seek_y = y0 + 136.0 - (seek_h - 6.0) * 0.5;
        self.fill_rr(pm, DipRect::from_xywh(x0 + SEEK_X_DIP, seek_y, SEEK_W_DIP, seek_h), seek_h * 0.5, 255, 255, 255, if seek_hov { 0.22 } else { 0.16 } * alpha);
        if frac > 0.0 {
            let (fr, fg, fb) = if frame.media.is_live { (229, 72, 77) } else { (240, 242, 246) };
            self.fill_rr(pm, DipRect::from_xywh(x0 + SEEK_X_DIP, seek_y, (SEEK_W_DIP * frac).max(seek_h), seek_h), seek_h * 0.5, fr, fg, fb, 0.96 * alpha);
        }
        if !frame.media.is_live && frame.media.duration_secs > 0 {
            let kx = x0 + SEEK_X_DIP + SEEK_W_DIP * frac;
            let kr = if seek_hov { 6.4 } else { 3.8 };
            self.fill_circle(pm, kx, seek_y + seek_h * 0.5, kr, 248, 250, 254, (if seek_hov { 0.98 } else { 0.86 }) * alpha);
        }
        self.draw_text(pm, &format_duration(pos_secs), DipRect::from_xywh(x0 + SEEK_X_DIP, y0 + 148.0, 80.0, 16.0), pill, 11.0, FontRole::Medium, AlignX::Leading, true, 174, 180, 190, 0.92 * alpha);
        let right_lbl = if frame.media.is_live { s.media_live.to_string() } else {
            let rem = frame.media.duration_secs.saturating_sub(pos_secs);
            format!("-{}", format_duration(rem))
        };
        let (rr, rg, rb, ra) = if frame.media.is_live { (229, 72, 77, 0.96) } else { (174, 180, 190, 0.92) };
        self.draw_text(pm, &right_lbl, DipRect::from_xywh(x0 + SEEK_X_DIP + SEEK_W_DIP - 80.0, y0 + 148.0, 80.0, 16.0), pill, 11.0, FontRole::SemiBold, AlignX::Trailing, true, rr, rg, rb, ra * alpha);

        if frame.mixer_open {
            self.draw_text(pm, s.media_app_mixer, DipRect::from_xywh(x0 + 22.0, y0 + 163.0, 160.0, 22.0), pill, 12.5, FontRole::SemiBold, AlignX::Leading, true, 242, 244, 248, 0.92 * alpha);
            let back_r = DipRect::from_xywh(x0 + 456.0, y0 + 162.0, 74.0, 24.0);
            self.draw_surface_card(pm, back_r, 11.0, frame.hover_target == Some(HitTarget::ToggleMixer), false, false, alpha);
            self.draw_text(pm, s.media_controls, back_r, pill, 11.0, FontRole::Medium, AlignX::Center, true, 236, 238, 242, 0.94 * alpha);

            if frame.app_sessions.is_empty() {
                self.draw_text(pm, s.media_no_streams, DipRect::from_xywh(x0 + 22.0, y0 + 226.0, 508.0, 24.0), pill, 12.0, FontRole::Regular, AlignX::Center, true, 164, 170, 181, 0.85 * alpha);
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

        // Balanced Two-Row Control Deck (Row A: Devices, Mixer, Transport; Row B: Full-Width Master Volume Bar)
        let dock_tray = DipRect::from_xywh(x0 + 16.0, y0 + 172.0, 520.0, 130.0);
        fill_glass_surface_fast(
            pm,
            self.scale,
            dock_tray,
            24.0,
            [14, 15, 20],
            [9, 10, 14],
            0.62 * alpha,
            0.07 * alpha,
            self.active_clip_px,
            self.is_bgra,
        );

        let dev_pill = DipRect::from_xywh(x0 + 24.0, y0 + 184.0, 136.0, 52.0);
        self.draw_surface_card(pm, dev_pill, 18.0, frame.hover_target == Some(HitTarget::Tab(IslandTab::Devices)), false, false, alpha);
        if let Some(bat) = frame.batteries.first() {
            let pct = bat.percent;
            self.draw_arc_ring(pm, dev_pill.left + 24.0, dev_pill.center_y(), 12.0, 2.5, (pct as f32) / 100.0, 236, 238, 244, alpha);
            self.draw_icon_clipped(pm, bat.kind.icon(), dev_pill.left + 17.5, dev_pill.center_y() - 6.5, 13.0, 240, 242, 248, 0.95 * alpha);
            self.draw_text(pm, &format!("{}%", pct), DipRect::from_xywh(dev_pill.left + 44.0, dev_pill.top, 64.0, 52.0), pill, 13.5, FontRole::SemiBold, AlignX::Leading, true, 242, 244, 248, 0.96 * alpha);
        } else {
            self.draw_icon_clipped(pm, IconId::Headphones, dev_pill.left + 16.0, dev_pill.center_y() - 10.0, 20.0, 236, 238, 244, 0.92 * alpha);
            self.draw_text(pm, s.media_audio, DipRect::from_xywh(dev_pill.left + 44.0, dev_pill.top, 64.0, 52.0), pill, 13.0, FontRole::SemiBold, AlignX::Leading, true, 238, 240, 246, 0.94 * alpha);
        }
        self.draw_icon_clipped(pm, IconId::ChevronRight, dev_pill.right - 22.0, dev_pill.center_y() - 5.5, 11.0, 210, 215, 226, 0.56 * alpha);

        let mix_r = DipRect::from_xywh(x0 + 168.0, y0 + 184.0, 56.0, 52.0);
        self.draw_surface_card(pm, mix_r, 18.0, frame.hover_target == Some(HitTarget::ToggleMixer), false, false, alpha);
        self.draw_icon_clipped(pm, IconId::Sliders, mix_r.center_x() - 11.0, mix_r.center_y() - 11.0, 22.0, 238, 240, 246, 0.94 * alpha);

        let transport_dock = DipRect::from_xywh(x0 + 232.0, y0 + 180.0, 296.0, 60.0);
        self.draw_surface_card(pm, transport_dock, 22.0, false, false, false, alpha);

        let prev_r = DipRect::from_xywh(x0 + 236.0, y0 + 184.0, 76.0, 52.0);
        if frame.hover_target == Some(HitTarget::PrevTrack) {
            self.draw_surface_card(pm, prev_r, 18.0, true, false, false, alpha);
        }
        self.draw_icon_clipped(pm, IconId::Prev, prev_r.center_x() - 12.0, prev_r.center_y() - 12.0, 24.0, 244, 246, 250, 0.96 * alpha);

        let play_r = DipRect::from_xywh(x0 + 322.0, y0 + 184.0, 116.0, 52.0);
        let play_hov = frame.hover_target == Some(HitTarget::PlayPause);
        self.draw_surface_card(pm, play_r, 18.0, play_hov, true, false, alpha);
        self.draw_icon_clipped(pm, if frame.media.is_playing { IconId::Pause } else { IconId::Play }, play_r.center_x() - 12.5, play_r.center_y() - 12.5, 25.0, 16, 17, 21, 0.98 * alpha);

        let next_r = DipRect::from_xywh(x0 + 448.0, y0 + 184.0, 76.0, 52.0);
        if frame.hover_target == Some(HitTarget::NextTrack) {
            self.draw_surface_card(pm, next_r, 18.0, true, false, false, alpha);
        }
        self.draw_icon_clipped(pm, IconId::Next, next_r.center_x() - 12.0, next_r.center_y() - 12.0, 24.0, 244, 246, 250, 0.96 * alpha);

        let vol_bar_card = DipRect::from_xywh(x0 + 24.0, y0 + 248.0, 504.0, 46.0);
        let vol_hov = matches!(frame.hover_target, Some(HitTarget::VolumeMute | HitTarget::VolumeBar));
        self.draw_surface_card(pm, vol_bar_card, 18.0, vol_hov, false, false, alpha);
        let mute_r = DipRect::from_xywh(x0 + 28.0, y0 + 251.0, 44.0, 40.0);
        if frame.hover_target == Some(HitTarget::VolumeMute) {
            self.fill_rr(pm, mute_r, 12.0, 255, 255, 255, 0.12 * alpha);
        }
        let muted = frame.audio.muted || frame.audio.volume_pct == 0;
        self.draw_reactive_speaker(pm, mute_r.center_x() - 10.0, mute_r.center_y() - 10.0, 20.0, muted, frame.vol_waves, alpha);

        let vf = if frame.audio.muted { 0.0 } else { frame.vol_level_t.clamp(0.0, 1.0) };
        if let Some(track_hit) = volume_track_rect(pill, IslandVisualState::Expanded, false, false) {
            let track_vis = DipRect::from_xywh(track_hit.left, track_hit.center_y() - 4.0, track_hit.width(), 8.0);
            self.fill_rr(pm, track_vis, 4.0, 255, 255, 255, 0.18 * alpha);
            if vf > 0.0 {
                self.fill_rr(
                    pm,
                    DipRect::from_xywh(track_vis.left, track_vis.top, (track_vis.width() * vf).max(8.0), track_vis.height()),
                    4.0,
                    236,
                    238,
                    244,
                    0.96 * alpha,
                );
            }
            let knob_r = lerp(4.4, 6.4, frame.vol_expand_t.clamp(0.0, 1.0));
            self.fill_circle(pm, track_vis.left + track_vis.width() * vf, track_vis.center_y(), knob_r, 248, 250, 254, 0.98 * alpha);
        }

        let pct_lbl = if muted { s.media_mute.to_string() } else { format!("{}%", frame.audio.volume_pct) };
        self.draw_text(
            pm,
            &pct_lbl,
            DipRect::from_xywh(x0 + 472.0, y0 + 251.0, 52.0, 40.0),
            pill,
            13.5,
            FontRole::SemiBold,
            AlignX::Trailing,
            true,
            236,
            238,
            244,
            0.94 * alpha,
        );
    }

    fn render_expanded_media_cover_zoom(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        let s = tr(frame.language);

        let art_rect = DipRect::from_xywh(x0 + 22.0, y0 + 54.0, 232.0, 232.0);
        self.draw_surface_card(pm, art_rect, 20.0, false, false, true, alpha);
        if let Some((_, ref cov)) = self.cover_pixmap {
            let clip_mask = self.active_clip_mask(pm.width(), pm.height());
            Self::draw_rounded_pixmap(pm, self.scale, cov, art_rect, 20.0, alpha, self.active_clip_px, clip_mask);
        } else {
            self.draw_icon_clipped(pm, IconId::Waveform, art_rect.center_x() - 28.0, art_rect.center_y() - 28.0, 56.0, 232, 234, 242, 0.72 * alpha);
        }
        // Top-right "< Back" / "< Назад" pill is the sole visible back button; cover stays a clean click-to-exit surface.

        let eq_r = DipRect::from_xywh(x0 + 272.0, y0 + 54.0, 42.0, 28.0);
        self.draw_surface_card(pm, eq_r, 10.0, frame.hover_target == Some(HitTarget::ToggleEqColor), false, false, alpha);
        self.draw_waveform_bars(
            pm,
            x0 + 280.0,
            y0 + 68.0,
            6,
            2.6,
            4.5,
            18.0,
            &frame.eq_bands,
            frame.media.is_playing,
            frame.eq_color_mode,
            frame.now_ms,
            alpha,
        );

        let back_r = DipRect::from_xywh(x0 + 448.0, y0 + 54.0, 82.0, 28.0);
        self.draw_surface_card(pm, back_r, 10.0, frame.hover_target == Some(HitTarget::ToggleCoverArtView), false, false, alpha);
        self.draw_icon_clipped(pm, IconId::ChevronLeft, back_r.left + 8.0, back_r.center_y() - 6.0, 12.0, 232, 234, 242, 0.92 * alpha);
        self.draw_text(
            pm,
            s.media_cover_back,
            DipRect::from_xywh(back_r.left + 20.0, back_r.top, back_r.width() - 26.0, back_r.height()),
            pill,
            11.2,
            FontRole::SemiBold,
            AlignX::Center,
            true,
            240,
            242,
            247,
            0.96 * alpha,
        );

        let title = if frame.media.title.is_empty() { s.media_nothing_playing } else { &frame.media.title };
        let artist = if frame.media.artist.is_empty() { s.media_source_hint } else { &frame.media.artist };
        self.draw_text(pm, title, DipRect::from_xywh(x0 + 272.0, y0 + 94.0, 258.0, 30.0), pill, 19.0, FontRole::SemiBold, AlignX::Leading, true, 248, 250, 254, 0.98 * alpha);
        self.draw_text(pm, artist, DipRect::from_xywh(x0 + 272.0, y0 + 128.0, 258.0, 22.0), pill, 13.0, FontRole::Medium, AlignX::Leading, true, 190, 196, 208, 0.94 * alpha);

        let pos_secs = frame.media.effective_position_secs(frame.now_ms);
        let frac = if frame.media.is_live {
            1.0
        } else if frame.media.duration_secs > 0 {
            (pos_secs as f32 / frame.media.duration_secs as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let seek_hov = frame.hover_target == Some(HitTarget::SeekBar);
        let seek_h = if seek_hov { 8.0 } else { 6.0 };
        let seek_y = y0 + 174.0 - (seek_h - 6.0) * 0.5;
        let seek_rect = DipRect::from_xywh(x0 + COVER_SEEK_X_DIP, seek_y, COVER_SEEK_W_DIP, seek_h);
        self.fill_rr(pm, seek_rect, seek_h * 0.5, 255, 255, 255, if seek_hov { 0.22 } else { 0.16 } * alpha);
        if frac > 0.0 {
            let (fr, fg, fb) = if frame.media.is_live { (229, 72, 77) } else { (240, 242, 246) };
            self.fill_rr(pm, DipRect::from_xywh(seek_rect.left, seek_rect.top, (seek_rect.width() * frac).max(seek_h), seek_h), seek_h * 0.5, fr, fg, fb, 0.96 * alpha);
        }
        if !frame.media.is_live && frame.media.duration_secs > 0 {
            self.fill_circle(pm, seek_rect.left + seek_rect.width() * frac, seek_rect.center_y(), if seek_hov { 6.2 } else { 3.8 }, 248, 250, 254, 0.96 * alpha);
        }
        self.draw_text(pm, &format_duration(pos_secs), DipRect::from_xywh(x0 + COVER_SEEK_X_DIP, y0 + 188.0, 74.0, 16.0), pill, 11.0, FontRole::Medium, AlignX::Leading, true, 174, 180, 190, 0.92 * alpha);
        let right_lbl = if frame.media.is_live { s.media_live.to_string() } else { format!("-{}", format_duration(frame.media.duration_secs.saturating_sub(pos_secs))) };
        let (rl_r, rl_g, rl_b) = if frame.media.is_live { (229, 72, 77) } else { (174, 180, 190) };
        self.draw_text(pm, &right_lbl, DipRect::from_xywh(x0 + COVER_SEEK_X_DIP + COVER_SEEK_W_DIP - 74.0, y0 + 188.0, 74.0, 16.0), pill, 11.0, FontRole::SemiBold, AlignX::Trailing, true, rl_r, rl_g, rl_b, 0.92 * alpha);

        let t_dock = DipRect::from_xywh(x0 + 272.0, y0 + 210.0, 258.0, 52.0);
        self.draw_surface_card(pm, t_dock, 18.0, false, false, false, alpha);
        let prev_r = DipRect::from_xywh(x0 + 276.0, y0 + 214.0, 68.0, 44.0);
        if frame.hover_target == Some(HitTarget::PrevTrack) {
            self.draw_surface_card(pm, prev_r, 14.0, true, false, false, alpha);
        }
        self.draw_icon_clipped(pm, IconId::Prev, prev_r.center_x() - 11.0, prev_r.center_y() - 11.0, 22.0, 244, 246, 250, 0.96 * alpha);

        let play_r = DipRect::from_xywh(x0 + 350.0, y0 + 214.0, 102.0, 44.0);
        self.draw_surface_card(pm, play_r, 14.0, frame.hover_target == Some(HitTarget::PlayPause), true, false, alpha);
        self.draw_icon_clipped(pm, if frame.media.is_playing { IconId::Pause } else { IconId::Play }, play_r.center_x() - 11.5, play_r.center_y() - 11.5, 23.0, 16, 17, 21, 0.98 * alpha);

        let next_r = DipRect::from_xywh(x0 + 458.0, y0 + 214.0, 68.0, 44.0);
        if frame.hover_target == Some(HitTarget::NextTrack) {
            self.draw_surface_card(pm, next_r, 14.0, true, false, false, alpha);
        }
        self.draw_icon_clipped(pm, IconId::Next, next_r.center_x() - 11.0, next_r.center_y() - 11.0, 22.0, 244, 246, 250, 0.96 * alpha);

        let vol_strip = DipRect::from_xywh(x0 + 272.0, y0 + 268.0, 258.0, 32.0);
        self.draw_surface_card(pm, vol_strip, 14.0, matches!(frame.hover_target, Some(HitTarget::VolumeMute | HitTarget::VolumeBar)), false, false, alpha);
        let mute_r = DipRect::from_xywh(x0 + 276.0, y0 + 271.0, 36.0, 26.0);
        if frame.hover_target == Some(HitTarget::VolumeMute) {
            self.fill_rr(pm, mute_r, 10.0, 255, 255, 255, 0.12 * alpha);
        }
        let muted = frame.audio.muted || frame.audio.volume_pct == 0;
        self.draw_reactive_speaker(pm, mute_r.center_x() - 8.5, mute_r.center_y() - 8.5, 17.0, muted, frame.vol_waves, alpha);

        let vf = if frame.audio.muted { 0.0 } else { frame.vol_level_t.clamp(0.0, 1.0) };
        if let Some(track_hit) = volume_track_rect(pill, IslandVisualState::Expanded, false, true) {
            let tv = DipRect::from_xywh(track_hit.left, track_hit.center_y() - 3.0, track_hit.width(), 6.0);
            self.fill_rr(pm, tv, 3.0, 255, 255, 255, 0.18 * alpha);
            if vf > 0.0 {
                self.fill_rr(pm, DipRect::from_xywh(tv.left, tv.top, (tv.width() * vf).max(6.0), tv.height()), 3.0, 236, 238, 244, 0.96 * alpha);
            }
            let knob_r = 4.4 + 2.0 * frame.vol_expand_t.clamp(0.0, 1.0);
            self.fill_circle(pm, tv.left + tv.width() * vf, tv.center_y(), knob_r, 248, 250, 254, 0.96 * alpha);
        }
        let pct_lbl = if muted { s.media_mute.to_string() } else { format!("{}%", frame.audio.volume_pct) };
        self.draw_text(pm, &pct_lbl, DipRect::from_xywh(x0 + 486.0, y0 + 271.0, 40.0, 26.0), pill, 11.2, FontRole::SemiBold, AlignX::Trailing, true, 232, 236, 244, 0.92 * alpha);
    }

    fn render_expanded_devices(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        let s = tr(frame.language);
        self.draw_text(pm, s.devices_title, DipRect::from_xywh(x0 + 18.0, y0 + 52.0, 260.0, 26.0), pill, 14.0, FontRole::SemiBold, AlignX::Leading, true, 244, 246, 250, 0.94 * alpha);
        let ref_r = DipRect::from_xywh(x0 + 456.0, y0 + 52.0, 78.0, 26.0);
        self.draw_surface_card(pm, ref_r, 11.0, frame.hover_target == Some(HitTarget::RefreshDevices), false, false, alpha);
        self.draw_text(pm, s.devices_refresh, ref_r, pill, 11.5, FontRole::Medium, AlignX::Center, true, 236, 238, 242, 0.95 * alpha);

        if frame.batteries.is_empty() {
            let stage = DipRect::from_xywh(x0 + 18.0, y0 + 90.0, 516.0, 214.0);
            self.draw_surface_card(pm, stage, 22.0, false, false, true, alpha);
            let pod_cx = pill.center_x();
            let pod_cy = y0 + 162.0;
            self.fill_circle(pm, pod_cx, pod_cy, 46.0, 255, 255, 255, 0.045 * alpha);
            self.fill_circle(pm, pod_cx, pod_cy, 33.0, 255, 255, 255, 0.075 * alpha);
            self.draw_icon_clipped(pm, IconId::AirPods, pod_cx - 29.0, pod_cy - 29.0, 58.0, 244, 246, 250, 0.95 * alpha);
            self.draw_text(pm, s.devices_ready_title, DipRect::from_xywh(x0 + 34.0, y0 + 210.0, 484.0, 24.0), pill, 14.0, FontRole::SemiBold, AlignX::Center, true, 244, 246, 250, 0.96 * alpha);
            self.draw_text(pm, s.devices_ready_sub, DipRect::from_xywh(x0 + 34.0, y0 + 234.0, 484.0, 20.0), pill, 11.5, FontRole::Regular, AlignX::Center, true, 176, 182, 194, 0.92 * alpha);
            let badge = DipRect::from_xywh(pill.center_x() - 122.0, y0 + 264.0, 244.0, 24.0);
            self.draw_surface_card(pm, badge, 12.0, false, false, false, alpha);
            self.draw_text(pm, s.devices_badge, badge, pill, 10.6, FontRole::Medium, AlignX::Center, true, 204, 210, 220, 0.92 * alpha);
            return;
        }

        for (i, dev) in frame.batteries.iter().take(4).enumerate() {
            let card = DipRect::from_xywh(x0 + 18.0 + (i as f32) * 131.0, y0 + 92.0, 123.0, 206.0);
            self.draw_surface_card(pm, card, 18.0, false, false, false, alpha);
            let cx = card.center_x();
            let cy = card.top + 64.0;
            self.fill_circle(pm, cx, cy, 31.0, 255, 255, 255, 0.04 * alpha);
            self.draw_arc_ring(pm, cx, cy, 28.0, 4.4, (dev.percent as f32) / 100.0, 236, 238, 244, alpha);
            self.draw_icon_clipped(pm, dev.kind.icon(), cx - 12.0, cy - 12.0, 24.0, 240, 242, 246, 0.95 * alpha);
            self.draw_text(pm, &format!("{}%", dev.percent), DipRect::from_xywh(card.left + 6.0, card.top + 116.0, card.width() - 12.0, 28.0), pill, 18.0, FontRole::SemiBold, AlignX::Center, true, 244, 246, 250, 0.96 * alpha);
            self.draw_text(pm, &dev.name, DipRect::from_xywh(card.left + 8.0, card.top + 150.0, card.width() - 16.0, 20.0), pill, 11.5, FontRole::Regular, AlignX::Center, true, 172, 178, 190, 0.92 * alpha);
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
        let mut tick_paint = Paint { anti_alias: true, ..Paint::default() };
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

        self.draw_text_with_preset(pm, frame.clock_font_preset, &frame.focus.formatted_remaining(), DipRect::from_xywh(cx - 56.0, cy - 24.0, 112.0, 38.0), pill, 30.0, FontRole::SemiBold, AlignX::Center, true, 244, 246, 250, 0.98 * alpha);
        let s = tr(frame.language);
        let sub = match frame.focus.phase {
            FocusPhase::Idle if frame.focus.mode == TimerMode::Stopwatch => s.stopwatch_label,
            FocusPhase::Idle => s.timer_ready,
            FocusPhase::Running => s.timer_running,
            FocusPhase::Paused => s.timer_paused,
            FocusPhase::Completed => s.timer_complete,
        };
        let badge_r = DipRect::from_xywh(cx - 49.0, cy + 16.0, 98.0, 20.0);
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
        self.draw_text(pm, s.timer_tab_timer, DipRect::from_xywh(mode_r.left + 3.0, mode_r.top + 3.0, half_w, 28.0), pill, 11.8, FontRole::SemiBold, AlignX::Center, true, if frame.focus.mode == TimerMode::Countdown { 18 } else { 220 }, if frame.focus.mode == TimerMode::Countdown { 19 } else { 224 }, if frame.focus.mode == TimerMode::Countdown { 23 } else { 232 }, alpha);
        self.draw_text(pm, s.timer_tab_stopwatch, DipRect::from_xywh(mode_r.left + 146.0, mode_r.top + 3.0, half_w, 28.0), pill, 11.8, FontRole::SemiBold, AlignX::Center, true, if frame.focus.mode == TimerMode::Stopwatch { 18 } else { 220 }, if frame.focus.mode == TimerMode::Stopwatch { 19 } else { 224 }, if frame.focus.mode == TimerMode::Stopwatch { 23 } else { 232 }, alpha);

        for (i, &mins) in [5u32, 15, 25, 45].iter().enumerate() {
            let chip = DipRect::from_xywh(x0 + 244.0 + (i as f32) * 74.0, y0 + 102.0, 68.0, 34.0);
            let act = frame.focus.mode == TimerMode::Countdown && frame.focus.duration_secs == mins * 60;
            let hov = frame.hover_target == Some(HitTarget::TimerPreset(mins));
            self.draw_surface_card(pm, chip, 11.0, hov, act, false, alpha);
            let (tr, tg, tb) = if act { (18, 19, 23) } else { (236, 238, 242) };
            self.draw_text(pm, &format!("{mins}{}", s.timer_min_suffix), chip, pill, 12.2, FontRole::SemiBold, AlignX::Center, true, tr, tg, tb, 0.96 * alpha);
        }
        for (x_off, delta) in [(244.0, -1i32), (393.0, 1i32)] {
            let adj = DipRect::from_xywh(x0 + x_off, y0 + 148.0, 141.0, 34.0);
            let hov = frame.hover_target == Some(HitTarget::TimerAdjust(delta));
            self.draw_surface_card(pm, adj, 11.0, hov, false, false, alpha);
            let lbl = if delta < 0 {
                format!("-1{}", s.timer_min_suffix)
            } else {
                format!("+1{}", s.timer_min_suffix)
            };
            self.draw_text(pm, &lbl, adj, pill, 12.2, FontRole::Medium, AlignX::Center, true, 232, 234, 238, 0.92 * alpha);
        }

        let btn_t = DipRect::from_xywh(x0 + 244.0, y0 + 200.0, 184.0, 46.0);
        self.draw_surface_card(pm, btn_t, 16.0, frame.hover_target == Some(HitTarget::TimerToggle), true, false, alpha);
        let t_lbl = match frame.focus.phase {
            FocusPhase::Running => s.timer_pause,
            FocusPhase::Paused => s.timer_resume,
            _ => s.timer_start,
        };
        self.draw_text(pm, t_lbl, btn_t, pill, 14.0, FontRole::SemiBold, AlignX::Center, true, 18, 19, 23, 0.96 * alpha);

        let btn_r = DipRect::from_xywh(x0 + 436.0, y0 + 200.0, 98.0, 46.0);
        self.draw_surface_card(pm, btn_r, 16.0, frame.hover_target == Some(HitTarget::TimerReset), false, false, alpha);
        self.draw_text(pm, s.timer_reset, btn_r, pill, 12.8, FontRole::Medium, AlignX::Center, true, 236, 238, 242, 0.94 * alpha);
    }

    fn render_expanded_shelf(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        let s = tr(frame.language);

        if let Some(prev_idx) = frame.shelf_preview_idx
            && let Some(item) = frame.shelf.get(prev_idx)
        {
            let age = frame.now_unix_secs.saturating_sub(item.modified_unix_secs);
            let title_lbl = if item.is_screenshot {
                if item.time_label.is_empty() {
                    format_relative_age(frame.language, age)
                } else {
                    format!("{} · {}", item.time_label, format_relative_age(frame.language, age))
                }
            } else {
                item.display_name.clone()
            };
            self.draw_text(
                pm,
                &title_lbl,
                DipRect::from_xywh(x0 + 18.0, y0 + 50.0, 320.0, 26.0),
                pill,
                13.5,
                FontRole::SemiBold,
                AlignX::Leading,
                true,
                244,
                246,
                250,
                0.95 * alpha,
            );
            self.draw_text(
                pm,
                &item.size_label,
                DipRect::from_xywh(x0 + 350.0, y0 + 50.0, 184.0, 26.0),
                pill,
                11.5,
                FontRole::Regular,
                AlignX::Trailing,
                true,
                172,
                178,
                190,
                0.90 * alpha,
            );

            let stage = DipRect::from_xywh(x0 + 18.0, y0 + 82.0, 516.0, 186.0);
            self.draw_surface_card(pm, stage, 16.0, false, false, true, alpha);
            let key = shelf_thumb_key(&item.path, item.modified_unix_secs);
            if let Some(tex) = self.shelf_thumbs.get(&key) {
                let clip_mask = self.active_clip_mask(pm.width(), pm.height());
                Self::draw_rounded_pixmap_fit(
                    pm,
                    self.scale,
                    tex,
                    DipRect::from_xywh(stage.left + 4.0, stage.top + 4.0, stage.width() - 8.0, stage.height() - 8.0),
                    12.0,
                    alpha,
                    self.active_clip_px,
                    clip_mask,
                    true,
                );
            } else {
                self.draw_icon_clipped(
                    pm,
                    IconId::Shelf,
                    stage.center_x() - 18.0,
                    stage.center_y() - 18.0,
                    36.0,
                    220,
                    224,
                    234,
                    0.80 * alpha,
                );
            }

            let meta_lbl = if item.is_screenshot {
                if item.time_label.is_empty() {
                    item.size_label.clone()
                } else {
                    format!("{} · {}", item.time_label, item.size_label)
                }
            } else if item.modified_unix_secs == 0 || item.time_label.is_empty() {
                item.size_label.clone()
            } else {
                format!(
                    "{} · {} · {}",
                    item.time_label,
                    format_relative_age(frame.language, age),
                    item.size_label
                )
            };
            self.draw_text(
                pm,
                &meta_lbl,
                DipRect::from_xywh(x0 + 18.0, y0 + 274.0, 270.0, 30.0),
                pill,
                11.2,
                FontRole::Regular,
                AlignX::Leading,
                true,
                174,
                180,
                192,
                0.92 * alpha,
            );

            let copy_r = DipRect::from_xywh(x0 + 280.0, y0 + 274.0, 96.0, 30.0);
            self.draw_surface_card(pm, copy_r, 11.0, frame.hover_target == Some(HitTarget::ShelfPreviewCopy(prev_idx)), true, false, alpha);
            self.draw_text(pm, s.shelf_copy_img, copy_r, pill, 11.2, FontRole::SemiBold, AlignX::Center, true, 16, 17, 21, 0.96 * alpha);

            let open_r = DipRect::from_xywh(x0 + 382.0, y0 + 274.0, 74.0, 30.0);
            self.draw_surface_card(pm, open_r, 11.0, frame.hover_target == Some(HitTarget::ShelfPreviewExternal(prev_idx)), false, false, alpha);
            self.draw_text(pm, s.shelf_open_ext, open_r, pill, 11.2, FontRole::Medium, AlignX::Center, true, 236, 238, 244, 0.94 * alpha);

            let back_r = DipRect::from_xywh(x0 + 462.0, y0 + 274.0, 72.0, 30.0);
            self.draw_surface_card(pm, back_r, 11.0, frame.hover_target == Some(HitTarget::ShelfPreviewClose), false, false, alpha);
            self.draw_text(pm, s.shelf_back, back_r, pill, 11.2, FontRole::Medium, AlignX::Center, true, 236, 238, 244, 0.94 * alpha);
            return;
        }

        self.draw_text(
            pm,
            &format!("{} ({})", s.shelf_title, frame.shelf.len()),
            DipRect::from_xywh(x0 + 18.0, y0 + 50.0, 240.0, 26.0),
            pill,
            14.0,
            FontRole::SemiBold,
            AlignX::Leading,
            true,
            244,
            246,
            250,
            0.94 * alpha,
        );

        let total_pages = frame.shelf.len().max(1).div_ceil(4);
        let page = frame.shelf_page.min(total_pages.saturating_sub(1));
        if frame.shelf.len() > 4 {
            let prev_r = DipRect::from_xywh(x0 + 344.0, y0 + 50.0, 26.0, 26.0);
            self.draw_surface_card(pm, prev_r, 9.0, frame.hover_target == Some(HitTarget::ShelfPage(-1)), false, false, alpha);
            self.draw_icon_clipped(pm, IconId::ChevronLeft, prev_r.center_x() - 6.0, prev_r.center_y() - 6.0, 12.0, 236, 238, 244, 0.92 * alpha);

            self.draw_text(
                pm,
                &format!("{}/{}", page + 1, total_pages),
                DipRect::from_xywh(x0 + 372.0, y0 + 50.0, 34.0, 26.0),
                pill,
                10.8,
                FontRole::Medium,
                AlignX::Center,
                true,
                192,
                198,
                210,
                0.92 * alpha,
            );

            let next_r = DipRect::from_xywh(x0 + 408.0, y0 + 50.0, 26.0, 26.0);
            self.draw_surface_card(pm, next_r, 9.0, frame.hover_target == Some(HitTarget::ShelfPage(1)), false, false, alpha);
            self.draw_icon_clipped(pm, IconId::ChevronRight, next_r.center_x() - 6.0, next_r.center_y() - 6.0, 12.0, 236, 238, 244, 0.92 * alpha);
        }

        if !frame.shelf.is_empty() {
            let clr = DipRect::from_xywh(x0 + 456.0, y0 + 50.0, 78.0, 26.0);
            let hov = frame.hover_target == Some(HitTarget::ShelfClear);
            self.fill_rr(pm, clr, 11.0, 229, 72, 77, if hov { 0.24 * alpha } else { 0.14 * alpha });
            self.draw_text(pm, s.shelf_clear, clr, pill, 11.5, FontRole::Medium, AlignX::Center, true, 244, 180, 182, 0.96 * alpha);
        }
        if frame.shelf.is_empty() {
            let zone = DipRect::from_xywh(x0 + 18.0, y0 + 88.0, 516.0, 212.0);
            self.draw_surface_card(pm, zone, 20.0, frame.shelf_drag_over, false, !frame.shelf_drag_over, alpha);
            self.draw_icon_clipped(pm, IconId::Shelf, pill.center_x() - 18.0, y0 + 148.0, 36.0, 232, 234, 238, 0.78 * alpha);
            self.draw_text(
                pm,
                if frame.shelf_drag_over { s.shelf_drop_release } else { s.shelf_drop_hint },
                DipRect::from_xywh(x0 + 28.0, y0 + 196.0, 496.0, 24.0),
                pill,
                12.5,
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

        let start = page * 4;
        let end = frame.shelf.len().min(start + 4);
        for (slot, real_idx) in (start..end).enumerate() {
            let item = &frame.shelf[real_idx];
            let col = (slot % 2) as f32;
            let row = (slot / 2) as f32;
            let cx = x0 + 18.0 + col * 262.0;
            let cy = y0 + 84.0 + row * 116.0;
            let card = DipRect::from_xywh(cx, cy, 254.0, 108.0);
            let card_hov = frame.hover_target == Some(HitTarget::ShelfOpen(real_idx));
            self.draw_surface_card(pm, card, 14.0, card_hov, false, false, alpha);

            let prev_box = DipRect::from_xywh(cx + 5.0, cy + 5.0, 244.0, 71.0);
            let key = shelf_thumb_key(&item.path, item.modified_unix_secs);
            if item.is_image {
                if let Some(tex) = self.shelf_thumbs.get(&key) {
                    let clip_mask = self.active_clip_mask(pm.width(), pm.height());
                    Self::draw_rounded_pixmap_fit(
                        pm,
                        self.scale,
                        tex,
                        prev_box,
                        10.0,
                        alpha,
                        self.active_clip_px,
                        clip_mask,
                        false,
                    );
                } else {
                    self.draw_surface_card(pm, prev_box, 10.0, false, false, true, alpha);
                    self.draw_icon_clipped(
                        pm,
                        IconId::Screenshot,
                        prev_box.center_x() - 12.0,
                        prev_box.center_y() - 12.0,
                        24.0,
                        196,
                        202,
                        214,
                        0.78 * alpha,
                    );
                }
            } else {
                self.draw_surface_card(pm, prev_box, 10.0, false, false, true, alpha);
                self.draw_icon_clipped(
                    pm,
                    if item.is_dir { IconId::Shelf } else { IconId::Notes },
                    prev_box.center_x() - 14.0,
                    prev_box.center_y() - 14.0,
                    28.0,
                    220,
                    224,
                    234,
                    0.85 * alpha,
                );
            }

            let age = frame.now_unix_secs.saturating_sub(item.modified_unix_secs);
            let age_str = format_relative_age(frame.language, age);
            let size_txt = if item.is_dir { s.shelf_folder } else { &item.size_label };
            let (primary_lbl, sub_lbl) = if item.is_screenshot {
                let left = if item.time_label.is_empty() {
                    age_str
                } else {
                    format!("{} · {}", item.time_label, age_str)
                };
                (left, size_txt.to_string())
            } else {
                let right = if item.time_label.is_empty() {
                    size_txt.to_string()
                } else {
                    format!("{} · {}", item.time_label, size_txt)
                };
                (item.display_name.clone(), right)
            };

            self.draw_text(
                pm,
                &primary_lbl,
                DipRect::from_xywh(cx + 10.0, cy + 79.0, 130.0, 24.0),
                pill,
                10.8,
                FontRole::Medium,
                AlignX::Leading,
                true,
                242,
                244,
                248,
                0.95 * alpha,
            );
            self.draw_text(
                pm,
                &sub_lbl,
                DipRect::from_xywh(cx + 142.0, cy + 79.0, 80.0, 24.0),
                pill,
                9.8,
                FontRole::Regular,
                AlignX::Trailing,
                true,
                172,
                178,
                190,
                0.90 * alpha,
            );

            let rem_r = DipRect::from_xywh(cx + 226.0, cy + 80.0, 24.0, 24.0);
            if frame.hover_target == Some(HitTarget::ShelfRemove(real_idx)) {
                self.fill_rr(pm, rem_r, 8.0, 229, 72, 77, 0.24 * alpha);
            }
            self.draw_icon_clipped(
                pm,
                IconId::Close,
                rem_r.center_x() - 6.0,
                rem_r.center_y() - 6.0,
                12.0,
                220,
                224,
                232,
                0.82 * alpha,
            );
        }
    }

    fn render_expanded_notes(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        let s = tr(frame.language);
        let inp = DipRect::from_xywh(x0 + 18.0, y0 + 54.0, 228.0, 34.0);
        if frame.note_input_focused {
            self.fill_rr(pm, inp, 11.0, 16, 17, 20, 0.92 * alpha);
            self.stroke_rr_rect(pm, inp, 11.0, 1.1, 232, 234, 238, 0.45 * alpha);
        } else {
            self.draw_surface_card(pm, inp, 11.0, frame.hover_target == Some(HitTarget::NoteInputFocus), false, true, alpha);
        }
        let cursor = if frame.note_input_focused && (frame.now_ms / 500).is_multiple_of(2) { "|" } else { "" };
        let draft_disp = if frame.note_draft.is_empty() && frame.note_input_focused {
            format!("{}{}", cursor, s.notes_type_enter)
        } else {
            format!("{}{}", frame.note_draft, cursor)
        };
        let disp_txt = if frame.note_draft.is_empty() && !frame.note_input_focused {
            s.notes_placeholder
        } else {
            &draft_disp
        };
        let txt_alpha = if frame.note_draft.is_empty() && !frame.note_input_focused { 0.62 } else { 0.96 };
        self.draw_text(pm, disp_txt, DipRect::from_xywh(inp.left + 10.0, inp.top, inp.width() - 18.0, inp.height()), pill, 11.5, FontRole::Regular, AlignX::Leading, true, 238, 240, 245, txt_alpha * alpha);

        let add_btn = DipRect::from_xywh(x0 + 252.0, y0 + 54.0, 34.0, 34.0);
        self.draw_surface_card(pm, add_btn, 11.0, frame.hover_target == Some(HitTarget::NoteAddSubmit), true, false, alpha);
        self.draw_icon_clipped(pm, IconId::Plus, add_btn.left + 9.0, add_btn.top + 9.0, 16.0, 18, 19, 23, 0.96 * alpha);

        if frame.notes.is_empty() {
            self.draw_text(pm, s.notes_empty, DipRect::from_xywh(x0 + 18.0, y0 + 168.0, 268.0, 24.0), pill, 11.5, FontRole::Regular, AlignX::Center, true, 164, 170, 181, 0.85 * alpha);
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
        self.draw_text(pm, s.clip_title, DipRect::from_xywh(x0 + 300.0, y0 + 54.0, 152.0, 26.0), pill, 13.0, FontRole::SemiBold, AlignX::Leading, true, 242, 244, 248, 0.92 * alpha);
        if !frame.clips.is_empty() {
            let c_clr = DipRect::from_xywh(x0 + 458.0, y0 + 54.0, 76.0, 26.0);
            if frame.hover_target == Some(HitTarget::ClipClear) {
                self.fill_rr(pm, c_clr, 9.0, 229, 72, 77, 0.22 * alpha);
            } else {
                self.draw_surface_card(pm, c_clr, 9.0, false, false, false, alpha);
            }
            self.draw_text(pm, s.clip_clear, c_clr, pill, 11.0, FontRole::Medium, AlignX::Center, true, 236, 238, 242, 0.92 * alpha);
        }

        if frame.clips.is_empty() {
            self.draw_text(pm, s.clip_empty, DipRect::from_xywh(x0 + 300.0, y0 + 168.0, 234.0, 24.0), pill, 11.5, FontRole::Regular, AlignX::Center, true, 164, 170, 181, 0.85 * alpha);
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

    #[allow(clippy::too_many_arguments)]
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
        self.draw_surface_card(pm, card, 10.0, hovered, false, false, alpha);
        self.draw_text(
            pm,
            label,
            DipRect::from_xywh(card.left + 10.0, card.top, (card.width() - 46.0).max(60.0), card.height()),
            pill,
            11.0,
            FontRole::Medium,
            AlignX::Leading,
            true,
            240,
            242,
            247,
            0.94 * alpha,
        );
        let sw_track = DipRect::from_xywh(card.right - 36.0, card.center_y() - 7.5, 28.0, 15.0);
        if on {
            self.fill_rr(pm, sw_track, 7.5, 236, 238, 244, 0.96 * alpha);
        } else {
            self.fill_rr(pm, sw_track, 7.5, 42, 45, 53, 0.92 * alpha);
        }
        let thumb_cx = if on { sw_track.right - 7.5 } else { sw_track.left + 7.5 };
        let (tr, tg, tb) = if on { (19, 20, 24) } else { (172, 178, 190) };
        self.fill_circle(pm, thumb_cx, sw_track.center_y(), 5.3, tr, tg, tb, 0.98 * alpha);
    }

    fn render_expanded_settings(&mut self, pm: &mut PixmapMut<'_>, pill: DipRect, frame: &RenderFrameData<'_>, alpha: f32) {
        let (x0, y0) = (pill.left, pill.top);
        let s = tr(frame.language);

        // Row 1: Dock position buttons + Center Reset + Display Monitor + EN/RU Language Switcher
        let docks = [
            (0u8, s.dock_top, matches!(frame.dock_position, DockPosition::TopCenter)),
            (1u8, s.dock_left, matches!(frame.dock_position, DockPosition::Left)),
            (2u8, s.dock_right, matches!(frame.dock_position, DockPosition::Right)),
            (3u8, s.dock_bottom, matches!(frame.dock_position, DockPosition::Bottom)),
        ];
        for (i, lbl, active) in docks {
            let btn = DipRect::from_xywh(x0 + 18.0 + (i as f32) * 51.0, y0 + 48.0, 48.0, 24.0);
            let hov = frame.hover_target == Some(HitTarget::SetDock(i));
            self.draw_surface_card(pm, btn, 8.5, hov, active, false, alpha);
            let (tr, tg, tb) = if active { (16, 17, 21) } else { (236, 238, 242) };
            self.draw_text(pm, lbl, btn, pill, 10.0, FontRole::SemiBold, AlignX::Center, true, tr, tg, tb, 0.96 * alpha);
        }
        let rst = DipRect::from_xywh(x0 + 224.0, y0 + 48.0, 58.0, 24.0);
        self.draw_surface_card(pm, rst, 8.5, frame.hover_target == Some(HitTarget::ResetPosition), false, false, alpha);
        self.draw_text(pm, s.settings_reset_pos, rst, pill, 10.0, FontRole::SemiBold, AlignX::Center, true, 236, 238, 242, 0.95 * alpha);

        let mon_card = DipRect::from_xywh(x0 + 287.0, y0 + 48.0, 166.0, 24.0);
        self.draw_surface_card(pm, mon_card, 8.5, frame.hover_target == Some(HitTarget::CycleMonitor), false, false, alpha);
        self.draw_text(pm, &format!("{} {}", s.settings_monitor_prefix, frame.monitor_label), DipRect::from_xywh(mon_card.left + 9.0, mon_card.top, 130.0, 24.0), pill, 10.2, FontRole::Medium, AlignX::Leading, true, 240, 242, 247, 0.94 * alpha);
        self.draw_icon_clipped(pm, IconId::Display, mon_card.right - 21.0, mon_card.top + 5.0, 14.0, 232, 234, 238, 0.90 * alpha);

        let lang_card = DipRect::from_xywh(x0 + 458.0, y0 + 48.0, 76.0, 24.0);
        self.draw_surface_card(pm, lang_card, 8.5, frame.hover_target == Some(HitTarget::ToggleLanguage), false, true, alpha);
        let en_r = DipRect::from_xywh(lang_card.left + 2.5, lang_card.top + 2.0, 34.5, 20.0);
        let ru_r = DipRect::from_xywh(lang_card.left + 39.0, lang_card.top + 2.0, 34.5, 20.0);
        let is_en = frame.language == UiLanguage::En;
        self.fill_rr(pm, if is_en { en_r } else { ru_r }, 6.5, 236, 238, 244, 0.94 * alpha);
        let (en_rgb, ru_rgb) = if is_en { ((16, 17, 21), (186, 192, 204)) } else { ((186, 192, 204), (16, 17, 21)) };
        self.draw_text(pm, "EN", en_r, pill, 10.0, FontRole::SemiBold, AlignX::Center, true, en_rgb.0, en_rgb.1, en_rgb.2, 0.96 * alpha);
        self.draw_text(pm, "RU", ru_r, pill, 10.0, FontRole::SemiBold, AlignX::Center, true, ru_rgb.0, ru_rgb.1, ru_rgb.2, 0.96 * alpha);

        // Row 2-4: 3 rows x 3 cols Control Center grid (>= 4 DIP spacing cleanly above Theme & Fonts)
        let toggles = [
            (0usize, s.settings_lock_pos, frame.drag_locked, HitTarget::ToggleDragLock, 1.0_f32),
            (1usize, s.settings_idle_clock, frame.idle_show_clock, HitTarget::ToggleIdleClock, 1.0),
            (2usize, s.settings_home_seconds, frame.idle_show_seconds, HitTarget::ToggleIdleSeconds, 1.0),
            (3usize, s.settings_fullscreen_hide, frame.auto_hide_fullscreen, HitTarget::ToggleAutoHide, 1.0),
            (4usize, s.settings_autostart, frame.autostart_enabled, HitTarget::ToggleAutostart, 1.0),
            (5usize, s.settings_snow_3d, frame.snowfall_enabled, HitTarget::ToggleSnowfall, 1.0),
            (
                6usize,
                s.settings_clock_cycle,
                frame.compact_clock_cycle && frame.idle_show_clock,
                HitTarget::ToggleCompactClockCycle,
                if frame.idle_show_clock { 1.0 } else { 0.56 },
            ),
        ];
        for (idx, lbl, on, tgt, item_a) in toggles {
            let col = (idx % 3) as f32;
            let row = (idx / 3) as f32;
            let card = DipRect::from_xywh(x0 + 18.0 + col * 174.0, y0 + 76.0 + row * 27.0, 168.0, 23.0);
            let hov = frame.hover_target == Some(tgt);
            self.draw_toggle_pill(pm, pill, card, lbl, on, hov, alpha * item_a);
        }
        let hotkey_pill = DipRect::from_xywh(x0 + 18.0 + 174.0, y0 + 130.0, 168.0, 23.0);
        self.draw_surface_card(pm, hotkey_pill, 9.0, false, false, true, alpha * 0.85);
        self.draw_text(pm, s.settings_hotkeys_badge, hotkey_pill, pill, 10.0, FontRole::Medium, AlignX::Center, true, 182, 188, 200, 0.92 * alpha);
        let ver_pill = DipRect::from_xywh(x0 + 18.0 + 2.0 * 174.0, y0 + 130.0, 168.0, 23.0);
        self.draw_surface_card(pm, ver_pill, 9.0, false, false, true, alpha * 0.85);
        self.draw_text(
            pm,
            &format!("v{} · MIT", env!("CARGO_PKG_VERSION")),
            ver_pill,
            pill,
            10.0,
            FontRole::SemiBold,
            AlignX::Center,
            true,
            196,
            202,
            214,
            0.94 * alpha,
        );

        // Row 5: Theme Style & Equalizer Palette selectors
        let theme_lbl = match frame.theme_style {
            ThemeStyle::Obsidian => s.settings_theme_obsidian,
            ThemeStyle::Frost => s.settings_theme_frost,
            ThemeStyle::Aurora => s.settings_theme_aurora,
            ThemeStyle::Prism => s.settings_theme_prism,
        };
        let thm_card = DipRect::from_xywh(x0 + 18.0, y0 + 157.0, 254.0, 25.0);
        self.draw_surface_card(pm, thm_card, 9.5, frame.hover_target == Some(HitTarget::CycleThemeStyle), false, false, alpha);
        self.draw_text(pm, theme_lbl, DipRect::from_xywh(thm_card.left + 12.0, thm_card.top, 206.0, 25.0), pill, 10.8, FontRole::Medium, AlignX::Leading, true, 240, 242, 247, 0.94 * alpha);
        self.draw_icon_clipped(pm, IconId::Palette, thm_card.right - 25.0, thm_card.top + 5.5, 14.0, 232, 234, 238, 0.92 * alpha);

        let eq_lbl = match frame.eq_color_mode {
            EqColorMode::Silver => s.settings_eq_silver,
            EqColorMode::Adaptive => s.settings_eq_adaptive,
            EqColorMode::Rgb => s.settings_eq_rgb,
        };
        let eq_card = DipRect::from_xywh(x0 + 280.0, y0 + 157.0, 254.0, 25.0);
        self.draw_surface_card(pm, eq_card, 9.5, frame.hover_target == Some(HitTarget::ToggleEqColor), false, false, alpha);
        self.draw_text(pm, eq_lbl, DipRect::from_xywh(eq_card.left + 12.0, eq_card.top, 206.0, 25.0), pill, 10.8, FontRole::Medium, AlignX::Leading, true, 240, 242, 247, 0.94 * alpha);
        self.draw_icon_clipped(pm, IconId::Waveform, eq_card.right - 25.0, eq_card.top + 5.5, 14.0, 232, 234, 238, 0.90 * alpha);

        // Row 6: Split Clock Display Font vs UI & Cyrillic Font visible 3x3 selectors (4 DIP clear of toast)
        let clock_panel = DipRect::from_xywh(x0 + 18.0, y0 + 186.0, 254.0, 116.0);
        self.draw_surface_card(pm, clock_panel, 14.0, false, false, true, alpha);
        self.draw_text(
            pm,
            s.settings_clock_font,
            DipRect::from_xywh(clock_panel.left + 10.0, clock_panel.top + 3.0, 154.0, 18.0),
            pill,
            10.5,
            FontRole::SemiBold,
            AlignX::Leading,
            true,
            218,
            222,
            232,
            0.94 * alpha,
        );
        self.draw_text_with_preset(
            pm,
            frame.clock_font_preset,
            frame.clock_hh_mm,
            DipRect::from_xywh(clock_panel.right - 84.0, clock_panel.top + 3.0, 74.0, 18.0),
            pill,
            11.4,
            FontRole::SemiBold,
            AlignX::Trailing,
            true,
            246,
            248,
            252,
            0.96 * alpha,
        );

        let ui_panel = DipRect::from_xywh(x0 + 280.0, y0 + 186.0, 254.0, 116.0);
        self.draw_surface_card(pm, ui_panel, 14.0, false, false, true, alpha);
        self.draw_text(
            pm,
            s.settings_ui_font,
            DipRect::from_xywh(ui_panel.left + 10.0, ui_panel.top + 3.0, 154.0, 18.0),
            pill,
            10.5,
            FontRole::SemiBold,
            AlignX::Leading,
            true,
            218,
            222,
            232,
            0.94 * alpha,
        );
        self.draw_text_with_preset(
            pm,
            frame.font_preset,
            "Aa Аа",
            DipRect::from_xywh(ui_panel.right - 84.0, ui_panel.top + 3.0, 74.0, 18.0),
            pill,
            11.0,
            FontRole::SemiBold,
            AlignX::Trailing,
            true,
            246,
            248,
            252,
            0.96 * alpha,
        );

        for (idx, &preset) in FontPreset::ALL.iter().enumerate() {
            let col = (idx % 3) as f32;
            let row = (idx / 3) as f32;
            let fy = y0 + 210.0 + row * 30.0;

            let c_btn = DipRect::from_xywh(x0 + 24.0 + col * 82.0, fy, 78.0, 26.0);
            let c_act = frame.clock_font_preset == preset;
            let c_hov = frame.hover_target == Some(HitTarget::SetClockFont(preset));
            self.draw_surface_card(pm, c_btn, 8.0, c_hov, c_act, false, alpha);
            let (cr, cg, cb) = if c_act { (16, 17, 21) } else { (236, 238, 244) };
            self.draw_text_with_preset(
                pm,
                preset,
                preset.short_label(),
                DipRect::from_xywh(c_btn.left + 3.0, c_btn.top, c_btn.width() - 6.0, c_btn.height()),
                pill,
                10.0,
                if c_act { FontRole::SemiBold } else { FontRole::Medium },
                AlignX::Center,
                true,
                cr,
                cg,
                cb,
                0.96 * alpha,
            );

            let u_btn = DipRect::from_xywh(x0 + 286.0 + col * 82.0, fy, 78.0, 26.0);
            let u_act = frame.font_preset == preset;
            let u_hov = frame.hover_target == Some(HitTarget::SetUiFont(preset));
            self.draw_surface_card(pm, u_btn, 8.0, u_hov, u_act, false, alpha);
            let (ur, ug, ub) = if u_act { (16, 17, 21) } else { (236, 238, 244) };
            self.draw_text_with_preset(
                pm,
                preset,
                preset.short_label(),
                DipRect::from_xywh(u_btn.left + 3.0, u_btn.top, u_btn.width() - 6.0, u_btn.height()),
                pill,
                10.0,
                if u_act { FontRole::SemiBold } else { FontRole::Medium },
                AlignX::Center,
                true,
                ur,
                ug,
                ub,
                0.96 * alpha,
            );
        }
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
        for (tab, mixer, cover_zoom, note_focus, cal_open) in [
            (IslandTab::Home, false, false, false, false),
            (IslandTab::Home, false, false, true, false),
            (IslandTab::Home, false, false, false, true),
            (IslandTab::Home, false, false, true, true),
            (IslandTab::NowPlaying, false, false, false, false),
            (IslandTab::NowPlaying, false, true, false, false),
            (IslandTab::NowPlaying, true, false, false, false),
            (IslandTab::Devices, false, false, false, false),
            (IslandTab::Focus, false, false, false, false),
            (IslandTab::Shelf, false, false, false, false),
            (IslandTab::Notes, false, false, false, false),
            (IslandTab::Settings, false, false, false, false),
        ] {
            let regions = expanded_hit_regions(
                pill,
                tab,
                6,
                0,
                None,
                8,
                4,
                4,
                mixer,
                cover_zoom,
                3,
                note_focus,
                cal_open,
                true,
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
            if tab == IslandTab::Settings {
                assert!(
                    regions.iter().any(|r| r.target == HitTarget::ToggleLanguage),
                    "missing Settings EN/RU language toggle button"
                );
                assert!(
                    regions.iter().any(|r| r.target == HitTarget::ToggleCompactClockCycle),
                    "missing Settings Clock w/ Track toggle button"
                );
                for r in &regions {
                    assert!(
                        r.rect.bottom <= pill.top + 302.0 + 0.1,
                        "Settings region {:?} bottom {} collides with toast zone (y0+306)",
                        r.target,
                        r.rect.bottom
                    );
                }
                for &preset in FontPreset::ALL {
                    assert!(
                        regions.iter().any(|r| r.target == HitTarget::SetClockFont(preset)),
                        "missing Settings clock font button for {:?}",
                        preset
                    );
                    assert!(
                        regions.iter().any(|r| r.target == HitTarget::SetUiFont(preset)),
                        "missing Settings UI font button for {:?}",
                        preset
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
            NoteItem { id: 1, text: "Finish 144Hz release".into(), done: false, created_ms: 100, due_date: None },
            NoteItem { id: 2, text: "Check calendar grid".into(), done: true, created_ms: 90, due_date: None },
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
            compact_clock_cycle: true,
            auto_hide_fullscreen: true,
            autostart_enabled: false,
            monitor_label: "DISPLAY1",
            clock_hh_mm: "16:41",
            clock_ss: "08",
            date_label: &cal.header_label,
            font_preset: FontPreset::Onest,
            clock_font_preset: FontPreset::Manrope,
            theme_style: ThemeStyle::Obsidian,
            snowfall_enabled: true,
            language: UiLanguage::En,
            calendar: &cal,
            selected_date: None,
            home_calendar_open: false,
            media: &media,
            media_visible: true,
            eq_bands: [0.85, 0.72, 0.95, 0.64, 0.48, 0.35],
            eq_color_mode: EqColorMode::Silver,
            audio: &audio,
            app_sessions: &[],
            mixer_open: false,
            media_cover_zoom: false,
            batteries: &[],
            focus: &focus,
            shelf: &[],
            shelf_drag_over: false,
            shelf_page: 0,
            shelf_preview_idx: None,
            quick_apps: &apps,
            notes: &notes,
            note_draft: "",
            note_input_focused: false,
            clips: &[],
            notification: None,
            toast_msg: None,
            now_ms: 12_345,
            now_unix_secs: 1_800_000_000,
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
            px.as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] >= 238 && (4..=24).contains(&p[0]) && (4..=24).contains(&p[1]) && p[2] > p[0]),
            "must contain deep obsidian chassis gradient pixels"
        );
        assert!(
            px.as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] > 200 && p[0] > 200 && p[1] > 200),
            "must contain bright crisp text/icon pixels"
        );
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
            NoteItem { id: 1, text: "Check To-Do".into(), done: false, created_ms: 10, due_date: None },
            NoteItem { id: 2, text: "Done task".into(), done: true, created_ms: 20, due_date: None },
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
            compact_clock_cycle: true,
            auto_hide_fullscreen: true,
            autostart_enabled: false,
            monitor_label: "DISPLAY1",
            clock_hh_mm: "16:41",
            clock_ss: "08",
            date_label: &cal.header_label,
            font_preset: FontPreset::SegoeVariable,
            clock_font_preset: FontPreset::Manrope,
            theme_style: ThemeStyle::Obsidian,
            snowfall_enabled: false,
            language: UiLanguage::En,
            calendar: &cal,
            selected_date: None,
            home_calendar_open: false,
            media: &media,
            media_visible: false,
            eq_bands: [0.85, 0.72, 0.95, 0.64, 0.48, 0.35],
            eq_color_mode: EqColorMode::Silver,
            audio: &audio,
            app_sessions: &[],
            mixer_open: false,
            media_cover_zoom: false,
            batteries: &[],
            focus: &focus,
            shelf: &[],
            shelf_drag_over: false,
            shelf_page: 0,
            shelf_preview_idx: None,
            quick_apps: &apps,
            notes: &notes,
            note_draft: "",
            note_input_focused: false,
            clips: &[],
            notification: None,
            toast_msg: None,
            now_ms: 12_345,
            now_unix_secs: 1_800_000_000,
            hover_target: None,
        };

        let assert_no_green_blue_or_flat_black = |label: &str, px: &[u8]| {
            let green_px = px
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 60 && p[1] > p[0].saturating_add(35) && p[1] > p[2].saturating_add(35))
                .count();
            let blue_px = px
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 60 && p[2] > p[0].saturating_add(40) && p[2] > p[1].saturating_add(25))
                .count();
            let flat_black_px = px
                .as_chunks::<4>()
                .0
                .iter()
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
            compact_clock_cycle: true,
            auto_hide_fullscreen: true,
            autostart_enabled: false,
            monitor_label: "DISPLAY1",
            clock_hh_mm: "12:00",
            clock_ss: "00",
            date_label: &cal.header_label,
            font_preset: FontPreset::SegoeVariable,
            clock_font_preset: FontPreset::Manrope,
            theme_style: ThemeStyle::Obsidian,
            snowfall_enabled: false,
            language: UiLanguage::En,
            calendar: &cal,
            selected_date: None,
            home_calendar_open: false,
            media: &media,
            media_visible: true,
            eq_bands: [0.0; 6],
            eq_color_mode: EqColorMode::Silver,
            audio: &audio,
            app_sessions: &[],
            mixer_open: false,
            media_cover_zoom: false,
            batteries: &[],
            focus: &focus,
            shelf: &[],
            shelf_drag_over: false,
            shelf_page: 0,
            shelf_preview_idx: None,
            quick_apps: &apps,
            notes: &[],
            note_draft: "",
            note_input_focused: false,
            clips: &[],
            notification: None,
            toast_msg: None,
            now_ms: 5_000,
            now_unix_secs: 1_800_000_000,
            hover_target: None,
        };
        let silent_lit = r.render_to_pixmap(&silent_frame)
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 180 && (p[0] > 80 || p[1] > 80 || p[2] > 80))
            .count();

        let loud_frame = RenderFrameData {
            eq_bands: [0.95, 0.85, 1.0, 0.9, 0.8, 0.7],
            ..silent_frame
        };
        let loud_lit = r.render_to_pixmap(&loud_frame)
            .as_chunks::<4>()
            .0
            .iter()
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
            0,
            None,
            8,
            0,
            0,
            false,
            false,
            0,
            false,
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
            NoteItem { id: 1, text: "Check To-Do".into(), done: false, created_ms: 10, due_date: None },
            NoteItem { id: 2, text: "Done To-Do".into(), done: true, created_ms: 20, due_date: None },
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
                compact_clock_cycle: true,
                auto_hide_fullscreen: true,
                autostart_enabled: true,
                monitor_label: "DISPLAY1",
                clock_hh_mm: "19:09",
                clock_ss: "00",
                date_label: &cal.header_label,
                font_preset: FontPreset::Onest,
                clock_font_preset: FontPreset::Manrope,
                theme_style: ThemeStyle::Obsidian,
                snowfall_enabled: true,
                language: UiLanguage::En,
                calendar: &cal,
                selected_date: None,
                home_calendar_open: false,
                media: &media,
                media_visible: true,
                eq_bands: [0.8, 0.6, 0.9, 0.5, 0.4, 0.3],
                eq_color_mode: EqColorMode::Silver,
                audio: &audio,
                app_sessions: &[],
                mixer_open: false,
                media_cover_zoom: false,
                batteries: &[],
                focus: &focus,
                shelf: &[],
                shelf_drag_over: false,
                shelf_page: 0,
                shelf_preview_idx: None,
                quick_apps: &apps,
                notes: &notes,
                note_draft: "",
                note_input_focused: false,
                clips: &[],
                notification: None,
                toast_msg: None,
                now_ms,
                now_unix_secs: 1_800_000_000,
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

    #[test]
    fn apply_pill_sdf_clip_handles_out_of_bounds_and_non_finite_pills() {
        let mut pm = Pixmap::new(64, 48).unwrap();
        pm.fill(Color::from_rgba8(255, 255, 255, 255));
        for pill in [
            DipRect::from_xywh(-120.0, -40.0, 50.0, 20.0),
            DipRect::from_xywh(80.0, 60.0, 120.0, 30.0),
            DipRect::from_xywh(-10.0, -5.0, 30.0, 25.0),
            DipRect::from_xywh(10.0, 10.0, 0.0, 10.0),
            DipRect::from_xywh(f32::NAN, 10.0, 20.0, 10.0),
            DipRect::from_xywh(10.0, 10.0, f32::INFINITY, 10.0),
        ] {
            apply_pill_sdf_clip(&mut pm.as_mut(), 1.0, pill, 8.0);
        }
        apply_pill_sdf_clip(&mut pm.as_mut(), f32::NAN, DipRect::from_xywh(4.0, 4.0, 20.0, 20.0), 6.0);
        apply_pill_sdf_clip(&mut pm.as_mut(), 0.0, DipRect::from_xywh(4.0, 4.0, 20.0, 20.0), 6.0);
        // Far bottom-right pixel must be cleared cleanly outside partial pill (-10..20, -5..20)
        assert_eq!(pm.pixel(60, 44).unwrap().alpha(), 0);
    }

    #[test]
    fn eq_bar_color_high_uptime_f64_and_adaptive_monochrome_fallback() {
        let now_a = 20_000_000_u64; // ~5.55 hours (>4.66h f32 precision floor)
        let now_b = now_a + 180;
        let c_a = eq_bar_color(EqColorMode::Rgb, 0, 6, 0.9, true, now_a, None);
        let c_b = eq_bar_color(EqColorMode::Rgb, 0, 6, 0.9, true, now_b, None);
        assert_ne!(c_a, c_b, "RGB hue must still advance smoothly past 4.66h uptime");

        let adapt = eq_bar_color(EqColorMode::Adaptive, 0, 6, 0.8, true, now_a, None);
        assert!(adapt.0.abs_diff(adapt.2) < 25, "Adaptive fallback without cover art must stay monochrome: {adapt:?}");

        let empty = CoverArt { width: 0, height: 0, bgra_premul: Vec::new() };
        let (fc1, fc2) = extract_cover_palette(&empty);
        assert!(fc1[0].abs_diff(fc1[2]) < 25 && fc2[0].abs_diff(fc2[2]) < 25);
    }

    #[test]
    fn split_morph_layout_never_overflows_parent_bounds() {
        let mut arb = Arbiter::new(false);
        arb.geom_x.value = 224.0;
        arb.geom_y.value = 8.0;
        arb.geom_w.value = 136.0;
        arb.geom_h.value = 36.0;
        arb.geom_r.value = 18.0;
        arb.split_spring.value = 1.0;
        let layout = compute_docked_layout(&arb, IslandVisualState::Split, DockPosition::TopCenter, HOST_W_DIP, HOST_H_DIP);
        assert_eq!(layout.rects.len(), 2);
        assert!(layout.rects[0].left >= 224.0 - 1e-3);
        assert!(layout.rects[1].right <= 224.0 + 136.0 + 1e-3, "badge right overflowed: {:?}", layout.rects);
        assert!(layout.rects[0].right <= layout.rects[1].left + 1e-3);
    }

    #[test]
    fn iridescent_themes_snowfall_and_day_reminders_render_cleanly() {
        let w_px = (HOST_W_DIP * 1.25).round() as u32;
        let h_px = (HOST_H_DIP * 1.25).round() as u32;
        let mut r = Renderer::new_headless(w_px, h_px, 120).expect("headless renderer init");
        let apps = default_quick_apps();
        let cal = build_calendar_snapshot(2026, 12, 5, 0);
        let exp_layout = compute_pill_layout(IslandVisualState::Expanded, 1.0, 0.0, HOST_W_DIP);
        let media = MediaSnapshot::default();
        let audio = AudioSnapshot { volume_pct: 64, muted: false, available: true };
        let focus = FocusTimer::new(25);
        let notes = vec![
            NoteItem { id: 1, text: "Today task".into(), done: false, created_ms: 1, due_date: None },
            NoteItem { id: 2, text: "Dec 12 dentist".into(), done: false, created_ms: 2, due_date: Some("2026-12-12".into()) },
        ];
        assert_eq!(filter_notes_for_date(&notes, &cal, None).len(), 1);
        assert_eq!(filter_notes_for_date(&notes, &cal, Some((2026, 12, 12))).len(), 1);
        assert!(has_pending_for_ymd(&notes, &cal, 2026, 12, 12));

        let mut base = RenderFrameData {
            visual_state: IslandVisualState::Expanded,
            layout: &exp_layout,
            expand_t: 1.0,
            vol_expand_t: 0.0,
            vol_level_t: 0.64,
            vol_waves: [1.0, 0.85, 0.4],
            active_tab: IslandTab::NowPlaying,
            dock_position: DockPosition::TopCenter,
            drag_locked: false,
            pinned: true,
            snap_preview: None,
            idle_show_clock: true,
            idle_show_seconds: false,
            compact_clock_cycle: true,
            auto_hide_fullscreen: true,
            autostart_enabled: false,
            monitor_label: "DISPLAY1",
            clock_hh_mm: "16:51",
            clock_ss: "00",
            date_label: &cal.header_label,
            font_preset: FontPreset::Onest,
            clock_font_preset: FontPreset::Manrope,
            theme_style: ThemeStyle::Obsidian,
            snowfall_enabled: true,
            language: UiLanguage::En,
            calendar: &cal,
            selected_date: Some((2026, 12, 12)),
            home_calendar_open: false,
            media: &media,
            media_visible: true,
            eq_bands: [0.0; 6],
            eq_color_mode: EqColorMode::Silver,
            audio: &audio,
            app_sessions: &[],
            mixer_open: false,
            media_cover_zoom: false,
            batteries: &[],
            focus: &focus,
            shelf: &[],
            shelf_drag_over: false,
            shelf_page: 0,
            shelf_preview_idx: None,
            quick_apps: &apps,
            notes: &notes,
            note_draft: "",
            note_input_focused: false,
            clips: &[],
            notification: None,
            toast_msg: None,
            now_ms: 2_000,
            now_unix_secs: 1_800_000_000,
            hover_target: None,
        };
        let px_a = r.render_to_pixmap(&base).to_vec();
        // Pure Obsidian + 3D Winter Snow must contain zero forbidden green/blue RGB perimeter glare
        let green_px = px_a
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 60 && p[1] > p[0].saturating_add(35) && p[1] > p[2].saturating_add(35))
            .count();
        let blue_px = px_a
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 60 && p[2] > p[0].saturating_add(40) && p[2] > p[1].saturating_add(25))
            .count();
        assert_eq!(green_px, 0, "Pure Obsidian + 3D snow must have 0 green pixels");
        assert_eq!(blue_px, 0, "Pure Obsidian + 3D snow must have 0 blue pixels");

        base.now_ms = 5_500;
        let px_b = r.render_to_pixmap(&base).to_vec();
        assert_ne!(px_a, px_b, "3D winter snowfall must animate over time");
        base.theme_style = ThemeStyle::Aurora;
        let px_aurora = r.render_to_pixmap(&base).to_vec();
        assert_ne!(px_b, px_aurora, "Aurora theme must differ visually from Obsidian");
        base.theme_style = ThemeStyle::Obsidian;
        base.active_tab = IslandTab::Settings;
        assert!(!r.render_to_pixmap(&base).is_empty());
        base.active_tab = IslandTab::Devices;
        let dev_px = r.render_to_pixmap(&base).to_vec();
        assert!(
            dev_px.as_chunks::<4>().0.iter().any(|p| p[3] > 200 && p[0] > 210 && p[1] > 210),
            "Devices standby stage card must draw bright sculpted AirPods Pro + typography"
        );

        // Verify volumetric 3D snowcap sits on top edge of Idle pill without scattering dots over center text
        let idle_layout = compute_pill_layout(IslandVisualState::Idle, 0.0, 0.0, HOST_W_DIP);
        let idle_snow = RenderFrameData {
            visual_state: IslandVisualState::Idle,
            layout: &idle_layout,
            expand_t: 0.0,
            snowfall_enabled: true,
            theme_style: ThemeStyle::Obsidian,
            ..base
        };
        let idle_px = r.render_to_pixmap(&idle_snow);
        let top_y = (idle_layout.rects[0].top * 1.25).round() as u32;
        let mid_x = (idle_layout.rects[0].center_x() * 1.25).round() as u32;
        assert!(
            (top_y.saturating_sub(4)..=top_y + 3).any(|y| {
                let off = ((y * w_px + mid_x) as usize) * 4;
                idle_px[off] > 180 && idle_px[off + 3] > 180
            }),
            "expected bright 3D snowcap crest along top edge of Idle pill"
        );
    }

    #[test]
    fn physics_snow_accumulates_relaxes_and_sheds_on_morph_and_hover() {
        let mut sim = SnowSimState::new();
        let (pill, r) = compute_target_rect(
            IslandVisualState::Expanded,
            DockPosition::TopCenter,
            HOST_W_DIP,
            HOST_H_DIP,
        );
        let initial_mass = sim.total_height();
        let mut now_ms = 1_000_u64;
        for _ in 0..180 {
            now_ms += 16;
            sim.step(1.0 / 60.0, pill, r, false, now_ms);
        }
        assert!(sim.total_landed() > 10, "expected falling flakes to land, got {}", sim.total_landed());
        assert!(sim.total_height() > initial_mass + 2.0, "expected snowdrift accumulation");

        let before_hover = sim.total_height();
        for _ in 0..15 {
            now_ms += 16;
            sim.step(1.0 / 60.0, pill, r, true, now_ms);
        }
        assert!(sim.active_puff_count() > 0, "expected hover impulse to spawn powder puffs");
        assert!(sim.total_height() < before_hover, "expected hover shake to shed excess snow mass");
    }

    #[test]
    fn two_row_deck_cover_zoom_and_lightbox_hit_regions_valid() {
        let (pill, _) = compute_target_rect(
            IslandVisualState::Expanded,
            DockPosition::TopCenter,
            HOST_W_DIP,
            HOST_H_DIP,
        );
        let layout = PillLayout { rects: vec![pill], radius_dip: EXPANDED_R_DIP };
        // Two-Row Deck Volume Mute + Full-Width Slider
        assert_eq!(
            hit_test(
                pill.left + 48.0,
                pill.top + 271.0,
                IslandVisualState::Expanded,
                &layout,
                IslandTab::NowPlaying,
                0, 0, None, 8, 0, 0, false, false, 0, false, false, false,
            ),
            Some(HitTarget::VolumeMute)
        );
        let deck_vol = volume_track_rect(pill, IslandVisualState::Expanded, false, false).unwrap();
        for probe_x in [deck_vol.left + 1.0, deck_vol.right - 1.0] {
            let hit_bar = hit_test(
                probe_x,
                deck_vol.center_y(),
                IslandVisualState::Expanded,
                &layout,
                IslandTab::NowPlaying,
                0, 0, None, 8, 0, 0, false, false, 0, false, false, false,
            );
            assert_eq!(hit_bar, Some(HitTarget::VolumeBar));
        }

        // Cover-Zoom view: art square, Back button, SeekBar & compact VolumeBar
        assert_eq!(
            hit_test(
                pill.left + 120.0,
                pill.top + 160.0,
                IslandVisualState::Expanded,
                &layout,
                IslandTab::NowPlaying,
                0, 0, None, 8, 0, 0, false, true, 0, false, false, false,
            ),
            Some(HitTarget::ToggleCoverArtView)
        );
        let cz_seek = seek_track_rect(pill, true);
        assert_eq!(
            hit_test(
                cz_seek.left + 2.0,
                cz_seek.center_y(),
                IslandVisualState::Expanded,
                &layout,
                IslandTab::NowPlaying,
                0, 0, None, 8, 0, 0, false, true, 0, false, false, false,
            ),
            Some(HitTarget::SeekBar)
        );
        let cz_vol = volume_track_rect(pill, IslandVisualState::Expanded, false, true).unwrap();
        assert_eq!(
            hit_test(
                cz_vol.center_x(),
                cz_vol.center_y(),
                IslandVisualState::Expanded,
                &layout,
                IslandTab::NowPlaying,
                0, 0, None, 8, 0, 0, false, true, 0, false, false, false,
            ),
            Some(HitTarget::VolumeBar)
        );

        let hit_today = hit_test(
            pill.left + 210.0,
            pill.top + 135.0,
            IslandVisualState::Expanded,
            &layout,
            IslandTab::Home,
            0, 0, None, 8, 0, 0, false, false, 0, false, false, false,
        );
        assert_ne!(hit_today, Some(HitTarget::SelectToday));

        // Shelf lightbox non-overlap + card remove separation
        let prev_regions = expanded_hit_regions(
            pill, IslandTab::Shelf, 4, 0, Some(0), 8, 0, 0, false, false, 0, false, false, false,
        );
        assert!(prev_regions.iter().any(|r| r.target == HitTarget::ShelfPreviewCopy(0)));
        assert!(prev_regions.iter().any(|r| r.target == HitTarget::ShelfPreviewClose));
        for (i, a) in prev_regions.iter().enumerate() {
            for b in &prev_regions[i + 1..] {
                assert!(!a.rect.overlaps(b.rect), "lightbox overlap: {:?} vs {:?}", a.target, b.target);
            }
        }
    }

    #[test]
    fn low_battery_rings_stay_white_snow_top_margin_and_ru_localization_differ() {
        const {
            assert!(TOP_MARGIN_DIP >= 12.0, "TOP_MARGIN_DIP must give >=12 DIP clearance for 3D snow");
            assert!(HOST_H_DIP >= 364.0, "HOST_H_DIP must preserve bottom clearance at >=364 DIP");
        }

        let scale = 1.25_f32;
        let w_px = (HOST_W_DIP * scale).round() as u32;
        let h_px = (HOST_H_DIP * scale).round() as u32;
        let mut r = Renderer::new_headless(w_px, h_px, 120).expect("headless renderer");
        let apps = default_quick_apps();
        let cal_en = crate::services::calendar::build_calendar_snapshot_lang(2026, 12, 10, 0, UiLanguage::En);
        let cal_ru = crate::services::calendar::build_calendar_snapshot_lang(2026, 12, 10, 0, UiLanguage::Ru);
        let media = MediaSnapshot {
            app_id: "spotifast.exe".into(),
            title: "Пятый нэп".into(),
            artist: "Track".into(),
            is_playing: true,
            position_secs: 15,
            duration_secs: 180,
            ..Default::default()
        };
        let audio = AudioSnapshot { volume_pct: 55, muted: false, available: true };
        let focus = FocusTimer::new(25);
        let bats = vec![DeviceBattery {
            id: "buds6".into(),
            name: "Redmi Buds 6 Lite".into(),
            kind: crate::sensors::battery::DeviceKind::AirPods,
            percent: 8,
        }];

        let compact_layout = compute_pill_layout(IslandVisualState::Compact, 0.0, 0.0, HOST_W_DIP);
        let mut compact_frame = RenderFrameData {
            visual_state: IslandVisualState::Compact,
            layout: &compact_layout,
            expand_t: 0.0,
            vol_expand_t: 0.0,
            vol_level_t: 0.55,
            vol_waves: [1.0, 0.6, 0.2],
            active_tab: IslandTab::Home,
            dock_position: DockPosition::TopCenter,
            drag_locked: false,
            pinned: false,
            snap_preview: None,
            idle_show_clock: true,
            idle_show_seconds: false,
            compact_clock_cycle: true,
            auto_hide_fullscreen: true,
            autostart_enabled: false,
            monitor_label: "DISPLAY1",
            clock_hh_mm: "21:30",
            clock_ss: "00",
            date_label: &cal_en.header_label,
            font_preset: FontPreset::Onest,
            clock_font_preset: FontPreset::Manrope,
            theme_style: ThemeStyle::Obsidian,
            snowfall_enabled: false,
            language: UiLanguage::En,
            calendar: &cal_en,
            selected_date: None,
            home_calendar_open: false,
            media: &media,
            media_visible: true,
            eq_bands: [0.6, 0.7, 0.5, 0.4, 0.3, 0.2],
            eq_color_mode: EqColorMode::Silver,
            audio: &audio,
            app_sessions: &[],
            mixer_open: false,
            media_cover_zoom: false,
            batteries: &bats,
            focus: &focus,
            shelf: &[],
            shelf_drag_over: false,
            shelf_page: 0,
            shelf_preview_idx: None,
            quick_apps: &apps,
            notes: &[],
            note_draft: "",
            note_input_focused: false,
            clips: &[],
            notification: None,
            toast_msg: None,
            now_ms: 4_000,
            now_unix_secs: 1_800_000_000,
            hover_target: None,
        };

        let cpx = r.render_to_pixmap(&compact_frame);
        let pill_c = compact_layout.rects[0];
        let ring_cx = ((pill_c.right - 46.0) * scale).round() as i32;
        let ring_cy = (pill_c.center_y() * scale).round() as i32;
        let mut red_ring_px = 0usize;
        let mut white_ring_px = 0usize;
        for py in (ring_cy - 14).max(0)..=(ring_cy + 14).min(h_px as i32 - 1) {
            for px in (ring_cx - 14).max(0)..=(ring_cx + 14).min(w_px as i32 - 1) {
                let off = ((py as u32 * w_px + px as u32) as usize) * 4;
                let p = &cpx[off..off + 4];
                if p[3] > 60 && p[0] > p[1].saturating_add(40) && p[0] > p[2].saturating_add(40) {
                    red_ring_px += 1;
                }
                if p[3] > 140
                    && p[0] > 180
                    && p[1] > 180
                    && p[2] > 180
                    && (p[0] as i32 - p[2] as i32).abs() <= 20
                {
                    white_ring_px += 1;
                }
            }
        }
        assert_eq!(red_ring_px, 0, "compact low-battery ring must be pure white, not red");
        assert!(white_ring_px >= 4, "expected visible white low-battery ring arc");

        let exp_layout = compute_pill_layout(IslandVisualState::Expanded, 1.0, 0.0, HOST_W_DIP);
        compact_frame.visual_state = IslandVisualState::Expanded;
        compact_frame.layout = &exp_layout;
        compact_frame.expand_t = 1.0;
        compact_frame.active_tab = IslandTab::Devices;
        let dev_en = r.render_to_pixmap(&compact_frame).to_vec();
        let dev_red_px = dev_en
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 60 && p[0] > p[1].saturating_add(40) && p[0] > p[2].saturating_add(40))
            .count();
        assert_eq!(dev_red_px, 0, "Devices low-battery ring must stay pure white");

        compact_frame.language = UiLanguage::Ru;
        compact_frame.calendar = &cal_ru;
        compact_frame.date_label = &cal_ru.header_label;
        let dev_ru = r.render_to_pixmap(&compact_frame).to_vec();
        assert_ne!(dev_en, dev_ru, "Devices tab must localize under UiLanguage::Ru");

        compact_frame.active_tab = IslandTab::Settings;
        let set_ru = r.render_to_pixmap(&compact_frame).to_vec();
        compact_frame.language = UiLanguage::En;
        compact_frame.calendar = &cal_en;
        compact_frame.date_label = &cal_en.header_label;
        let set_en = r.render_to_pixmap(&compact_frame).to_vec();
        assert_ne!(set_en, set_ru, "Settings tab must localize under UiLanguage::Ru");

        // Verify expanded month calendar weekday column headers (y + 148..168) localize to Russian
        compact_frame.active_tab = IslandTab::Home;
        compact_frame.home_calendar_open = true;
        compact_frame.snowfall_enabled = false;
        let cal_en_px = r.render_to_pixmap(&compact_frame).to_vec();
        compact_frame.language = UiLanguage::Ru;
        compact_frame.calendar = &cal_ru;
        compact_frame.date_label = &cal_ru.header_label;
        let cal_ru_px = r.render_to_pixmap(&compact_frame).to_vec();
        let pill_e = exp_layout.rects[0];
        let x_dow0 = ((pill_e.left + 18.0) * scale).round() as usize;
        let x_dow1 = ((pill_e.left + 333.0) * scale).round() as usize;
        let y_dow0 = ((pill_e.top + 148.0) * scale).round() as usize;
        let y_dow1 = ((pill_e.top + 167.0) * scale).round() as usize;
        let row_bytes = (w_px as usize) * 4;
        let dow_diff = (y_dow0..y_dow1).any(|py| {
            let base = py * row_bytes;
            cal_en_px[base + x_dow0 * 4..base + x_dow1 * 4]
                != cal_ru_px[base + x_dow0 * 4..base + x_dow1 * 4]
        });
        assert!(
            dow_diff,
            "Month Calendar weekday headers (Mo..Su / Пн..Вс) must localize under UiLanguage::Ru"
        );
        compact_frame.home_calendar_open = false;

        compact_frame.language = UiLanguage::Ru;
        compact_frame.calendar = &cal_ru;
        compact_frame.date_label = &cal_ru.header_label;
        compact_frame.snowfall_enabled = true;
        for tab in [
            IslandTab::Home,
            IslandTab::NowPlaying,
            IslandTab::Devices,
            IslandTab::Focus,
            IslandTab::Shelf,
            IslandTab::Notes,
            IslandTab::Settings,
        ] {
            compact_frame.active_tab = tab;
            let px = r.render_to_pixmap(&compact_frame);
            let bad_blue = px
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 60 && p[2] > p[0].saturating_add(40) && p[2] > p[1].saturating_add(25))
                .count();
            let bad_green = px
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 60 && p[1] > p[0].saturating_add(35) && p[1] > p[2].saturating_add(35))
                .count();
            assert_eq!(bad_blue, 0, "unexpected blue glare in RU tab {:?} + snow", tab);
            assert_eq!(bad_green, 0, "unexpected green glare in RU tab {:?} + snow", tab);
        }

        // Cover-zoom mode without cover art must keep Obsidian zero-blue monochrome invariant
        compact_frame.active_tab = IslandTab::NowPlaying;
        compact_frame.media_cover_zoom = true;
        compact_frame.snowfall_enabled = false;
        let cz_no_art = r.render_to_pixmap(&compact_frame);
        let bad_blue_cz = cz_no_art
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 60 && p[2] > p[0].saturating_add(40) && p[2] > p[1].saturating_add(25))
            .count();
        assert_eq!(bad_blue_cz, 0, "CoverZoom without cover art must keep monochrome Obsidian");

        // Cover-zoom mode with saturated blue art must clip glow strictly inside pill bounds
        let mut blue_art = Vec::with_capacity(32 * 32 * 4);
        for _ in 0..(32 * 32) {
            blue_art.extend_from_slice(&[210, 95, 22, 255]);
        }
        let media_with_art = MediaSnapshot {
            app_id: "spotifast.exe".into(),
            cover_key: "cz-blue".into(),
            title: "Пятый нэп".into(),
            artist: "Basta".into(),
            cover: Some(std::sync::Arc::new(CoverArt { width: 32, height: 32, bgra_premul: blue_art })),
            is_playing: true,
            position_secs: 60,
            duration_secs: 180,
            ..Default::default()
        };
        compact_frame.media = &media_with_art;
        let cz_art_px = r.render_to_pixmap(&compact_frame);
        let pill_cz = exp_layout.rects[0];
        let rad_px = EXPANDED_R_DIP * scale;
        let cx_l = pill_cz.left * scale;
        let cy_t = pill_cz.top * scale;
        let off_tl = (((cy_t.floor() as u32).saturating_sub(2) * w_px + cx_l.floor() as u32) as usize) * 4;
        assert_eq!(cz_art_px[off_tl + 2], 0, "ambient cover glow must not bleed above top pill edge (r={rad_px})");
    }

    #[test]
    fn render_v24_states_and_optional_snapshot_dump() {
        let scale = 1.5_f32;
        let w_px = (HOST_W_DIP * scale).round() as u32;
        let h_px = (HOST_H_DIP * scale).round() as u32;
        let mut r = Renderer::new_headless(w_px, h_px, 144).expect("headless renderer");
        let apps = default_quick_apps();
        let cal_ru = crate::services::calendar::build_calendar_snapshot_lang(2026, 12, 10, 0, UiLanguage::Ru);
        let cal_en = crate::services::calendar::build_calendar_snapshot_lang(2026, 12, 10, 0, UiLanguage::En);

        // 64x64 burgundy-red / silver album art gradient mimicking Basta/Guf 2010 aesthetic
        let mut bgra = Vec::with_capacity(64 * 64 * 4);
        for y in 0..64 {
            for x in 0..64 {
                let rad = (((x as f32 - 32.0).powi(2) + (y as f32 - 32.0).powi(2)).sqrt() / 45.0).clamp(0.0, 1.0);
                let red_strip = y > 24 && y < 40 && x > 10 && x < 54;
                let (rr, gg, bb) = if red_strip {
                    (204u8, 42u8, 42u8)
                } else {
                    let v = (210.0 - rad * 95.0) as u8;
                    (v, v.saturating_sub(4), v.saturating_sub(8))
                };
                bgra.extend_from_slice(&[bb, gg, rr, 255]);
            }
        }
        let media = MediaSnapshot {
            app_id: "spotifast.exe".into(),
            cover_key: "basta-2010".into(),
            title: "Только сегодня".into(),
            artist: "Basta, GUF".into(),
            cover: Some(std::sync::Arc::new(CoverArt { width: 64, height: 64, bgra_premul: bgra })),
            is_playing: true,
            position_secs: 94,
            duration_secs: 339,
            ..Default::default()
        };
        let audio = AudioSnapshot { volume_pct: 83, muted: false, available: true };
        let focus = FocusTimer::new(25);
        let bats = vec![DeviceBattery {
            id: "buds6".into(),
            name: "Redmi Buds 6 Lite".into(),
            kind: crate::sensors::battery::DeviceKind::AirPods,
            percent: 60,
        }];

        let dump = std::env::var_os("LIGHTISLAND_DUMP_SNAPS").is_some();
        if dump {
            let _ = std::fs::create_dir_all("target/snaps");
        }
        let save_comp = |name: &str, rgba_premul: &[u8]| {
            if !dump {
                return;
            }
            let mut out = vec![0u8; rgba_premul.len()];
            let bg = [26u8, 30, 38];
            for (dst, src) in out.as_chunks_mut::<4>().0.iter_mut().zip(rgba_premul.as_chunks::<4>().0.iter()) {
                let sa = src[3] as u32;
                let inv = 255u32.saturating_sub(sa);
                dst[0] = (src[0] as u32 + (bg[0] as u32 * inv + 127) / 255).min(255) as u8;
                dst[1] = (src[1] as u32 + (bg[1] as u32 * inv + 127) / 255).min(255) as u8;
                dst[2] = (src[2] as u32 + (bg[2] as u32 * inv + 127) / 255).min(255) as u8;
                dst[3] = 255;
            }
            if let Some(sz) = tiny_skia::IntSize::from_wh(w_px, h_px)
                && let Some(pm) = tiny_skia::Pixmap::from_vec(out, sz)
            {
                let _ = pm.save_png(format!("target/snaps/{name}.png"));
            }
        };

        let idle_layout = compute_pill_layout(IslandVisualState::Idle, 0.0, 0.0, HOST_W_DIP);
        let compact_layout = compute_pill_layout(IslandVisualState::Compact, 0.0, 0.0, HOST_W_DIP);
        let exp_layout = compute_pill_layout(IslandVisualState::Expanded, 1.0, 0.0, HOST_W_DIP);

        let mut frame = RenderFrameData {
            visual_state: IslandVisualState::Compact,
            layout: &compact_layout,
            expand_t: 0.0,
            vol_expand_t: 0.0,
            vol_level_t: 0.83,
            vol_waves: [1.0, 0.9, 0.45],
            active_tab: IslandTab::NowPlaying,
            dock_position: DockPosition::TopCenter,
            drag_locked: false,
            pinned: false,
            snap_preview: None,
            idle_show_clock: true,
            idle_show_seconds: false,
            compact_clock_cycle: true,
            auto_hide_fullscreen: true,
            autostart_enabled: false,
            monitor_label: "DISPLAY1",
            clock_hh_mm: "21:28",
            clock_ss: "00",
            date_label: &cal_ru.header_label,
            font_preset: FontPreset::Onest,
            clock_font_preset: FontPreset::Manrope,
            theme_style: ThemeStyle::Obsidian,
            snowfall_enabled: true,
            language: UiLanguage::Ru,
            calendar: &cal_ru,
            selected_date: None,
            home_calendar_open: false,
            media: &media,
            media_visible: true,
            eq_bands: [0.7, 0.88, 0.62, 0.48, 0.32, 0.25],
            eq_color_mode: EqColorMode::Silver,
            audio: &audio,
            app_sessions: &[],
            mixer_open: false,
            media_cover_zoom: false,
            batteries: &bats,
            focus: &focus,
            shelf: &[],
            shelf_drag_over: false,
            shelf_page: 0,
            shelf_preview_idx: None,
            quick_apps: &apps,
            notes: &[],
            note_draft: "",
            note_input_focused: false,
            clips: &[],
            notification: None,
            toast_msg: None,
            now_ms: 4_000,
            now_unix_secs: 1_800_000_000,
            hover_target: None,
        };
        save_comp("v24_compact_track", r.render_to_pixmap(&frame));

        frame.visual_state = IslandVisualState::Idle;
        frame.layout = &idle_layout;
        save_comp("v24_compact_clock", r.render_to_pixmap(&frame));

        frame.visual_state = IslandVisualState::Expanded;
        frame.layout = &exp_layout;
        frame.expand_t = 1.0;
        frame.vol_expand_t = 1.0;
        save_comp("v24_nowplaying_deck", r.render_to_pixmap(&frame));

        frame.media_cover_zoom = true;
        save_comp("v24_cover_zoom", r.render_to_pixmap(&frame));

        frame.media_cover_zoom = false;
        frame.active_tab = IslandTab::Settings;
        frame.toast_msg = Some("Часы в треке: Вкл");
        save_comp("v24_settings_ru_toast", r.render_to_pixmap(&frame));

        frame.language = UiLanguage::En;
        frame.calendar = &cal_en;
        frame.date_label = &cal_en.header_label;
        frame.toast_msg = Some("Track Clock: On");
        save_comp("v24_settings_en", r.render_to_pixmap(&frame));
    }
}
