use crate::platform::{SENSOR_AUTOSTART, post_sensor_wake};
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Win32::Foundation::{ERROR_SUCCESS, HMODULE};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::core::{HSTRING, PCWSTR, s, w};

const RUN_SUBKEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE_NAME: PCWSTR = w!("LightIsland");
const LEGACY_VALUE_NAME: PCWSTR = w!("IslandDanik");
const MSIX_STARTUP_TASK_ID: &str = "LightIslandStartup";
const WINRT_TIMEOUT_MS: u64 = 1_500;
const ERROR_INSUFFICIENT_BUFFER_CODE: i32 = 122;

static PENDING_AUTOSTART_RESULT: OnceLock<Mutex<Option<AutostartOpResult>>> = OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutostartDenyReason {
    DisabledByUser,
    DisabledByPolicy,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutostartOpResult {
    Ready(bool),
    Denied(AutostartDenyReason),
}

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

struct ComMtaGuard(bool);

impl ComMtaGuard {
    fn init() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for ComMtaGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

pub fn format_run_command(exe_path: &Path) -> String {
    format!("\"{}\"", exe_path.to_string_lossy())
}

/// Returns `true` when `GetCurrentPackageFullName` reports `ERROR_SUCCESS` (`0`) or `ERROR_INSUFFICIENT_BUFFER` (`122`).
pub fn interpret_package_full_name_rc(rc: i32) -> bool {
    rc == 0 || rc == ERROR_INSUFFICIENT_BUFFER_CODE
}

/// Detects whether the current process has a Windows MSIX / AppX package identity.
pub fn has_msix_package_identity() -> bool {
    type GetCurrentPackageFullNameFn = unsafe extern "system" fn(*mut u32, *mut u16) -> i32;
    unsafe {
        let Ok(k32): Result<HMODULE, _> = GetModuleHandleW(w!("kernel32.dll")) else {
            return false;
        };
        let Some(proc_addr) = GetProcAddress(k32, s!("GetCurrentPackageFullName")) else {
            return false;
        };
        let func: GetCurrentPackageFullNameFn = std::mem::transmute(proc_addr);
        let mut len: u32 = 0;
        let rc = func(&mut len, std::ptr::null_mut());
        interpret_package_full_name_rc(rc)
    }
}

fn wait_winrt_until_done<FStatus, FCancel>(mut status_fn: FStatus, mut cancel_fn: FCancel) -> bool
where
    FStatus: FnMut() -> Option<i32>,
    FCancel: FnMut(),
{
    let deadline = Instant::now() + Duration::from_millis(WINRT_TIMEOUT_MS);
    let mut step_ms = 2u64;
    loop {
        match status_fn() {
            Some(1) => return true,  // AsyncStatus::Completed
            Some(0) => {}            // AsyncStatus::Started
            _ => return false,
        }
        if Instant::now() >= deadline {
            cancel_fn();
            return false;
        }
        std::thread::sleep(Duration::from_millis(step_ms));
        step_ms = (step_ms * 2).min(20);
    }
}

pub fn map_startup_task_state(state: StartupTaskState) -> Result<bool, AutostartDenyReason> {
    if state == StartupTaskState::Enabled || state == StartupTaskState::EnabledByPolicy {
        Ok(true)
    } else if state == StartupTaskState::Disabled {
        Ok(false)
    } else if state == StartupTaskState::DisabledByUser {
        Err(AutostartDenyReason::DisabledByUser)
    } else if state == StartupTaskState::DisabledByPolicy {
        Err(AutostartDenyReason::DisabledByPolicy)
    } else {
        Ok(false)
    }
}

fn query_msix_startup_task_mta() -> Result<bool, String> {
    let _com = ComMtaGuard::init();
    let op = StartupTask::GetAsync(&HSTRING::from(MSIX_STARTUP_TASK_ID))
        .map_err(|e| format!("StartupTask::GetAsync failed: {}", e))?;
    if !wait_winrt_until_done(
        || op.Status().ok().map(|s| s.0),
        || {
            let _ = op.Cancel();
        },
    ) {
        return Err("StartupTask::GetAsync timed out".into());
    }
    let task = op
        .GetResults()
        .map_err(|e| format!("StartupTask GetResults failed: {}", e))?;
    let state = task
        .State()
        .map_err(|e| format!("StartupTask::State failed: {}", e))?;
    Ok(state == StartupTaskState::Enabled || state == StartupTaskState::EnabledByPolicy)
}

fn set_msix_startup_task_mta(enabled: bool) -> AutostartOpResult {
    let _com = ComMtaGuard::init();
    let Ok(op) = StartupTask::GetAsync(&HSTRING::from(MSIX_STARTUP_TASK_ID)) else {
        return AutostartOpResult::Denied(AutostartDenyReason::Failed(
            "StartupTask::GetAsync failed".into(),
        ));
    };
    if !wait_winrt_until_done(
        || op.Status().ok().map(|s| s.0),
        || {
            let _ = op.Cancel();
        },
    ) {
        return AutostartOpResult::Denied(AutostartDenyReason::Failed(
            "StartupTask::GetAsync timed out".into(),
        ));
    }
    let Ok(task) = op.GetResults() else {
        return AutostartOpResult::Denied(AutostartDenyReason::Failed(
            "StartupTask GetResults failed".into(),
        ));
    };

    if enabled {
        let Ok(cur_state) = task.State() else {
            return AutostartOpResult::Denied(AutostartDenyReason::Failed(
                "StartupTask::State failed".into(),
            ));
        };
        if let Err(reason) = map_startup_task_state(cur_state) {
            return AutostartOpResult::Denied(reason);
        }
        let Ok(req) = task.RequestEnableAsync() else {
            return AutostartOpResult::Denied(AutostartDenyReason::Failed(
                "RequestEnableAsync failed".into(),
            ));
        };
        if !wait_winrt_until_done(
            || req.Status().ok().map(|s| s.0),
            || {
                let _ = req.Cancel();
            },
        ) {
            return AutostartOpResult::Denied(AutostartDenyReason::Failed(
                "RequestEnableAsync timed out".into(),
            ));
        }
        match req.GetResults().map(map_startup_task_state) {
            Ok(Ok(active)) => AutostartOpResult::Ready(active),
            Ok(Err(reason)) => AutostartOpResult::Denied(reason),
            Err(e) => AutostartOpResult::Denied(AutostartDenyReason::Failed(format!(
                "RequestEnableAsync GetResults failed: {}",
                e
            ))),
        }
    } else {
        if let Err(e) = task.Disable() {
            return AutostartOpResult::Denied(AutostartDenyReason::Failed(format!(
                "StartupTask::Disable failed: {}",
                e
            )));
        }
        match task.State() {
            Ok(st) => AutostartOpResult::Ready(
                st == StartupTaskState::Enabled || st == StartupTaskState::EnabledByPolicy,
            ),
            Err(_) => AutostartOpResult::Ready(false),
        }
    }
}

fn is_registry_autostart_enabled() -> bool {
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

fn set_registry_autostart_enabled(enabled: bool) -> Result<(), String> {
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

/// Checks current startup registration cleanly (`HKCU\...\Run` for unpackaged, `StartupTask` on MTA thread if MSIX).
pub fn is_autostart_enabled() -> bool {
    if !has_msix_package_identity() {
        return is_registry_autostart_enabled();
    }
    std::thread::spawn(query_msix_startup_task_mta)
        .join()
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or(false)
}

/// Requests initial startup state cleanly without blocking the STA UI thread.
pub fn request_initial_autostart_refresh(hwnd_raw: isize) {
    if !has_msix_package_identity() {
        return;
    }
    std::thread::spawn(move || {
        let res = match query_msix_startup_task_mta() {
            Ok(enabled) => AutostartOpResult::Ready(enabled),
            Err(err) => AutostartOpResult::Denied(AutostartDenyReason::Failed(err)),
        };
        if let Ok(mut slot) = PENDING_AUTOSTART_RESULT.get_or_init(|| Mutex::new(None)).lock() {
            *slot = Some(res);
        }
        post_sensor_wake(hwnd_raw, SENSOR_AUTOSTART);
    });
}

/// Toggles autostart cleanly: immediate on `HKCU\...\Run` when unpackaged, non-blocking MTA WinRT `StartupTask` when MSIX.
pub fn request_autostart_toggle(hwnd_raw: isize, enabled: bool) -> Option<AutostartOpResult> {
    if !has_msix_package_identity() {
        return match set_registry_autostart_enabled(enabled) {
            Ok(()) => Some(AutostartOpResult::Ready(is_registry_autostart_enabled())),
            Err(err) => Some(AutostartOpResult::Denied(AutostartDenyReason::Failed(err))),
        };
    }
    std::thread::spawn(move || {
        let res = set_msix_startup_task_mta(enabled);
        if let Ok(mut slot) = PENDING_AUTOSTART_RESULT.get_or_init(|| Mutex::new(None)).lock() {
            *slot = Some(res);
        }
        post_sensor_wake(hwnd_raw, SENSOR_AUTOSTART);
    });
    None
}

/// Drains the latest async MSIX StartupTask operation result posted by `SENSOR_AUTOSTART`.
pub fn take_pending_autostart_result() -> Option<AutostartOpResult> {
    PENDING_AUTOSTART_RESULT
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|mut s| s.take())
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

    #[test]
    fn interprets_appmodel_package_identity_return_codes() {
        assert!(interpret_package_full_name_rc(0));
        assert!(interpret_package_full_name_rc(122));
        assert!(!interpret_package_full_name_rc(15_700)); // APPMODEL_ERROR_NO_PACKAGE
        assert!(!interpret_package_full_name_rc(-1));
        assert!(!has_msix_package_identity());
    }

    #[test]
    fn maps_startup_task_states_correctly() {
        assert_eq!(map_startup_task_state(StartupTaskState::Enabled), Ok(true));
        assert_eq!(map_startup_task_state(StartupTaskState::EnabledByPolicy), Ok(true));
        assert_eq!(map_startup_task_state(StartupTaskState::Disabled), Ok(false));
        assert_eq!(
            map_startup_task_state(StartupTaskState::DisabledByUser),
            Err(AutostartDenyReason::DisabledByUser)
        );
        assert_eq!(
            map_startup_task_state(StartupTaskState::DisabledByPolicy),
            Err(AutostartDenyReason::DisabledByPolicy)
        );
    }
}
