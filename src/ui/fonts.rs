use crate::config::FontPreset;
use std::collections::HashMap;
use std::sync::Arc;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_AUTOMATIC_FONT_AXES_OPTICAL_SIZE, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_AXIS_TAG,
    DWRITE_FONT_AXIS_VALUE, DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC, DWRITE_FONT_FEATURE,
    DWRITE_FONT_FEATURE_TAG, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_GLYPH_RUN,
    DWRITE_GLYPH_RUN_DESCRIPTION, DWRITE_GRID_FIT_MODE_ENABLED, DWRITE_MATRIX,
    DWRITE_MEASURING_MODE, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC, DWRITE_STRIKETHROUGH, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE, DWRITE_TEXT_RANGE, DWRITE_TEXTURE_ALIASED_1x1,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_UNDERLINE,
    DWRITE_UNICODE_RANGE, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory2,
    IDWriteFactory5, IDWriteFactory6, IDWriteFontCollection, IDWriteFontCollection1,
    IDWriteFontFallback, IDWriteInMemoryFontFileLoader,
    IDWriteInlineObject, IDWritePixelSnapping_Impl, IDWriteTextFormat, IDWriteTextFormat1,
    IDWriteTextLayout, IDWriteTextLayout1, IDWriteTextRenderer, IDWriteTextRenderer_Impl,
    IDWriteTypography,
};
use windows::core::{BOOL, HSTRING, IUnknown, Interface, PCWSTR, Ref, Result as WinResult, implement, w};

pub const INTER_REGULAR_TTF: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");
pub const INTER_MEDIUM_TTF: &[u8] = include_bytes!("../../assets/fonts/Inter-Medium.ttf");
pub const INTER_SEMIBOLD_TTF: &[u8] = include_bytes!("../../assets/fonts/Inter-SemiBold.ttf");
pub const ONEST_VAR_TTF: &[u8] = include_bytes!("../../assets/fonts/Onest.ttf");
pub const MANROPE_VAR_TTF: &[u8] = include_bytes!("../../assets/fonts/Manrope.ttf");
pub const GOLOS_TEXT_VAR_TTF: &[u8] = include_bytes!("../../assets/fonts/GolosText.ttf");
pub const GEOLOGICA_VAR_TTF: &[u8] = include_bytes!("../../assets/fonts/Geologica.ttf");
pub const RUBIK_VAR_TTF: &[u8] = include_bytes!("../../assets/fonts/Rubik.ttf");
pub const JETBRAINS_MONO_VAR_TTF: &[u8] = include_bytes!("../../assets/fonts/JetBrainsMono.ttf");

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
    preset: FontPreset,
    size_tenths: u16,
    role: FontRole,
    align_x: AlignX,
    center_y: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RasterMeta {
    preset: FontPreset,
    size_tenths: u16,
    role: FontRole,
    align_x: AlignX,
    center_y: bool,
    w_px: u32,
    h_px: u32,
    scale_pct: u16,
    track_milliem: i16,
}

struct RasterCacheSlot {
    text: Box<str>,
    meta: RasterMeta,
    last_used: u64,
    raster: Arc<RasterizedText>,
}

const MAX_TEXT_CACHE: usize = 256;

pub struct FontSystem {
    pub dwrite: IDWriteFactory5,
    dwrite2: IDWriteFactory2,
    dwrite6: Option<IDWriteFactory6>,
    _mem_loader: Option<IDWriteInMemoryFontFileLoader>,
    custom_collection: Option<IDWriteFontCollection>,
    typo_collection: Option<IDWriteFontCollection>,
    fallback: Option<IDWriteFontFallback>,
    segoe_var_family: Option<&'static str>,
    has_cascadia_mono: bool,
    preset: FontPreset,
    pub family_name: String,
    typography: Option<IDWriteTypography>,
    format_cache: HashMap<FormatKey, IDWriteTextFormat>,
    raster_cache: HashMap<u64, RasterCacheSlot>,
    use_seq: u64,
}

const fn make_tag(b: [u8; 4]) -> DWRITE_FONT_FEATURE_TAG {
    DWRITE_FONT_FEATURE_TAG(u32::from_le_bytes(b))
}

const fn make_axis_tag(b: [u8; 4]) -> DWRITE_FONT_AXIS_TAG {
    DWRITE_FONT_AXIS_TAG(u32::from_le_bytes(b))
}

fn family_usable_in_col(col: &IDWriteFontCollection, name: PCWSTR) -> bool {
    unsafe {
        let mut idx = 0u32;
        let mut exists = BOOL(0);
        if col.FindFamilyName(name, &mut idx, &mut exists).is_ok()
            && exists.as_bool()
            && let Ok(fam) = col.GetFontFamily(idx)
        {
            return fam.GetFontCount() > 0;
        }
        false
    }
}

fn hash_raster_key(text: &str, meta: &RasterMeta) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mix = |h: &mut u64, byte: u8| {
        *h ^= byte as u64;
        *h = h.wrapping_mul(0x100000001b3);
    };
    mix(&mut h, meta.preset as u8);
    for &b in &meta.size_tenths.to_le_bytes() {
        mix(&mut h, b);
    }
    mix(&mut h, meta.role as u8);
    mix(&mut h, meta.align_x as u8);
    mix(&mut h, meta.center_y as u8);
    for &b in &meta.w_px.to_le_bytes() {
        mix(&mut h, b);
    }
    for &b in &meta.h_px.to_le_bytes() {
        mix(&mut h, b);
    }
    for &b in &meta.scale_pct.to_le_bytes() {
        mix(&mut h, b);
    }
    for &b in &meta.track_milliem.to_le_bytes() {
        mix(&mut h, b);
    }
    mix(&mut h, 0xff);
    for &b in text.as_bytes() {
        mix(&mut h, b);
    }
    h
}

impl FontSystem {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let dwrite: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory failed: {}", e))?;
            let dwrite2: IDWriteFactory2 = dwrite
                .cast()
                .map_err(|e| format!("IDWriteFactory2 cast failed: {}", e))?;
            let dwrite6: Option<IDWriteFactory6> = dwrite.cast().ok();

            let mut typo_col_base: Option<IDWriteFontCollection> = None;
            let mut segoe_var_family: Option<&'static str> = None;
            let mut has_cascadia_mono = false;

            if let Some(ref f6) = dwrite6
                && let Ok(col2) = f6.GetSystemFontCollection(false, DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC)
                && let Ok(base) = col2.cast::<IDWriteFontCollection>()
            {
                if family_usable_in_col(&base, w!("Segoe UI Variable")) {
                    segoe_var_family = Some("Segoe UI Variable");
                } else if family_usable_in_col(&base, w!("Segoe UI Variable Display")) {
                    segoe_var_family = Some("Segoe UI Variable Display");
                }
                has_cascadia_mono = family_usable_in_col(&base, w!("Cascadia Mono"));
                typo_col_base = Some(base);
            } else {
                let mut sys_col: Option<IDWriteFontCollection1> = None;
                if dwrite.GetSystemFontCollection(false, &mut sys_col, false).is_ok()
                    && let Some(col1) = sys_col
                    && let Ok(base) = col1.cast::<IDWriteFontCollection>()
                {
                    if family_usable_in_col(&base, w!("Segoe UI Variable Display")) {
                        segoe_var_family = Some("Segoe UI Variable Display");
                    } else if family_usable_in_col(&base, w!("Segoe UI Variable")) {
                        segoe_var_family = Some("Segoe UI Variable");
                    }
                    has_cascadia_mono = family_usable_in_col(&base, w!("Cascadia Mono"));
                    typo_col_base = Some(base);
                }
            }

            let mut mem_loader = None;
            let mut custom_collection = None;
            if let Ok(loader) = dwrite.CreateInMemoryFontFileLoader()
                && dwrite.RegisterFontFileLoader(&loader).is_ok()
            {
                let loaded_col = (|| -> Option<IDWriteFontCollection> {
                    let builder = dwrite.CreateFontSetBuilder().ok()?;
                    let mut loaded_any = false;
                    for slice in [
                        ONEST_VAR_TTF,
                        MANROPE_VAR_TTF,
                        GOLOS_TEXT_VAR_TTF,
                        GEOLOGICA_VAR_TTF,
                        RUBIK_VAR_TTF,
                        JETBRAINS_MONO_VAR_TTF,
                        INTER_REGULAR_TTF,
                        INTER_MEDIUM_TTF,
                        INTER_SEMIBOLD_TTF,
                    ] {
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

            let fallback = (|| -> Option<IDWriteFontFallback> {
                let fb_builder = dwrite2.CreateFontFallbackBuilder().ok()?;
                let range = [DWRITE_UNICODE_RANGE {
                    first: 0x0020,
                    last: 0x10FFFF,
                }];
                let s_var = if segoe_var_family == Some("Segoe UI Variable Display") {
                    w!("Segoe UI Variable Display")
                } else {
                    w!("Segoe UI Variable")
                };
                let s2 = w!("Segoe UI");
                if segoe_var_family.is_some() {
                    let fams = [s_var.as_ptr(), s2.as_ptr()];
                    let _ = fb_builder.AddMapping(
                        &range,
                        &fams,
                        typo_col_base.as_ref(),
                        w!(""),
                        w!(""),
                        1.0,
                    );
                } else {
                    let fams = [s2.as_ptr()];
                    let _ = fb_builder.AddMapping(
                        &range,
                        &fams,
                        typo_col_base.as_ref(),
                        w!(""),
                        w!(""),
                        1.0,
                    );
                }
                if let Ok(sys_fb) = dwrite2.GetSystemFontFallback() {
                    let _ = fb_builder.AddMappings(&sys_fb);
                }
                fb_builder.CreateFontFallback().ok()
            })();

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

            let mut fs = Self {
                dwrite,
                dwrite2,
                dwrite6,
                _mem_loader: mem_loader,
                custom_collection,
                typo_collection: typo_col_base,
                fallback,
                segoe_var_family,
                has_cascadia_mono,
                preset: FontPreset::default(),
                family_name: String::new(),
                typography,
                format_cache: HashMap::new(),
                raster_cache: HashMap::with_capacity(MAX_TEXT_CACHE),
                use_seq: 0,
            };
            fs.family_name = fs.resolve_family_for_preset(fs.preset).to_string();
            Ok(fs)
        }
    }

    pub fn active_preset(&self) -> FontPreset {
        self.preset
    }

    pub fn set_preset(&mut self, preset: FontPreset) {
        if self.preset == preset {
            return;
        }
        self.preset = preset;
        self.family_name = self.resolve_family_for_preset(preset).to_string();
    }

    fn resolve_family_for_preset(&self, preset: FontPreset) -> &'static str {
        let embedded = |name: &'static str| -> &'static str {
            if let Some(ref col) = self.custom_collection {
                let h = HSTRING::from(name);
                if family_usable_in_col(col, PCWSTR(h.as_ptr())) {
                    return name;
                }
            }
            if let Some(fam) = self.segoe_var_family {
                fam
            } else {
                "Segoe UI"
            }
        };
        match preset {
            FontPreset::Onest => embedded("Onest"),
            FontPreset::Manrope => embedded("Manrope"),
            FontPreset::GolosText => embedded("Golos Text"),
            FontPreset::Geologica => embedded("Geologica"),
            FontPreset::Rubik => embedded("Rubik"),
            FontPreset::JetBrainsMono => embedded("JetBrains Mono"),
            FontPreset::Inter => embedded("Inter"),
            FontPreset::SegoeVariable => {
                if let Some(fam) = self.segoe_var_family {
                    fam
                } else if self.custom_collection.is_some() {
                    "Onest"
                } else {
                    "Segoe UI"
                }
            }
            FontPreset::CascadiaMono => {
                if self.has_cascadia_mono {
                    "Cascadia Mono"
                } else {
                    embedded("JetBrains Mono")
                }
            }
        }
    }

    pub fn create_format(
        &self,
        size_dip: f32,
        role: FontRole,
        align_x: AlignX,
        center_y: bool,
    ) -> Option<IDWriteTextFormat> {
        self.create_format_for_preset(self.preset, size_dip, role, align_x, center_y)
    }

    pub fn create_format_for_preset(
        &self,
        preset: FontPreset,
        size_dip: f32,
        role: FontRole,
        align_x: AlignX,
        center_y: bool,
    ) -> Option<IDWriteTextFormat> {
        let weight_num = match role {
            FontRole::Regular => 400.0_f32,
            FontRole::Medium => 500.0_f32,
            FontRole::SemiBold => 600.0_f32,
            FontRole::Bold => 700.0_f32,
        };
        let weight = match role {
            FontRole::Regular => DWRITE_FONT_WEIGHT_NORMAL,
            FontRole::Medium => DWRITE_FONT_WEIGHT_MEDIUM,
            FontRole::SemiBold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
            FontRole::Bold => DWRITE_FONT_WEIGHT_BOLD,
        };
        let fam_str = self.resolve_family_for_preset(preset);
        let fam = HSTRING::from(fam_str);
        unsafe {
            let is_embedded_var = matches!(
                fam_str,
                "Onest" | "Manrope" | "Golos Text" | "Geologica" | "Rubik" | "JetBrains Mono"
            );
            let is_embedded = is_embedded_var || fam_str == "Inter";
            let fmt: IDWriteTextFormat = if fam_str == "Segoe UI Variable"
                && let Some(ref f6) = self.dwrite6
                && let Some(ref tcol) = self.typo_collection
            {
                let axes = [
                    DWRITE_FONT_AXIS_VALUE {
                        axisTag: make_axis_tag(*b"wght"),
                        value: weight_num,
                    },
                    DWRITE_FONT_AXIS_VALUE {
                        axisTag: make_axis_tag(*b"opsz"),
                        value: size_dip.clamp(8.0, 36.0),
                    },
                ];
                if let Ok(fmt3) = f6.CreateTextFormat(&fam, tcol, &axes, size_dip, w!("en-us")) {
                    let _ = fmt3.SetAutomaticFontAxes(DWRITE_AUTOMATIC_FONT_AXES_OPTICAL_SIZE);
                    fmt3.cast().ok()?
                } else {
                    self.dwrite
                        .CreateTextFormat(
                            &fam,
                            Some(tcol),
                            DWRITE_FONT_WEIGHT(weight.0),
                            DWRITE_FONT_STYLE_NORMAL,
                            DWRITE_FONT_STRETCH_NORMAL,
                            size_dip,
                            w!("en-us"),
                        )
                        .ok()?
                }
            } else if is_embedded_var
                && let Some(ref f6) = self.dwrite6
                && let Some(ref col) = self.custom_collection
            {
                let axes = [DWRITE_FONT_AXIS_VALUE {
                    axisTag: make_axis_tag(*b"wght"),
                    value: weight_num,
                }];
                if let Ok(fmt3) = f6.CreateTextFormat(&fam, col, &axes, size_dip, w!("en-us")) {
                    fmt3.cast().ok()?
                } else {
                    self.dwrite
                        .CreateTextFormat(
                            &fam,
                            Some(col),
                            DWRITE_FONT_WEIGHT(weight.0),
                            DWRITE_FONT_STYLE_NORMAL,
                            DWRITE_FONT_STRETCH_NORMAL,
                            size_dip,
                            w!("en-us"),
                        )
                        .ok()?
                }
            } else {
                let col_opt = if is_embedded {
                    self.custom_collection.as_ref()
                } else {
                    self.typo_collection.as_ref()
                };
                self.dwrite
                    .CreateTextFormat(
                        &fam,
                        col_opt,
                        DWRITE_FONT_WEIGHT(weight.0),
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        size_dip,
                        w!("en-us"),
                    )
                    .ok()?
            };

            if let Some(ref fb) = self.fallback
                && let Ok(fmt1) = fmt.cast::<IDWriteTextFormat1>()
            {
                let _ = fmt1.SetFontFallback(fb);
            }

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
        self.create_layout_tracked(text, fmt, max_w, max_h, 0.0)
    }

    pub fn create_layout_tracked(
        &self,
        text: &str,
        fmt: &IDWriteTextFormat,
        max_w: f32,
        max_h: f32,
        tracking_em: f32,
    ) -> Option<IDWriteTextLayout> {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let layout = self
                .dwrite
                .CreateTextLayout(&utf16, fmt, max_w.max(1.0), max_h.max(1.0))
                .ok()?;
            let range = DWRITE_TEXT_RANGE {
                startPosition: 0,
                length: utf16.len() as u32,
            };
            if let Some(ref typo) = self.typography {
                let _ = layout.SetTypography(typo, range);
            }
            if tracking_em.abs() > 1e-4
                && let Ok(layout1) = layout.cast::<IDWriteTextLayout1>()
            {
                let size_dip = fmt.GetFontSize();
                let delta = tracking_em * size_dip;
                let _ = layout1.SetCharacterSpacing(delta * 0.45, delta * 0.55, 0.0, range);
                let _ = layout1.SetPairKerning(true, range);
            }
            Some(layout)
        }
    }
}

impl Drop for FontSystem {
    fn drop(&mut self) {
        self.format_cache.clear();
        self.raster_cache.clear();
        self.fallback = None;
        self.typography = None;
        self.typo_collection = None;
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
    renderer_raw: *mut core::ffi::c_void,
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
        let scale = if ctx.is_null() {
            1.0
        } else {
            unsafe { (*(ctx as *const AlphaTargetCtx<'_>)).scale }
        };
        if !transform.is_null() {
            unsafe {
                *transform = DWRITE_MATRIX {
                    m11: scale,
                    m12: 0.0,
                    m21: 0.0,
                    m22: scale,
                    dx: 0.0,
                    dy: 0.0,
                };
            }
        }
        Ok(())
    }

    fn GetPixelsPerDip(&self, ctx: *const core::ffi::c_void) -> WinResult<f32> {
        if ctx.is_null() {
            return Ok(1.0);
        }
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
            // Color-emoji or unsupported glyph runs must not abort rendering of the entire text line.
            let Ok(analysis) = state.factory2.CreateGlyphRunAnalysis(
                glyphrun,
                Some(&xform),
                DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
                measuringmode,
                DWRITE_GRID_FIT_MODE_ENABLED,
                DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE,
                baselineoriginx,
                baselineoriginy,
            ) else {
                return Ok(());
            };
            let Ok(bounds) = analysis.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1) else {
                return Ok(());
            };
            let bw = bounds.right.saturating_sub(bounds.left);
            let bh = bounds.bottom.saturating_sub(bounds.top);
            if bw <= 0 || bh <= 0 {
                return Ok(());
            }
            let Some(tex_len) = (bw as usize).checked_mul(bh as usize) else {
                return Ok(());
            };
            if tex_len > 16 * 1024 * 1024 {
                return Ok(());
            }
            let mut tex = vec![0u8; tex_len];
            if analysis
                .CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &bounds, &mut tex)
                .is_err()
            {
                return Ok(());
            }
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

    fn DrawUnderline(&self, _: *const core::ffi::c_void, _: f32, _: f32, _: *const DWRITE_UNDERLINE, _: Ref<IUnknown>) -> WinResult<()> {
        Ok(())
    }
    fn DrawStrikethrough(&self, _: *const core::ffi::c_void, _: f32, _: f32, _: *const DWRITE_STRIKETHROUGH, _: Ref<IUnknown>) -> WinResult<()> {
        Ok(())
    }
    fn DrawInlineObject(
        &self,
        ctx: *const core::ffi::c_void,
        originx: f32,
        originy: f32,
        inlineobject: Ref<IDWriteInlineObject>,
        issideways: BOOL,
        isrighttoleft: BOOL,
        clientdrawingeffect: Ref<IUnknown>,
    ) -> WinResult<()> {
        if ctx.is_null() {
            return Ok(());
        }
        let Some(obj) = inlineobject.as_ref() else {
            return Ok(());
        };
        let renderer_raw = unsafe { (*(ctx as *const AlphaTargetCtx<'_>)).renderer_raw };
        if renderer_raw.is_null() {
            return Ok(());
        }
        unsafe {
            let Some(renderer) = IDWriteTextRenderer::from_raw_borrowed(&renderer_raw) else {
                return Ok(());
            };
            let _ = obj.Draw(
                Some(ctx),
                renderer,
                originx,
                originy,
                issideways.as_bool(),
                isrighttoleft.as_bool(),
                clientdrawingeffect.as_ref(),
            );
        }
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
        self.get_or_create_format_for_preset(self.preset, size_dip, role, align_x, center_y)
    }

    pub fn get_or_create_format_for_preset(
        &mut self,
        preset: FontPreset,
        size_dip: f32,
        role: FontRole,
        align_x: AlignX,
        center_y: bool,
    ) -> Option<IDWriteTextFormat> {
        if !size_dip.is_finite() || size_dip <= 0.0 {
            return None;
        }
        let key = FormatKey {
            preset,
            size_tenths: (size_dip.clamp(6.0, 96.0) * 10.0).round() as u16,
            role,
            align_x,
            center_y,
        };
        if let Some(existing) = self.format_cache.get(&key) {
            return Some(existing.clone());
        }
        let fmt = self.create_format_for_preset(preset, (key.size_tenths as f32) * 0.1, role, align_x, center_y)?;
        if self.format_cache.len() >= 128 {
            self.format_cache.clear();
        }
        self.format_cache.insert(key, fmt.clone());
        Some(fmt)
    }

    #[allow(clippy::too_many_arguments)]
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
    ) -> Option<Arc<RasterizedText>> {
        self.rasterize_tracked_with_preset(
            self.preset,
            text,
            size_dip,
            role,
            align_x,
            center_y,
            max_w_dip,
            max_h_dip,
            scale,
            0.0,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn rasterize_tracked(
        &mut self,
        text: &str,
        size_dip: f32,
        role: FontRole,
        align_x: AlignX,
        center_y: bool,
        max_w_dip: f32,
        max_h_dip: f32,
        scale: f32,
        tracking_em: f32,
    ) -> Option<Arc<RasterizedText>> {
        self.rasterize_tracked_with_preset(
            self.preset,
            text,
            size_dip,
            role,
            align_x,
            center_y,
            max_w_dip,
            max_h_dip,
            scale,
            tracking_em,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn rasterize_tracked_with_preset(
        &mut self,
        preset: FontPreset,
        text: &str,
        size_dip: f32,
        role: FontRole,
        align_x: AlignX,
        center_y: bool,
        max_w_dip: f32,
        max_h_dip: f32,
        scale: f32,
        tracking_em: f32,
    ) -> Option<Arc<RasterizedText>> {
        const MAX_RASTER_DIM_PX: u32 = 4096;
        const MAX_RASTER_BYTES: usize = 8 * 1024 * 1024;
        if text.is_empty()
            || !size_dip.is_finite()
            || !max_w_dip.is_finite()
            || !max_h_dip.is_finite()
            || !scale.is_finite()
            || !tracking_em.is_finite()
            || size_dip <= 0.0
            || max_w_dip <= 0.5
            || max_h_dip <= 0.5
        {
            return None;
        }
        let scale = scale.clamp(0.5, 4.0);
        let w_px = (max_w_dip * scale).ceil().clamp(1.0, MAX_RASTER_DIM_PX as f32) as u32;
        let h_px = (max_h_dip * scale).ceil().clamp(1.0, MAX_RASTER_DIM_PX as f32) as u32;
        let alpha_len = (w_px as usize).checked_mul(h_px as usize)?;
        if alpha_len > MAX_RASTER_BYTES {
            return None;
        }
        let meta = RasterMeta {
            preset,
            size_tenths: (size_dip.clamp(6.0, 96.0) * 10.0).round() as u16,
            role,
            align_x,
            center_y,
            w_px,
            h_px,
            scale_pct: (scale * 100.0).round() as u16,
            track_milliem: (tracking_em * 1000.0).round().clamp(-200.0, 400.0) as i16,
        };
        let hash = hash_raster_key(text, &meta);
        self.use_seq = self.use_seq.wrapping_add(1);
        let seq = self.use_seq;
        if let Some(slot) = self.raster_cache.get_mut(&hash)
            && slot.meta == meta
            && slot.text.as_ref() == text
        {
            slot.last_used = seq;
            return Some(Arc::clone(&slot.raster));
        }

        let fmt = self.get_or_create_format_for_preset(preset, size_dip, role, align_x, center_y)?;
        let layout = self.create_layout_tracked(
            text,
            &fmt,
            max_w_dip.min(MAX_RASTER_DIM_PX as f32),
            max_h_dip.min(MAX_RASTER_DIM_PX as f32),
            tracking_em,
        )?;
        let mut alpha = vec![0u8; alpha_len];
        let renderer: IDWriteTextRenderer = GlyphAlphaRenderer.into();
        let mut ctx = AlphaTargetCtx {
            factory2: &self.dwrite2,
            renderer_raw: renderer.as_raw(),
            scale,
            width: w_px as i32,
            height: h_px as i32,
            alpha: &mut alpha,
        };
        unsafe {
            layout
                .Draw(Some(&mut ctx as *mut AlphaTargetCtx<'_> as *const _), &renderer, 0.0, 0.0)
                .ok()?;
        }
        let out = Arc::new(RasterizedText {
            width_px: w_px,
            height_px: h_px,
            alpha,
        });
        if self.raster_cache.len() >= MAX_TEXT_CACHE
            && let Some(oldest_key) = self
                .raster_cache
                .iter()
                .min_by_key(|(_, v)| v.last_used)
                .map(|(k, _)| *k)
        {
            self.raster_cache.remove(&oldest_key);
        }
        self.raster_cache.insert(
            hash,
            RasterCacheSlot {
                text: text.into(),
                meta,
                last_used: seq,
                raster: Arc::clone(&out),
            },
        );
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_inter_ttfs_have_valid_sfnt_headers() {
        for slice in [
            INTER_REGULAR_TTF,
            INTER_MEDIUM_TTF,
            INTER_SEMIBOLD_TTF,
            ONEST_VAR_TTF,
            MANROPE_VAR_TTF,
            GOLOS_TEXT_VAR_TTF,
            GEOLOGICA_VAR_TTF,
            RUBIK_VAR_TTF,
            JETBRAINS_MONO_VAR_TTF,
        ] {
            assert!(slice.len() > 20_000, "embedded font unexpected small size");
            assert!(is_valid_sfnt_header(slice));
        }
    }

    #[test]
    fn directwrite_loads_embedded_fonts_without_error() {
        let fonts = FontSystem::new().expect("FontSystem should initialize on Windows");
        assert!(
            matches!(
                fonts.family_name.as_str(),
                "Onest" | "Manrope" | "Segoe UI Variable" | "Segoe UI Variable Display" | "Inter" | "Segoe UI"
            ),
            "unexpected default family {}",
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

    #[test]
    fn font_system_resolves_variable_cyrillic_and_clock_tight_bounds() {
        let mut fonts = FontSystem::new().expect("FontSystem init");
        assert_eq!(fonts.active_preset(), FontPreset::Onest);
        assert_eq!(fonts.family_name, "Onest");

        for (preset, expected_fam) in [
            (FontPreset::Onest, "Onest"),
            (FontPreset::Manrope, "Manrope"),
            (FontPreset::GolosText, "Golos Text"),
            (FontPreset::Geologica, "Geologica"),
            (FontPreset::Rubik, "Rubik"),
            (FontPreset::JetBrainsMono, "JetBrains Mono"),
            (FontPreset::Inter, "Inter"),
        ] {
            fonts.set_preset(preset);
            assert_eq!(fonts.active_preset(), preset);
            assert_eq!(fonts.family_name, expected_fam);
            let hero = fonts
                .rasterize_tracked("16:51", 40.0, FontRole::SemiBold, AlignX::Leading, true, 160.0, 56.0, 1.25, -0.025)
                .expect("hero clock rasterizes");
            let cyr = fonts
                .rasterize_tracked("Дубляж · Суббота, 5 дек", 13.0, FontRole::Medium, AlignX::Leading, true, 240.0, 24.0, 1.25, 0.0)
                .expect("cyrillic rasterizes");
            assert!(hero.width_px > 40 && hero.alpha.iter().any(|&a| a >= 200));
            assert!(cyr.width_px > 60 && cyr.alpha.iter().any(|&a| a >= 180));
        }

        // Dual preset rendering keeps format/raster caches intact across clock & UI presets simultaneously
        let r_clock = fonts
            .rasterize_tracked_with_preset(FontPreset::Manrope, "16:51", 36.5, FontRole::SemiBold, AlignX::Leading, true, 134.0, 56.0, 1.25, -0.025)
            .expect("Manrope clock rasterizes");
        let r_ui = fonts
            .rasterize_tracked_with_preset(FontPreset::GolosText, "Задачи · 5 дек", 12.0, FontRole::Medium, AlignX::Leading, true, 180.0, 24.0, 1.25, 0.0)
            .expect("Golos Text UI rasterizes");
        assert_ne!(r_clock.alpha, r_ui.alpha);

        fonts.set_preset(FontPreset::SegoeVariable);
        assert!(matches!(fonts.family_name.as_str(), "Segoe UI Variable" | "Segoe UI Variable Display"));
        fonts.set_preset(FontPreset::CascadiaMono);
        assert!(matches!(fonts.family_name.as_str(), "Cascadia Mono" | "JetBrains Mono" | "Consolas"));
        fonts.set_preset(FontPreset::Onest);
    }

    #[test]
    fn directwrite_truncation_renders_ellipsis_inline_object() {
        let mut fonts = FontSystem::new().expect("FontSystem init");
        let truncated = fonts
            .rasterize_text(
                "MMMMMMMMMMMMMMMMMMMM",
                14.0,
                FontRole::SemiBold,
                AlignX::Leading,
                true,
                68.0,
                24.0,
                1.0,
            )
            .expect("truncated text rasterizes");

        let w = truncated.width_px as usize;
        let h = truncated.height_px as usize;
        let last_ink_x = (0..w)
            .rev()
            .find(|&x| (0..h).any(|y| truncated.alpha[y * w + x] >= 80))
            .expect("expected non-empty ink columns");

        // Ellipsis dots occupy only baseline rows near bottom of glyph box, leaving upper cap rows empty.
        let (mut min_y, mut max_y) = (usize::MAX, 0usize);
        for x in last_ink_x.saturating_sub(2)..=last_ink_x {
            for y in 0..h {
                if truncated.alpha[y * w + x] >= 80 {
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        assert!(
            max_y >= min_y && (max_y - min_y) <= 4,
            "expected trailing glyph to be low ellipsis dot (vertical span <= 4px), got y={min_y}..={max_y} at x={last_ink_x}"
        );
    }
}
