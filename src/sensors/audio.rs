use crate::platform::{SENSOR_AUDIO, post_sensor_wake};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use windows::Win32::Foundation::{CloseHandle, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole, IAudioSessionControl2,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, IMMNotificationClient,
    IMMNotificationClient_Impl, ISimpleAudioVolume, MMDeviceEnumerator, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::{Interface, PCWSTR, implement};

struct ComGuard(bool);

impl ComGuard {
    fn init_mta() -> Self {
        let ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        Self(ok)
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppAudioSession {
    pub pid: u32,
    pub name: String,
    pub volume_pct: u8,
    pub muted: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AudioSnapshot {
    pub volume_pct: u8,
    pub muted: bool,
    pub available: bool,
}

/// Converts normalized `0.0..=1.0` scalar volume into integer percentage `0..=100`.
pub fn scalar_to_percent(scalar: f32) -> u8 {
    if !scalar.is_finite() {
        return 0;
    }
    (scalar.clamp(0.0, 1.0) * 100.0).round() as u8
}

/// Computes exact 3-wave reactive speaker opacities `[wave1, wave2, wave3]` matching macOS / user reference.
pub fn volume_wave_levels(volume_pct: u8, muted: bool) -> [f32; 3] {
    if muted || volume_pct == 0 {
        return [0.0, 0.0, 0.0];
    }
    if volume_pct <= 33 {
        [1.0, 0.24, 0.20]
    } else if volume_pct <= 68 {
        [1.0, 0.90, 0.24]
    } else {
        [1.0, 0.92, 0.86]
    }
}

#[derive(Debug, Clone)]
pub enum AudioCommand {
    RebindDefaultDevice,
    SetVolumeScalar(f32),
    ToggleMute,
    RefreshSessions,
    SetAppVolume(u32, f32),
    ToggleAppMute(u32),
    Shutdown,
}

#[implement(IAudioEndpointVolumeCallback)]
struct EndpointVolumeCb {
    state: Arc<Mutex<AudioSnapshot>>,
    hwnd_raw: isize,
    pending_rebind: Arc<AtomicBool>,
}

impl IAudioEndpointVolumeCallback_Impl for EndpointVolumeCb_Impl {
    fn OnNotify(&self, pnotify: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
        if let Some(data) = unsafe { pnotify.as_ref() } {
            let pct = scalar_to_percent(data.fMasterVolume);
            let muted = data.bMuted.as_bool();
            {
                let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
                g.volume_pct = pct;
                g.muted = muted;
                g.available = true;
            }
            if !self.pending_rebind.load(Ordering::Relaxed) {
                post_sensor_wake(self.hwnd_raw, SENSOR_AUDIO);
            }
        }
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceNotifyCb {
    tx: mpsc::Sender<AudioCommand>,
    pending_rebind: Arc<AtomicBool>,
}

impl IMMNotificationClient_Impl for DeviceNotifyCb_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> windows::core::Result<()> {
        if flow == eRender && role == eConsole {
            self.pending_rebind.store(true, Ordering::Relaxed);
            let _ = self.tx.send(AudioCommand::RebindDefaultDevice);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}

pub struct AudioMonitor {
    state: Arc<Mutex<AudioSnapshot>>,
    sessions: Arc<Mutex<Vec<AppAudioSession>>>,
    tx: mpsc::Sender<AudioCommand>,
    join: Option<std::thread::JoinHandle<()>>,
}

fn friendly_process_name(pid: u32) -> String {
    if pid == 0 {
        return "System".into();
    }
    unsafe {
        let Ok(proc_h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return format!("App #{pid}");
        };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            proc_h,
            PROCESS_NAME_FORMAT(0),
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(proc_h);
        if ok && len > 0 {
            let full = String::from_utf16_lossy(&buf[..len as usize]);
            if let Some(stem) = Path::new(&full).file_stem().and_then(|s| s.to_str()) {
                let mut chars = stem.chars();
                if let Some(first) = chars.next() {
                    return format!("{}{}", first.to_uppercase(), chars.as_str());
                }
            }
        }
    }
    format!("App #{pid}")
}

fn enumerate_sessions(session_mgr: Option<&IAudioSessionManager2>) -> Vec<AppAudioSession> {
    let Some(mgr) = session_mgr else {
        return Vec::new();
    };
    let mut out: Vec<AppAudioSession> = Vec::new();
    unsafe {
        let Ok(list) = mgr.GetSessionEnumerator() else {
            return out;
        };
        let count = list.GetCount().unwrap_or(0);
        for i in 0..count {
            let Ok(ctrl) = list.GetSession(i) else { continue };
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else { continue };
            if ctrl2.IsSystemSoundsSession().0 == 0 {
                continue;
            }
            let Ok(pid) = ctrl2.GetProcessId() else { continue };
            if pid == 0 || out.iter().any(|s| s.pid == pid) {
                continue;
            }
            let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() else { continue };
            let level = vol.GetMasterVolume().unwrap_or(1.0);
            let muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            let mut name = friendly_process_name(pid);
            if name.starts_with("App #")
                && let Ok(pw) = ctrl2.GetDisplayName()
            {
                if !pw.is_null() {
                    let s = pw.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(pw.0 as _));
                    if !s.trim().is_empty() && !s.starts_with('@') {
                        name = s;
                    }
                }
            }
            out.push(AppAudioSession {
                pid,
                name,
                volume_pct: scalar_to_percent(level),
                muted,
            });
            if out.len() >= 6 {
                break;
            }
        }
    }
    out
}

fn mutate_app_session(session_mgr: Option<&IAudioSessionManager2>, target_pid: u32, set_vol: Option<f32>, toggle_mute: bool) {
    let Some(mgr) = session_mgr else {
        return;
    };
    unsafe {
        let Ok(list) = mgr.GetSessionEnumerator() else {
            return;
        };
        let count = list.GetCount().unwrap_or(0);
        for i in 0..count {
            let Ok(ctrl) = list.GetSession(i) else { continue };
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else { continue };
            if ctrl2.GetProcessId().ok() != Some(target_pid) {
                continue;
            }
            if let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() {
                if let Some(s) = set_vol {
                    let clamped = s.clamp(0.0, 1.0);
                    let _ = vol.SetMasterVolume(clamped, std::ptr::null());
                    if clamped > 0.0 {
                        let _ = vol.SetMute(false, std::ptr::null());
                    }
                }
                if toggle_mute {
                    let cur = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                    let _ = vol.SetMute(!cur, std::ptr::null());
                }
            }
        }
    }
}

fn bind_default_endpoint(
    enum_opt: &Option<IMMDeviceEnumerator>,
    vol_cb: &IAudioEndpointVolumeCallback,
    state_bg: &Arc<Mutex<AudioSnapshot>>,
    pending_rebind: &Arc<AtomicBool>,
    hwnd_raw: isize,
    emit_hud: bool,
) -> Option<(IMMDevice, IAudioEndpointVolume, Option<IAudioSessionManager2>)> {
    unsafe {
        let enumerator = enum_opt.as_ref()?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let vol: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
        let mgr: Option<IAudioSessionManager2> = device.Activate(CLSCTX_ALL, None).ok();
        let _ = vol.RegisterControlChangeNotify(vol_cb);
        let scalar = vol.GetMasterVolumeLevelScalar().unwrap_or(0.5);
        let muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        {
            let mut g = state_bg.lock().unwrap_or_else(|e| e.into_inner());
            g.volume_pct = scalar_to_percent(scalar);
            g.muted = muted;
            g.available = true;
        }
        pending_rebind.store(false, Ordering::Relaxed);
        if emit_hud {
            post_sensor_wake(hwnd_raw, SENSOR_AUDIO);
        }
        Some((device, vol, mgr))
    }
}

impl AudioMonitor {
    pub fn start(hwnd_raw: isize) -> Self {
        let state = Arc::new(Mutex::new(AudioSnapshot::default()));
        let sessions = Arc::new(Mutex::new(Vec::new()));
        let state_bg = Arc::clone(&state);
        let sessions_bg = Arc::clone(&sessions);
        let (tx, rx) = mpsc::channel::<AudioCommand>();
        let tx_cb = tx.clone();

        let join = std::thread::Builder::new()
            .name("audio-sensor".into())
            .spawn(move || {
                // `_com` is declared first so it drops LAST, ensuring all COM pointers release before CoUninitialize().
                let _com = ComGuard::init_mta();
                let pending_rebind = Arc::new(AtomicBool::new(false));

                let enumerator: Option<IMMDeviceEnumerator> =
                    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok() };
                let notify_cb: Option<IMMNotificationClient> = enumerator.as_ref().map(|e| {
                    let client: IMMNotificationClient = DeviceNotifyCb {
                        tx: tx_cb,
                        pending_rebind: Arc::clone(&pending_rebind),
                    }
                    .into();
                    unsafe {
                        let _ = e.RegisterEndpointNotificationCallback(&client);
                    }
                    client
                });

                let vol_cb: IAudioEndpointVolumeCallback = EndpointVolumeCb {
                    state: Arc::clone(&state_bg),
                    hwnd_raw,
                    pending_rebind: Arc::clone(&pending_rebind),
                }
                .into();

                let mut bound = bind_default_endpoint(
                    &enumerator,
                    &vol_cb,
                    &state_bg,
                    &pending_rebind,
                    hwnd_raw,
                    false,
                );
                *sessions_bg.lock().unwrap_or_else(|e| e.into_inner()) =
                    enumerate_sessions(bound.as_ref().and_then(|b| b.2.as_ref()));

                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        AudioCommand::RebindDefaultDevice => {
                            if let Some((_, prev, _)) = bound.take() {
                                unsafe {
                                    let _ = prev.UnregisterControlChangeNotify(&vol_cb);
                                }
                            }
                            bound = bind_default_endpoint(
                                &enumerator,
                                &vol_cb,
                                &state_bg,
                                &pending_rebind,
                                hwnd_raw,
                                true,
                            );
                            *sessions_bg.lock().unwrap_or_else(|e| e.into_inner()) =
                                enumerate_sessions(bound.as_ref().and_then(|b| b.2.as_ref()));
                        }
                        AudioCommand::SetVolumeScalar(scalar) => {
                            if let Some((_, ep, _)) = bound.as_ref() {
                                let clamped = scalar.clamp(0.0, 1.0);
                                unsafe {
                                    let _ = ep.SetMasterVolumeLevelScalar(clamped, std::ptr::null());
                                    if clamped > 0.0 {
                                        let _ = ep.SetMute(false, std::ptr::null());
                                    }
                                }
                            }
                        }
                        AudioCommand::ToggleMute => {
                            if let Some((_, ep, _)) = bound.as_ref() {
                                unsafe {
                                    let cur = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                                    let _ = ep.SetMute(!cur, std::ptr::null());
                                }
                            }
                        }
                        AudioCommand::RefreshSessions => {
                            *sessions_bg.lock().unwrap_or_else(|e| e.into_inner()) =
                                enumerate_sessions(bound.as_ref().and_then(|b| b.2.as_ref()));
                        }
                        AudioCommand::SetAppVolume(pid, scalar) => {
                            mutate_app_session(
                                bound.as_ref().and_then(|b| b.2.as_ref()),
                                pid,
                                Some(scalar),
                                false,
                            );
                            *sessions_bg.lock().unwrap_or_else(|e| e.into_inner()) =
                                enumerate_sessions(bound.as_ref().and_then(|b| b.2.as_ref()));
                        }
                        AudioCommand::ToggleAppMute(pid) => {
                            mutate_app_session(
                                bound.as_ref().and_then(|b| b.2.as_ref()),
                                pid,
                                None,
                                true,
                            );
                            *sessions_bg.lock().unwrap_or_else(|e| e.into_inner()) =
                                enumerate_sessions(bound.as_ref().and_then(|b| b.2.as_ref()));
                        }
                        AudioCommand::Shutdown => break,
                    }
                }

                if let Some((_, ep, _)) = bound.take() {
                    unsafe {
                        let _ = ep.UnregisterControlChangeNotify(&vol_cb);
                    }
                }
                if let (Some(enum_ref), Some(client)) = (enumerator.as_ref(), notify_cb.as_ref()) {
                    unsafe {
                        let _ = enum_ref.UnregisterEndpointNotificationCallback(client);
                    }
                }
            })
            .ok();

        Self { state, sessions, tx, join }
    }

    pub fn snapshot(&self) -> AudioSnapshot {
        *self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn sessions_snapshot(&self) -> Vec<AppAudioSession> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn set_volume_scalar(&self, scalar: f32) {
        let _ = self.tx.send(AudioCommand::SetVolumeScalar(scalar));
    }

    pub fn toggle_mute(&self) {
        let _ = self.tx.send(AudioCommand::ToggleMute);
    }

    pub fn refresh_sessions(&self) {
        let _ = self.tx.send(AudioCommand::RefreshSessions);
    }

    pub fn set_app_volume(&self, pid: u32, scalar: f32) {
        let _ = self.tx.send(AudioCommand::SetAppVolume(pid, scalar));
    }

    pub fn toggle_app_mute(&self, pid: u32) {
        let _ = self.tx.send(AudioCommand::ToggleAppMute(pid));
    }
}

impl Drop for AudioMonitor {
    fn drop(&mut self) {
        let _ = self.tx.send(AudioCommand::Shutdown);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_scalar_clamps_and_rounds_cleanly() {
        assert_eq!(scalar_to_percent(-0.2), 0);
        assert_eq!(scalar_to_percent(0.0), 0);
        assert_eq!(scalar_to_percent(0.496), 50);
        assert_eq!(scalar_to_percent(1.25), 100);
    }

    #[test]
    fn volume_waves_progress_across_four_mac_tiers() {
        assert_eq!(volume_wave_levels(70, true), [0.0, 0.0, 0.0]);
        assert_eq!(volume_wave_levels(0, false), [0.0, 0.0, 0.0]);
        let low = volume_wave_levels(20, false);
        assert!(low[0] > 0.8 && low[1] < 0.3 && low[2] < 0.3);
        let mid = volume_wave_levels(50, false);
        assert!(mid[0] > 0.8 && mid[1] > 0.7 && mid[2] < 0.3);
        let high = volume_wave_levels(85, false);
        assert!(high[0] > 0.8 && high[1] > 0.7 && high[2] > 0.6);
    }
}
