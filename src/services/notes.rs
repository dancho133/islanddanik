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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotesStore {
    pub next_id: u64,
    pub items: Vec<NoteItem>,
}

impl NotesStore {
    pub fn add(&mut self, text: &str, now_ms: u64) -> Option<u64> {
        self.add_for_date(text, None, now_ms)
    }

    pub fn add_for_date(
        &mut self,
        text: &str,
        due_date: Option<String>,
        now_ms: u64,
    ) -> Option<u64> {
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
                due_date: due_date.filter(|d| !d.trim().is_empty()),
            },
        );
        if self.items.len() > MAX_NOTES {
            self.items.truncate(MAX_NOTES);
        }
        Some(id)
    }

    pub fn visible_for_date<'a>(
        &'a self,
        selected_date: Option<&str>,
        today_key: &str,
    ) -> Vec<&'a NoteItem> {
        let sel = selected_date.unwrap_or(today_key);
        let is_today = sel == today_key;
        self.items
            .iter()
            .filter(|n| match n.due_date.as_deref() {
                Some(d) => d == sel,
                None => is_today,
            })
            .collect()
    }

    pub fn has_pending_on(&self, date_key: &str, today_key: &str) -> bool {
        let is_today = date_key == today_key;
        self.items.iter().any(|n| {
            !n.done
                && match n.due_date.as_deref() {
                    Some(d) => d == date_key,
                    None => is_today,
                }
        })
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
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(err) => {
            if err.kind() != std::io::ErrorKind::NotFound {
                crate::logging::log_line(
                    "WARN",
                    &format!("failed to read notes {:?}, starting empty: {}", path, err),
                );
            }
            return NotesStore::default();
        }
    };
    match serde_json::from_str(raw.trim_start_matches('\u{FEFF}')) {
        Ok(store) => store,
        Err(err) => {
            let bak = path.with_extension("json.corrupt.bak");
            let _ = fs::copy(path, &bak);
            crate::logging::log_line(
                "WARN",
                &format!("failed to parse notes {:?} (backed up to {:?}), starting empty: {}", path, bak, err),
            );
            NotesStore::default()
        }
    }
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

        // Per-date reminders filtering
        let mut dated = NotesStore::default();
        let _ = dated.add_for_date("General task", None, 1);
        let _ = dated.add_for_date("Today reminder", Some("2026-12-05".into()), 2);
        let fut = dated.add_for_date("Holiday prep", Some("2026-12-25".into()), 3).unwrap();
        assert_eq!(dated.visible_for_date(None, "2026-12-05").len(), 2);
        assert_eq!(dated.visible_for_date(Some("2026-12-25"), "2026-12-05").len(), 1);
        assert!(dated.has_pending_on("2026-12-25", "2026-12-05"));
        assert!(dated.toggle_done(fut));
        assert!(!dated.has_pending_on("2026-12-25", "2026-12-05"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
