use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE,
    DWRITE_FONT_FEATURE_TAG, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_RANGE, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory,
    IDWriteFactory5, IDWriteFontCollection, IDWriteFontCollection1,
    IDWriteInMemoryFontFileLoader, IDWriteTextFormat, IDWriteTextLayout, IDWriteTypography,
};
use windows::core::{HSTRING, Interface, w};

pub const INTER_REGULAR_TTF: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");
pub const INTER_MEDIUM_TTF: &[u8] = include_bytes!("../../assets/fonts/Inter-Medium.ttf");
pub const INTER_SEMIBOLD_TTF: &[u8] = include_bytes!("../../assets/fonts/Inter-SemiBold.ttf");

/// Verifies minimal SFNT/TrueType magic header (`\x00\x01\x00\x00` or `OTTO`).
pub fn is_valid_sfnt_header(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && (bytes[..4] == [0x00, 0x01, 0x00, 0x00] || &bytes[..4] == b"OTTO")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignX {
    Leading,
    Center,
    Trailing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontRole {
    Regular,
    Medium,
    SemiBold,
    Bold,
}

pub struct FontSystem {
    pub dwrite: IDWriteFactory5,
    _mem_loader: Option<IDWriteInMemoryFontFileLoader>,
    custom_collection: Option<IDWriteFontCollection>,
    pub family_name: String,
    typography: Option<IDWriteTypography>,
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

            Ok(Self {
                dwrite,
                _mem_loader: mem_loader,
                custom_collection,
                family_name,
                typography,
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
        self.typography = None;
        self.custom_collection = None;
        if let Some(loader) = self._mem_loader.take() {
            unsafe {
                let _ = self.dwrite.UnregisterFontFileLoader(&loader);
            }
        }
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
}
