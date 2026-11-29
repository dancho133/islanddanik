use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once};

const MAX_LOG_BYTES: u64 = 512 * 1024;

struct LogState {
    path: PathBuf,
    writer: Option<BufWriter<File>>,
}

static LOG_STATE: Mutex<Option<LogState>> = Mutex::new(None);
static PANIC_HOOK_ONCE: Once = Once::new();

fn format_local_timestamp() -> String {
    unsafe {
        let st = windows::Win32::System::SystemInformation::GetLocalTime();
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, st.wMilliseconds
        )
    }
}

fn rotate_if_oversized(log_path: &Path) -> Result<(), String> {
    let Ok(meta) = fs::metadata(log_path) else {
        return Ok(());
    };
    if meta.len() < MAX_LOG_BYTES {
        return Ok(());
    }
    let backup = log_path.with_extension("log.1");
    let _ = fs::remove_file(&backup);
    fs::rename(log_path, &backup)
        .map_err(|e| format!("failed to rotate oversized log {:?}: {}", log_path, e))
}

fn open_log_writer(log_path: &Path) -> Result<BufWriter<File>, String> {
    rotate_if_oversized(log_path)?;
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
        .map_err(|e| format!("failed to open log {:?}: {}", log_path, e))?;
    Ok(BufWriter::new(file))
}

/// Initializes the rotating diagnostic log in `log_dir\app.log` and installs a panic hook once.
pub fn init_logging(log_dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(log_dir)
        .map_err(|e| format!("failed to create log directory {:?}: {}", log_dir, e))?;
    let log_path = log_dir.join("app.log");
    let writer = open_log_writer(&log_path)?;

    {
        let mut guard = LOG_STATE.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(LogState {
            path: log_path.clone(),
            writer: Some(writer),
        });
    }

    PANIC_HOOK_ONCE.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let loc = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_else(|| "<unknown>".to_string());
            let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "non-string panic payload".to_string()
            };
            log_line("PANIC", &format!("{} — {}", loc, payload));
            prev(info);
        }));
    });

    Ok(log_path)
}

/// Appends one timestamped diagnostic line, closing before Windows rename when live rotation triggers.
pub fn log_line(level: &str, msg: &str) {
    let line = format!("{} [{}] {}\n", format_local_timestamp(), level, msg);
    let mut guard = LOG_STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(state) = guard.as_mut() else {
        return;
    };
    if let Ok(meta) = fs::metadata(&state.path)
        && meta.len() >= MAX_LOG_BYTES
    {
        if let Some(mut old_w) = state.writer.take() {
            let _ = old_w.flush();
            drop(old_w);
        }
        match open_log_writer(&state.path) {
            Ok(new_writer) => state.writer = Some(new_writer),
            Err(_) => return,
        }
    }
    if let Some(w) = state.writer.as_mut() {
        let _ = w.write_all(line.as_bytes());
        let _ = w.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_and_write_creates_log_file_and_rotates() {
        let dir = std::env::temp_dir().join(format!("islanddanik_log_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let seeded = dir.join("app.log");
        fs::write(&seeded, vec![b'x'; (MAX_LOG_BYTES as usize) + 64]).unwrap();

        let log_path = init_logging(&dir).expect("init_logging should succeed");
        assert!(dir.join("app.log.1").exists(), "oversized log must rotate on startup");

        // Trigger live mid-session rotation while handle is open
        let chunk = "A".repeat(1024);
        for _ in 0..((MAX_LOG_BYTES as usize / 1024) + 8) {
            log_line("INFO", &chunk);
        }
        log_line("INFO", "post live rotate");

        let content = fs::read_to_string(&log_path).expect("log file should exist");
        assert!(content.contains("[INFO] post live rotate"));
        assert!(content.len() < (MAX_LOG_BYTES as usize), "live rotated log should stay bounded");

        {
            let mut guard = LOG_STATE.lock().unwrap_or_else(|e| e.into_inner());
            *guard = None;
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
