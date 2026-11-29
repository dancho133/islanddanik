use std::path::Path;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::core::{PCWSTR, w};

const RUN_SUBKEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE_NAME: PCWSTR = w!("LightIsland");
const LEGACY_VALUE_NAME: PCWSTR = w!("IslandDanik");

struct RegKeyGuard(HKEY);

impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

pub fn format_run_command(exe_path: &Path) -> String {
    format!("\"{}\"", exe_path.to_string_lossy())
}

pub fn is_autostart_enabled() -> bool {
    unsafe {
        let mut raw = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, Some(0), KEY_READ, &mut raw) != ERROR_SUCCESS
        {
            return false;
        }
        let key = RegKeyGuard(raw);
        let mut size: u32 = 0;
        let rc = RegQueryValueExW(key.0, VALUE_NAME, None, None, None, Some(&mut size));
        rc == ERROR_SUCCESS && size > 2
    }
}

pub fn set_autostart_enabled(enabled: bool) -> Result<(), String> {
    unsafe {
        let mut raw = HKEY::default();
        let rc = RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, Some(0), KEY_WRITE, &mut raw);
        if rc != ERROR_SUCCESS {
            return Err(format!("RegOpenKeyExW Run failed: {:?}", rc));
        }
        let key = RegKeyGuard(raw);

        if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("current_exe failed: {}", e))?;
            let cmd = format_run_command(&exe);
            let mut wide: Vec<u16> = cmd.encode_utf16().collect();
            wide.push(0);
            let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
            let wr = RegSetValueExW(key.0, VALUE_NAME, Some(0), REG_SZ, Some(bytes));
            let _ = RegDeleteValueW(key.0, LEGACY_VALUE_NAME);
            if wr == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(format!("RegSetValueExW failed: {:?}", wr))
            }
        } else {
            let _ = RegDeleteValueW(key.0, LEGACY_VALUE_NAME);
            let dr = RegDeleteValueW(key.0, VALUE_NAME);
            if dr == ERROR_SUCCESS || dr.0 == 2 {
                Ok(())
            } else {
                Err(format!("RegDeleteValueW failed: {:?}", dr))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn quotes_executable_path_for_hkcu_run() {
        assert_eq!(
            format_run_command(&PathBuf::from("C:\\Program Files\\IslandDanik\\islanddanik.exe")),
            "\"C:\\Program Files\\IslandDanik\\islanddanik.exe\""
        );
    }
}
