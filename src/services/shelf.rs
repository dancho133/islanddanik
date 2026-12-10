use crate::platform::{SENSOR_SHELF, WM_APP_SHELF_DRAG_OVER, WM_APP_SHELF_DROP, post_sensor_wake};
use crate::sensors::media::CoverArt;
use std::collections::HashSet;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{FILETIME, HWND, LPARAM, POINTL, SYSTEMTIME, WPARAM};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, GUID_WICPixelFormat32bppPBGRA,
    IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL,
};
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, DoDragDrop, IDropSource, IDropSource_Impl,
    IDropTarget, IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{
    BHID_DataObject, DragQueryFileW, HDROP, IShellItem, SHCreateItemFromParsingName, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL};
use windows::core::{BOOL, HRESULT, HSTRING, Ref, implement, w};

pub const MAX_SHELF_ITEMS: usize = 12;
const MAX_SHELF_IMAGE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_WIC_SOURCE_DIM: u32 = 8192;
pub const SHELF_THUMB_MAX_W: u32 = 512;
pub const SHELF_THUMB_MAX_H: u32 = 256;

// Standard OLE drag-drop status HRESULTs from <winerror.h>
const DRAGDROP_S_DROP: i32 = 0x00040100;
const DRAGDROP_S_CANCEL: i32 = 0x00040101;
const DRAGDROP_S_USEDEFAULTCURSORS: i32 = 0x00040102;
const MK_LBUTTON: u32 = 0x0001;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShelfItem {
    pub path: PathBuf,
    pub display_name: String,
    pub size_label: String,
    pub is_dir: bool,
    pub is_image: bool,
    pub is_screenshot: bool,
    pub modified_unix_secs: u64,
    pub time_label: String,
    pub thumb: Option<Arc<CoverArt>>,
}

#[derive(Debug, Clone, Default)]
pub struct FileShelf {
    items: Vec<ShelfItem>,
}

pub fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn is_image_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "ico"
    )
}

pub fn is_screenshot_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("shot_") else {
        return false;
    };
    let bytes = rest.as_bytes();
    bytes.len() >= 15
        && bytes[..8].iter().all(|b| b.is_ascii_digit())
        && bytes[8] == b'_'
        && bytes[9..15].iter().all(|b| b.is_ascii_digit())
}

pub fn unix_secs_to_hhmm(unix_secs: u64) -> String {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn FileTimeToLocalFileTime(lpFileTime: *const FILETIME, lpLocalFileTime: *mut FILETIME) -> i32;
        fn FileTimeToSystemTime(lpFileTime: *const FILETIME, lpSystemTime: *mut SYSTEMTIME) -> i32;
    }
    const WIN_EPOCH_DELTA_100NS: u64 = 116_444_736_000_000_000;
    let ticks = unix_secs
        .saturating_mul(10_000_000)
        .saturating_add(WIN_EPOCH_DELTA_100NS);
    let ft_utc = FILETIME {
        dwLowDateTime: (ticks & 0xFFFF_FFFF) as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut ft_local = FILETIME::default();
    let mut st = SYSTEMTIME::default();
    unsafe {
        if FileTimeToLocalFileTime(&ft_utc, &mut ft_local) != 0
            && FileTimeToSystemTime(&ft_local, &mut st) != 0
        {
            return format!("{:02}:{:02}", st.wHour, st.wMinute);
        }
    }
    let day_secs = unix_secs % 86_400;
    format!("{:02}:{:02}", day_secs / 3600, (day_secs % 3600) / 60)
}

fn build_shelf_item(path: PathBuf) -> Option<ShelfItem> {
    let meta = std::fs::metadata(&path).ok()?;
    let display_name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let is_dir = meta.is_dir();
    let is_image = !is_dir && is_image_extension(&path);
    let is_screenshot = is_image && is_screenshot_filename(&display_name);
    let modified_unix_secs = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let time_label = if modified_unix_secs > 0 {
        unix_secs_to_hhmm(modified_unix_secs)
    } else {
        String::new()
    };
    let size_label = if is_dir {
        "Folder".to_string()
    } else {
        format_file_size(meta.len())
    };
    Some(ShelfItem {
        path,
        display_name,
        size_label,
        is_dir,
        is_image,
        is_screenshot,
        modified_unix_secs,
        time_label,
        thumb: None,
    })
}

fn file_modified_unix_ns(path: &Path) -> u128 {
    std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

impl FileShelf {
    pub fn items(&self) -> &[ShelfItem] {
        &self.items
    }

    pub fn from_config_paths(paths: &[String]) -> Self {
        Self::from_config_paths_migrated(paths, false)
    }

    /// Loads persisted shelf paths; on `v5 -> v6` migration sorts legacy entries newest-first by `mtime`.
    pub fn from_config_paths_migrated(paths: &[String], sort_legacy_by_mtime: bool) -> Self {
        let mut shelf = Self::default();
        let mut seen = HashSet::new();
        for p_str in paths {
            if shelf.items.len() >= MAX_SHELF_ITEMS {
                break;
            }
            let path = PathBuf::from(p_str);
            let norm = path.to_string_lossy().to_lowercase();
            if !seen.insert(norm) {
                continue;
            }
            if let Some(item) = build_shelf_item(path) {
                shelf.items.push(item);
            }
        }
        if sort_legacy_by_mtime {
            shelf
                .items
                .sort_by_cached_key(|item| std::cmp::Reverse(file_modified_unix_ns(&item.path)));
        }
        shelf
    }

    /// Prepends newly dropped or captured paths at the front (index `0`), capping total items at `MAX_SHELF_ITEMS`.
    pub fn add_paths<I: IntoIterator<Item = PathBuf>>(&mut self, paths: I) -> usize {
        let mut existing: HashSet<String> = self
            .items
            .iter()
            .map(|i| i.path.to_string_lossy().to_lowercase())
            .collect();
        let mut fresh = Vec::new();
        for path in paths {
            let norm = path.to_string_lossy().to_lowercase();
            if existing.contains(&norm) {
                continue;
            }
            if let Some(item) = build_shelf_item(path) {
                existing.insert(norm);
                fresh.push(item);
            }
        }
        let added = fresh.len();
        if added > 0 {
            self.items.splice(0..0, fresh);
            self.items.truncate(MAX_SHELF_ITEMS);
        }
        added
    }

    pub fn apply_thumb(&mut self, path: &Path, modified_unix_secs: u64, thumb: Arc<CoverArt>) -> bool {
        let norm = path.to_string_lossy().to_lowercase();
        for item in &mut self.items {
            if item.path.to_string_lossy().to_lowercase() == norm
                && item.modified_unix_secs == modified_unix_secs
            {
                item.thumb = Some(thumb);
                return true;
            }
        }
        false
    }

    pub fn remove_at(&mut self, idx: usize) -> bool {
        if idx < self.items.len() {
            self.items.remove(idx);
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn config_paths(&self) -> Vec<String> {
        self.items
            .iter()
            .map(|i| i.path.to_string_lossy().into_owned())
            .collect()
    }
}

fn decode_image_with_wic(
    wic: &IWICImagingFactory,
    path: &Path,
    max_w: u32,
    max_h: u32,
    premul: bool,
) -> Option<CoverArt> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_SHELF_IMAGE_BYTES {
        return None;
    }
    let encoded = std::fs::read(path).ok()?;
    unsafe {
        let stream = wic.CreateStream().ok()?;
        stream.InitializeFromMemory(&encoded).ok()?;
        let decoder = wic
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 || w > MAX_WIC_SOURCE_DIM || h > MAX_WIC_SOURCE_DIM {
            return None;
        }
        let sx = (max_w.max(1) as f32) / (w as f32);
        let sy = (max_h.max(1) as f32) / (h as f32);
        let scale = sx.min(sy).min(1.0);
        let dst_w = ((w as f32) * scale).round().max(1.0) as u32;
        let dst_h = ((h as f32) * scale).round().max(1.0) as u32;

        let src: IWICBitmapSource = if dst_w != w || dst_h != h {
            let scaler = wic.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(&frame, dst_w, dst_h, WICBitmapInterpolationModeFant)
                .ok()?;
            scaler.into()
        } else {
            frame.into()
        };
        let fmt = if premul {
            &GUID_WICPixelFormat32bppPBGRA
        } else {
            &GUID_WICPixelFormat32bppBGRA
        };
        let converter = wic.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &src,
                fmt,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
        let stride = dst_w.checked_mul(4)?;
        let total = (stride as usize).checked_mul(dst_h as usize)?;
        let mut bgra = vec![0u8; total];
        converter.CopyPixels(std::ptr::null(), stride, &mut bgra).ok()?;
        Some(CoverArt {
            width: dst_w,
            height: dst_h,
            bgra_premul: bgra,
        })
    }
}

/// Decodes a shelved image file via WIC (`premul = false` for clipboard `CF_DIB`, `true` for tiny-skia).
pub fn decode_image_file_bgra(
    path: &Path,
    max_w: u32,
    max_h: u32,
    premul: bool,
) -> Option<CoverArt> {
    struct ComUninit(bool);
    impl Drop for ComUninit {
        fn drop(&mut self) {
            if self.0 {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }
    let _com = ComUninit(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok());
    let wic: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }.ok()?;
    decode_image_with_wic(&wic, path, max_w, max_h, premul)
}

enum ThumbJob {
    Decode(Vec<(PathBuf, u64)>),
    Stop,
}

type ThumbReadyList = Vec<(PathBuf, u64, Arc<CoverArt>)>;

pub struct ShelfThumbWorker {
    tx: mpsc::Sender<ThumbJob>,
    ready: Arc<Mutex<ThumbReadyList>>,
    inflight: Arc<Mutex<HashSet<(PathBuf, u64)>>>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl ShelfThumbWorker {
    pub fn start(hwnd_raw: isize) -> Self {
        let (tx, rx) = mpsc::channel::<ThumbJob>();
        let ready = Arc::new(Mutex::new(Vec::new()));
        let inflight = Arc::new(Mutex::new(HashSet::new()));
        let ready_bg = Arc::clone(&ready);
        let inflight_bg = Arc::clone(&inflight);

        let join = std::thread::Builder::new()
            .name("shelf-thumbs".into())
            .spawn(move || {
                struct ComUninit(bool);
                impl Drop for ComUninit {
                    fn drop(&mut self) {
                        if self.0 {
                            unsafe {
                                CoUninitialize();
                            }
                        }
                    }
                }
                let _com = ComUninit(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok());
                let mut wic: Option<IWICImagingFactory> = None;

                while let Ok(job) = rx.recv() {
                    let ThumbJob::Decode(batch) = job else {
                        break;
                    };
                    if wic.is_none() {
                        wic = unsafe {
                            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                        }
                        .ok();
                    }
                    let mut produced = false;
                    for (path, mtime) in batch {
                        if let Some(ref factory) = wic
                            && let Some(art) = decode_image_with_wic(
                                factory,
                                &path,
                                SHELF_THUMB_MAX_W,
                                SHELF_THUMB_MAX_H,
                                true,
                            )
                        {
                            let mut g = ready_bg.lock().unwrap_or_else(|e| e.into_inner());
                            g.push((path.clone(), mtime, Arc::new(art)));
                            if g.len() > MAX_SHELF_ITEMS * 2 {
                                let drain = g.len() - MAX_SHELF_ITEMS;
                                g.drain(0..drain);
                            }
                            produced = true;
                        }
                        inflight_bg
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .remove(&(path, mtime));
                    }
                    if produced {
                        post_sensor_wake(hwnd_raw, SENSOR_SHELF);
                    }
                }
            })
            .ok();

        Self {
            tx,
            ready,
            inflight,
            join,
        }
    }

    pub fn request_missing(&self, items: &[ShelfItem]) {
        let mut batch = Vec::new();
        {
            let mut guard = self.inflight.lock().unwrap_or_else(|e| e.into_inner());
            for item in items {
                if item.is_image && item.thumb.is_none() {
                    let key = (item.path.clone(), item.modified_unix_secs);
                    if guard.insert(key.clone()) {
                        batch.push(key);
                    }
                }
            }
        }
        if !batch.is_empty() {
            let _ = self.tx.send(ThumbJob::Decode(batch));
        }
    }

    pub fn take_ready(&self) -> ThumbReadyList {
        let mut guard = self.ready.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *guard)
    }
}

impl Drop for ShelfThumbWorker {
    fn drop(&mut self) {
        let _ = self.tx.send(ThumbJob::Stop);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

pub fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", (bytes as f64) / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", (bytes as f64) / (1024.0 * 1024.0))
    } else {
        format!("{:.1} GB", (bytes as f64) / (1024.0 * 1024.0 * 1024.0))
    }
}

fn is_untrusted_or_executable_shelf_path(path: &Path) -> bool {
    let raw = path.to_string_lossy();
    if raw.starts_with(r"\\") || raw.starts_with("//") {
        return true;
    }
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "exe" | "bat" | "cmd" | "com" | "msi" | "msix" | "ps1" | "psm1"
            | "vbs" | "vbe" | "js" | "jse" | "wsf" | "wsh" | "scr" | "pif"
            | "hta" | "lnk" | "cpl" | "reg" | "jar" | "dll"
    )
}

/// Opens a safe shelved file/folder with Shell `open`, or reveals executables/UNC paths in Explorer.
pub fn open_shelf_item(path: &Path) {
    if is_untrusted_or_executable_shelf_path(path) {
        let escaped = path.to_string_lossy().replace('"', "");
        let params = HSTRING::from(format!("/select,\"{}\"", escaped));
        unsafe {
            let _ = ShellExecuteW(
                Some(HWND::default()),
                w!("open"),
                w!("explorer.exe"),
                &params,
                None,
                SW_SHOWNORMAL,
            );
        }
        return;
    }
    let wide = HSTRING::from(path.as_os_str());
    unsafe {
        let _ = ShellExecuteW(
            Some(HWND::default()),
            w!("open"),
            &wide,
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

#[implement(IDropSource)]
struct ShelfDropSource;

impl IDropSource_Impl for ShelfDropSource_Impl {
    fn QueryContinueDrag(
        &self,
        fescapepressed: BOOL,
        grfkeystate: MODIFIERKEYS_FLAGS,
    ) -> HRESULT {
        if fescapepressed.as_bool() {
            HRESULT(DRAGDROP_S_CANCEL)
        } else if (grfkeystate.0 & MK_LBUTTON) == 0 {
            HRESULT(DRAGDROP_S_DROP)
        } else {
            HRESULT(0) // S_OK
        }
    }

    fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> HRESULT {
        HRESULT(DRAGDROP_S_USEDEFAULTCURSORS)
    }
}

/// Starts a native Windows OLE drag-out operation from a shelved file/folder via `IShellItem`.
pub fn begin_shelf_drag_out(path: &Path) -> bool {
    let wide = HSTRING::from(path.as_os_str());
    unsafe {
        let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&wide, None) else {
            return false;
        };
        let Ok(data_obj) = item.BindToHandler::<_, IDataObject>(None, &BHID_DataObject) else {
            return false;
        };
        let source: IDropSource = ShelfDropSource.into();
        let mut effect = DROPEFFECT(0);
        let hr = DoDragDrop(&data_obj, &source, DROPEFFECT_COPY, &mut effect);
        hr.0 == DRAGDROP_S_DROP
    }
}

const CF_HDROP_ID: u16 = 15;

fn hdrop_format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP_ID,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

/// Extracts file/folder paths from a Win32 `HDROP` handle safely with a bounded cap.
pub fn extract_paths_from_hdrop(hdrop: HDROP) -> Vec<PathBuf> {
    unsafe {
        let count = DragQueryFileW(hdrop, u32::MAX, None);
        let capped = (count as usize).min(MAX_SHELF_ITEMS * 4);
        let mut paths = Vec::with_capacity(capped.min(MAX_SHELF_ITEMS));
        for i in 0..capped {
            let needed = DragQueryFileW(hdrop, i as u32, None);
            if needed > 0 && needed < 32768 {
                let mut buf = vec![0u16; (needed + 1) as usize];
                let written = DragQueryFileW(hdrop, i as u32, Some(&mut buf));
                if written > 0 {
                    paths.push(PathBuf::from(OsString::from_wide(
                        &buf[..written as usize],
                    )));
                }
            }
        }
        paths
    }
}

#[implement(IDropTarget)]
struct ShelfDropTarget {
    hwnd_raw: isize,
    pending_paths: Arc<Mutex<Vec<PathBuf>>>,
    drag_has_hdrop: AtomicBool,
}

impl ShelfDropTarget {
    fn has_hdrop(pdataobj: &Ref<IDataObject>) -> bool {
        let Some(obj) = pdataobj.as_ref() else {
            return false;
        };
        let fmt = hdrop_format();
        unsafe { obj.QueryGetData(&fmt).is_ok() }
    }

    fn allowed_copy_effect(pdweffect: *mut DROPEFFECT) -> DROPEFFECT {
        if pdweffect.is_null() {
            return DROPEFFECT_COPY;
        }
        let allowed = unsafe { *pdweffect };
        if (allowed.0 & DROPEFFECT_COPY.0) != 0 {
            DROPEFFECT_COPY
        } else {
            DROPEFFECT_NONE
        }
    }
}

impl IDropTarget_Impl for ShelfDropTarget_Impl {
    fn DragEnter(
        &self,
        pdataobj: Ref<IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let has_hdrop = ShelfDropTarget::has_hdrop(&pdataobj);
        let effect = if has_hdrop {
            ShelfDropTarget::allowed_copy_effect(pdweffect)
        } else {
            DROPEFFECT_NONE
        };
        let accepted = effect != DROPEFFECT_NONE;
        self.drag_has_hdrop.store(accepted, Ordering::Relaxed);
        if !pdweffect.is_null() {
            unsafe {
                *pdweffect = effect;
            }
        }
        if accepted && self.hwnd_raw != 0 {
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(self.hwnd_raw as *mut _)),
                    WM_APP_SHELF_DRAG_OVER,
                    WPARAM(1),
                    LPARAM(0),
                );
            }
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let accepted = self.drag_has_hdrop.load(Ordering::Relaxed);
        if !pdweffect.is_null() {
            let effect = if accepted {
                ShelfDropTarget::allowed_copy_effect(pdweffect)
            } else {
                DROPEFFECT_NONE
            };
            unsafe {
                *pdweffect = effect;
            }
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        self.drag_has_hdrop.store(false, Ordering::Relaxed);
        if self.hwnd_raw != 0 {
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(self.hwnd_raw as *mut _)),
                    WM_APP_SHELF_DRAG_OVER,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
        Ok(())
    }

    fn Drop(
        &self,
        pdataobj: Ref<IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        self.drag_has_hdrop.store(false, Ordering::Relaxed);
        let copy_allowed = ShelfDropTarget::allowed_copy_effect(pdweffect);
        let mut dropped = Vec::new();
        if copy_allowed != DROPEFFECT_NONE
            && let Some(obj) = pdataobj.as_ref()
        {
            let fmt = hdrop_format();
            if let Ok(mut med) = unsafe { obj.GetData(&fmt) } {
                if (med.tymed & (TYMED_HGLOBAL.0 as u32)) != 0 {
                    let hglobal = unsafe { med.u.hGlobal };
                    if !hglobal.is_invalid() {
                        dropped = extract_paths_from_hdrop(HDROP(hglobal.0));
                    }
                }
                unsafe {
                    ReleaseStgMedium(&mut med);
                }
            }
        }
        if !pdweffect.is_null() {
            unsafe {
                *pdweffect = if dropped.is_empty() {
                    DROPEFFECT_NONE
                } else {
                    copy_allowed
                };
            }
        }
        if !dropped.is_empty() {
            self.pending_paths
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .extend(dropped);
        }
        if self.hwnd_raw != 0 {
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(self.hwnd_raw as *mut _)),
                    WM_APP_SHELF_DROP,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
        Ok(())
    }
}

pub struct ShelfDropGuard {
    hwnd: HWND,
    pending_paths: Arc<Mutex<Vec<PathBuf>>>,
    registered: bool,
}

impl ShelfDropGuard {
    pub fn register(hwnd: HWND) -> Self {
        let pending_paths = Arc::new(Mutex::new(Vec::new()));
        let target: IDropTarget = ShelfDropTarget {
            hwnd_raw: hwnd.0 as isize,
            pending_paths: Arc::clone(&pending_paths),
            drag_has_hdrop: AtomicBool::new(false),
        }
        .into();
        let registered = unsafe { RegisterDragDrop(hwnd, &target) }.is_ok();
        Self {
            hwnd,
            pending_paths,
            registered,
        }
    }

    pub fn is_registered(&self) -> bool {
        self.registered
    }

    pub fn take_dropped_paths(&self) -> Vec<PathBuf> {
        let mut g = self.pending_paths.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *g)
    }
}

impl Drop for ShelfDropGuard {
    fn drop(&mut self) {
        if self.registered {
            unsafe {
                let _ = RevokeDragDrop(self.hwnd);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shelf_dedups_caps_and_formats_sizes() {
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(1536), "1.5 KB");
        assert_eq!(format_file_size(2 * 1024 * 1024), "2.0 MB");

        let dir = std::env::temp_dir().join(format!("islanddanik_shelf_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let f0 = dir.join("doc0.txt");
        std::fs::write(&f0, "hello").unwrap();

        let mut shelf = FileShelf::default();
        assert_eq!(shelf.add_paths([f0.clone(), f0.clone()]), 1);
        assert_eq!(shelf.items().len(), 1);

        let mut many = Vec::new();
        for i in 1..20 {
            let p = dir.join(format!("f{i}.txt"));
            std::fs::write(&p, "x").unwrap();
            many.push(p);
        }
        shelf.add_paths(many);
        assert_eq!(shelf.items().len(), MAX_SHELF_ITEMS);

        assert!(shelf.remove_at(0));
        assert_eq!(shelf.items().len(), MAX_SHELF_ITEMS - 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn add_paths_prepends_newest_first_even_for_older_mtime_and_caps_at_max() {
        let dir = std::env::temp_dir().join(format!("islanddanik_shelf_recency_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let p1 = dir.join("first.png");
        let p2 = dir.join("second.png");
        let p_old = dir.join("old_dropped.png");
        std::fs::write(&p1, "a").unwrap();
        std::fs::write(&p2, "b").unwrap();
        std::fs::write(&p_old, "c").unwrap();

        let mut shelf = FileShelf::default();
        assert_eq!(shelf.add_paths([p1.clone()]), 1);
        assert_eq!(shelf.add_paths([p2.clone()]), 1);
        assert_eq!(shelf.items()[0].display_name, "second.png");

        // Dropping an older file still places it at index 0 (newest on shelf)
        assert_eq!(shelf.add_paths([p_old.clone()]), 1);
        assert_eq!(shelf.items()[0].display_name, "old_dropped.png");

        // Adding 15 more caps at MAX_SHELF_ITEMS = 12 and keeps newest at front
        let mut batch = Vec::new();
        for i in 0..15 {
            let p = dir.join(format!("extra_{i}.txt"));
            std::fs::write(&p, "x").unwrap();
            batch.push(p);
        }
        shelf.add_paths(batch);
        assert_eq!(shelf.items().len(), MAX_SHELF_ITEMS);
        assert_eq!(shelf.items()[0].display_name, "extra_0.txt");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_migration_sorts_existing_paths_newest_mtime_first() {
        let dir = std::env::temp_dir().join(format!("islanddanik_shelf_legacy_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let older = dir.join("shot_20261210_204430_631.png");
        let newer = dir.join("shot_20261210_204436_127.png");
        std::fs::write(&older, "1").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(&newer, "2").unwrap();

        let paths = vec![
            older.to_string_lossy().into_owned(),
            newer.to_string_lossy().into_owned(),
        ];
        let shelf = FileShelf::from_config_paths_migrated(&paths, true);
        assert_eq!(shelf.items().len(), 2);
        assert_eq!(shelf.items()[0].display_name, "shot_20261210_204436_127.png");
        assert!(shelf.items()[0].is_screenshot);
        assert!(shelf.items()[0].is_image);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn is_screenshot_filename_detects_shot_pattern() {
        assert!(is_screenshot_filename("shot_20261210_204430_631.png"));
        assert!(!is_screenshot_filename("photo.png"));
        assert!(is_image_extension(Path::new("pic.WEBP")));
        assert!(!is_image_extension(Path::new("report.pdf")));
    }
}
