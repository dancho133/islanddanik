use std::collections::{HashMap, VecDeque};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_GLYPH_RUN, DWRITE_GLYPH_RUN_DESCRIPTION,
    DWRITE_GRID_FIT_MODE_ENABLED, DWRITE_MATRIX, DWRITE_MEASURING_MODE,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC, DWRITE_STRIKETHROUGH, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE, DWRITE_TEXT_RANGE, DWRITE_TEXTURE_ALIASED_1x1,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_UNDERLINE,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory2, IDWriteFactory5,
    IDWriteFontCollection, IDWriteFontCollection1, IDWriteInMemoryFontFileLoader,
    IDWriteInlineObject, IDWritePixelSnapping_Impl, IDWriteTextFormat, IDWriteTextLayout,
    IDWriteTextRenderer, IDWriteTextRenderer_Impl, IDWriteTypography,
};
use windows::core::{BOOL, HSTRING, IUnknown, Interface, Ref, Result as WinResult, implement, w};

pub const INTER_REGULAR_TTF: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");
pub const INTER_MEDIUM_TTF: &[u8] = include_bytes!("../../assets/fonts/Inter-Medium.ttf");
pub const INTER_SEMIBOLD_TTF: &[u8] = include_bytes!("../../assets/fonts/Inter-SemiBold.ttf");

/// Verifies minimal SFNT/TrueType magic header (`\x00\x01\x00\x00` or `OTTO`).
pub fn is_valid_sfnt_header(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && (bytes[..4] == [0x00, 0x01, 0x00, 0x00] || &bytes[..4] == b"OTTO")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlignX {
    Leading,
    Center,
    Trailing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontRole {
    Regular,
    Medium,
    SemiBold,
    Bold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct FormatKey {
    size_tenths: u16,
    role: FontRole,
    align_x: AlignX,
    center_y: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct RasterKey {
    text: String,
    size_tenths: u16,
    role: FontRole,
    align_x: AlignX,
    center_y: bool,
    max_w_px: u32,
    max_h_px: u32,
    scale_pct: u16,
}

const MAX_TEXT_CACHE: usize = 128;

pub struct FontSystem {
    pub dwrite: IDWriteFactory5,
    dwrite2: IDWriteFactory2,
    _mem_loader: Option<IDWriteInMemoryFontFileLoader>,
    custom_collection: Option<IDWriteFontCollection>,
    pub family_name: String,
    typography: Option<IDWriteTypography>,
    format_cache: HashMap<FormatKey, IDWriteTextFormat>,
    raster_cache: VecDeque<(RasterKey, RasterizedText)>,
}

const fn make_tag(b: [u8; 4]) -> DWRITE_FONT_FEATURE_TAG {
    DWRITE_FONT_FEATURE_TAG(u32::from_le_bytes(b))
}

impl FontSystem {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let dwrite: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory failed: {}", e))?;

            // Prefer Apple SF Pro Display if installed on user's machine
            let mut use_sf_pro = false;
            let mut sys_col: Option<IDWriteFontCollection1> = None;
            if dwrite.GetSystemFontCollection(false, &mut sys_col, false).is_ok()
                && let Some(col1) = sys_col
            {
                let mut idx = 0u32;
                let mut exists = windows::core::BOOL(0);
                if col1.FindFamilyName(w!("SF Pro Display"), &mut idx, &mut exists).is_ok()
                    && exists.as_bool()
                {
                    use_sf_pro = true;
                }
            }

            let mut mem_loader = None;
            let mut custom_collection = None;
            let family_name = if use_sf_pro {
                "SF Pro Display".to_string()
            } else {
                if let Ok(loader) = dwrite.CreateInMemoryFontFileLoader()
                    && dwrite.RegisterFontFileLoader(&loader).is_ok()
                {
                    let loaded_col = (|| -> Option<IDWriteFontCollection> {
                        let builder = dwrite.CreateFontSetBuilder().ok()?;
                        let mut loaded_any = false;
                        for slice in [INTER_REGULAR_TTF, INTER_MEDIUM_TTF, INTER_SEMIBOLD_TTF] {
                            if let Ok(file) = loader.CreateInMemoryFontFileReference(
                                &dwrite,
                                slice.as_ptr() as *const _,
                                slice.len() as u32,
                                None,
                            ) && builder.AddFontFile(&file).is_ok()
                            {
                                loaded_any = true;
                            }
                        }
                        if !loaded_any {
                            return None;
                        }
                        let font_set = builder.CreateFontSet().ok()?;
                        let col1 = dwrite.CreateFontCollectionFromFontSet(&font_set).ok()?;
                        col1.cast::<IDWriteFontCollection>().ok()
                    })();

                    if let Some(col_base) = loaded_col {
                        mem_loader = Some(loader);
                        custom_collection = Some(col_base);
                    } else {
                        let _ = dwrite.UnregisterFontFileLoader(&loader);
                    }
                }
                if custom_collection.is_some() {
                    "Inter".to_string()
                } else {
                    "Segoe UI".to_string()
                }
            };

            let typography = dwrite.CreateTypography().ok();
            if let Some(ref typo) = typography {
                for tag in [
                    make_tag(*b"tnum"),
                    make_tag(*b"cv02"),
                    make_tag(*b"cv03"),
                    make_tag(*b"cv04"),
                    make_tag(*b"cv11"),
                    make_tag(*b"kern"),
                ] {
                    let _ = typo.AddFontFeature(DWRITE_FONT_FEATURE {
                        nameTag: tag,
                        parameter: 1,
                    });
                }
            }

            let dwrite2: IDWriteFactory2 = dwrite
                .cast()
                .map_err(|e| format!("IDWriteFactory2 cast failed: {}", e))?;

            Ok(Self {
                dwrite,
                dwrite2,
                _mem_loader: mem_loader,
                custom_collection,
                family_name,
                typography,
                format_cache: HashMap::new(),
                raster_cache: VecDeque::with_capacity(MAX_TEXT_CACHE),
            })
        }
    }

    pub fn create_format(
        &self,
        size_dip: f32,
        role: FontRole,
        align_x: AlignX,
        center_y: bool,
    ) -> Option<IDWriteTextFormat> {
        let weight = match role {
            FontRole::Regular => DWRITE_FONT_WEIGHT_NORMAL,
            FontRole::Medium => DWRITE_FONT_WEIGHT_MEDIUM,
            FontRole::SemiBold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
            FontRole::Bold => DWRITE_FONT_WEIGHT_BOLD,
        };
        let fam = HSTRING::from(&self.family_name);
        unsafe {
            let fmt = self
                .dwrite
                .CreateTextFormat(
                    &fam,
                    self.custom_collection.as_ref(),
                    DWRITE_FONT_WEIGHT(weight.0),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size_dip,
                    w!("en-us"),
                )
                .ok()?;

            let tx = match align_x {
                AlignX::Leading => DWRITE_TEXT_ALIGNMENT_LEADING,
                AlignX::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                AlignX::Trailing => DWRITE_TEXT_ALIGNMENT_TRAILING,
            };
            let _ = fmt.SetTextAlignment(tx);
            let _ = fmt.SetParagraphAlignment(if center_y {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            });
            let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let trim = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            if let Ok(ellipsis) = self.dwrite.CreateEllipsisTrimmingSign(&fmt) {
                let _ = fmt.SetTrimming(&trim, &ellipsis);
            }
            Some(fmt)
        }
    }

    pub fn create_layout(
        &self,
        text: &str,
        fmt: &IDWriteTextFormat,
        max_w: f32,
        max_h: f32,
    ) -> Option<IDWriteTextLayout> {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let layout = self
                .dwrite
                .CreateTextLayout(&utf16, fmt, max_w.max(1.0), max_h.max(1.0))
                .ok()?;
            if let Some(ref typo) = self.typography {
                let _ = layout.SetTypography(
                    typo,
                    DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: utf16.len() as u32,
                    },
                );
            }
            Some(layout)
        }
    }
}

impl Drop for FontSystem {
    fn drop(&mut self) {
        // Release font collection referencing in-memory font files BEFORE unregistering loader.
        self.format_cache.clear();
        self.raster_cache.clear();
        self.typography = None;
        self.custom_collection = None;
        if let Some(loader) = self._mem_loader.take() {
            unsafe {
                let _ = self.dwrite.UnregisterFontFileLoader(&loader);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct RasterizedText {
    pub width_px: u32,
    pub height_px: u32,
    pub alpha: Vec<u8>,
}

struct AlphaTargetCtx<'a> {
    factory2: &'a IDWriteFactory2,
    scale: f32,
    width: i32,
    height: i32,
    alpha: &'a mut [u8],
}

#[implement(IDWriteTextRenderer)]
struct GlyphAlphaRenderer;

impl IDWritePixelSnapping_Impl for GlyphAlphaRenderer_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const core::ffi::c_void) -> WinResult<BOOL> {
        Ok(BOOL(0))
    }

    fn GetCurrentTransform(&self, ctx: *const core::ffi::c_void, transform: *mut DWRITE_MATRIX) -> WinResult<()> {
        let state = unsafe { &*(ctx as *const AlphaTargetCtx<'_>) };
        if !transform.is_null() {
            unsafe {
                *transform = DWRITE_MATRIX {
                    m11: state.scale,
                    m12: 0.0,
                    m21: 0.0,
                    m22: state.scale,
                    dx: 0.0,
                    dy: 0.0,
                };
            }
        }
        Ok(())
    }

    fn GetPixelsPerDip(&self, ctx: *const core::ffi::c_void) -> WinResult<f32> {
        let state = unsafe { &*(ctx as *const AlphaTargetCtx<'_>) };
        Ok(state.scale)
    }
}

impl IDWriteTextRenderer_Impl for GlyphAlphaRenderer_Impl {
    fn DrawGlyphRun(
        &self,
        ctx: *const core::ffi::c_void,
        baselineoriginx: f32,
        baselineoriginy: f32,
        measuringmode: DWRITE_MEASURING_MODE,
        glyphrun: *const DWRITE_GLYPH_RUN,
        _glyphrundescription: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        _clientdrawingeffect: Ref<IUnknown>,
    ) -> WinResult<()> {
        if ctx.is_null() || glyphrun.is_null() {
            return Ok(());
        }
        let state = unsafe { &mut *(ctx as *mut AlphaTargetCtx<'_>) };
        let xform = DWRITE_MATRIX {
            m11: state.scale,
            m12: 0.0,
            m21: 0.0,
            m22: state.scale,
            dx: 0.0,
            dy: 0.0,
        };
        unsafe {
            let analysis = state.factory2.CreateGlyphRunAnalysis(
                glyphrun,
                Some(&xform),
                DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
                measuringmode,
                DWRITE_GRID_FIT_MODE_ENABLED,
                DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE,
                baselineoriginx,
                baselineoriginy,
            )?;
            let bounds: RECT = analysis.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1)?;
            let bw = bounds.right - bounds.left;
            let bh = bounds.bottom - bounds.top;
            if bw <= 0 || bh <= 0 {
                return Ok(());
            }
            let mut tex = vec![0u8; (bw as usize) * (bh as usize)];
            analysis.CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &bounds, &mut tex)?;
            for row in 0..bh {
                let dst_y = bounds.top + row;
                if dst_y < 0 || dst_y >= state.height {
                    continue;
                }
                let src_off = (row as usize) * (bw as usize);
                let dst_row_off = (dst_y as usize) * (state.width as usize);
                for col in 0..bw {
                    let dst_x = bounds.left + col;
                    if dst_x < 0 || dst_x >= state.width {
                        continue;
                    }
                    let a = tex[src_off + (col as usize)];
                    if a > 0 {
                        let d = &mut state.alpha[dst_row_off + (dst_x as usize)];
                        if a > *d {
                            *d = a;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn DrawUnderline(
        &self,
        _ctx: *const core::ffi::c_void,
        _x: f32,
        _y: f32,
        _u: *const DWRITE_UNDERLINE,
        _eff: Ref<IUnknown>,
    ) -> WinResult<()> {
        Ok(())
    }

    fn DrawStrikethrough(
        &self,
        _ctx: *const core::ffi::c_void,
        _x: f32,
        _y: f32,
        _s: *const DWRITE_STRIKETHROUGH,
        _eff: Ref<IUnknown>,
    ) -> WinResult<()> {
        Ok(())
    }

    fn DrawInlineObject(
        &self,
        _ctx: *const core::ffi::c_void,
        _x: f32,
        _y: f32,
        _obj: Ref<IDWriteInlineObject>,
        _sideways: BOOL,
        _rtl: BOOL,
        _eff: Ref<IUnknown>,
    ) -> WinResult<()> {
        Ok(())
    }
}

impl FontSystem {
    pub fn get_or_create_format(
        &mut self,
        size_dip: f32,
        role: FontRole,
        align_x: AlignX,
        center_y: bool,
    ) -> Option<IDWriteTextFormat> {
        let key = FormatKey {
            size_tenths: (size_dip.clamp(6.0, 96.0) * 10.0).round() as u16,
            role,
            align_x,
            center_y,
        };
        if let Some(existing) = self.format_cache.get(&key) {
            return Some(existing.clone());
        }
        let fmt = self.create_format((key.size_tenths as f32) * 0.1, role, align_x, center_y)?;
        self.format_cache.insert(key, fmt.clone());
        Some(fmt)
    }

    pub fn rasterize_text(
        &mut self,
        text: &str,
        size_dip: f32,
        role: FontRole,
        align_x: AlignX,
        center_y: bool,
        max_w_dip: f32,
        max_h_dip: f32,
        scale: f32,
    ) -> Option<RasterizedText> {
        if text.is_empty() || max_w_dip <= 0.5 || max_h_dip <= 0.5 {
            return None;
        }
        let scale = scale.clamp(0.5, 4.0);
        let w_px = (max_w_dip * scale).ceil().max(1.0) as u32;
        let h_px = (max_h_dip * scale).ceil().max(1.0) as u32;
        let key = RasterKey {
            text: text.to_string(),
            size_tenths: (size_dip.clamp(6.0, 96.0) * 10.0).round() as u16,
            role,
            align_x,
            center_y,
            max_w_px: w_px,
            max_h_px: h_px,
            scale_pct: (scale * 100.0).round() as u16,
        };
        if let Some(pos) = self.raster_cache.iter().position(|(k, _)| k == &key) {
            if let Some(entry) = self.raster_cache.remove(pos) {
                self.raster_cache.push_back(entry);
            }
            return self.raster_cache.back().map(|(_, v)| v.clone());
        }

        let fmt = self.get_or_create_format(size_dip, role, align_x, center_y)?;
        let layout = self.create_layout(text, &fmt, max_w_dip, max_h_dip)?;
        let mut alpha = vec![0u8; (w_px as usize) * (h_px as usize)];
        let mut ctx = AlphaTargetCtx {
            factory2: &self.dwrite2,
            scale,
            width: w_px as i32,
            height: h_px as i32,
            alpha: &mut alpha,
        };
        let renderer: IDWriteTextRenderer = GlyphAlphaRenderer.into();
        unsafe {
            layout
                .Draw(Some(&mut ctx as *mut AlphaTargetCtx<'_> as *const _), &renderer, 0.0, 0.0)
                .ok()?;
        }
        let out = RasterizedText {
            width_px: w_px,
            height_px: h_px,
            alpha,
        };
        if self.raster_cache.len() >= MAX_TEXT_CACHE {
            self.raster_cache.pop_front();
        }
        self.raster_cache.push_back((key, out.clone()));
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_inter_ttfs_have_valid_sfnt_headers() {
        for slice in [INTER_REGULAR_TTF, INTER_MEDIUM_TTF, INTER_SEMIBOLD_TTF] {
            assert!(slice.len() > 20_000, "embedded font unexpected small size");
            assert!(is_valid_sfnt_header(slice));
        }
    }

    #[test]
    fn directwrite_loads_embedded_fonts_without_error() {
        let fonts = FontSystem::new().expect("FontSystem should initialize on Windows");
        assert!(
            matches!(fonts.family_name.as_str(), "Inter" | "SF Pro Display"),
            "unexpected fallback family {}",
            fonts.family_name
        );
        let fmt = fonts
            .create_format(13.0, FontRole::SemiBold, AlignX::Leading, true)
            .expect("create_format should succeed");
        let layout = fonts
            .create_layout("12:45 Midnight City", &fmt, 200.0, 24.0)
            .expect("create_layout should succeed");
        drop(layout);
    }

    #[test]
    fn directwrite_rasterizes_grayscale_latin_and_cyrillic_without_d2d() {
        let mut fonts = FontSystem::new().expect("FontSystem init");
        let raster = fonts
            .rasterize_text("12:45 Тест", 14.0, FontRole::SemiBold, AlignX::Leading, true, 180.0, 28.0, 1.25)
            .expect("rasterize_text must produce non-empty alpha buffer");
        assert!(raster.width_px > 20 && raster.height_px > 10);
        assert!(raster.alpha.iter().any(|&a| a >= 180), "expected solid glyph strokes");
        assert!(raster.alpha.iter().any(|&a| a > 5 && a < 240), "expected smooth grayscale AA edges");

        // Verify baseline origin scales accurately with DPI (2.0x scale -> 80px box -> centered around y=40px)
        let r2 = fonts
            .rasterize_text("A", 14.0, FontRole::SemiBold, AlignX::Center, true, 100.0, 40.0, 2.0)
            .expect("2x rasterize");
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (u32::MAX, 0u32, u32::MAX, 0u32);
        for y in 0..r2.height_px {
            for x in 0..r2.width_px {
                if r2.alpha[(y * r2.width_px + x) as usize] > 32 {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        let cx = (min_x + max_x) / 2;
        let cy = (min_y + max_y) / 2;
        assert!((80..=120).contains(&cx), "expected x centered near 100px at 2.0x, got {cx} ({min_x}..{max_x})");
        assert!((26..=54).contains(&cy), "expected y centered near 40px at 2.0x, got {cy} ({min_y}..{max_y})");
    }
}
