use crate::platform::WM_APP_SCREENSHOT_DONE;
use crate::services::clipboard::write_clipboard_bgra_dib;
use std::cell::RefCell;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use tiny_skia::{IntSize, Pixmap};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_OVER, AlphaBlend, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BitBlt,
    CAPTUREBLT, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, CreatePen,
    CreateSolidBrush, DIB_RGB_COLORS, DeleteDC, DeleteObject, DrawTextW, GetDC, GetStockObject,
    HBITMAP, HDC, HGDIOBJ, HOLLOW_BRUSH, PS_SOLID, PatBlt, ReleaseDC, SRCCOPY, SelectObject,
    SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, RegisterHotKey, ReleaseCapture, SetCapture, UnregisterHotKey, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GWLP_USERDATA, GetMessageW, GetSystemMetrics, GetWindowLongPtrW, IDC_CROSS, IsWindow,
    LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassExW, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOW, SetForegroundWindow,
    SetWindowLongPtrW, TranslateMessage, WM_CAPTURECHANGED, WM_DESTROY, WM_ERASEBKGND, WM_HOTKEY,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT, WM_RBUTTONUP,
    WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::w;

const HOTKEY_CAPTURE_ESC: i32 = 1;

type ScreenshotOutcome = Result<Option<PathBuf>, String>;
static SCREENSHOT_ACTIVE: AtomicBool = AtomicBool::new(false);
static LAST_SCREENSHOT_OUT: OnceLock<Mutex<Option<ScreenshotOutcome>>> = OnceLock::new();

fn result_slot() -> &'static Mutex<Option<ScreenshotOutcome>> {
    LAST_SCREENSHOT_OUT.get_or_init(|| Mutex::new(None))
}

pub fn take_last_screenshot_result() -> Option<ScreenshotOutcome> {
    result_slot().lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Normalizes drag start/end coordinates into `[left, top, width, height]`, rejecting clicks `< 8x8 px`.
pub fn normalize_drag_rect(x0: i32, y0: i32, x1: i32, y1: i32, max_w: i32, max_h: i32) -> Option<[i32; 4]> {
    let l = x0.min(x1).clamp(0, max_w.max(0));
    let t = y0.min(y1).clamp(0, max_h.max(0));
    let r = x0.max(x1).clamp(0, max_w.max(0));
    let b = y0.max(y1).clamp(0, max_h.max(0));
    let w = r - l;
    let h = b - t;
    if w >= 8 && h >= 8 {
        Some([l, t, w, h])
    } else {
        None
    }
}

/// Crops a top-down opaque BGRA buffer `[src_w x src_h]` to `[rx, ry, rw, rh]`, returning `(bgra, rgba_premul)`.
pub fn crop_bgra_region(
    src_bgra: &[u8],
    src_w: u32,
    src_h: u32,
    rx: u32,
    ry: u32,
    rw: u32,
    rh: u32,
) -> Option<(Vec<u8>, Vec<u8>)> {
    if rw == 0
        || rh == 0
        || rx.checked_add(rw).is_none_or(|end| end > src_w)
        || ry.checked_add(rh).is_none_or(|end| end > src_h)
    {
        return None;
    }
    let expected = (src_w as usize).checked_mul(src_h as usize)?.checked_mul(4)?;
    if src_bgra.len() < expected {
        return None;
    }
    let out_len = (rw as usize).checked_mul(rh as usize)?.checked_mul(4)?;
    let mut bgra = Vec::with_capacity(out_len);
    let mut rgba = Vec::with_capacity(out_len);
    let src_stride = (src_w as usize) * 4;
    for row in 0..rh as usize {
        let row_off = ((ry as usize) + row) * src_stride + (rx as usize) * 4;
        let slice = &src_bgra[row_off..row_off + (rw as usize) * 4];
        for px in slice.as_chunks::<4>().0 {
            bgra.extend_from_slice(&[px[0], px[1], px[2], 255]);
            rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
        }
    }
    Some((bgra, rgba))
}

pub fn save_rgba_png(path: &Path, rgba_premul: Vec<u8>, width: u32, height: u32) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create screenshots dir {:?}: {}", parent, e))?;
    }
    let size = IntSize::from_wh(width, height).ok_or("invalid PNG dimensions")?;
    let pm = Pixmap::from_vec(rgba_premul, size).ok_or("Pixmap::from_vec failed")?;
    let png_bytes = pm.encode_png().map_err(|e| format!("PNG encode failed: {}", e))?;
    std::fs::write(path, png_bytes).map_err(|e| format!("failed to write PNG {:?}: {}", path, e))
}

struct CaptureDib {
    mem_dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bgra: Vec<u8>,
    width: u32,
    height: u32,
}

impl Drop for CaptureDib {
    fn drop(&mut self) {
        unsafe {
            if !self.mem_dc.is_invalid() {
                if !self.old.is_invalid() {
                    let _ = SelectObject(self.mem_dc, self.old);
                }
                if !self.bmp.is_invalid() {
                    let _ = DeleteObject(self.bmp.into());
                }
                let _ = DeleteDC(self.mem_dc);
            } else if !self.bmp.is_invalid() {
                let _ = DeleteObject(self.bmp.into());
            }
        }
    }
}

struct CompatibleSurface {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
}

impl CompatibleSurface {
    fn new(screen_dc: HDC, w: i32, h: i32) -> Result<Self, String> {
        unsafe {
            let dc = CreateCompatibleDC(Some(screen_dc));
            if dc.is_invalid() {
                return Err("CreateCompatibleDC failed".into());
            }
            let bmp = CreateCompatibleBitmap(screen_dc, w, h);
            if bmp.is_invalid() {
                let _ = DeleteDC(dc);
                return Err("CreateCompatibleBitmap failed".into());
            }
            let old = SelectObject(dc, HGDIOBJ(bmp.0));
            if old.is_invalid() {
                let _ = DeleteObject(bmp.into());
                let _ = DeleteDC(dc);
                return Err("SelectObject failed".into());
            }
            Ok(Self { dc, bmp, old })
        }
    }
}

impl Drop for CompatibleSurface {
    fn drop(&mut self) {
        unsafe {
            if !self.dc.is_invalid() {
                if !self.old.is_invalid() {
                    let _ = SelectObject(self.dc, self.old);
                }
                if !self.bmp.is_invalid() {
                    let _ = DeleteObject(self.bmp.into());
                }
                let _ = DeleteDC(self.dc);
            } else if !self.bmp.is_invalid() {
                let _ = DeleteObject(self.bmp.into());
            }
        }
    }
}

pub fn capture_virtual_screen_bgra() -> Result<(i32, i32, u32, u32, Vec<u8>), String> {
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1) as u32;
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1) as u32;
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return Err("GetDC(None) failed".into());
        }
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        if mem_dc.is_invalid() {
            let _ = ReleaseDC(None, screen_dc);
            return Err("CreateCompatibleDC failed".into());
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: vw as i32,
                biHeight: -(vh as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(bmp) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
            return Err("CreateDIBSection failed".into());
        };
        let old = SelectObject(mem_dc, HGDIOBJ(bmp.0));
        let mut blt_res = BitBlt(mem_dc, 0, 0, vw as i32, vh as i32, Some(screen_dc), vx, vy, SRCCOPY | CAPTUREBLT);
        if blt_res.is_err() {
            blt_res = BitBlt(mem_dc, 0, 0, vw as i32, vh as i32, Some(screen_dc), vx, vy, SRCCOPY);
        }
        let ok = blt_res.is_ok();
        let err_detail = blt_res.err().map(|e| {
            format!(
                "BitBlt virtual screen capture failed: {} (screen_dc={:?}, mem_dc={:?}, bmp={:?}, old={:?}, rect={},{},{}x{})",
                e, screen_dc.0, mem_dc.0, bmp.0, old.0, vx, vy, vw, vh
            )
        });
        let len = (vw as usize) * (vh as usize) * 4;
        let mut bgra = vec![0u8; len];
        if ok && !bits.is_null() {
            std::ptr::copy_nonoverlapping(bits as *const u8, bgra.as_mut_ptr(), len);
        }
        let _ = SelectObject(mem_dc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
        if let Some(msg) = err_detail {
            return Err(msg);
        }
        Ok((vx, vy, vw, vh, bgra))
    }
}

fn create_dib_from_bgra(bgra: Vec<u8>, w: u32, h: u32) -> Result<CaptureDib, String> {
    unsafe {
        let screen_dc = GetDC(None);
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        if !screen_dc.is_invalid() {
            let _ = ReleaseDC(None, screen_dc);
        }
        if mem_dc.is_invalid() {
            return Err("CreateCompatibleDC failed".into());
        }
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
        let Ok(bmp) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mem_dc);
            return Err("CreateDIBSection failed".into());
        };
        let old = SelectObject(mem_dc, HGDIOBJ(bmp.0));
        if old.is_invalid() {
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem_dc);
            return Err("SelectObject failed".into());
        }
        let expected_len = (w as usize).checked_mul(h as usize).and_then(|n| n.checked_mul(4));
        if !bits.is_null() && expected_len == Some(bgra.len()) {
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len());
        }
        Ok(CaptureDib {
            mem_dc,
            bmp,
            old,
            bgra,
            width: w,
            height: h,
        })
    }
}

struct CaptureState {
    dib: CaptureDib,
    dim: CompatibleSurface,
    back: CompatibleSurface,
    dragging: bool,
    start_x: i32,
    start_y: i32,
    cur_x: i32,
    cur_y: i32,
    save_dir: PathBuf,
    outcome: Option<Result<Option<PathBuf>, String>>,
}

unsafe extern "system" fn capture_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_ERASEBKGND {
        return LRESULT(1);
    }
    if msg == WM_DESTROY {
        unsafe {
            let _ = UnregisterHotKey(Some(hwnd), HOTKEY_CAPTURE_ESC);
            PostQuitMessage(0);
        }
        return LRESULT(0);
    }
    if msg == WM_NCDESTROY {
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
    }

    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if ptr == 0 {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let cell = unsafe { &*(ptr as *const RefCell<CaptureState>) };
    match msg {
        WM_HOTKEY if wparam.0 as i32 == HOTKEY_CAPTURE_ESC => {
            let was_dragging = if let Ok(mut st) = cell.try_borrow_mut() {
                let d = st.dragging;
                st.dragging = false;
                st.outcome = Some(Ok(None));
                d
            } else {
                false
            };
            unsafe {
                if was_dragging {
                    let _ = ReleaseCapture();
                }
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 as u16 == VK_ESCAPE.0 => {
            let was_dragging = if let Ok(mut st) = cell.try_borrow_mut() {
                let d = st.dragging;
                st.dragging = false;
                st.outcome = Some(Ok(None));
                d
            } else {
                false
            };
            unsafe {
                if was_dragging {
                    let _ = ReleaseCapture();
                }
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let was_dragging = if let Ok(mut st) = cell.try_borrow_mut() {
                let d = st.dragging;
                st.dragging = false;
                st.outcome = Some(Ok(None));
                d
            } else {
                false
            };
            unsafe {
                if was_dragging {
                    let _ = ReleaseCapture();
                }
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            let changed = if let Ok(mut st) = cell.try_borrow_mut() {
                let d = st.dragging;
                st.dragging = false;
                d
            } else {
                false
            };
            if changed {
                unsafe {
                    let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let changed = if let Ok(mut st) = cell.try_borrow_mut() {
                st.dragging = true;
                st.start_x = x;
                st.start_y = y;
                st.cur_x = x;
                st.cur_y = y;
                true
            } else {
                false
            };
            if changed {
                unsafe {
                    let _ = SetCapture(hwnd);
                    let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let should_paint = if let Ok(mut st) = cell.try_borrow_mut() {
                if st.dragging {
                    st.cur_x = (lparam.0 & 0xFFFF) as i16 as i32;
                    st.cur_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if should_paint {
                unsafe {
                    let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(hwnd), None, false);
                }
                return LRESULT(0);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_LBUTTONUP => {
            enum UpAction {
                Ignore,
                Cancel,
                Save {
                    bgra_crop: Vec<u8>,
                    rgba_crop: Vec<u8>,
                    rw: u32,
                    rh: u32,
                    save_dir: PathBuf,
                },
            }
            let action = if let Ok(mut st) = cell.try_borrow_mut() {
                if !st.dragging {
                    UpAction::Ignore
                } else {
                    st.dragging = false;
                    st.cur_x = (lparam.0 & 0xFFFF) as i16 as i32;
                    st.cur_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    if let Some([rx, ry, rw, rh]) = normalize_drag_rect(
                        st.start_x,
                        st.start_y,
                        st.cur_x,
                        st.cur_y,
                        st.dib.width as i32,
                        st.dib.height as i32,
                    ) {
                        if let Some((bgra_crop, rgba_crop)) = crop_bgra_region(
                            &st.dib.bgra,
                            st.dib.width,
                            st.dib.height,
                            rx as u32,
                            ry as u32,
                            rw as u32,
                            rh as u32,
                        ) {
                            UpAction::Save {
                                bgra_crop,
                                rgba_crop,
                                rw: rw as u32,
                                rh: rh as u32,
                                save_dir: st.save_dir.clone(),
                            }
                        } else {
                            st.outcome = Some(Ok(None));
                            UpAction::Cancel
                        }
                    } else {
                        st.outcome = Some(Ok(None));
                        UpAction::Cancel
                    }
                }
            } else {
                UpAction::Ignore
            };

            match action {
                UpAction::Ignore => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
                UpAction::Cancel => {
                    unsafe {
                        let _ = ReleaseCapture();
                        let _ = DestroyWindow(hwnd);
                    }
                    LRESULT(0)
                }
                UpAction::Save {
                    bgra_crop,
                    rgba_crop,
                    rw,
                    rh,
                    save_dir,
                } => {
                    // RefCell borrow is dropped before calling ReleaseCapture, clipboard, or DestroyWindow.
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    let _ = write_clipboard_bgra_dib(hwnd, &bgra_crop, rw, rh);
                    let lt = unsafe { GetLocalTime() };
                    let fname = format!(
                        "shot_{:04}{:02}{:02}_{:02}{:02}{:02}_{:03}.png",
                        lt.wYear, lt.wMonth, lt.wDay, lt.wHour, lt.wMinute, lt.wSecond, lt.wMilliseconds
                    );
                    let out_path = save_dir.join(fname);
                    let outcome = save_rgba_png(&out_path, rgba_crop, rw, rh).map(|_| Some(out_path));
                    if let Ok(mut st) = cell.try_borrow_mut() {
                        st.outcome = Some(outcome);
                    }
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                    LRESULT(0)
                }
            }
        }
        WM_PAINT => unsafe {
            let mut ps = windows::Win32::Graphics::Gdi::PAINTSTRUCT::default();
            let hdc = windows::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut ps);
            if let Ok(st) = cell.try_borrow() {
                let w = st.dib.width as i32;
                let h = st.dib.height as i32;
                let _ = BitBlt(st.back.dc, 0, 0, w, h, Some(st.dib.mem_dc), 0, 0, SRCCOPY);
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 105,
                    AlphaFormat: 0,
                };
                let _ = AlphaBlend(st.back.dc, 0, 0, w, h, st.dim.dc, 0, 0, 1, 1, blend);

                if st.dragging
                    && let Some([rx, ry, rw, rh]) =
                        normalize_drag_rect(st.start_x, st.start_y, st.cur_x, st.cur_y, w, h)
                {
                    let _ = BitBlt(st.back.dc, rx, ry, rw, rh, Some(st.dib.mem_dc), rx, ry, SRCCOPY);
                    let pen = CreatePen(PS_SOLID, 2, windows::Win32::Foundation::COLORREF(0x00FF840A));
                    if !pen.is_invalid() {
                        let old_pen = SelectObject(st.back.dc, HGDIOBJ(pen.0));
                        let old_br = SelectObject(st.back.dc, GetStockObject(HOLLOW_BRUSH));
                        let _ = windows::Win32::Graphics::Gdi::Rectangle(st.back.dc, rx, ry, rx + rw, ry + rh);
                        let _ = SelectObject(st.back.dc, old_br);
                        let _ = SelectObject(st.back.dc, old_pen);
                        let _ = DeleteObject(pen.into());
                    }

                    let lbl = format!("{} × {}", rw, rh);
                    let mut wide: Vec<u16> = lbl.encode_utf16().collect();
                    let ty = if ry > 28 { ry - 26 } else { ry + 6 };
                    let mut tr = RECT {
                        left: rx,
                        top: ty,
                        right: rx + 110,
                        bottom: ty + 22,
                    };
                    let bg_br = CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x00101014));
                    if !bg_br.is_invalid() {
                        let _ = windows::Win32::Graphics::Gdi::FillRect(st.back.dc, &tr, bg_br);
                        let _ = DeleteObject(bg_br.into());
                    }
                    let _ = SetBkMode(st.back.dc, TRANSPARENT);
                    let _ = SetTextColor(st.back.dc, windows::Win32::Foundation::COLORREF(0x00FFFFFF));
                    let _ = DrawTextW(
                        st.back.dc,
                        &mut wide,
                        &mut tr,
                        windows::Win32::Graphics::Gdi::DT_CENTER
                            | windows::Win32::Graphics::Gdi::DT_VCENTER
                            | windows::Win32::Graphics::Gdi::DT_SINGLELINE,
                    );
                }
                let _ = BitBlt(hdc, 0, 0, w, h, Some(st.back.dc), 0, 0, SRCCOPY);
            }
            let _ = windows::Win32::Graphics::Gdi::EndPaint(hwnd, &ps);
            LRESULT(0)
        },
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Launches a non-blocking borderless virtual-screen region screenshotter on a worker thread.
/// Posts `WM_APP_SCREENSHOT_DONE` to `owner_raw` when completed or cancelled.
pub fn begin_area_screenshot(owner_raw: isize, save_dir: PathBuf) -> bool {
    if SCREENSHOT_ACTIVE.swap(true, Ordering::SeqCst) {
        return false;
    }
    let spawned = std::thread::Builder::new()
        .name("area-screenshot".into())
        .spawn(move || {
            // Brief settle so main overlay SW_HIDE completes in DWM before BitBlt captures screen.
            std::thread::sleep(std::time::Duration::from_millis(65));
            let res = run_capture_session(save_dir);
            *result_slot().lock().unwrap_or_else(|e| e.into_inner()) = Some(res);
            SCREENSHOT_ACTIVE.store(false, Ordering::SeqCst);
            if owner_raw != 0 {
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(owner_raw as *mut _)),
                        WM_APP_SCREENSHOT_DONE,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        });
    if spawned.is_err() {
        SCREENSHOT_ACTIVE.store(false, Ordering::SeqCst);
        return false;
    }
    true
}

fn run_capture_session(save_dir: PathBuf) -> Result<Option<PathBuf>, String> {
    let (vx, vy, vw, vh, bgra) = capture_virtual_screen_bgra()?;
    let dib = create_dib_from_bgra(bgra, vw, vh)?;

    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return Err("GetDC(None) failed".into());
        }
        let dim_res = CompatibleSurface::new(screen_dc, 1, 1);
        let back_res = CompatibleSurface::new(screen_dc, vw as i32, vh as i32);
        let _ = ReleaseDC(None, screen_dc);
        let dim = dim_res?;
        let back = back_res?;
        let _ = PatBlt(dim.dc, 0, 0, 1, 1, windows::Win32::Graphics::Gdi::BLACKNESS);

        let hmod = GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW: {}", e))?;
        let cls = w!("LightIslandScreenshot");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(capture_wnd_proc),
            hInstance: hmod.into(),
            hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
            lpszClassName: cls,
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            cls,
            w!("LightIslandCapture"),
            WS_POPUP,
            vx,
            vy,
            vw as i32,
            vh as i32,
            None,
            None,
            Some(hmod.into()),
            None,
        )
        .map_err(|e| format!("capture CreateWindowExW: {}", e))?;

        let state = Box::new(RefCell::new(CaptureState {
            dib,
            dim,
            back,
            dragging: false,
            start_x: 0,
            start_y: 0,
            cur_x: 0,
            cur_y: 0,
            save_dir,
            outcome: None,
        }));
        let ptr = Box::into_raw(state);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        let _ = RegisterHotKey(
            Some(hwnd),
            HOTKEY_CAPTURE_ESC,
            HOT_KEY_MODIFIERS(0),
            VK_ESCAPE.0 as u32,
        );
        let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);

        let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if IsWindow(Some(hwnd)).as_bool() {
            let _ = UnregisterHotKey(Some(hwnd), HOTKEY_CAPTURE_ESC);
            let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(hwnd);
        }
        let finished = Box::from_raw(ptr);
        let mut st = finished.borrow_mut();
        st.outcome.take().unwrap_or(Ok(None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_drag_rects_and_crops_bgra_to_png() {
        assert_eq!(normalize_drag_rect(100, 100, 104, 104, 1920, 1080), None);
        assert_eq!(normalize_drag_rect(200, 150, 100, 50, 1920, 1080), Some([100, 50, 100, 100]));

        // 4x4 BGRA source (blue pixel = [255, 10, 20, 255])
        let mut src = vec![0u8; 4 * 4 * 4];
        for px in src.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[255, 10, 20, 255]);
        }
        let (bgra, rgba) = crop_bgra_region(&src, 4, 4, 1, 1, 2, 2).expect("crop 2x2");
        assert_eq!(&bgra[0..4], &[255, 10, 20, 255]);
        assert_eq!(&rgba[0..4], &[20, 10, 255, 255]);

        let out = std::env::temp_dir().join(format!("light_island_shot_{}.png", std::process::id()));
        save_rgba_png(&out, rgba, 2, 2).expect("PNG write");
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(&bytes[0..8], b"\x89PNG\r\n\x1a\n");
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn virtual_screen_capture_succeeds_on_windows() {
        // Always exercise real Win32 GDI CreateDIBSection -> CreateCompatibleDC -> BitBlt -> DIB readback.
        unsafe {
            let sdc = GetDC(None);
            let src_dc = CreateCompatibleDC(Some(sdc));
            let dst_dc = CreateCompatibleDC(Some(sdc));
            let _ = ReleaseDC(None, sdc);
            let src_dib = create_dib_from_bgra(vec![10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, 100, 110, 120, 255], 2, 2)
                .expect("create_dib_from_bgra 2x2");
            let mut out_bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: 2,
                    biHeight: -2,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let out_bmp = CreateDIBSection(Some(dst_dc), &bmi, DIB_RGB_COLORS, &mut out_bits, None, 0)
                .expect("CreateDIBSection 2x2");
            let old_dst = SelectObject(dst_dc, HGDIOBJ(out_bmp.0));
            let _ = DeleteDC(src_dc);
            BitBlt(dst_dc, 0, 0, 2, 2, Some(src_dib.mem_dc), 0, 0, SRCCOPY)
                .expect("offscreen DIB BitBlt");
            let copied = std::slice::from_raw_parts(out_bits as *const u8, 16).to_vec();
            assert_eq!(&copied[0..4], &[10, 20, 30, 255]);
            let _ = SelectObject(dst_dc, old_dst);
            let _ = DeleteObject(out_bmp.into());
            let _ = DeleteDC(dst_dc);
        }

        // Also test live virtual-screen readback; in non-interactive desktops (CI / isolated exebox-*),
        // Windows intentionally blocks GetDC(None) screen BitBlt with ERROR_INVALID_HANDLE (0x80070006).
        match capture_virtual_screen_bgra() {
            Ok((_vx, _vy, vw, vh, bgra)) => {
                assert!(vw > 0 && vh > 0);
                assert_eq!(bgra.len(), (vw as usize) * (vh as usize) * 4);
            }
            Err(err) if err.contains("0x80070006") => {
                eprintln!("Skipping live virtual-screen assertion in isolated desktop: {err}");
            }
            Err(err) => panic!("unexpected virtual capture failure: {err}"),
        }
    }
}
