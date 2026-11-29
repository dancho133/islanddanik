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
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT,
    D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_CAP_STYLE_ROUND, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_INTERPOLATION_MODE_LINEAR,
    D2D1_LINE_JOIN_ROUND, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES, D2D1CreateFactory,
    ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext, ID2D1Factory, ID2D1Factory1,
    ID2D1PathGeometry, ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2,
    IDXGISurface, IDXGISwapChain1,
};
use windows::core::Interface;
use windows_numerics::{Matrix3x2, Vector2};

pub const HOST_W_DIP: f32 = 460.0;
pub const HOST_H_DIP: f32 = 240.0;
pub const TOP_MARGIN_DIP: f32 = 6.0;
pub const SPLIT_GAP_DIP: f32 = 12.0;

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
    let top = 12.0_f32;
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

    let w = lerp(base_w.max(124.0), 384.0, t_exp);
    let h = lerp(base_h.max(34.0), 186.0, t_exp);
    let r = lerp(base_r.max(17.0), 38.0, t_exp).clamp(16.0, 42.0);
    let x = (host_w_dip - w) * 0.5;
    PillLayout {
        rects: vec![DipRect::from_xywh(x, top, w, h)],
        radius_dip: r,
    }
}

/// Computes non-overlapping hit-test boxes inside the Expanded (`384x186` DIP) squircle.
pub fn expanded_hit_regions(host_w_dip: f32, tab: IslandTab, shelf_count: usize) -> Vec<HitRegion> {
    let x0 = (host_w_dip - 384.0) * 0.5;
    let y0 = 12.0;
    let mut regions = Vec::new();

    let tab_defs = [
        (IslandTab::NowPlaying, 18.0, 56.0),
        (IslandTab::Devices, 78.0, 64.0),
        (IslandTab::Focus, 146.0, 56.0),
        (IslandTab::Shelf, 206.0, 54.0),
    ];
    for (t, ox, w) in tab_defs {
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
                rect: DipRect::from_xywh(x0 + 94.0, y0 + 92.0, 272.0, 18.0),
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
                rect: DipRect::from_xywh(x0 + 194.0, y0 + 136.0, 172.0, 28.0),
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
            let presets = [5u32, 15, 25, 45];
            for (i, &mins) in presets.iter().enumerate() {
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
            let shown = shelf_count.min(4);
            for i in 0..shown {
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
        let mut figure_filled = true;

        for cmd in cmds {
            match cmd {
                PathCmd::MoveTo(x, y) => {
                    if figure_open {
                        let _ = sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    figure_filled = true;
                    sink.BeginFigure(
                        Vector2 { X: x, Y: y },
                        D2D1_FIGURE_BEGIN_FILLED,
                    );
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
                        let _ = figure_filled;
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

pub struct Renderer {
    _d3d_device: ID3D11Device,
    d2d_factory: ID2D1Factory1,
    _d2d_device: ID2D1Device,
    dc: ID2D1DeviceContext,
    swap_chain: IDXGISwapChain1,
    target_bitmap: Option<ID2D1Bitmap1>,
    dcomp_device: IDCompositionDevice,
    _dcomp_target: IDCompositionTarget,
    _dcomp_visual: IDCompositionVisual,
    round_stroke: ID2D1StrokeStyle,
    brush: ID2D1SolidColorBrush,
    fonts: FontSystem,
    icon_cache: HashMap<IconId, Vec<CachedPrimGeom>>,
    cached_cover: Option<(String, ID2D1Bitmap1)>,
    dpi: f32,
}

impl Renderer {
    pub fn new(hwnd: HWND, width_px: u32, height_px: u32, dpi: u32) -> Result<Self, String> {
        unsafe {
            let mut d3d_dev: Option<ID3D11Device> = None;
            let levels = [D3D_FEATURE_LEVEL_11_0];
            let hr_hw = D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut d3d_dev),
                None,
                None,
            );
            if hr_hw.is_err() {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    Default::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut d3d_dev),
                    None,
                    None,
                )
                .map_err(|e| format!("D3D11CreateDevice failed: {}", e))?;
            }
            let d3d_device = d3d_dev.ok_or("D3D11 device is None")?;
            let dxgi_device: IDXGIDevice = d3d_device
                .cast()
                .map_err(|e| format!("cast IDXGIDevice failed: {}", e))?;
            let dxgi_factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))
                .map_err(|e| format!("CreateDXGIFactory2 failed: {}", e))?;

            let sc_desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: width_px.max(1),
                Height: height_px.max(1),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: Default::default(),
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: 0,
            };
            let swap_chain = dxgi_factory
                .CreateSwapChainForComposition(&dxgi_device, &sc_desc, None)
                .map_err(|e| format!("CreateSwapChainForComposition failed: {}", e))?;

            let d2d_factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(|e| format!("D2D1CreateFactory failed: {}", e))?;
            let d2d_device = d2d_factory
                .CreateDevice(&dxgi_device)
                .map_err(|e| format!("ID2D1Factory1::CreateDevice failed: {}", e))?;
            let dc = d2d_device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .map_err(|e| format!("CreateDeviceContext failed: {}", e))?;

            let dcomp_device: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)
                .map_err(|e| format!("DCompositionCreateDevice failed: {}", e))?;
            let dcomp_target = dcomp_device
                .CreateTargetForHwnd(hwnd, true)
                .map_err(|e| format!("CreateTargetForHwnd failed: {}", e))?;
            let dcomp_visual = dcomp_device
                .CreateVisual()
                .map_err(|e| format!("CreateVisual failed: {}", e))?;
            dcomp_visual
                .SetContent(&swap_chain)
                .map_err(|e| format!("Visual::SetContent failed: {}", e))?;
            dcomp_target
                .SetRoot(&dcomp_visual)
                .map_err(|e| format!("Target::SetRoot failed: {}", e))?;
            dcomp_device
                .Commit()
                .map_err(|e| format!("DComposition::Commit failed: {}", e))?;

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

            let mut icon_cache = HashMap::with_capacity(IconId::ALL.len());
            for &id in IconId::ALL {
                let mut list = Vec::new();
                for prim in icon_shapes(id) {
                    match *prim {
                        ShapePrim::Path {
                            d,
                            fill_opacity,
                            stroke_opacity,
                            stroke_width,
                            round,
                        } => {
                            if let Some(geom) = build_svg_geometry(&d2d_factory, d) {
                                list.push(CachedPrimGeom::Path {
                                    geom,
                                    fill_opacity,
                                    stroke_opacity,
                                    stroke_width,
                                    round,
                                });
                            }
                        }
                        ShapePrim::Rect {
                            x,
                            y,
                            w,
                            h,
                            rx,
                            fill_opacity,
                            stroke_opacity,
                            stroke_width,
                        } => list.push(CachedPrimGeom::Rect {
                            x,
                            y,
                            w,
                            h,
                            rx,
                            fill_opacity,
                            stroke_opacity,
                            stroke_width,
                        }),
                        ShapePrim::Circle {
                            cx,
                            cy,
                            r,
                            fill_opacity,
                            stroke_opacity,
                            stroke_width,
                        } => list.push(CachedPrimGeom::Circle {
                            cx,
                            cy,
                            r,
                            fill_opacity,
                            stroke_opacity,
                            stroke_width,
                        }),
                    }
                }
                icon_cache.insert(id, list);
            }

            let mut renderer = Self {
                _d3d_device: d3d_device,
                d2d_factory,
                _d2d_device: d2d_device,
                dc,
                swap_chain,
                target_bitmap: None,
                dcomp_device,
                _dcomp_target: dcomp_target,
                _dcomp_visual: dcomp_visual,
                round_stroke,
                brush,
                fonts,
                icon_cache,
                cached_cover: None,
                dpi: dpi.max(48) as f32,
            };
            renderer.bind_swapchain_target()?;
            Ok(renderer)
        }
    }

    fn bind_swapchain_target(&mut self) -> Result<(), String> {
        unsafe {
            self.dc.SetTarget(None);
            self.target_bitmap = None;
            let surface: IDXGISurface = self
                .swap_chain
                .GetBuffer(0)
                .map_err(|e| format!("GetBuffer(0) failed: {}", e))?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: self.dpi,
                dpiY: self.dpi,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let bmp = self
                .dc
                .CreateBitmapFromDxgiSurface(&surface, Some(&props))
                .map_err(|e| format!("CreateBitmapFromDxgiSurface failed: {}", e))?;
            self.dc.SetDpi(self.dpi, self.dpi);
            self.dc.SetTarget(&bmp);
            self.target_bitmap = Some(bmp);
            Ok(())
        }
    }

    pub fn resize(&mut self, width_px: u32, height_px: u32, dpi: u32) -> Result<(), String> {
        self.dpi = dpi.max(48) as f32;
        unsafe {
            self.dc.SetTarget(None);
            self.target_bitmap = None;
            self.swap_chain
                .ResizeBuffers(
                    2,
                    width_px.max(1),
                    height_px.max(1),
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    Default::default(),
                )
                .map_err(|e| format!("ResizeBuffers failed: {}", e))?;
        }
        self.bind_swapchain_target()
    }

    fn set_color(&self, c: D2D1_COLOR_F) {
        unsafe {
            self.brush.SetColor(&c);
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
        self.set_color(color);
        unsafe {
            self.dc.DrawTextLayout(
                Vector2 {
                    X: rect.left,
                    Y: rect.top,
                },
                &layout,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
    }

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
        let xform = Matrix3x2 {
            M11: s,
            M12: 0.0,
            M21: 0.0,
            M22: s,
            M31: x_dip,
            M32: y_dip,
        };
        unsafe {
            let mut prev = Matrix3x2::default();
            self.dc.GetTransform(&mut prev);
            self.dc.SetTransform(&xform);

            for prim in prims {
                match prim {
                    CachedPrimGeom::Path {
                        geom,
                        fill_opacity,
                        stroke_opacity,
                        stroke_width,
                        round,
                    } => {
                        if let Some(op) = fill_opacity {
                            self.set_color(rgba(r, g, b, op * alpha));
                            self.dc.FillGeometry(geom, &self.brush, None);
                        }
                        if let Some(op) = stroke_opacity {
                            self.set_color(rgba(r, g, b, op * alpha));
                            self.dc.DrawGeometry(
                                geom,
                                &self.brush,
                                (*stroke_width).max(0.5),
                                if *round { Some(&self.round_stroke) } else { None },
                            );
                        }
                    }
                    CachedPrimGeom::Rect {
                        x,
                        y,
                        w,
                        h,
                        rx,
                        fill_opacity,
                        stroke_opacity,
                        stroke_width,
                    } => {
                        let rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: *x,
                                top: *y,
                                right: *x + *w,
                                bottom: *y + *h,
                            },
                            radiusX: *rx,
                            radiusY: *rx,
                        };
                        if let Some(op) = fill_opacity {
                            self.set_color(rgba(r, g, b, op * alpha));
                            self.dc.FillRoundedRectangle(&rr, &self.brush);
                        }
                        if let Some(op) = stroke_opacity {
                            self.set_color(rgba(r, g, b, op * alpha));
                            self.dc.DrawRoundedRectangle(
                                &rr,
                                &self.brush,
                                (*stroke_width).max(0.5),
                                Some(&self.round_stroke),
                            );
                        }
                    }
                    CachedPrimGeom::Circle {
                        cx,
                        cy,
                        r: rad,
                        fill_opacity,
                        stroke_opacity,
                        stroke_width,
                    } => {
                        let ell = D2D1_ELLIPSE {
                            point: Vector2 { X: *cx, Y: *cy },
                            radiusX: *rad,
                            radiusY: *rad,
                        };
                        if let Some(op) = fill_opacity {
                            self.set_color(rgba(r, g, b, op * alpha));
                            self.dc.FillEllipse(&ell, &self.brush);
                        }
                        if let Some(op) = stroke_opacity {
                            self.set_color(rgba(r, g, b, op * alpha));
                            self.dc.DrawEllipse(
                                &ell,
                                &self.brush,
                                (*stroke_width).max(0.5),
                                Some(&self.round_stroke),
                            );
                        }
                    }
                }
            }
            self.dc.SetTransform(&prev);
        }
    }

    fn draw_squircle_shell(&self, rect: DipRect, radius: f32) {
        let rr = D2D1_ROUNDED_RECT {
            rect: rect.to_d2d(),
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            // Pure #000000 body + 1px crisp outer hairline rgba(255,255,255,0.09)
            self.set_color(rgba(0, 0, 0, 1.0));
            self.dc.FillRoundedRectangle(&rr, &self.brush);
            self.set_color(rgba(255, 255, 255, 0.09));
            self.dc.DrawRoundedRectangle(&rr, &self.brush, 1.0, None);

            // Top specular highlight ~0.5px rgba(255,255,255,0.16)
            let inset = (radius * 0.55).min(rect.width() * 0.25);
            self.set_color(rgba(255, 255, 255, 0.16));
            self.dc.DrawLine(
                Vector2 {
                    X: rect.left + inset,
                    Y: rect.top + 0.75,
                },
                Vector2 {
                    X: rect.right - inset,
                    Y: rect.top + 0.75,
                },
                &self.brush,
                0.65,
                Some(&self.round_stroke),
            );
        }
    }

    fn ensure_cover_bitmap(&mut self, key: &str, art: &CoverArt) -> Option<&ID2D1Bitmap1> {
        if self
            .cached_cover
            .as_ref()
            .is_some_and(|(cached_key, _)| cached_key == key)
        {
            return self.cached_cover.as_ref().map(|(_, b)| b);
        }
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let bmp = self
                .dc
                .CreateBitmap(
                    D2D_SIZE_U {
                        width: art.width,
                        height: art.height,
                    },
                    Some(art.bgra_premul.as_ptr() as *const _),
                    art.width * 4,
                    &props,
                )
                .ok()?;
            self.cached_cover = Some((key.to_string(), bmp));
            self.cached_cover.as_ref().map(|(_, b)| b)
        }
    }

    fn draw_waveform_bars(&self, x_dip: f32, y_center: f32, playing: bool, now_ms: u64) {
        let heights = if playing {
            let phase = (now_ms as f32) * 0.008;
            [
                4.5 + 3.5 * (phase).sin().abs(),
                7.0 + 5.0 * (phase + 1.1).sin().abs(),
                9.5 + 5.5 * (phase + 2.2).sin().abs(),
                6.0 + 4.5 * (phase + 3.1).sin().abs(),
            ]
        } else {
            [4.0, 4.0, 4.0, 4.0]
        };
        let colors = [
            rgba(52, 199, 89, 0.75),
            rgba(52, 199, 89, 0.95),
            rgba(90, 225, 128, 1.0),
            rgba(52, 199, 89, 0.75),
        ];
        unsafe {
            for i in 0..4 {
                let h = heights[i];
                let bx = x_dip + (i as f32) * 4.5;
                self.set_color(colors[i]);
                self.dc.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: bx,
                            top: y_center - h * 0.5,
                            right: bx + 2.4,
                            bottom: y_center + h * 0.5,
                        },
                        radiusX: 1.2,
                        radiusY: 1.2,
                    },
                    &self.brush,
                );
            }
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
            self.set_color(rgba(255, 255, 255, 0.14));
            self.dc.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: radius,
                    radiusY: radius,
                },
                &self.brush,
                2.5,
                None,
            );
            let frac = (percent.min(100) as f32) / 100.0;
            if frac > 0.01 {
                if let Ok(geom) = self.d2d_factory.CreatePathGeometry()
                    && let Ok(sink) = geom.Open()
                {
                    let start = -std::f32::consts::FRAC_PI_2;
                    let total = std::f32::consts::TAU * frac.min(0.999);
                    let steps = ((total / 0.2).ceil() as usize).clamp(4, 32);
                    let sx = cx + radius * start.cos();
                    let sy = cy + radius * start.sin();
                    sink.BeginFigure(Vector2 { X: sx, Y: sy }, D2D1_FIGURE_BEGIN_HOLLOW);
                    for s in 1..=steps {
                        let a = start + total * ((s as f32) / (steps as f32));
                        sink.AddLine(Vector2 {
                            X: cx + radius * a.cos(),
                            Y: cy + radius * a.sin(),
                        });
                    }
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    let _ = sink.Close();
                    self.set_color(rgba(cr, cg, cb, 1.0));
                    self.dc.DrawGeometry(&geom, &self.brush, 2.5, Some(&self.round_stroke));
                }
            }
        }
    }

    pub fn render(&mut self, frame: &RenderFrameData<'_>) -> Result<(), String> {
        let cover_bmp_opt = if let (key, Some(art)) = (&frame.media.cover_key, &frame.media.cover) {
            self.ensure_cover_bitmap(key, art).cloned()
        } else {
            None
        };

        unsafe {
            self.dc.BeginDraw();
            self.dc.Clear(Some(&rgba(0, 0, 0, 0.0)));

            for rect in &frame.layout.rects {
                self.draw_squircle_shell(*rect, frame.layout.radius_dip);
            }

            match frame.visual_state {
                IslandVisualState::Hidden => {}
                IslandVisualState::Idle if frame.expand_t < 0.05 => {
                    if let Some(pill) = frame.layout.rects.first() {
                        // Subtle emerald status dot + crisp Apple-style HH:MM clock
                        self.set_color(rgba(52, 199, 89, 0.92));
                        self.dc.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: Vector2 {
                                    X: pill.left + 16.0,
                                    Y: pill.center_y(),
                                },
                                radiusX: 3.5,
                                radiusY: 3.5,
                            },
                            &self.brush,
                        );
                        let label = if frame.idle_show_clock {
                            frame.clock_hh_mm
                        } else {
                            "Island"
                        };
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
                }
                IslandVisualState::Compact if frame.expand_t < 0.05 => {
                    if let Some(pill) = frame.layout.rects.first() {
                        if !frame.media.title.is_empty() || frame.media.is_playing {
                            let art_box = DipRect::from_xywh(pill.left + 7.0, pill.top + 7.0, 22.0, 22.0);
                            if let Some(ref bmp) = cover_bmp_opt {
                                self.dc.DrawBitmap(
                                    bmp,
                                    Some(&art_box.to_d2d()),
                                    1.0,
                                    D2D1_INTERPOLATION_MODE_LINEAR,
                                    None,
                                    None,
                                );
                            } else {
                                self.draw_sf_icon(IconId::Waveform, pill.left + 9.0, pill.top + 9.0, 18.0, 255, 255, 255, 0.9);
                            }
                            let label = if frame.media.title.is_empty() {
                                "Playing"
                            } else {
                                &frame.media.title
                            };
                            self.draw_text(
                                label,
                                DipRect::from_xywh(pill.left + 35.0, pill.top, pill.width() - 66.0, pill.height()),
                                12.5,
                                FontRole::Medium,
                                AlignX::Leading,
                                true,
                                rgba(255, 255, 255, 0.95),
                            );
                            self.draw_waveform_bars(pill.right - 26.0, pill.center_y(), frame.media.is_playing, frame.now_ms);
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
                            let count_txt = format!("Shelf · {} files", frame.shelf.len());
                            self.draw_text(
                                &count_txt,
                                DipRect::from_xywh(pill.left + 36.0, pill.top, pill.width() - 50.0, pill.height()),
                                13.0,
                                FontRole::Medium,
                                AlignX::Leading,
                                true,
                                rgba(255, 255, 255, 0.94),
                            );
                        }
                    }
                }
                IslandVisualState::Split if frame.expand_t < 0.05 => {
                    if let Some(main_pill) = frame.layout.rects.first() {
                        if let Some(ref bmp) = cover_bmp_opt {
                            let art_box = DipRect::from_xywh(main_pill.left + 7.0, main_pill.top + 7.0, 22.0, 22.0);
                            self.dc.DrawBitmap(
                                bmp,
                                Some(&art_box.to_d2d()),
                                1.0,
                                D2D1_INTERPOLATION_MODE_LINEAR,
                                None,
                                None,
                            );
                        } else {
                            self.draw_sf_icon(IconId::Waveform, main_pill.left + 9.0, main_pill.top + 9.0, 18.0, 255, 255, 255, 0.9);
                        }
                        let title = if frame.media.title.is_empty() { "Media" } else { &frame.media.title };
                        self.draw_text(
                            title,
                            DipRect::from_xywh(main_pill.left + 34.0, main_pill.top, main_pill.width() - 62.0, main_pill.height()),
                            12.5,
                            FontRole::Medium,
                            AlignX::Leading,
                            true,
                            rgba(255, 255, 255, 0.95),
                        );
                        self.draw_waveform_bars(main_pill.right - 24.0, main_pill.center_y(), frame.media.is_playing, frame.now_ms);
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
                IslandVisualState::VolumeHud if frame.expand_t < 0.05 => {
                    if let Some(pill) = frame.layout.rects.first() {
                        let icon = if frame.audio.muted || frame.audio.volume_pct == 0 {
                            IconId::VolumeMute
                        } else {
                            IconId::Volume3
                        };
                        self.draw_sf_icon(icon, pill.left + 12.0, pill.top + 10.0, 18.0, 255, 255, 255, 0.95);
                        let bar_x = pill.left + 38.0;
                        let bar_w = pill.width() - 86.0;
                        let bar_y = pill.center_y() - 3.0;
                        self.set_color(rgba(255, 255, 255, 0.16));
                        self.dc.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: bar_x, top: bar_y, right: bar_x + bar_w, bottom: bar_y + 6.0 },
                                radiusX: 3.0,
                                radiusY: 3.0,
                            },
                            &self.brush,
                        );
                        let fill_frac = if frame.audio.muted { 0.0 } else { (frame.audio.volume_pct as f32) / 100.0 };
                        if fill_frac > 0.0 {
                            self.set_color(rgba(255, 255, 255, 0.95));
                            self.dc.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F { left: bar_x, top: bar_y, right: bar_x + bar_w * fill_frac, bottom: bar_y + 6.0 },
                                    radiusX: 3.0,
                                    radiusY: 3.0,
                                },
                                &self.brush,
                            );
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
                }
                _ => {
                    // Expanded squircle or mid-expand transition (fade interior gently as expand_t > 0.45)
                    let content_alpha = ((frame.expand_t - 0.4) / 0.6).clamp(0.0, 1.0);
                    if content_alpha > 0.02
                        && let Some(pill) = frame.layout.rects.first()
                        && pill.width() > 300.0
                    {
                        self.render_expanded_contents(*pill, frame, cover_bmp_opt.as_ref(), content_alpha);
                    }
                }
            }

            let _ = self.dc.EndDraw(None, None);
            let _ = self.swap_chain.Present(1, Default::default());
            let _ = self.dcomp_device.Commit();
        }
        Ok(())
    }

    unsafe fn render_expanded_contents(
        &self,
        pill: DipRect,
        frame: &RenderFrameData<'_>,
        cover_bmp: Option<&ID2D1Bitmap1>,
        alpha: f32,
    ) {
        let regions = expanded_hit_regions(HOST_W_DIP, frame.active_tab, frame.shelf.len());

        // Top tabs + hide/collapse chrome
        for r in &regions {
            let hovered = frame.hover_target == Some(r.target);
            match r.target {
                HitTarget::Tab(tab) => {
                    let active = tab == frame.active_tab;
                    if active || hovered {
                        self.set_color(rgba(255, 255, 255, if active { 0.16 * alpha } else { 0.08 * alpha }));
                        unsafe {
                            self.dc.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: r.rect.to_d2d(),
                                    radiusX: 12.0,
                                    radiusY: 12.0,
                                },
                                &self.brush,
                            );
                        }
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
                        self.set_color(rgba(255, 255, 255, 0.12 * alpha));
                        unsafe {
                            self.dc.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT { rect: r.rect.to_d2d(), radiusX: 12.0, radiusY: 12.0 },
                                &self.brush,
                            );
                        }
                    }
                    self.draw_sf_icon(IconId::Close, r.rect.left + 4.0, r.rect.top + 4.0, 16.0, 255, 255, 255, 0.72 * alpha);
                }
                HitTarget::Collapse => {
                    if hovered {
                        self.set_color(rgba(255, 255, 255, 0.12 * alpha));
                        unsafe {
                            self.dc.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT { rect: r.rect.to_d2d(), radiusX: 12.0, radiusY: 12.0 },
                                &self.brush,
                            );
                        }
                    }
                    self.draw_sf_icon(IconId::ChevronUp, r.rect.left + 4.0, r.rect.top + 4.0, 16.0, 255, 255, 255, 0.85 * alpha);
                }
                _ => {}
            }
        }

        let x0 = pill.left;
        let y0 = pill.top;

        match frame.active_tab {
            IslandTab::NowPlaying => {
                // Album artwork tile (64x64 DIP)
                let art_rect = DipRect::from_xywh(x0 + 18.0, y0 + 48.0, 64.0, 64.0);
                unsafe {
                    self.set_color(rgba(255, 255, 255, 0.08 * alpha));
                    self.dc.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: art_rect.to_d2d(), radiusX: 14.0, radiusY: 14.0 },
                        &self.brush,
                    );
                    if let Some(bmp) = cover_bmp {
                        self.dc.DrawBitmap(
                            bmp,
                            Some(&art_rect.to_d2d()),
                            alpha,
                            D2D1_INTERPOLATION_MODE_LINEAR,
                            None,
                            None,
                        );
                    } else {
                        self.draw_sf_icon(IconId::Waveform, art_rect.left + 16.0, art_rect.top + 16.0, 32.0, 255, 255, 255, 0.65 * alpha);
                    }
                }

                let title = if frame.media.title.is_empty() {
                    "Nothing Playing"
                } else {
                    &frame.media.title
                };
                let artist = if frame.media.artist.is_empty() {
                    "Start Spotify, browser, or local media"
                } else {
                    &frame.media.artist
                };
                self.draw_text(
                    title,
                    DipRect::from_xywh(x0 + 94.0, y0 + 46.0, 272.0, 22.0),
                    14.5,
                    FontRole::SemiBold,
                    AlignX::Leading,
                    true,
                    rgba(255, 255, 255, 0.98 * alpha),
                );
                self.draw_text(
                    artist,
                    DipRect::from_xywh(x0 + 94.0, y0 + 67.0, 272.0, 18.0),
                    12.5,
                    FontRole::Regular,
                    AlignX::Leading,
                    true,
                    rgba(255, 255, 255, 0.62 * alpha),
                );

                // Seek progress bar
                let seek_x = x0 + 94.0;
                let seek_w = 272.0;
                let seek_y = y0 + 99.0;
                let pos_secs = frame.media.effective_position_secs(frame.now_ms);
                let frac = if frame.media.is_live {
                    1.0
                } else if frame.media.duration_secs > 0 {
                    (pos_secs as f32 / frame.media.duration_secs as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                unsafe {
                    self.set_color(rgba(255, 255, 255, 0.16 * alpha));
                    self.dc.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: seek_x, top: seek_y, right: seek_x + seek_w, bottom: seek_y + 4.0 },
                            radiusX: 2.0,
                            radiusY: 2.0,
                        },
                        &self.brush,
                    );
                    if frac > 0.0 {
                        self.set_color(if frame.media.is_live {
                            rgba(255, 69, 58, 0.92 * alpha)
                        } else {
                            rgba(255, 255, 255, 0.92 * alpha)
                        });
                        self.dc.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: seek_x, top: seek_y, right: seek_x + seek_w * frac, bottom: seek_y + 4.0 },
                                radiusX: 2.0,
                                radiusY: 2.0,
                            },
                            &self.brush,
                        );
                    }
                }
                self.draw_text(
                    &format_duration(pos_secs),
                    DipRect::from_xywh(seek_x, y0 + 106.0, 80.0, 16.0),
                    11.0,
                    FontRole::Medium,
                    AlignX::Leading,
                    true,
                    rgba(255, 255, 255, 0.56 * alpha),
                );
                let right_lbl = if frame.media.is_live {
                    "LIVE".to_string()
                } else {
                    format_duration(frame.media.duration_secs)
                };
                self.draw_text(
                    &right_lbl,
                    DipRect::from_xywh(seek_x + seek_w - 80.0, y0 + 106.0, 80.0, 16.0),
                    11.0,
                    FontRole::SemiBold,
                    AlignX::Trailing,
                    true,
                    if frame.media.is_live {
                        rgba(255, 69, 58, 0.96 * alpha)
                    } else {
                        rgba(255, 255, 255, 0.56 * alpha)
                    },
                );

                // Transport + volume capsule
                let prev_hover = frame.hover_target == Some(HitTarget::PrevTrack);
                let play_hover = frame.hover_target == Some(HitTarget::PlayPause);
                let next_hover = frame.hover_target == Some(HitTarget::NextTrack);
                if prev_hover {
                    self.set_color(rgba(255, 255, 255, 0.1 * alpha));
                    unsafe {
                        self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: DipRect::from_xywh(x0 + 18.0, y0 + 134.0, 34.0, 32.0).to_d2d(), radiusX: 16.0, radiusY: 16.0 }, &self.brush);
                    }
                }
                self.draw_sf_icon(IconId::Prev, x0 + 25.0, y0 + 140.0, 20.0, 255, 255, 255, 0.9 * alpha);

                self.set_color(rgba(255, 255, 255, if play_hover { 0.22 * alpha } else { 0.14 * alpha }));
                unsafe {
                    self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: DipRect::from_xywh(x0 + 58.0, y0 + 132.0, 38.0, 36.0).to_d2d(), radiusX: 18.0, radiusY: 18.0 }, &self.brush);
                }
                self.draw_sf_icon(
                    if frame.media.is_playing { IconId::Pause } else { IconId::Play },
                    x0 + 66.0,
                    y0 + 139.0,
                    22.0,
                    255,
                    255,
                    255,
                    0.98 * alpha,
                );

                if next_hover {
                    self.set_color(rgba(255, 255, 255, 0.1 * alpha));
                    unsafe {
                        self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: DipRect::from_xywh(x0 + 102.0, y0 + 134.0, 34.0, 32.0).to_d2d(), radiusX: 16.0, radiusY: 16.0 }, &self.brush);
                    }
                }
                self.draw_sf_icon(IconId::Next, x0 + 109.0, y0 + 140.0, 20.0, 255, 255, 255, 0.9 * alpha);

                // Quick volume slider on right
                self.draw_sf_icon(
                    if frame.audio.muted || frame.audio.volume_pct == 0 { IconId::VolumeMute } else { IconId::Volume3 },
                    x0 + 163.0,
                    y0 + 140.0,
                    20.0,
                    255,
                    255,
                    255,
                    0.85 * alpha,
                );
                let vx = x0 + 194.0;
                let vw = 172.0;
                let vy = y0 + 147.0;
                unsafe {
                    self.set_color(rgba(255, 255, 255, 0.14 * alpha));
                    self.dc.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: vx, top: vy, right: vx + vw, bottom: vy + 6.0 },
                            radiusX: 3.0,
                            radiusY: 3.0,
                        },
                        &self.brush,
                    );
                    let vf = if frame.audio.muted { 0.0 } else { (frame.audio.volume_pct as f32) / 100.0 };
                    if vf > 0.0 {
                        self.set_color(rgba(255, 255, 255, 0.92 * alpha));
                        self.dc.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: vx, top: vy, right: vx + vw * vf, bottom: vy + 6.0 },
                                radiusX: 3.0,
                                radiusY: 3.0,
                            },
                            &self.brush,
                        );
                    }
                }
            }
            IslandTab::Devices => {
                self.draw_text(
                    "Wireless Battery",
                    DipRect::from_xywh(x0 + 18.0, y0 + 42.0, 200.0, 20.0),
                    12.5,
                    FontRole::SemiBold,
                    AlignX::Leading,
                    true,
                    rgba(255, 255, 255, 0.72 * alpha),
                );
                self.draw_text(
                    "Refresh",
                    DipRect::from_xywh(x0 + 312.0, y0 + 42.0, 54.0, 20.0),
                    11.5,
                    FontRole::Medium,
                    AlignX::Center,
                    true,
                    rgba(10, 132, 255, 0.95 * alpha),
                );

                if frame.batteries.is_empty() {
                    self.draw_text(
                        "No Bluetooth / Xbox wireless batteries detected",
                        DipRect::from_xywh(x0 + 24.0, y0 + 88.0, 336.0, 44.0),
                        12.5,
                        FontRole::Regular,
                        AlignX::Center,
                        true,
                        rgba(255, 255, 255, 0.56 * alpha),
                    );
                } else {
                    for (i, dev) in frame.batteries.iter().take(4).enumerate() {
                        let col = (i % 2) as f32;
                        let row = (i / 2) as f32;
                        let card = DipRect::from_xywh(
                            x0 + 18.0 + col * 178.0,
                            y0 + 70.0 + row * 50.0,
                            170.0,
                            44.0,
                        );
                        unsafe {
                            self.set_color(rgba(255, 255, 255, 0.07 * alpha));
                            self.dc.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT { rect: card.to_d2d(), radiusX: 14.0, radiusY: 14.0 },
                                &self.brush,
                            );
                        }
                        self.draw_sf_icon(dev.kind.icon(), card.left + 10.0, card.top + 11.0, 22.0, 255, 255, 255, 0.94 * alpha);
                        self.draw_text(
                            &dev.name,
                            DipRect::from_xywh(card.left + 38.0, card.top + 5.0, 88.0, 18.0),
                            11.5,
                            FontRole::Medium,
                            AlignX::Leading,
                            true,
                            rgba(255, 255, 255, 0.94 * alpha),
                        );
                        self.draw_text(
                            &format!("{}%", dev.percent),
                            DipRect::from_xywh(card.left + 38.0, card.top + 22.0, 60.0, 16.0),
                            11.0,
                            FontRole::SemiBold,
                            AlignX::Leading,
                            true,
                            rgba(255, 255, 255, 0.62 * alpha),
                        );
                        self.draw_battery_ring(card.right - 20.0, card.center_y(), 10.5, dev.percent);
                    }
                }
            }
            IslandTab::Focus => {
                self.draw_text(
                    &frame.focus.formatted_remaining(),
                    DipRect::from_xywh(x0 + 20.0, y0 + 54.0, 150.0, 56.0),
                    42.0,
                    FontRole::Bold,
                    AlignX::Center,
                    true,
                    rgba(255, 255, 255, 0.98 * alpha),
                );
                let phase_txt = match frame.focus.phase {
                    FocusPhase::Idle => "Ready",
                    FocusPhase::Running => "Focus Active",
                    FocusPhase::Paused => "Paused",
                    FocusPhase::Completed => "Complete!",
                };
                self.draw_text(
                    phase_txt,
                    DipRect::from_xywh(x0 + 20.0, y0 + 114.0, 150.0, 20.0),
                    12.0,
                    FontRole::Medium,
                    AlignX::Center,
                    true,
                    rgba(255, 159, 10, 0.95 * alpha),
                );

                for (i, &mins) in [5u32, 15, 25, 45].iter().enumerate() {
                    let chip = DipRect::from_xywh(x0 + 180.0 + (i as f32) * 47.0, y0 + 52.0, 42.0, 28.0);
                    let active = frame.focus.duration_secs == mins * 60;
                    unsafe {
                        self.set_color(rgba(255, 255, 255, if active { 0.2 * alpha } else { 0.08 * alpha }));
                        self.dc.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT { rect: chip.to_d2d(), radiusX: 12.0, radiusY: 12.0 },
                            &self.brush,
                        );
                    }
                    self.draw_text(
                        &format!("{mins}m"),
                        chip,
                        12.0,
                        FontRole::SemiBold,
                        AlignX::Center,
                        true,
                        rgba(255, 255, 255, 0.95 * alpha),
                    );
                }

                let btn_toggle = DipRect::from_xywh(x0 + 180.0, y0 + 100.0, 112.0, 36.0);
                unsafe {
                    self.set_color(rgba(255, 159, 10, 0.88 * alpha));
                    self.dc.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: btn_toggle.to_d2d(), radiusX: 16.0, radiusY: 16.0 },
                        &self.brush,
                    );
                }
                let tlabel = if frame.focus.phase == FocusPhase::Running {
                    "Pause"
                } else if frame.focus.phase == FocusPhase::Paused {
                    "Resume"
                } else {
                    "Start"
                };
                self.draw_text(
                    tlabel,
                    btn_toggle,
                    13.0,
                    FontRole::SemiBold,
                    AlignX::Center,
                    true,
                    rgba(0, 0, 0, 0.96 * alpha),
                );

                let btn_reset = DipRect::from_xywh(x0 + 298.0, y0 + 100.0, 68.0, 36.0);
                unsafe {
                    self.set_color(rgba(255, 255, 255, 0.1 * alpha));
                    self.dc.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: btn_reset.to_d2d(), radiusX: 16.0, radiusY: 16.0 },
                        &self.brush,
                    );
                }
                self.draw_text(
                    "Reset",
                    btn_reset,
                    12.5,
                    FontRole::Medium,
                    AlignX::Center,
                    true,
                    rgba(255, 255, 255, 0.9 * alpha),
                );
            }
            IslandTab::Shelf => {
                self.draw_text(
                    &format!("File Shelf ({})", frame.shelf.len()),
                    DipRect::from_xywh(x0 + 18.0, y0 + 42.0, 200.0, 20.0),
                    12.5,
                    FontRole::SemiBold,
                    AlignX::Leading,
                    true,
                    rgba(255, 255, 255, 0.72 * alpha),
                );
                if !frame.shelf.is_empty() {
                    self.draw_text(
                        "Clear",
                        DipRect::from_xywh(x0 + 312.0, y0 + 42.0, 54.0, 20.0),
                        11.5,
                        FontRole::Medium,
                        AlignX::Center,
                        true,
                        rgba(255, 69, 58, 0.9 * alpha),
                    );
                }
                if frame.shelf.is_empty() {
                    self.draw_sf_icon(IconId::Shelf, x0 + 178.0, y0 + 78.0, 28.0, 255, 255, 255, 0.45 * alpha);
                    self.draw_text(
                        "Drag & drop files onto the pill to stash",
                        DipRect::from_xywh(x0 + 24.0, y0 + 114.0, 336.0, 26.0),
                        12.5,
                        FontRole::Regular,
                        AlignX::Center,
                        true,
                        rgba(255, 255, 255, 0.56 * alpha),
                    );
                } else {
                    for (i, item) in frame.shelf.iter().take(4).enumerate() {
                        let ry = y0 + 66.0 + (i as f32) * 26.0;
                        let row = DipRect::from_xywh(x0 + 18.0, ry, 316.0, 22.0);
                        unsafe {
                            self.set_color(rgba(255, 255, 255, 0.06 * alpha));
                            self.dc.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT { rect: row.to_d2d(), radiusX: 9.0, radiusY: 9.0 },
                                &self.brush,
                            );
                        }
                        self.draw_text(
                            &item.display_name,
                            DipRect::from_xywh(row.left + 8.0, row.top, 224.0, 22.0),
                            12.0,
                            FontRole::Medium,
                            AlignX::Leading,
                            true,
                            rgba(255, 255, 255, 0.94 * alpha),
                        );
                        self.draw_text(
                            &item.size_label,
                            DipRect::from_xywh(row.left + 236.0, row.top, 72.0, 22.0),
                            11.0,
                            FontRole::Regular,
                            AlignX::Trailing,
                            true,
                            rgba(255, 255, 255, 0.55 * alpha),
                        );
                        self.draw_sf_icon(IconId::Close, x0 + 345.0, ry + 3.0, 15.0, 255, 255, 255, 0.65 * alpha);
                    }
                }
            }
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
        assert!((exp.rects[0].width() - 384.0).abs() < 0.5);
        assert!((exp.rects[0].height() - 186.0).abs() < 0.5);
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
