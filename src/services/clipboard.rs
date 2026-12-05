use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFOHEADER};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardFormatNameW,
    OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};

pub const MAX_CLIP_HISTORY: usize = 12;
const CF_UNICODETEXT_ID: u32 = 13;
const CF_DIB_ID: u32 = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipEntry {
    pub text: String,
    pub preview: String,
    pub char_count: usize,
}

#[derive(Debug, Clone, Default)]
pub struct ClipboardHistory {
    entries: Vec<ClipEntry>,
}

impl ClipboardHistory {
    pub fn entries(&self) -> &[ClipEntry] {
        &self.entries
    }

    pub fn push_text(&mut self, raw: &str) -> bool {
        if raw.trim().is_empty() {
            return false;
        }
        let stored_text: String = raw.chars().take(16_384).collect();
        if self.entries.first().is_some_and(|e| e.text == stored_text) {
            return false;
        }
        self.entries.retain(|e| e.text != stored_text);
        let collapsed: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        let preview: String = collapsed.chars().take(60).collect();
        let preview = if collapsed.chars().count() > 60 {
            format!("{preview}…")
        } else {
            preview
        };
        let char_count = raw.chars().count();
        self.entries.insert(
            0,
            ClipEntry {
                text: stored_text,
                preview,
                char_count,
            },
        );
        if self.entries.len() > MAX_CLIP_HISTORY {
            self.entries.truncate(MAX_CLIP_HISTORY);
        }
        true
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

pub fn is_can_include_format(name: &str) -> bool {
    name.to_ascii_lowercase().contains("canincludeinclipboardhistory")
}

pub fn should_ignore_format_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("excludeclipboardcontentfrommonitorprocessing")
        || lower.contains("clipboard viewer ignore")
}

pub fn is_clipboard_history_marker_excluded(dword_bytes: Option<&[u8]>) -> bool {
    let Some(bytes) = dword_bytes else {
        return false;
    };
    if bytes.len() < 4 {
        return false;
    }
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) == 0
}

struct ClipboardGuard;
impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// Reads CF_UNICODETEXT from the Windows clipboard unless a password/privacy marker format is present.
pub fn read_clipboard_text_if_allowed(owner: HWND) -> Option<String> {
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return None;
        }
        let _guard = ClipboardGuard;

        let mut fmt = EnumClipboardFormats(0);
        let mut has_unicode = false;
        let mut can_include_fmt: Option<u32> = None;
        let mut name_buf = [0u16; 128];
        while fmt != 0 {
            if fmt == CF_UNICODETEXT_ID {
                has_unicode = true;
            }
            if fmt >= 0xC000 {
                let len = GetClipboardFormatNameW(fmt, &mut name_buf);
                if len > 0 {
                    let name = String::from_utf16_lossy(&name_buf[..len as usize]);
                    if should_ignore_format_name(&name) {
                        return None;
                    }
                    if is_can_include_format(&name) {
                        can_include_fmt = Some(fmt);
                    }
                }
            }
            fmt = EnumClipboardFormats(fmt);
        }
        if !has_unicode {
            return None;
        }
        if let Some(ci_fmt) = can_include_fmt
            && let Ok(h_ci) = GetClipboardData(ci_fmt)
        {
            let hg_ci = HGLOBAL(h_ci.0);
            if GlobalSize(hg_ci) >= 4 {
                let ptr = GlobalLock(hg_ci) as *const u8;
                if !ptr.is_null() {
                    let bytes = std::slice::from_raw_parts(ptr, 4);
                    let excluded = is_clipboard_history_marker_excluded(Some(bytes));
                    let _ = GlobalUnlock(hg_ci);
                    if excluded {
                        return None;
                    }
                }
            }
        }

        let h = GetClipboardData(CF_UNICODETEXT_ID).ok()?;
        let hg = HGLOBAL(h.0);
        let bytes = GlobalSize(hg);
        if bytes < 2 {
            return None;
        }
        let ptr = GlobalLock(hg) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let max_u16 = (bytes / 2).min(65_536);
        let slice = std::slice::from_raw_parts(ptr, max_u16);
        let nul = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        let text = String::from_utf16_lossy(&slice[..nul]);
        let _ = GlobalUnlock(hg);
        if text.trim().is_empty() {
            None
        } else {
            Some(text)
        }
    }
}

/// Copies UTF-8 text into the Windows clipboard as `CF_UNICODETEXT`.
pub fn write_clipboard_text(owner: HWND, text: &str) -> bool {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let Some(byte_len) = wide.len().checked_mul(2) else {
        return false;
    };
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return false;
        }
        let _guard = ClipboardGuard;
        if EmptyClipboard().is_err() {
            return false;
        }
        let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) else {
            return false;
        };
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            let _ = GlobalFree(Some(hmem));
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = GlobalUnlock(hmem);
        if SetClipboardData(CF_UNICODETEXT_ID, Some(HANDLE(hmem.0))).is_err() {
            let _ = GlobalFree(Some(hmem));
            return false;
        }
        true
    }
}

/// Copies an opaque top-down BGRA pixel buffer to the Windows clipboard as `CF_DIB`.
pub fn write_clipboard_bgra_dib(owner: HWND, bgra: &[u8], width: u32, height: u32) -> bool {
    if width == 0 || height == 0 {
        return false;
    }
    let Some(row_bytes) = (width as usize).checked_mul(4) else {
        return false;
    };
    let Some(img_bytes) = row_bytes.checked_mul(height as usize) else {
        return false;
    };
    if bgra.len() < img_bytes {
        return false;
    }
    let Ok(bi_width) = i32::try_from(width) else {
        return false;
    };
    let Ok(bi_height_pos) = i32::try_from(height) else {
        return false;
    };
    let Ok(bi_size_image) = u32::try_from(img_bytes) else {
        return false;
    };
    let hdr_size = std::mem::size_of::<BITMAPINFOHEADER>();
    let Some(total_bytes) = hdr_size.checked_add(img_bytes) else {
        return false;
    };

    let bmi = BITMAPINFOHEADER {
        biSize: hdr_size as u32,
        biWidth: bi_width,
        biHeight: -bi_height_pos,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        biSizeImage: bi_size_image,
        ..Default::default()
    };

    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return false;
        }
        let _guard = ClipboardGuard;
        if EmptyClipboard().is_err() {
            return false;
        }
        let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, total_bytes) else {
            return false;
        };
        let dst = GlobalLock(hmem) as *mut u8;
        if dst.is_null() {
            let _ = GlobalFree(Some(hmem));
            return false;
        }
        std::ptr::copy_nonoverlapping(&bmi as *const BITMAPINFOHEADER as *const u8, dst, hdr_size);
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), dst.add(hdr_size), img_bytes);
        let _ = GlobalUnlock(hmem);
        if SetClipboardData(CF_DIB_ID, Some(HANDLE(hmem.0))).is_err() {
            let _ = GlobalFree(Some(hmem));
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_secret_clipboard_formats() {
        assert!(should_ignore_format_name("ExcludeClipboardContentFromMonitorProcessing"));
        assert!(should_ignore_format_name("Clipboard Viewer Ignore"));
        assert!(!should_ignore_format_name("CanIncludeInClipboardHistory"));
        assert!(is_can_include_format("CanIncludeInClipboardHistory"));
        assert!(is_clipboard_history_marker_excluded(Some(&0u32.to_le_bytes())));
        assert!(!is_clipboard_history_marker_excluded(Some(&1u32.to_le_bytes())));
        assert!(!should_ignore_format_name("CF_UNICODETEXT"));
    }

    #[test]
    fn clipboard_history_dedups_trims_preview_and_caps_at_12() {
        let mut hist = ClipboardHistory::default();
        assert!(!hist.push_text("   \n  "));
        assert!(hist.push_text("hello world"));
        assert!(!hist.push_text("hello world"));

        for i in 0..16 {
            assert!(hist.push_text(&format!("clip item {i} — {}", "x".repeat(80))));
        }
        assert_eq!(hist.entries().len(), MAX_CLIP_HISTORY);
        assert!(hist.entries()[0].text.starts_with("clip item 15"));
        assert!(hist.entries()[0].preview.chars().count() <= 64);

        assert!(hist.push_text(&format!("clip item 10 — {}", "x".repeat(80))));
        assert_eq!(hist.entries().len(), MAX_CLIP_HISTORY);
        assert!(hist.entries()[0].text.starts_with("clip item 10"));
    }

    #[test]
    fn clipboard_history_dedups_texts_exceeding_16k_chars() {
        let mut hist = ClipboardHistory::default();
        let big = "a".repeat(16_400);
        assert!(hist.push_text(&big));
        assert!(!hist.push_text(&big), "exact >16K repeat on top must dedup");
        assert!(hist.push_text("middle"));
        assert!(hist.push_text(&big), "moving existing >16K entry to front returns true");
        assert_eq!(hist.entries().len(), 2, ">16K entry must not duplicate");
        assert_eq!(hist.entries()[0].text.chars().count(), 16_384);
        assert_eq!(hist.entries()[0].char_count, 16_400);
    }
}
