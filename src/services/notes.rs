use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const MAX_NOTES: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteItem {
    pub id: u64,
    pub text: String,
    pub done: bool,
    pub created_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotesStore {
    pub next_id: u64,
    pub items: Vec<NoteItem>,
}

impl NotesStore {
    pub fn add(&mut self, text: &str, now_ms: u64) -> Option<u64> {
        let clean = text.trim();
        if clean.is_empty() {
            return None;
        }
        if self.next_id == 0 {
            self.next_id = self.items.iter().map(|n| n.id).max().unwrap_or(0) + 1;
        }
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.items.insert(
            0,
            NoteItem {
                id,
                text: clean.chars().take(160).collect(),
                done: false,
                created_ms: now_ms,
            },
        );
        if self.items.len() > MAX_NOTES {
            self.items.truncate(MAX_NOTES);
        }
        Some(id)
    }

    pub fn toggle_done(&mut self, id: u64) -> bool {
        if let Some(item) = self.items.iter_mut().find(|n| n.id == id) {
            item.done = !item.done;
            true
        } else {
            false
        }
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|n| n.id != id);
        self.items.len() != before
    }

    pub fn clear_completed(&mut self) -> usize {
        let before = self.items.len();
        self.items.retain(|n| !n.done);
        before.saturating_sub(self.items.len())
    }
}

pub fn notes_file_path(app_dir: &Path) -> PathBuf {
    app_dir.join("notes.json")
}

pub fn load_notes(path: &Path) -> NotesStore {
    let Ok(raw) = fs::read_to_string(path) else {
        return NotesStore::default();
    };
    serde_json::from_str(raw.trim_start_matches('\u{FEFF}')).unwrap_or_default()
}

pub fn save_notes(path: &Path, store: &NotesStore) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create notes directory {:?}: {}", parent, e))?;
    }
    let tmp_path = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(store)
        .map_err(|e| format!("failed to serialize notes: {}", e))?;

    let write_res = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(json.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp_path, path)?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("failed to write notes {:?}: {}", path, err));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_add_toggle_remove_and_persist_atomically() {
        let dir = std::env::temp_dir().join(format!("light_island_notes_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = notes_file_path(&dir);

        let mut store = NotesStore::default();
        assert!(store.add("   ", 100).is_none(), "blank notes must be ignored");
        let id1 = store.add("Buy coffee", 101).expect("note 1 added");
        let id2 = store.add("Проверить 144 Гц", 102).expect("cyrillic note added");
        assert_ne!(id1, id2);
        assert_eq!(store.items.len(), 2);

        assert!(store.toggle_done(id1));
        assert!(store.items.iter().find(|n| n.id == id1).unwrap().done);
        assert_eq!(store.clear_completed(), 1);
        assert_eq!(store.items.len(), 1);
        assert_eq!(store.items[0].text, "Проверить 144 Гц");

        save_notes(&path, &store).expect("save_notes should succeed");
        let mut loaded = load_notes(&path);
        assert_eq!(loaded, store);

        // Verify UTF-8 BOM-prefixed notes.json files also deserialize cleanly.
        let mut bom_bytes = vec![0xEF, 0xBB, 0xBF];
        bom_bytes.extend_from_slice(std::fs::read(&path).unwrap().as_slice());
        std::fs::write(&path, bom_bytes).unwrap();
        assert_eq!(load_notes(&path), store);

        assert!(loaded.remove(id2));
        assert!(loaded.items.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
