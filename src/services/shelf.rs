use crate::platform::{WM_APP_SHELF_DRAG_OVER, WM_APP_SHELF_DROP};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{HWND, LPARAM, POINTL, WPARAM};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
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
}

#[derive(Debug, Clone, Default)]
pub struct FileShelf {
    items: Vec<ShelfItem>,
}

impl FileShelf {
    pub fn items(&self) -> &[ShelfItem] {
        &self.items
    }

    pub fn from_config_paths(paths: &[String]) -> Self {
        let mut shelf = Self::default();
        shelf.add_paths(paths.iter().map(PathBuf::from));
        shelf
    }

    pub fn add_paths<I: IntoIterator<Item = PathBuf>>(&mut self, paths: I) -> usize {
        let mut added = 0;
        for path in paths {
            if self.items.len() >= MAX_SHELF_ITEMS {
                break;
            }
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            let norm = path.to_string_lossy().to_ascii_lowercase();
            if self
                .items
                .iter()
                .any(|existing| existing.path.to_string_lossy().to_ascii_lowercase() == norm)
            {
                continue;
            }
            let display_name = path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| path.to_string_lossy().into_owned());
            let is_dir = meta.is_dir();
            let size_label = if is_dir {
                "Folder".to_string()
            } else {
                format_file_size(meta.len())
            };
            self.items.push(ShelfItem {
                path,
                display_name,
                size_label,
                is_dir,
            });
            added += 1;
        }
        added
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

/// Opens a shelved file or folder with the default Windows Shell verb.
pub fn open_shelf_item(path: &Path) {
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

/// Extracts all file/folder paths from a Win32 `HDROP` handle safely.
pub fn extract_paths_from_hdrop(hdrop: HDROP) -> Vec<PathBuf> {
    unsafe {
        let count = DragQueryFileW(hdrop, u32::MAX, None);
        let mut paths = Vec::with_capacity((count as usize).min(MAX_SHELF_ITEMS));
        for i in 0..count {
            let needed = DragQueryFileW(hdrop, i, None);
            if needed > 0 && needed < 32768 {
                let mut buf = vec![0u16; (needed + 1) as usize];
                let written = DragQueryFileW(hdrop, i, Some(&mut buf));
                if written > 0 {
                    paths.push(PathBuf::from(String::from_utf16_lossy(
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
}

impl ShelfDropTarget {
    fn has_hdrop(pdataobj: &Ref<IDataObject>) -> bool {
        let Some(obj) = pdataobj.as_ref() else {
            return false;
        };
        let fmt = hdrop_format();
        unsafe { obj.QueryGetData(&fmt).is_ok() }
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
        let ok = ShelfDropTarget::has_hdrop(&pdataobj);
        if !pdweffect.is_null() {
            unsafe {
                *pdweffect = if ok { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
            }
        }
        if ok && self.hwnd_raw != 0 {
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
        if !pdweffect.is_null() {
            unsafe {
                *pdweffect = DROPEFFECT_COPY;
            }
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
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
        let mut dropped = Vec::new();
        if let Some(obj) = pdataobj.as_ref() {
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
                    DROPEFFECT_COPY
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
}
