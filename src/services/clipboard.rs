use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFOHEADER};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardFormatNameW,
    OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};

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
        if self.entries.first().is_some_and(|e| e.text == raw) {
            return false;
        }
        self.entries.retain(|e| e.text != raw);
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
                text: raw.chars().take(16_384).collect(),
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

pub fn should_ignore_format_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("excludeclipboardcontentfrommonitorprocessing")
        || lower.contains("clipboard viewer ignore")
        || lower.contains("canincludeinclipboardhistory")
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
                }
            }
            fmt = EnumClipboardFormats(fmt);
        }
        if !has_unicode {
            return None;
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
    let byte_len = wide.len() * 2;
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
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = GlobalUnlock(hmem);
        SetClipboardData(CF_UNICODETEXT_ID, Some(HANDLE(hmem.0))).is_ok()
    }
}

/// Copies an opaque top-down BGRA pixel buffer to the Windows clipboard as `CF_DIB`.
pub fn write_clipboard_bgra_dib(owner: HWND, bgra: &[u8], width: u32, height: u32) -> bool {
    if width == 0 || height == 0 || bgra.len() < (width as usize * height as usize * 4) {
        return false;
    }
    let hdr_size = std::mem::size_of::<BITMAPINFOHEADER>();
    let row_bytes = width as usize * 4;
    let total_bytes = hdr_size + row_bytes * height as usize;

    let bmi = BITMAPINFOHEADER {
        biSize: hdr_size as u32,
        biWidth: width as i32,
        biHeight: -(height as i32),
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        biSizeImage: (row_bytes * height as usize) as u32,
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
            return false;
        }
        std::ptr::copy_nonoverlapping(&bmi as *const BITMAPINFOHEADER as *const u8, dst, hdr_size);
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), dst.add(hdr_size), row_bytes * height as usize);
        let _ = GlobalUnlock(hmem);
        SetClipboardData(CF_DIB_ID, Some(HANDLE(hmem.0))).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_secret_clipboard_formats() {
        assert!(should_ignore_format_name("ExcludeClipboardContentFromMonitorProcessing"));
        assert!(should_ignore_format_name("Clipboard Viewer Ignore"));
        assert!(should_ignore_format_name("CanIncludeInClipboardHistory"));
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
}
