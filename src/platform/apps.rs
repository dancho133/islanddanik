use crate::config::{QuickAppEntry, QuickAppKind};
use std::mem::size_of;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GetDC, GetDIBits, HBITMAP, HGDIOBJ, ReleaseDC, SelectObject,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::{
    AttachThreadInput, OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY,
    VK_LMENU, VK_SPACE,
};
use windows::Win32::UI::Shell::{
    ExtractIconExW, IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
    SIIGBF_ICONONLY, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, DI_NORMAL, DestroyIcon, DrawIconEx, EnumWindows, GetForegroundWindow,
    GetWindowRect, GetWindowThreadProcessId, HICON, IsIconic, IsWindowVisible,
    PrivateExtractIconsW, SW_RESTORE, SW_SHOWNORMAL, SetForegroundWindow, ShowWindow,
};
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, w};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedIcon {
    pub width: u32,
    pub height: u32,
    pub rgba_premul: Vec<u8>,
}

pub fn process_basename(path_str: &str) -> String {
    Path::new(path_str.trim())
        .file_name()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

struct HbmpGuard(HBITMAP);
impl Drop for HbmpGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = DeleteObject(self.0.into());
            }
        }
    }
}

struct ComGuard(bool);
impl ComGuard {
    fn ensure_sta() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self(hr.is_ok())
    }
}
impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

fn bgra_to_rgba_premul(pixels: &mut [u8]) {
    let has_alpha = pixels.chunks_exact(4).any(|px| px[3] != 0);
    for px in pixels.chunks_exact_mut(4) {
        let (b, g, r) = (px[0], px[1], px[2]);
        let a = if has_alpha {
            px[3]
        } else if r != 0 || g != 0 || b != 0 {
            255
        } else {
            0
        };
        let af = (a as f32) / 255.0;
        px[0] = ((r as f32) * af).round().min(255.0) as u8;
        px[1] = ((g as f32) * af).round().min(255.0) as u8;
        px[2] = ((b as f32) * af).round().min(255.0) as u8;
        px[3] = a;
    }
}

fn rasterize_hicon(hicon: HICON, sz: i32) -> Option<ExtractedIcon> {
    if hicon.is_invalid() {
        return None;
    }
    unsafe {
        let screen_dc = GetDC(None);
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        if mem_dc.is_invalid() {
            let _ = ReleaseDC(None, screen_dc);
            let _ = DestroyIcon(hicon);
            return None;
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: sz,
                biHeight: -sz,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(dib) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
            let _ = DestroyIcon(hicon);
            return None;
        };
        let old = SelectObject(mem_dc, HGDIOBJ(dib.0));
        let len = (sz as usize) * (sz as usize) * 4;
        std::ptr::write_bytes(bits as *mut u8, 0, len);
        let drew = DrawIconEx(mem_dc, 0, 0, hicon, sz, sz, 0, None, DI_NORMAL).is_ok();
        let mut pixels = vec![0u8; len];
        if drew {
            std::ptr::copy_nonoverlapping(bits as *const u8, pixels.as_mut_ptr(), len);
        }
        let _ = SelectObject(mem_dc, old);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
        let _ = DestroyIcon(hicon);
        if !drew {
            return None;
        }
        bgra_to_rgba_premul(&mut pixels);
        Some(ExtractedIcon {
            width: sz as u32,
            height: sz as u32,
            rgba_premul: pixels,
        })
    }
}

fn extract_via_private_extract(wide_path: &HSTRING, sz: i32) -> Option<ExtractedIcon> {
    let wide: &[u16] = wide_path;
    if wide.is_empty() || wide.len() >= 260 {
        return None;
    }
    let mut path_buf = [0u16; 260];
    path_buf[..wide.len()].copy_from_slice(wide);
    unsafe {
        let mut hicon = [HICON::default()];
        let mut id = 0u32;
        let count = PrivateExtractIconsW(
            &path_buf,
            0,
            sz,
            sz,
            Some(&mut hicon),
            Some(&mut id),
            0,
        );
        if count == 0 || count == u32::MAX || hicon[0].is_invalid() {
            return None;
        }
        rasterize_hicon(hicon[0], sz)
    }
}

fn extract_via_extract_icon_ex(wide_path: &HSTRING, sz: i32) -> Option<ExtractedIcon> {
    unsafe {
        let mut hicon = HICON::default();
        let count = ExtractIconExW(wide_path, 0, Some(&mut hicon), None, 1);
        if count == 0 || hicon.is_invalid() {
            return None;
        }
        rasterize_hicon(hicon, sz)
    }
}

/// Extracts an app's native Windows icon into premultiplied RGBA (`size_px x size_px`).
/// Uses lightweight `PrivateExtractIconsW`/`ExtractIconExW` first to avoid initializing heavy Shell COM caches.
pub fn extract_app_icon(path_str: &str, size_px: u32) -> Option<ExtractedIcon> {
    let trimmed = path_str.trim();
    if trimmed.is_empty() || !Path::new(trimmed).exists() {
        return None;
    }
    let sz = size_px.clamp(16, 128) as i32;
    let wide = HSTRING::from(trimmed);

    if let Some(icon) = extract_via_private_extract(&wide, sz) {
        return Some(icon);
    }
    if let Some(icon) = extract_via_extract_icon_ex(&wide, sz) {
        return Some(icon);
    }

    let _com = ComGuard::ensure_sta();
    unsafe {
        if let Ok(factory) = SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(&wide, None)
            && let Ok(hbmp) = factory.GetImage(SIZE { cx: sz, cy: sz }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)
        {
            let _hbmp_guard = HbmpGuard(hbmp);
            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            if !mem_dc.is_invalid() {
                let mut bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: sz,
                        biHeight: -sz,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut pixels = vec![0u8; (sz as usize) * (sz as usize) * 4];
                let lines = GetDIBits(
                    mem_dc,
                    hbmp,
                    0,
                    sz as u32,
                    Some(pixels.as_mut_ptr() as *mut _),
                    &mut bmi,
                    DIB_RGB_COLORS,
                );
                let _ = DeleteDC(mem_dc);
                let _ = ReleaseDC(None, screen_dc);
                if lines > 0 {
                    bgra_to_rgba_premul(&mut pixels);
                    return Some(ExtractedIcon {
                        width: sz as u32,
                        height: sz as u32,
                        rgba_premul: pixels,
                    });
                }
            } else {
                let _ = ReleaseDC(None, screen_dc);
            }
        }
    }
    None
}

struct FindProcWindow {
    target_basename: String,
    found: Option<HWND>,
}

unsafe extern "system" fn enum_proc_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = unsafe { &mut *(lparam.0 as *mut FindProcWindow) };
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }
        if !IsIconic(hwnd).as_bool() {
            let mut r = RECT::default();
            if GetWindowRect(hwnd, &mut r).is_err() || (r.right - r.left) < 40 || (r.bottom - r.top) < 40 {
                return BOOL(1);
            }
        }
        let mut pid = 0u32;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return BOOL(1);
        }
        let Ok(proc_h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return BOOL(1);
        };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            proc_h,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(proc_h);
        if ok && len > 0 {
            let full = String::from_utf16_lossy(&buf[..len as usize]);
            if process_basename(&full) == ctx.target_basename {
                ctx.found = Some(hwnd);
                return BOOL(0);
            }
        }
    }
    BOOL(1)
}

/// Restores and brings an already-open window matching `exe_path`'s basename to foreground.
pub fn focus_existing_window_by_exe(exe_path: &str) -> bool {
    let base = process_basename(exe_path);
    if base.is_empty() {
        return false;
    }
    let mut state = FindProcWindow {
        target_basename: base,
        found: None,
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_proc_window),
            LPARAM(&mut state as *mut FindProcWindow as isize),
        );
        let Some(hwnd) = state.found else {
            return false;
        };
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        }
        let fg = GetForegroundWindow();
        let fg_tid = if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let target_tid = GetWindowThreadProcessId(hwnd, None);
        let attached = fg_tid != 0
            && target_tid != 0
            && fg_tid != target_tid
            && AttachThreadInput(fg_tid, target_tid, true).as_bool();
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        if attached {
            let _ = AttachThreadInput(fg_tid, target_tid, false);
        }
        true
    }
}

pub fn find_brave_executable() -> Option<PathBuf> {
    let mut candidates = vec![
        PathBuf::from(r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe"),
        PathBuf::from(r"C:\Program Files (x86)\BraveSoftware\Brave-Browser\Application\brave.exe"),
    ];
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local).join(r"BraveSoftware\Brave-Browser\Application\brave.exe"),
        );
    }
    candidates.into_iter().find(|p| p.exists())
}

fn send_alt_space_hotkey() {
    let make_key = |vk: VIRTUAL_KEY, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let inputs = [
        make_key(VK_LMENU, Default::default()),
        make_key(VK_SPACE, Default::default()),
        make_key(VK_SPACE, KEYEVENTF_KEYUP),
        make_key(VK_LMENU, KEYEVENTF_KEYUP),
    ];
    unsafe {
        let _ = SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

fn shell_open(target: &str, params: Option<&str>) -> Result<(), String> {
    let wide_target = HSTRING::from(target);
    let wide_params = params.map(HSTRING::from);
    let params_pcw = wide_params
        .as_ref()
        .map(|h| PCWSTR(h.as_ptr()))
        .unwrap_or(PCWSTR::null());
    unsafe {
        let hinst = ShellExecuteW(
            Some(HWND::default()),
            w!("open"),
            &wide_target,
            params_pcw,
            None,
            SW_SHOWNORMAL,
        );
        if (hinst.0 as usize) <= 32 {
            Err(format!("ShellExecuteW failed ({}) for {}", hinst.0 as usize, target))
        } else {
            Ok(())
        }
    }
}

pub fn launch_quick_app(entry: &QuickAppEntry) -> Result<(), String> {
    match entry.kind {
        QuickAppKind::BuiltinScreenshot => Ok(()),
        QuickAppKind::ShortcutAltSpace => {
            if entry.target.trim().is_empty() {
                return Err("empty Google shortcut target".into());
            }
            send_alt_space_hotkey();
            Ok(())
        }
        QuickAppKind::BraveUrl => {
            let url = entry.target.trim();
            if url.is_empty() || (!url.starts_with("https://") && !url.starts_with("http://")) {
                return Err(format!("invalid web URL: {}", url));
            }
            if let Some(brave) = find_brave_executable() {
                let b_str = brave.to_string_lossy();
                shell_open(&b_str, Some(url))
            } else {
                shell_open(url, None)
            }
        }
        QuickAppKind::Exe => {
            let target = entry.target.trim();
            if target.is_empty() {
                return Err("empty executable path".into());
            }
            let base = process_basename(target);
            // Everything.exe running -startup should open a search window cleanly via ShellExecuteW;
            // single-instance tray/minimized desktop apps (ZapFast/Spotifast/Taskmgr) restore if visible/minimized first.
            if base != "everything.exe" && focus_existing_window_by_exe(target) {
                return Ok(());
            }
            if !Path::new(target).exists() {
                return Err(format!("application not found: {}", target));
            }
            let arg_line = if entry.args.is_empty() {
                None
            } else {
                Some(entry.args.join(" "))
            };
            shell_open(target, arg_line.as_deref())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_basename_and_real_system_icon() {
        assert_eq!(process_basename(r"C:\Windows\System32\Taskmgr.exe"), "taskmgr.exe");
        assert_eq!(process_basename(r"C:\Program Files\Everything\Everything.exe"), "everything.exe");

        let icon = extract_app_icon(r"C:\Windows\System32\Taskmgr.exe", 32)
            .expect("Taskmgr.exe icon should extract natively");
        assert_eq!(icon.width, 32);
        assert_eq!(icon.height, 32);
        assert_eq!(icon.rgba_premul.len(), 32 * 32 * 4);
        assert!(icon.rgba_premul.iter().skip(3).step_by(4).any(|&a| a > 0));
    }

    #[test]
    fn quick_app_rejects_empty_and_invalid_targets() {
        let bad_exe = QuickAppEntry {
            id: "empty".into(),
            label: "Bad".into(),
            kind: QuickAppKind::Exe,
            target: "".into(),
            args: Vec::new(),
        };
        assert_eq!(launch_quick_app(&bad_exe).unwrap_err(), "empty executable path");

        let bad_url = QuickAppEntry {
            id: "badurl".into(),
            label: "BadUrl".into(),
            kind: QuickAppKind::BraveUrl,
            target: "javascript:alert(1)".into(),
            args: Vec::new(),
        };
        assert!(launch_quick_app(&bad_url).unwrap_err().contains("invalid web URL"));
    }
}
