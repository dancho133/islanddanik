use crate::platform::{SENSOR_AUDIO, post_sensor_wake};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole, IMMDeviceEnumerator,
    IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::{PCWSTR, implement};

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

#[derive(Debug, Clone, Copy)]
pub enum AudioCommand {
    RebindDefaultDevice,
    SetVolumeScalar(f32),
    ToggleMute,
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
    tx: mpsc::Sender<AudioCommand>,
    join: Option<std::thread::JoinHandle<()>>,
}

fn bind_default_endpoint(
    enum_opt: &Option<IMMDeviceEnumerator>,
    vol_cb: &IAudioEndpointVolumeCallback,
    state_bg: &Arc<Mutex<AudioSnapshot>>,
    pending_rebind: &Arc<AtomicBool>,
    hwnd_raw: isize,
    emit_hud: bool,
) -> Option<IAudioEndpointVolume> {
    unsafe {
        let enumerator = enum_opt.as_ref()?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let vol: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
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
        Some(vol)
    }
}

impl AudioMonitor {
    pub fn start(hwnd_raw: isize) -> Self {
        let state = Arc::new(Mutex::new(AudioSnapshot::default()));
        let state_bg = Arc::clone(&state);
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

                let mut endpoint = bind_default_endpoint(
                    &enumerator,
                    &vol_cb,
                    &state_bg,
                    &pending_rebind,
                    hwnd_raw,
                    false,
                );

                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        AudioCommand::RebindDefaultDevice => {
                            if let Some(prev) = endpoint.take() {
                                unsafe {
                                    let _ = prev.UnregisterControlChangeNotify(&vol_cb);
                                }
                            }
                            endpoint = bind_default_endpoint(
                                &enumerator,
                                &vol_cb,
                                &state_bg,
                                &pending_rebind,
                                hwnd_raw,
                                true,
                            );
                        }
                        AudioCommand::SetVolumeScalar(scalar) => {
                            if let Some(ep) = endpoint.as_ref() {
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
                            if let Some(ep) = endpoint.as_ref() {
                                unsafe {
                                    let cur = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                                    let _ = ep.SetMute(!cur, std::ptr::null());
                                }
                            }
                        }
                        AudioCommand::Shutdown => break,
                    }
                }

                if let Some(ep) = endpoint.take() {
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

        Self { state, tx, join }
    }

    pub fn snapshot(&self) -> AudioSnapshot {
        *self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_volume_scalar(&self, scalar: f32) {
        let _ = self.tx.send(AudioCommand::SetVolumeScalar(scalar));
    }

    pub fn toggle_mute(&self) {
        let _ = self.tx.send(AudioCommand::ToggleMute);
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
}
