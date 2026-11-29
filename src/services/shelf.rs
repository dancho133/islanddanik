use std::path::{Path, PathBuf};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_COPY, DoDragDrop, IDropSource, IDropSource_Impl,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{BOOL, HSTRING, HRESULT, implement, w};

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
