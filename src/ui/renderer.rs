use crate::sensors::audio::AudioSnapshot;
use crate::sensors::battery::DeviceBattery;
use crate::sensors::media::{CoverArt, MediaSnapshot};
use crate::services::arbiter::{IslandTab, IslandVisualState};
use crate::services::shelf::ShelfItem;
use crate::services::timer::{FocusPhase, FocusTimer, format_duration};
use crate::ui::fonts::{AlignX, FontRole, FontSystem};
use crate::ui::icons::{IconId, PathCmd, ShapePrim, parse_svg_path};
use crate::ui::icons_data::icon_shapes;
use std::collections::HashMap;
use std::mem::size_of;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F,
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_BRUSH_PROPERTIES, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES,
    D2D1_BRUSH_PROPERTIES, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_LINE_JOIN_ROUND, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1CreateFactory, ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1Factory, ID2D1Factory1,
    ID2D1PathGeometry, ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC,
    HBITMAP, HDC, HGDIOBJ, ReleaseDC, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};
use windows_numerics::{Matrix3x2, Vector2};

pub const HOST_W_DIP: f32 = 460.0;
pub const HOST_H_DIP: f32 = 240.0;
pub const TOP_MARGIN_DIP: f32 = 6.0;
pub const SPLIT_GAP_DIP: f32 = 12.0;

pub const EXPANDED_W_DIP: f32 = 384.0;
pub const EXPANDED_H_DIP: f32 = 186.0;
pub const EXPANDED_X0_DIP: f32 = (HOST_W_DIP - EXPANDED_W_DIP) * 0.5;
pub const EXPANDED_Y0_DIP: f32 = 12.0;
pub const SEEK_X_DIP: f32 = EXPANDED_X0_DIP + 94.0;
pub const SEEK_W_DIP: f32 = 272.0;
pub const VOL_X_DIP: f32 = EXPANDED_X0_DIP + 194.0;
pub const VOL_W_DIP: f32 = 172.0;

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

    fn to_d2d(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.left,
            top: self.top,
            right: self.right,
            bottom: self.bottom,
        }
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
    PrevTrack,
    PlayPause,
    NextTrack,
    SeekBar,
    VolumeMute,
    VolumeBar,
    RefreshDevices,
    TimerToggle,
    TimerReset,
    TimerPreset(u32),
    ShelfOpen(usize),
    ShelfRemove(usize),
    ShelfClear,
}

#[derive(Debug, Clone, Copy)]
pub struct HitRegion {
    pub rect: DipRect,
    pub target: HitTarget,
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Computes exact DIP bounding boxes and corner radius for the active island visual state.
pub fn compute_pill_layout(
    state: IslandVisualState,
    expand_t: f32,
    split_t: f32,
    host_w_dip: f32,
) -> PillLayout {
    let top = EXPANDED_Y0_DIP;
    let t_exp = expand_t.clamp(0.0, 1.25);

    if state == IslandVisualState::Split && t_exp < 0.05 {
        let gap = lerp(0.0, SPLIT_GAP_DIP, split_t.clamp(0.0, 1.0));
        let main_w = 214.0_f32;
        let badge_w = 78.0_f32;
        let total_w = main_w + gap + badge_w;
        let x0 = (host_w_dip - total_w) * 0.5;
        return PillLayout {
            rects: vec![
                DipRect::from_xywh(x0, top, main_w, 36.0),
                DipRect::from_xywh(x0 + main_w + gap, top, badge_w, 36.0),
            ],
            radius_dip: 18.0,
        };
    }

    let (base_w, base_h, base_r) = match state {
        IslandVisualState::Hidden => (0.0, 0.0, 0.0),
        IslandVisualState::Idle => (124.0, 34.0, 17.0),
        IslandVisualState::Compact | IslandVisualState::Split => (228.0, 36.0, 18.0),
        IslandVisualState::VolumeHud => (248.0, 38.0, 19.0),
        IslandVisualState::Expanded => (124.0, 34.0, 17.0),
    };

    if t_exp <= 0.001 && state != IslandVisualState::Expanded {
        let x = (host_w_dip - base_w) * 0.5;
        return PillLayout {
            rects: if base_w > 0.0 {
                vec![DipRect::from_xywh(x, top, base_w, base_h)]
            } else {
                Vec::new()
            },
            radius_dip: base_r,
        };
    }

    let w = lerp(base_w.max(124.0), EXPANDED_W_DIP, t_exp);
    let h = lerp(base_h.max(34.0), EXPANDED_H_DIP, t_exp);
    let r = lerp(base_r.max(17.0), 38.0, t_exp).clamp(16.0, 42.0);
    let x = (host_w_dip - w) * 0.5;
    PillLayout {
        rects: vec![DipRect::from_xywh(x, top, w, h)],
        radius_dip: r,
    }
}

/// Computes non-overlapping hit-test boxes inside the Expanded (`384x186` DIP) squircle.
pub fn expanded_hit_regions(host_w_dip: f32, tab: IslandTab, shelf_count: usize) -> Vec<HitRegion> {
    let x0 = (host_w_dip - EXPANDED_W_DIP) * 0.5;
    let y0 = EXPANDED_Y0_DIP;
    let mut regions = Vec::new();

    for (t, ox, w) in [
        (IslandTab::NowPlaying, 18.0, 56.0),
        (IslandTab::Devices, 78.0, 64.0),
        (IslandTab::Focus, 146.0, 56.0),
        (IslandTab::Shelf, 206.0, 54.0),
    ] {
        regions.push(HitRegion {
            rect: DipRect::from_xywh(x0 + ox, y0 + 10.0, w, 24.0),
            target: HitTarget::Tab(t),
        });
    }
    regions.push(HitRegion {
        rect: DipRect::from_xywh(x0 + 312.0, y0 + 10.0, 24.0, 24.0),
        target: HitTarget::HideOverlay,
    });
    regions.push(HitRegion {
        rect: DipRect::from_xywh(x0 + 342.0, y0 + 10.0, 24.0, 24.0),
        target: HitTarget::Collapse,
    });

    match tab {
        IslandTab::NowPlaying => {
            regions.push(HitRegion {
                rect: DipRect::from_xywh(SEEK_X_DIP, y0 + 92.0, SEEK_W_DIP, 18.0),
                target: HitTarget::SeekBar,
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 18.0, y0 + 134.0, 34.0, 32.0),
                target: HitTarget::PrevTrack,
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 58.0, y0 + 132.0, 38.0, 36.0),
                target: HitTarget::PlayPause,
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 102.0, y0 + 134.0, 34.0, 32.0),
                target: HitTarget::NextTrack,
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 158.0, y0 + 134.0, 30.0, 32.0),
                target: HitTarget::VolumeMute,
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(VOL_X_DIP, y0 + 136.0, VOL_W_DIP, 28.0),
                target: HitTarget::VolumeBar,
            });
        }
        IslandTab::Devices => {
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 312.0, y0 + 42.0, 54.0, 20.0),
                target: HitTarget::RefreshDevices,
            });
        }
        IslandTab::Focus => {
            for (i, &mins) in [5u32, 15, 25, 45].iter().enumerate() {
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 180.0 + (i as f32) * 47.0, y0 + 52.0, 42.0, 28.0),
                    target: HitTarget::TimerPreset(mins),
                });
            }
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 180.0, y0 + 100.0, 112.0, 36.0),
                target: HitTarget::TimerToggle,
            });
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 298.0, y0 + 100.0, 68.0, 36.0),
                target: HitTarget::TimerReset,
            });
        }
        IslandTab::Shelf => {
            regions.push(HitRegion {
                rect: DipRect::from_xywh(x0 + 312.0, y0 + 42.0, 54.0, 20.0),
                target: HitTarget::ShelfClear,
            });
            for i in 0..shelf_count.min(4) {
                let ry = y0 + 66.0 + (i as f32) * 26.0;
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 18.0, ry, 316.0, 22.0),
                    target: HitTarget::ShelfOpen(i),
                });
                regions.push(HitRegion {
                    rect: DipRect::from_xywh(x0 + 340.0, ry, 26.0, 22.0),
                    target: HitTarget::ShelfRemove(i),
                });
            }
        }
    }

    regions
}

pub fn hit_test(
    x_dip: f32,
    y_dip: f32,
    state: IslandVisualState,
    layout: &PillLayout,
    tab: IslandTab,
    shelf_count: usize,
) -> Option<HitTarget> {
    if state == IslandVisualState::Expanded {
        for r in expanded_hit_regions(HOST_W_DIP, tab, shelf_count) {
            if r.rect.contains(x_dip, y_dip) {
                return Some(r.target);
            }
        }
        if layout.rects.iter().any(|r| r.contains(x_dip, y_dip)) {
            return Some(HitTarget::PillBody);
        }
        return None;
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
    pub active_tab: IslandTab,
    pub idle_show_clock: bool,
    pub clock_hh_mm: &'a str,
    pub media: &'a MediaSnapshot,
    pub audio: &'a AudioSnapshot,
    pub batteries: &'a [DeviceBattery],
    pub focus: &'a FocusTimer,
    pub shelf: &'a [ShelfItem],
    pub now_ms: u64,
    pub hover_target: Option<HitTarget>,
}

enum CachedPrimGeom {
    Path {
        geom: ID2D1PathGeometry,
        fill_opacity: Option<f32>,
        stroke_opacity: Option<f32>,
        stroke_width: f32,
        round: bool,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rx: f32,
        fill_opacity: Option<f32>,
        stroke_opacity: Option<f32>,
        stroke_width: f32,
    },
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
        fill_opacity: Option<f32>,
        stroke_opacity: Option<f32>,
        stroke_width: f32,
    },
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: (r as f32) / 255.0,
        g: (g as f32) / 255.0,
        b: (b as f32) / 255.0,
        a: a.clamp(0.0, 1.0),
    }
}

fn build_svg_geometry(d2d_factory: &ID2D1Factory1, d: &str) -> Option<ID2D1PathGeometry> {
    let cmds = parse_svg_path(d).ok()?;
    unsafe {
        let geom = d2d_factory.CreatePathGeometry().ok()?;
        let sink = geom.Open().ok()?;
        let mut figure_open = false;

        for cmd in cmds {
            match cmd {
                PathCmd::MoveTo(x, y) => {
                    if figure_open {
                        let _ = sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    sink.BeginFigure(Vector2 { X: x, Y: y }, D2D1_FIGURE_BEGIN_FILLED);
                    figure_open = true;
                }
                PathCmd::LineTo(x, y) => {
                    if figure_open {
                        sink.AddLine(Vector2 { X: x, Y: y });
                    }
                }
                PathCmd::CubicTo { x1, y1, x2, y2, x, y } => {
                    if figure_open {
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                            point1: Vector2 { X: x1, Y: y1 },
                            point2: Vector2 { X: x2, Y: y2 },
                            point3: Vector2 { X: x, Y: y },
                        });
                    }
                }
                PathCmd::Close => {
                    if figure_open {
                        let _ = sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        figure_open = false;
                    }
                }
            }
        }
        if figure_open {
            let _ = sink.EndFigure(D2D1_FIGURE_END_OPEN);
        }
        let _ = sink.Close();
        Some(geom.into())
    }
}

fn build_icon_cache(d2d_factory: &ID2D1Factory1) -> HashMap<IconId, Vec<CachedPrimGeom>> {
    let mut icon_cache = HashMap::with_capacity(IconId::ALL.len());
    for &id in IconId::ALL {
        let mut list = Vec::new();
        for prim in icon_shapes(id) {
            match *prim {
                ShapePrim::Path { d, fill_opacity, stroke_opacity, stroke_width, round } => {
                    if let Some(geom) = build_svg_geometry(d2d_factory, d) {
                        list.push(CachedPrimGeom::Path {
                            geom,
                            fill_opacity,
                            stroke_opacity,
                            stroke_width,
                            round,
                        });
                    }
                }
                ShapePrim::Rect { x, y, w, h, rx, fill_opacity, stroke_opacity, stroke_width } => {
                    list.push(CachedPrimGeom::Rect {
                        x, y, w, h, rx, fill_opacity, stroke_opacity, stroke_width,
                    });
                }
                ShapePrim::Circle { cx, cy, r, fill_opacity, stroke_opacity, stroke_width } => {
                    list.push(CachedPrimGeom::Circle {
                        cx, cy, r, fill_opacity, stroke_opacity, stroke_width,
                    });
                }
            }
        }
        icon_cache.insert(id, list);
    }
    icon_cache
}

/// RAII owner for `HDC` + 32-bit PBGRA `CreateDIBSection`; guarantees zero GDI leaks or double-deletes.
struct GdiDibSurface {
    mem_dc: HDC,
    dib_bmp: HBITMAP,
    old_obj: HGDIOBJ,
    width_px: u32,
    height_px: u32,
}

impl GdiDibSurface {
    fn alloc_dib(mem_dc: HDC, w: u32, h: u32) -> Result<(HBITMAP, HGDIOBJ), String> {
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
        Ok((bmp, old))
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
                Ok((dib_bmp, old_obj)) => Ok(Self {
                    mem_dc,
                    dib_bmp,
                    old_obj,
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
        // Allocate new DIB first so on error the previous valid DIB remains bound safely.
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let new_bmp = unsafe { CreateDIBSection(Some(self.mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }
            .map_err(|e| format!("CreateDIBSection resize failed: {}", e))?;
        unsafe {
            let prev = SelectObject(self.mem_dc, HGDIOBJ(new_bmp.0));
            let _ = prev;
            let _ = DeleteObject(self.dib_bmp.into());
        }
        self.dib_bmp = new_bmp;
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

/// CPU-rasterized Direct2D (`ID2D1DCRenderTarget`) + `UpdateLayeredWindow` renderer.
pub struct Renderer {
    hwnd: HWND,
    surface: GdiDibSurface,
    d2d_factory: ID2D1Factory1,
    dc: ID2D1DCRenderTarget,
    round_stroke: ID2D1StrokeStyle,
    brush: ID2D1SolidColorBrush,
    fonts: FontSystem,
    icon_cache: HashMap<IconId, Vec<CachedPrimGeom>>,
    cached_cover: Option<(String, ID2D1Bitmap)>,
}

impl Renderer {
    pub fn new(hwnd: HWND, width_px: u32, height_px: u32, dpi: u32) -> Result<Self, String> {
        let surface = GdiDibSurface::new(width_px, height_px)?;
        unsafe {
            let d2d_factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(|e| format!("D2D1CreateFactory failed: {}", e))?;

            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi.max(48) as f32,
                dpiY: dpi.max(48) as f32,
                usage: D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let dc = d2d_factory
                .CreateDCRenderTarget(&rt_props)
                .map_err(|e| format!("CreateDCRenderTarget failed: {}", e))?;
            dc.SetDpi(dpi.max(48) as f32, dpi.max(48) as f32);

            let round_stroke = ID2D1Factory::CreateStrokeStyle(
                &d2d_factory,
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    ..Default::default()
                },
                None,
            )
            .map_err(|e| format!("CreateStrokeStyle failed: {}", e))?;

            let brush = dc
                .CreateSolidColorBrush(&rgba(255, 255, 255, 1.0), None)
                .map_err(|e| format!("CreateSolidColorBrush failed: {}", e))?;

            let fonts = FontSystem::new()?;
            let icon_cache = build_icon_cache(&d2d_factory);

            Ok(Self {
                hwnd,
                surface,
                d2d_factory,
                dc,
                round_stroke,
                brush,
                fonts,
                icon_cache,
                cached_cover: None,
            })
        }
    }

    pub fn resize(&mut self, width_px: u32, height_px: u32, dpi: u32) -> Result<(), String> {
        self.surface.resize(width_px, height_px)?;
        unsafe {
            self.dc.SetDpi(dpi.max(48) as f32, dpi.max(48) as f32);
        }
        Ok(())
    }

    fn fill_rr(&self, rect: DipRect, radius: f32, color: D2D1_COLOR_F) {
        unsafe {
            self.brush.SetColor(&color);
            self.dc.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: rect.to_d2d(),
                    radiusX: radius,
                    radiusY: radius,
                },
                &self.brush,
            );
        }
    }

    fn draw_text(
        &self,
        text: &str,
        rect: DipRect,
        size: f32,
        role: FontRole,
        align_x: AlignX,
        center_y: bool,
        color: D2D1_COLOR_F,
    ) {
        let Some(fmt) = self.fonts.create_format(size, role, align_x, center_y) else {
            return;
        };
        let Some(layout) = self.fonts.create_layout(text, &fmt, rect.width(), rect.height()) else {
            return;
        };
        unsafe {
            self.brush.SetColor(&color);
            self.dc.DrawTextLayout(
                Vector2 { X: rect.left, Y: rect.top },
                &layout,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_sf_icon(
        &self,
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
        let s = size_dip / 24.0;
        let xform = Matrix3x2 { M11: s, M12: 0.0, M21: 0.0, M22: s, M31: x_dip, M32: y_dip };
        unsafe {
            let mut prev = Matrix3x2::default();
            self.dc.GetTransform(&mut prev);
            self.dc.SetTransform(&xform);

            for prim in prims {
                match prim {
                    CachedPrimGeom::Path { geom, fill_opacity, stroke_opacity, stroke_width, round } => {
                        if let Some(op) = fill_opacity {
                            self.brush.SetColor(&rgba(r, g, b, op * alpha));
                            self.dc.FillGeometry(geom, &self.brush, None);
                        }
                        if let Some(op) = stroke_opacity {
                            self.brush.SetColor(&rgba(r, g, b, op * alpha));
                            self.dc.DrawGeometry(
                                geom,
                                &self.brush,
                                (*stroke_width).max(0.5),
                                if *round { Some(&self.round_stroke) } else { None },
                            );
                        }
                    }
                    CachedPrimGeom::Rect { x, y, w, h, rx, fill_opacity, stroke_opacity, stroke_width } => {
                        let rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: *x, top: *y, right: *x + *w, bottom: *y + *h },
                            radiusX: *rx,
                            radiusY: *rx,
                        };
                        if let Some(op) = fill_opacity {
                            self.brush.SetColor(&rgba(r, g, b, op * alpha));
                            self.dc.FillRoundedRectangle(&rr, &self.brush);
                        }
                        if let Some(op) = stroke_opacity {
                            self.brush.SetColor(&rgba(r, g, b, op * alpha));
                            self.dc.DrawRoundedRectangle(&rr, &self.brush, (*stroke_width).max(0.5), Some(&self.round_stroke));
                        }
                    }
                    CachedPrimGeom::Circle { cx, cy, r: rad, fill_opacity, stroke_opacity, stroke_width } => {
                        let ell = D2D1_ELLIPSE { point: Vector2 { X: *cx, Y: *cy }, radiusX: *rad, radiusY: *rad };
                        if let Some(op) = fill_opacity {
                            self.brush.SetColor(&rgba(r, g, b, op * alpha));
                            self.dc.FillEllipse(&ell, &self.brush);
                        }
                        if let Some(op) = stroke_opacity {
                            self.brush.SetColor(&rgba(r, g, b, op * alpha));
                            self.dc.DrawEllipse(&ell, &self.brush, (*stroke_width).max(0.5), Some(&self.round_stroke));
                        }
                    }
                }
            }
            self.dc.SetTransform(&prev);
        }
    }

    fn draw_squircle_shell(&self, rect: DipRect, radius: f32) {
        self.fill_rr(rect, radius, rgba(0, 0, 0, 1.0));
        unsafe {
            self.brush.SetColor(&rgba(255, 255, 255, 0.09));
            self.dc.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: rect.to_d2d(), radiusX: radius, radiusY: radius },
                &self.brush,
                1.0,
                None,
            );

            let inset = (radius * 0.55).min(rect.width() * 0.25);
            self.brush.SetColor(&rgba(255, 255, 255, 0.16));
            self.dc.DrawLine(
                Vector2 { X: rect.left + inset, Y: rect.top + 0.75 },
                Vector2 { X: rect.right - inset, Y: rect.top + 0.75 },
                &self.brush,
                0.55,
                Some(&self.round_stroke),
            );
        }
    }

    fn ensure_cover_bitmap(&mut self, key: &str, art: &CoverArt) -> Option<&ID2D1Bitmap> {
        if self.cached_cover.as_ref().is_some_and(|(k, _)| k == key) {
            return self.cached_cover.as_ref().map(|(_, b)| b);
        }
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            let bmp = self
                .dc
                .CreateBitmap(
                    D2D_SIZE_U { width: art.width, height: art.height },
                    Some(art.bgra_premul.as_ptr() as *const _),
                    art.width * 4,
                    &props,
                )
                .ok()?;
            self.cached_cover = Some((key.to_string(), bmp));
            self.cached_cover.as_ref().map(|(_, b)| b)
        }
    }

    fn draw_rounded_cover(&self, bmp: &ID2D1Bitmap, rect: DipRect, radius: f32, alpha: f32) {
        unsafe {
            let sz = bmp.GetSize();
            if sz.width <= 0.0 || sz.height <= 0.0 {
                return;
            }
            let scale = (rect.width() / sz.width).max(rect.height() / sz.height);
            let tx = rect.left + (rect.width() - sz.width * scale) * 0.5;
            let ty = rect.top + (rect.height() - sz.height * scale) * 0.5;
            let bmp_props = D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            };
            let brush_props = D2D1_BRUSH_PROPERTIES {
                opacity: alpha,
                transform: Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: tx, M32: ty },
            };
            if let Ok(bbrush) = self.dc.CreateBitmapBrush(bmp, Some(&bmp_props), Some(&brush_props)) {
                self.dc.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: rect.to_d2d(), radiusX: radius, radiusY: radius },
                    &bbrush,
                );
            }
        }
    }

    fn draw_waveform_bars(&self, x_dip: f32, y_center: f32, playing: bool, now_ms: u64) {
        let heights = if playing {
            let phase = (now_ms as f32) * 0.008;
            [
                4.5 + 3.5 * phase.sin().abs(),
                7.0 + 5.0 * (phase + 1.1).sin().abs(),
                9.5 + 5.5 * (phase + 2.2).sin().abs(),
                6.0 + 4.5 * (phase + 3.1).sin().abs(),
            ]
        } else {
            [4.0, 4.0, 4.0, 4.0]
        };
        // DESIGN_LOCK pink -> violet waveform palette (#FF7EB6 -> #C084FC)
        let colors = [
            rgba(255, 126, 182, 0.90),
            rgba(235, 128, 206, 0.95),
            rgba(213, 130, 232, 1.0),
            rgba(192, 132, 252, 0.90),
        ];
        for i in 0..4 {
            let h = heights[i];
            let bx = x_dip + (i as f32) * 4.5;
            self.fill_rr(DipRect::from_xywh(bx, y_center - h * 0.5, 2.4, h), 1.2, colors[i]);
        }
    }

    fn draw_battery_ring(&self, cx: f32, cy: f32, radius: f32, percent: u8) {
        let (cr, cg, cb) = if percent <= 10 {
            (255, 69, 58)
        } else if percent <= 20 {
            (255, 159, 10)
        } else {
            (52, 199, 89)
        };
        unsafe {
            self.brush.SetColor(&rgba(255, 255, 255, 0.14));
            self.dc.DrawEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: radius, radiusY: radius },
                &self.brush,
                2.5,
                None,
            );
            let frac = (percent.min(100) as f32) / 100.0;
            if frac > 0.01
                && let Ok(geom) = self.d2d_factory.CreatePathGeometry()
                && let Ok(sink) = geom.Open()
            {
                let start = -std::f32::consts::FRAC_PI_2;
                let total = std::f32::consts::TAU * frac.clamp(0.05, 0.999);
                let steps = ((total / 0.2).ceil() as usize).clamp(4, 32);
                sink.BeginFigure(
                    Vector2 { X: cx + radius * start.cos(), Y: cy + radius * start.sin() },
                    D2D1_FIGURE_BEGIN_HOLLOW,
                );
                for s in 1..=steps {
                    let a = start + total * ((s as f32) / (steps as f32));
                    sink.AddLine(Vector2 { X: cx + radius * a.cos(), Y: cy + radius * a.sin() });
                }
                let _ = sink.EndFigure(D2D1_FIGURE_END_OPEN);
                let _ = sink.Close();
                self.brush.SetColor(&rgba(cr, cg, cb, 1.0));
                self.dc.DrawGeometry(&geom, &self.brush, 2.5, Some(&self.round_stroke));
            }
        }
    }

    pub fn render(&mut self, frame: &RenderFrameData<'_>, dst_x_px: i32, dst_y_px: i32) -> Result<(), String> {
        let cover_bmp = if let (key, Some(art)) = (&frame.media.cover_key, &frame.media.cover) {
            self.ensure_cover_bitmap(key, art).cloned()
        } else {
            None
        };

        let bind_rect = RECT {
            left: 0,
            top: 0,
            right: self.surface.width_px as i32,
            bottom: self.surface.height_px as i32,
        };
        unsafe {
            self.dc
                .BindDC(self.surface.mem_dc, &bind_rect)
                .map_err(|e| format!("BindDC failed: {}", e))?;
            self.dc.BeginDraw();
            self.dc.Clear(Some(&rgba(0, 0, 0, 0.0)));
        }

        for rect in &frame.layout.rects {
            self.draw_squircle_shell(*rect, frame.layout.radius_dip);
        }
        self.render_body(frame, cover_bmp.as_ref());

        unsafe {
            self.dc
                .EndDraw(None, None)
                .map_err(|e| format!("EndDraw failed: {}", e))?;
            let _ = GdiFlush();

            let screen_dc = GetDC(None);
            let pt_dst = POINT { x: dst_x_px, y: dst_y_px };
            let pt_src = POINT { x: 0, y: 0 };
            let sz = SIZE { cx: self.surface.width_px as i32, cy: self.surface.height_px as i32 };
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
                Some(self.surface.mem_dc),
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

    fn render_body(&self, frame: &RenderFrameData<'_>, cover_bmp: Option<&ID2D1Bitmap>) {
        match frame.visual_state {
            IslandVisualState::Hidden => {}
            IslandVisualState::Idle if frame.expand_t < 0.05 => self.render_idle(frame),
            IslandVisualState::Compact if frame.expand_t < 0.05 => self.render_compact(frame, cover_bmp),
            IslandVisualState::Split if frame.expand_t < 0.05 => self.render_split(frame, cover_bmp),
            IslandVisualState::VolumeHud if frame.expand_t < 0.05 => self.render_volume_hud(frame),
            _ => {
                let alpha = ((frame.expand_t - 0.4) / 0.6).clamp(0.0, 1.0);
                if alpha > 0.02
                    && let Some(pill) = frame.layout.rects.first()
                    && pill.width() > 300.0
                {
                    self.render_expanded_contents(*pill, frame, cover_bmp, alpha);
                }
            }
        }
    }

    fn render_idle(&self, frame: &RenderFrameData<'_>) {
        let Some(pill) = frame.layout.rects.first() else { return };
        unsafe {
            self.brush.SetColor(&rgba(52, 199, 89, 0.92));
            self.dc.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: pill.left + 16.0, Y: pill.center_y() },
                    radiusX: 3.5,
                    radiusY: 3.5,
                },
                &self.brush,
            );
        }
        let label = if frame.idle_show_clock { frame.clock_hh_mm } else { "Island" };
        self.draw_text(
            label,
            DipRect::from_xywh(pill.left + 24.0, pill.top, pill.width() - 34.0, pill.height()),
            13.0,
            FontRole::SemiBold,
            AlignX::Center,
            true,
            rgba(255, 255, 255, 0.92),
        );
    }

    fn render_compact_media_pill(&self, pill: DipRect, frame: &RenderFrameData<'_>, cover_bmp: Option<&ID2D1Bitmap>) {
        let art_box = DipRect::from_xywh(pill.left + 10.0, pill.top + 7.0, 22.0, 22.0);
        if let Some(bmp) = cover_bmp {
            self.draw_rounded_cover(bmp, art_box, 6.0, 1.0);
        } else {
            self.draw_sf_icon(IconId::Waveform, pill.left + 11.0, pill.top + 9.0, 18.0, 255, 255, 255, 0.9);
        }
        let label = if frame.media.title.is_empty() { "Playing" } else { &frame.media.title };
        self.draw_text(
            label,
            DipRect::from_xywh(pill.left + 38.0, pill.top, pill.width() - 68.0, pill.height()),
            12.5,
            FontRole::Medium,
            AlignX::Leading,
            true,
            rgba(255, 255, 255, 0.95),
        );
        self.draw_waveform_bars(pill.right - 25.0, pill.center_y(), frame.media.is_playing, frame.now_ms);
    }

    fn render_compact(&self, frame: &RenderFrameData<'_>, cover_bmp: Option<&ID2D1Bitmap>) {
        let Some(pill) = frame.layout.rects.first() else { return };
        if !frame.media.title.is_empty() || frame.media.is_playing {
            self.render_compact_media_pill(*pill, frame, cover_bmp);
        } else if matches!(frame.focus.phase, FocusPhase::Running | FocusPhase::Paused | FocusPhase::Completed) {
            self.draw_sf_icon(IconId::Timer, pill.left + 12.0, pill.top + 9.0, 18.0, 255, 159, 10, 1.0);
            self.draw_text(
                &format!("Focus {}", frame.focus.formatted_remaining()),
                DipRect::from_xywh(pill.left + 36.0, pill.top, pill.width() - 50.0, pill.height()),
                13.0,
                FontRole::SemiBold,
                AlignX::Leading,
                true,
                rgba(255, 255, 255, 0.96),
            );
        } else {
            self.draw_sf_icon(IconId::Shelf, pill.left + 12.0, pill.top + 9.0, 18.0, 10, 132, 255, 1.0);
            self.draw_text(
                &format!("Shelf · {} files", frame.shelf.len()),
                DipRect::from_xywh(pill.left + 36.0, pill.top, pill.width() - 50.0, pill.height()),
                13.0,
                FontRole::Medium,
                AlignX::Leading,
                true,
                rgba(255, 255, 255, 0.94),
            );
        }
    }

    fn render_split(&self, frame: &RenderFrameData<'_>, cover_bmp: Option<&ID2D1Bitmap>) {
        if let Some(main_pill) = frame.layout.rects.first() {
            self.render_compact_media_pill(*main_pill, frame, cover_bmp);
        }
        if let Some(badge) = frame.layout.rects.get(1) {
            self.draw_sf_icon(IconId::Timer, badge.left + 8.0, badge.top + 10.0, 15.0, 255, 159, 10, 1.0);
            self.draw_text(
                &frame.focus.formatted_remaining(),
                DipRect::from_xywh(badge.left + 24.0, badge.top, badge.width() - 30.0, badge.height()),
                12.0,
                FontRole::SemiBold,
                AlignX::Center,
                true,
                rgba(255, 255, 255, 0.96),
            );
        }
    }

    fn render_volume_hud(&self, frame: &RenderFrameData<'_>) {
        let Some(pill) = frame.layout.rects.first() else { return };
        let icon = if frame.audio.muted || frame.audio.volume_pct == 0 {
            IconId::VolumeMute
        } else {
            IconId::Volume3
        };
        self.draw_sf_icon(icon, pill.left + 12.0, pill.top + 10.0, 18.0, 255, 255, 255, 0.95);
        let bar_x = pill.left + 38.0;
        let bar_w = pill.width() - 86.0;
        let bar_y = pill.center_y() - 3.0;
        self.fill_rr(DipRect::from_xywh(bar_x, bar_y, bar_w, 6.0), 3.0, rgba(255, 255, 255, 0.16));
        let fill_frac = if frame.audio.muted { 0.0 } else { (frame.audio.volume_pct as f32) / 100.0 };
        if fill_frac > 0.0 {
            self.fill_rr(DipRect::from_xywh(bar_x, bar_y, bar_w * fill_frac, 6.0), 3.0, rgba(255, 255, 255, 0.95));
        }
        self.draw_text(
            &format!("{}%", frame.audio.volume_pct),
            DipRect::from_xywh(pill.right - 44.0, pill.top, 34.0, pill.height()),
            12.0,
            FontRole::SemiBold,
            AlignX::Trailing,
            true,
            rgba(255, 255, 255, 0.92),
        );
    }

    fn render_expanded_contents(
        &self,
        pill: DipRect,
        frame: &RenderFrameData<'_>,
        cover_bmp: Option<&ID2D1Bitmap>,
        alpha: f32,
    ) {
        self.render_expanded_header(frame, alpha);
        let (x0, y0) = (pill.left, pill.top);
        match frame.active_tab {
            IslandTab::NowPlaying => self.render_expanded_media(x0, y0, frame, cover_bmp, alpha),
            IslandTab::Devices => self.render_expanded_devices(x0, y0, frame, alpha),
            IslandTab::Focus => self.render_expanded_focus(x0, y0, frame, alpha),
            IslandTab::Shelf => self.render_expanded_shelf(x0, y0, frame, alpha),
        }
    }

    fn render_expanded_header(&self, frame: &RenderFrameData<'_>, alpha: f32) {
        for r in expanded_hit_regions(HOST_W_DIP, frame.active_tab, frame.shelf.len()) {
            let hovered = frame.hover_target == Some(r.target);
            match r.target {
                HitTarget::Tab(tab) => {
                    let active = tab == frame.active_tab;
                    if active || hovered {
                        self.fill_rr(r.rect, 12.0, rgba(255, 255, 255, if active { 0.16 * alpha } else { 0.08 * alpha }));
                    }
                    let label = match tab {
                        IslandTab::NowPlaying => "Media",
                        IslandTab::Devices => "Devices",
                        IslandTab::Focus => "Focus",
                        IslandTab::Shelf => "Shelf",
                    };
                    self.draw_text(
                        label,
                        r.rect,
                        12.0,
                        if active { FontRole::SemiBold } else { FontRole::Medium },
                        AlignX::Center,
                        true,
                        rgba(255, 255, 255, if active { 0.98 * alpha } else { 0.62 * alpha }),
                    );
                }
                HitTarget::HideOverlay => {
                    if hovered {
                        self.fill_rr(r.rect, 12.0, rgba(255, 255, 255, 0.12 * alpha));
                    }
                    self.draw_sf_icon(IconId::Close, r.rect.left + 4.0, r.rect.top + 4.0, 16.0, 255, 255, 255, 0.72 * alpha);
                }
                HitTarget::Collapse => {
                    if hovered {
                        self.fill_rr(r.rect, 12.0, rgba(255, 255, 255, 0.12 * alpha));
                    }
                    self.draw_sf_icon(IconId::ChevronUp, r.rect.left + 4.0, r.rect.top + 4.0, 16.0, 255, 255, 255, 0.85 * alpha);
                }
                _ => {}
            }
        }
    }

    fn render_expanded_media(
        &self,
        x0: f32,
        y0: f32,
        frame: &RenderFrameData<'_>,
        cover_bmp: Option<&ID2D1Bitmap>,
        alpha: f32,
    ) {
        let art_rect = DipRect::from_xywh(x0 + 18.0, y0 + 48.0, 64.0, 64.0);
        self.fill_rr(art_rect, 14.0, rgba(255, 255, 255, 0.08 * alpha));
        if let Some(bmp) = cover_bmp {
            self.draw_rounded_cover(bmp, art_rect, 14.0, alpha);
        } else {
            self.draw_sf_icon(IconId::Waveform, art_rect.left + 16.0, art_rect.top + 16.0, 32.0, 255, 255, 255, 0.65 * alpha);
        }

        let title = if frame.media.title.is_empty() { "Nothing Playing" } else { &frame.media.title };
        let artist = if frame.media.artist.is_empty() { "Start Spotify, browser, or local media" } else { &frame.media.artist };
        self.draw_text(title, DipRect::from_xywh(x0 + 94.0, y0 + 46.0, 272.0, 22.0), 14.5, FontRole::SemiBold, AlignX::Leading, true, rgba(255, 255, 255, 0.98 * alpha));
        self.draw_text(artist, DipRect::from_xywh(x0 + 94.0, y0 + 67.0, 272.0, 18.0), 12.5, FontRole::Regular, AlignX::Leading, true, rgba(255, 255, 255, 0.62 * alpha));

        let pos_secs = frame.media.effective_position_secs(frame.now_ms);
        let frac = if frame.media.is_live {
            1.0
        } else if frame.media.duration_secs > 0 {
            (pos_secs as f32 / frame.media.duration_secs as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let seek_y = y0 + 99.0;
        self.fill_rr(DipRect::from_xywh(SEEK_X_DIP, seek_y, SEEK_W_DIP, 4.0), 2.0, rgba(255, 255, 255, 0.16 * alpha));
        if frac > 0.0 {
            let fill_c = if frame.media.is_live { rgba(255, 69, 58, 0.92 * alpha) } else { rgba(255, 255, 255, 0.92 * alpha) };
            self.fill_rr(DipRect::from_xywh(SEEK_X_DIP, seek_y, SEEK_W_DIP * frac, 4.0), 2.0, fill_c);
        }
        self.draw_text(&format_duration(pos_secs), DipRect::from_xywh(SEEK_X_DIP, y0 + 106.0, 80.0, 16.0), 11.0, FontRole::Medium, AlignX::Leading, true, rgba(255, 255, 255, 0.56 * alpha));
        let right_lbl = if frame.media.is_live { "LIVE".to_string() } else { format_duration(frame.media.duration_secs) };
        let right_col = if frame.media.is_live { rgba(255, 69, 58, 0.96 * alpha) } else { rgba(255, 255, 255, 0.56 * alpha) };
        self.draw_text(&right_lbl, DipRect::from_xywh(SEEK_X_DIP + SEEK_W_DIP - 80.0, y0 + 106.0, 80.0, 16.0), 11.0, FontRole::SemiBold, AlignX::Trailing, true, right_col);

        if frame.hover_target == Some(HitTarget::PrevTrack) {
            self.fill_rr(DipRect::from_xywh(x0 + 18.0, y0 + 134.0, 34.0, 32.0), 16.0, rgba(255, 255, 255, 0.1 * alpha));
        }
        self.draw_sf_icon(IconId::Prev, x0 + 25.0, y0 + 140.0, 20.0, 255, 255, 255, 0.9 * alpha);

        let play_bg = if frame.hover_target == Some(HitTarget::PlayPause) { 0.22 } else { 0.14 };
        self.fill_rr(DipRect::from_xywh(x0 + 58.0, y0 + 132.0, 38.0, 36.0), 18.0, rgba(255, 255, 255, play_bg * alpha));
        self.draw_sf_icon(if frame.media.is_playing { IconId::Pause } else { IconId::Play }, x0 + 66.0, y0 + 139.0, 22.0, 255, 255, 255, 0.98 * alpha);

        if frame.hover_target == Some(HitTarget::NextTrack) {
            self.fill_rr(DipRect::from_xywh(x0 + 102.0, y0 + 134.0, 34.0, 32.0), 16.0, rgba(255, 255, 255, 0.1 * alpha));
        }
        self.draw_sf_icon(IconId::Next, x0 + 109.0, y0 + 140.0, 20.0, 255, 255, 255, 0.9 * alpha);

        let vol_icon = if frame.audio.muted || frame.audio.volume_pct == 0 { IconId::VolumeMute } else { IconId::Volume3 };
        self.draw_sf_icon(vol_icon, x0 + 163.0, y0 + 140.0, 20.0, 255, 255, 255, 0.85 * alpha);
        self.fill_rr(DipRect::from_xywh(VOL_X_DIP, y0 + 147.0, VOL_W_DIP, 6.0), 3.0, rgba(255, 255, 255, 0.14 * alpha));
        let vf = if frame.audio.muted { 0.0 } else { (frame.audio.volume_pct as f32) / 100.0 };
        if vf > 0.0 {
            self.fill_rr(DipRect::from_xywh(VOL_X_DIP, y0 + 147.0, VOL_W_DIP * vf, 6.0), 3.0, rgba(255, 255, 255, 0.92 * alpha));
        }
    }

    fn render_expanded_devices(&self, x0: f32, y0: f32, frame: &RenderFrameData<'_>, alpha: f32) {
        self.draw_text("Wireless Battery", DipRect::from_xywh(x0 + 18.0, y0 + 42.0, 200.0, 20.0), 12.5, FontRole::SemiBold, AlignX::Leading, true, rgba(255, 255, 255, 0.72 * alpha));
        self.draw_text("Refresh", DipRect::from_xywh(x0 + 312.0, y0 + 42.0, 54.0, 20.0), 11.5, FontRole::Medium, AlignX::Center, true, rgba(10, 132, 255, 0.95 * alpha));

        if frame.batteries.is_empty() {
            self.draw_text("No Bluetooth / Xbox wireless batteries detected", DipRect::from_xywh(x0 + 24.0, y0 + 88.0, 336.0, 44.0), 12.5, FontRole::Regular, AlignX::Center, true, rgba(255, 255, 255, 0.56 * alpha));
            return;
        }
        for (i, dev) in frame.batteries.iter().take(4).enumerate() {
            let col = (i % 2) as f32;
            let row = (i / 2) as f32;
            let card = DipRect::from_xywh(x0 + 18.0 + col * 178.0, y0 + 70.0 + row * 50.0, 170.0, 44.0);
            self.fill_rr(card, 14.0, rgba(255, 255, 255, 0.07 * alpha));
            self.draw_sf_icon(dev.kind.icon(), card.left + 10.0, card.top + 11.0, 22.0, 255, 255, 255, 0.94 * alpha);
            self.draw_text(&dev.name, DipRect::from_xywh(card.left + 38.0, card.top + 5.0, 88.0, 18.0), 11.5, FontRole::Medium, AlignX::Leading, true, rgba(255, 255, 255, 0.94 * alpha));
            self.draw_text(&format!("{}%", dev.percent), DipRect::from_xywh(card.left + 38.0, card.top + 22.0, 60.0, 16.0), 11.0, FontRole::SemiBold, AlignX::Leading, true, rgba(255, 255, 255, 0.62 * alpha));
            self.draw_battery_ring(card.right - 20.0, card.center_y(), 10.5, dev.percent);
        }
    }

    fn render_expanded_focus(&self, x0: f32, y0: f32, frame: &RenderFrameData<'_>, alpha: f32) {
        self.draw_text(&frame.focus.formatted_remaining(), DipRect::from_xywh(x0 + 20.0, y0 + 54.0, 150.0, 56.0), 42.0, FontRole::SemiBold, AlignX::Center, true, rgba(255, 255, 255, 0.98 * alpha));
        let phase_txt = match frame.focus.phase {
            FocusPhase::Idle => "Ready",
            FocusPhase::Running => "Focus Active",
            FocusPhase::Paused => "Paused",
            FocusPhase::Completed => "Complete!",
        };
        self.draw_text(phase_txt, DipRect::from_xywh(x0 + 20.0, y0 + 114.0, 150.0, 20.0), 12.0, FontRole::Medium, AlignX::Center, true, rgba(255, 159, 10, 0.95 * alpha));

        for (i, &mins) in [5u32, 15, 25, 45].iter().enumerate() {
            let chip = DipRect::from_xywh(x0 + 180.0 + (i as f32) * 47.0, y0 + 52.0, 42.0, 28.0);
            let active = frame.focus.duration_secs == mins * 60;
            self.fill_rr(chip, 12.0, rgba(255, 255, 255, if active { 0.2 * alpha } else { 0.08 * alpha }));
            self.draw_text(&format!("{mins}m"), chip, 12.0, FontRole::SemiBold, AlignX::Center, true, rgba(255, 255, 255, 0.95 * alpha));
        }

        let btn_toggle = DipRect::from_xywh(x0 + 180.0, y0 + 100.0, 112.0, 36.0);
        self.fill_rr(btn_toggle, 16.0, rgba(255, 159, 10, 0.88 * alpha));
        let tlabel = match frame.focus.phase {
            FocusPhase::Running => "Pause",
            FocusPhase::Paused => "Resume",
            _ => "Start",
        };
        self.draw_text(tlabel, btn_toggle, 13.0, FontRole::SemiBold, AlignX::Center, true, rgba(0, 0, 0, 0.96 * alpha));

        let btn_reset = DipRect::from_xywh(x0 + 298.0, y0 + 100.0, 68.0, 36.0);
        self.fill_rr(btn_reset, 16.0, rgba(255, 255, 255, 0.1 * alpha));
        self.draw_text("Reset", btn_reset, 12.5, FontRole::Medium, AlignX::Center, true, rgba(255, 255, 255, 0.9 * alpha));
    }

    fn render_expanded_shelf(&self, x0: f32, y0: f32, frame: &RenderFrameData<'_>, alpha: f32) {
        self.draw_text(&format!("File Shelf ({})", frame.shelf.len()), DipRect::from_xywh(x0 + 18.0, y0 + 42.0, 200.0, 20.0), 12.5, FontRole::SemiBold, AlignX::Leading, true, rgba(255, 255, 255, 0.72 * alpha));
        if !frame.shelf.is_empty() {
            self.draw_text("Clear", DipRect::from_xywh(x0 + 312.0, y0 + 42.0, 54.0, 20.0), 11.5, FontRole::Medium, AlignX::Center, true, rgba(255, 69, 58, 0.9 * alpha));
        }
        if frame.shelf.is_empty() {
            self.draw_sf_icon(IconId::Shelf, x0 + 178.0, y0 + 78.0, 28.0, 255, 255, 255, 0.45 * alpha);
            self.draw_text("Drag & drop files onto the pill to stash", DipRect::from_xywh(x0 + 24.0, y0 + 114.0, 336.0, 26.0), 12.5, FontRole::Regular, AlignX::Center, true, rgba(255, 255, 255, 0.56 * alpha));
            return;
        }
        for (i, item) in frame.shelf.iter().take(4).enumerate() {
            let ry = y0 + 66.0 + (i as f32) * 26.0;
            let row = DipRect::from_xywh(x0 + 18.0, ry, 316.0, 22.0);
            self.fill_rr(row, 9.0, rgba(255, 255, 255, 0.06 * alpha));
            self.draw_text(&item.display_name, DipRect::from_xywh(row.left + 8.0, row.top, 224.0, 22.0), 12.0, FontRole::Medium, AlignX::Leading, true, rgba(255, 255, 255, 0.94 * alpha));
            self.draw_text(&item.size_label, DipRect::from_xywh(row.left + 236.0, row.top, 72.0, 22.0), 11.0, FontRole::Regular, AlignX::Trailing, true, rgba(255, 255, 255, 0.55 * alpha));
            self.draw_sf_icon(IconId::Close, x0 + 345.0, ry + 3.0, 15.0, 255, 255, 255, 0.65 * alpha);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_split_and_expanded_layout_geometry() {
        let idle = compute_pill_layout(IslandVisualState::Idle, 0.0, 0.0, HOST_W_DIP);
        assert_eq!(idle.rects.len(), 1);
        assert!((idle.rects[0].width() - 124.0).abs() < 0.5);
        assert!((idle.rects[0].height() - 34.0).abs() < 0.5);

        let split = compute_pill_layout(IslandVisualState::Split, 0.0, 1.0, HOST_W_DIP);
        assert_eq!(split.rects.len(), 2);
        let gap = split.rects[1].left - split.rects[0].right;
        assert!((gap - SPLIT_GAP_DIP).abs() < 0.1, "expected 12 DIP gap, got {}", gap);

        let exp = compute_pill_layout(IslandVisualState::Expanded, 1.0, 0.0, HOST_W_DIP);
        assert_eq!(exp.rects.len(), 1);
        assert!((exp.rects[0].width() - EXPANDED_W_DIP).abs() < 0.5);
        assert!((exp.rects[0].height() - EXPANDED_H_DIP).abs() < 0.5);
        assert!((exp.radius_dip - 38.0).abs() < 0.5);
    }

    #[test]
    fn expanded_hit_regions_fit_squircle_and_never_overlap() {
        let pill = compute_pill_layout(IslandVisualState::Expanded, 1.0, 0.0, HOST_W_DIP).rects[0];
        for (tab, count) in [
            (IslandTab::NowPlaying, 0),
            (IslandTab::Devices, 0),
            (IslandTab::Focus, 0),
            (IslandTab::Shelf, 4),
        ] {
            let regions = expanded_hit_regions(HOST_W_DIP, tab, count);
            assert!(!regions.is_empty());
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
}
