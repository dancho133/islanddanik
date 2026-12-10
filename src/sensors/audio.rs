use crate::platform::{SENSOR_AUDIO, post_sensor_wake};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole, IAudioCaptureClient,
    IAudioClient, IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator,
    IMMNotificationClient, IMMNotificationClient_Impl, ISimpleAudioVolume, MMDeviceEnumerator,
    WAVEFORMATEX, WAVEFORMATEXTENSIBLE, eConsole, eRender,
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

pub const EQ_BANDS: usize = 6;
pub const FFT_SIZE: usize = 1024;
const WAVE_FORMAT_PCM_TAG: u16 = 1;
const WAVE_FORMAT_IEEE_FLOAT_TAG: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE_TAG: u16 = 0xFFFE;
const SUBFORMAT_COMMON_TAIL: [u8; 8] = [0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleFormat {
    Float32,
    Pcm16,
    Pcm24Packed,
    Pcm24In32,
    Pcm32,
}

/// Parses a Windows `WAVEFORMATEX` / `WAVEFORMATEXTENSIBLE` mix format descriptor safely.
///
/// # Safety
/// `pwfx` must point to a valid `WAVEFORMATEX` struct (with `cbSize` extra bytes readable when `wFormatTag == 0xFFFE`).
pub unsafe fn parse_wave_format(pwfx: *const WAVEFORMATEX) -> Option<(SampleFormat, u16, u32)> {
    if pwfx.is_null() {
        return None;
    }
    let wfx = unsafe { std::ptr::read_unaligned(pwfx) };
    let channels = wfx.nChannels;
    let rate = wfx.nSamplesPerSec;
    if channels == 0 || rate == 0 {
        return None;
    }
    match wfx.wFormatTag {
        WAVE_FORMAT_IEEE_FLOAT_TAG if wfx.wBitsPerSample == 32 => {
            Some((SampleFormat::Float32, channels, rate))
        }
        WAVE_FORMAT_PCM_TAG if wfx.wBitsPerSample == 16 => Some((SampleFormat::Pcm16, channels, rate)),
        WAVE_FORMAT_PCM_TAG if wfx.wBitsPerSample == 24 => Some((SampleFormat::Pcm24Packed, channels, rate)),
        WAVE_FORMAT_PCM_TAG if wfx.wBitsPerSample == 32 => Some((SampleFormat::Pcm32, channels, rate)),
        WAVE_FORMAT_EXTENSIBLE_TAG if wfx.cbSize >= 22 => {
            let ext = unsafe { std::ptr::read_unaligned(pwfx as *const WAVEFORMATEXTENSIBLE) };
            let sub = ext.SubFormat;
            let tail_ok = sub.data2 == 0x0000 && sub.data3 == 0x0010 && sub.data4 == SUBFORMAT_COMMON_TAIL;
            if !tail_ok {
                return None;
            }
            if sub.data1 == 0x0000_0003 && wfx.wBitsPerSample == 32 {
                Some((SampleFormat::Float32, channels, rate))
            } else if sub.data1 == 0x0000_0001 {
                match wfx.wBitsPerSample {
                    16 => Some((SampleFormat::Pcm16, channels, rate)),
                    24 => Some((SampleFormat::Pcm24Packed, channels, rate)),
                    32 => {
                        let valid = unsafe { ext.Samples.wValidBitsPerSample };
                        if valid == 24 {
                            Some((SampleFormat::Pcm24In32, channels, rate))
                        } else {
                            Some((SampleFormat::Pcm32, channels, rate))
                        }
                    }
                    _ => None,
                }
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Converts interleaved multi-channel WASAPI audio frames into mono `f32` samples in `[-1.0, 1.0]`.
pub fn decode_frames_to_mono(
    bytes: &[u8],
    frames: usize,
    channels: usize,
    fmt: SampleFormat,
    out: &mut Vec<f32>,
) {
    out.clear();
    if frames == 0 || channels == 0 {
        return;
    }
    let bps = match fmt {
        SampleFormat::Pcm16 => 2,
        SampleFormat::Pcm24Packed => 3,
        SampleFormat::Float32 | SampleFormat::Pcm24In32 | SampleFormat::Pcm32 => 4,
    };
    let frame_stride = channels * bps;
    let avail_frames = (bytes.len() / frame_stride).min(frames);
    out.reserve(avail_frames);
    let inv_ch = 1.0 / (channels as f32);

    for f in 0..avail_frames {
        let f_off = f * frame_stride;
        let mut sum = 0.0_f32;
        for ch in 0..channels {
            let off = f_off + ch * bps;
            let s = match fmt {
                SampleFormat::Float32 => {
                    let v = f32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]]);
                    if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 }
                }
                SampleFormat::Pcm16 => {
                    let v = i16::from_le_bytes([bytes[off], bytes[off + 1]]);
                    (v as f32) / 32768.0
                }
                SampleFormat::Pcm24Packed => {
                    let v = i32::from_le_bytes([0, bytes[off], bytes[off + 1], bytes[off + 2]]) >> 8;
                    (v as f32) / 8_388_608.0
                }
                SampleFormat::Pcm24In32 => {
                    let v = i32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]]);
                    ((v >> 8) as f32) / 8_388_608.0
                }
                SampleFormat::Pcm32 => {
                    let v = i32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]]);
                    (v as f32) / 2_147_483_648.0
                }
            };
            sum += s;
        }
        out.push(sum * inv_ch);
    }
}

/// Zero-allocation 1024-point Hann-windowed radix-2 FFT analyzer mapping live PCM into 6 perceptual EQ bands.
pub struct SpectrumAnalyzer {
    ring: [f32; FFT_SIZE],
    write_pos: usize,
    hann: [f32; FFT_SIZE],
    fft_buf: [(f32, f32); FFT_SIZE],
    peak_env: f32,
}

impl Default for SpectrumAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectrumAnalyzer {
    pub fn new() -> Self {
        let mut hann = [0.0_f32; FFT_SIZE];
        let denom = (FFT_SIZE - 1) as f32;
        for (i, w) in hann.iter_mut().enumerate() {
            *w = 0.5 * (1.0 - (std::f32::consts::TAU * (i as f32) / denom).cos());
        }
        Self {
            ring: [0.0; FFT_SIZE],
            write_pos: 0,
            hann,
            fft_buf: [(0.0, 0.0); FFT_SIZE],
            peak_env: 0.05,
        }
    }

    pub fn reset(&mut self) {
        self.ring.fill(0.0);
        self.write_pos = 0;
        self.peak_env = 0.05;
    }

    pub fn push_samples(&mut self, mono: &[f32]) {
        for &s in mono {
            self.ring[self.write_pos] = if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 };
            self.write_pos = (self.write_pos + 1) & (FFT_SIZE - 1);
        }
    }

    pub fn compute_bands(&mut self, sample_rate: u32) -> [f32; EQ_BANDS] {
        let mut mean = 0.0_f32;
        for &v in &self.ring {
            mean += v;
        }
        mean /= FFT_SIZE as f32;

        let mut energy_sum = 0.0_f32;
        for i in 0..FFT_SIZE {
            let idx = (self.write_pos + i) & (FFT_SIZE - 1);
            let centered = self.ring[idx] - mean;
            energy_sum += centered * centered;
            self.fft_buf[i] = (centered * self.hann[i], 0.0);
        }
        let rms_total = (energy_sum / (FFT_SIZE as f32)).sqrt();
        if rms_total < 2.0e-4 {
            self.peak_env = (self.peak_env * 0.96).max(0.035);
            return [0.0; EQ_BANDS];
        }

        // In-place bit-reversal permutation
        let mut j = 0usize;
        for i in 1..FFT_SIZE {
            let mut bit = FFT_SIZE >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j ^= bit;
            if i < j {
                self.fft_buf.swap(i, j);
            }
        }

        // Iterative Cooley-Tukey radix-2 DIT FFT
        let mut len = 2usize;
        while len <= FFT_SIZE {
            let half = len >> 1;
            let ang = -std::f32::consts::TAU / (len as f32);
            let (w_sin, w_cos) = ang.sin_cos();
            let mut start = 0usize;
            while start < FFT_SIZE {
                let (mut wr, mut wi) = (1.0_f32, 0.0_f32);
                for k in 0..half {
                    let (er, ei) = self.fft_buf[start + k];
                    let (or, oi) = self.fft_buf[start + k + half];
                    let tr = wr * or - wi * oi;
                    let ti = wr * oi + wi * or;
                    self.fft_buf[start + k] = (er + tr, ei + ti);
                    self.fft_buf[start + k + half] = (er - tr, ei - ti);
                    let next_wr = wr * w_cos - wi * w_sin;
                    wi = wr * w_sin + wi * w_cos;
                    wr = next_wr;
                }
                start += len;
            }
            len <<= 1;
        }

        const BAND_EDGES: [(f32, f32); EQ_BANDS] = [
            (40.0, 120.0),
            (120.0, 260.0),
            (260.0, 600.0),
            (600.0, 1500.0),
            (1500.0, 3800.0),
            (3800.0, 11000.0),
        ];
        // Perceptual pink-noise compensation so treble & upper-mid stay lively alongside sub-bass kicks.
        const TILT_GAINS: [f32; EQ_BANDS] = [0.76, 0.94, 1.18, 1.44, 1.88, 2.55];

        let norm = 4.0 / (FFT_SIZE as f32); // Hann coherent gain = 0.5, single-sided = *2
        let bin_hz = (sample_rate.max(8_000) as f32) / (FFT_SIZE as f32);
        let max_bin = (FFT_SIZE / 2) - 1;

        let mut raw_bands = [0.0_f32; EQ_BANDS];
        for (b, &(f_lo, f_hi)) in BAND_EDGES.iter().enumerate() {
            let b0 = ((f_lo / bin_hz).floor() as usize).clamp(1, max_bin);
            let b1 = ((f_hi / bin_hz).ceil() as usize).clamp(b0, max_bin);
            let mut sum_sq = 0.0_f32;
            let mut max_mag = 0.0_f32;
            let count = (b1 - b0 + 1) as f32;
            for &(re, im) in &self.fft_buf[b0..=b1] {
                let mag = (re * re + im * im).sqrt() * norm;
                sum_sq += mag * mag;
                if mag > max_mag {
                    max_mag = mag;
                }
            }
            let band_rms = (sum_sq / count).sqrt();
            raw_bands[b] = (0.50 * band_rms + 0.50 * max_mag) * TILT_GAINS[b];
        }

        let frame_peak = raw_bands.iter().copied().fold(0.0_f32, f32::max);
        if frame_peak > self.peak_env {
            self.peak_env = self.peak_env * 0.55 + frame_peak * 0.45;
        } else {
            self.peak_env = (self.peak_env * 0.992).max(frame_peak).max(0.035);
        }

        let denom = (1.0 + 16.0_f32).ln();
        let mut out = [0.0_f32; EQ_BANDS];
        for b in 0..EQ_BANDS {
            if raw_bands[b] < 0.0007 {
                continue;
            }
            let rel = (raw_bands[b] / self.peak_env).clamp(0.0, 1.35);
            let comp = ((1.0 + rel * 16.0).ln() / denom).clamp(0.0, 1.0);
            let gated = ((comp - 0.06) / 0.94).clamp(0.0, 1.0);
            out[b] = gated.powf(1.15);
        }
        out
    }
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
    device_epoch: Arc<AtomicU32>,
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
            self.device_epoch.fetch_add(1, Ordering::Relaxed);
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
    eq_bands: Arc<[AtomicU32; EQ_BANDS]>,
    loopback_gate: Arc<(Mutex<bool>, Condvar)>,
    loopback_shutdown: Arc<AtomicBool>,
    tx: mpsc::Sender<AudioCommand>,
    join: Option<std::thread::JoinHandle<()>>,
    loopback_join: Option<std::thread::JoinHandle<()>>,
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
                && !pw.is_null()
            {
                let s = pw.to_string().unwrap_or_default();
                CoTaskMemFree(Some(pw.0 as _));
                if !s.trim().is_empty() && !s.starts_with('@') {
                    name = s;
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
    let bound = bind_default_endpoint_inner(
        enum_opt,
        vol_cb,
        state_bg,
        pending_rebind,
        hwnd_raw,
        emit_hud,
    );
    if bound.is_none() {
        let mut g = state_bg.lock().unwrap_or_else(|e| e.into_inner());
        let was_avail = g.available;
        g.available = false;
        drop(g);
        pending_rebind.store(false, Ordering::Relaxed);
        if was_avail {
            post_sensor_wake(hwnd_raw, SENSOR_AUDIO);
        }
    }
    bound
}

fn bind_default_endpoint_inner(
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

fn publish_bands(dst: &[AtomicU32; EQ_BANDS], bands: &[f32; EQ_BANDS]) {
    for (slot, &val) in dst.iter().zip(bands.iter()) {
        slot.store(val.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }
}

fn open_loopback_client(
    enumerator: &IMMDeviceEnumerator,
) -> Option<(IAudioClient, IAudioCaptureClient, SampleFormat, u16, u32)> {
    unsafe {
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).ok()?;
        let pwfx = client.GetMixFormat().ok()?;
        let parsed = parse_wave_format(pwfx);
        let Some((fmt, channels, sample_rate)) = parsed else {
            CoTaskMemFree(Some(pwfx as _));
            return None;
        };
        let init_res = client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            400_000, // 40ms shared loopback ring buffer
            0,
            pwfx,
            None,
        );
        CoTaskMemFree(Some(pwfx as _));
        init_res.ok()?;
        let capture: IAudioCaptureClient = client.GetService().ok()?;
        client.Start().ok()?;
        Some((client, capture, fmt, channels, sample_rate))
    }
}

fn run_loopback_worker(
    eq_bands: Arc<[AtomicU32; EQ_BANDS]>,
    gate: Arc<(Mutex<bool>, Condvar)>,
    shutdown: Arc<AtomicBool>,
    device_epoch: Arc<AtomicU32>,
) {
    let _com = ComGuard::init_mta();
    let enumerator: Option<IMMDeviceEnumerator> =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok() };
    let mut analyzer = SpectrumAnalyzer::new();
    let mut mono_scratch = Vec::<f32>::with_capacity(2048);
    let mut bound: Option<(IAudioClient, IAudioCaptureClient, SampleFormat, u16, u32)> = None;
    let mut bound_epoch = device_epoch.load(Ordering::Relaxed);
    let mut current_bands = [0.0_f32; EQ_BANDS];
    let mut silent_polls = 0u32;
    let mut is_started = false;

    while !shutdown.load(Ordering::Acquire) {
        // Park completely with 0% CPU when visualizer is paused, muted, dismissed, or hidden.
        // Release `gate.0` before calling blocking COM `Stop()` / `Reset()`, then re-check under lock.
        let active = {
            let (lock, cv) = &*gate;
            loop {
                let state_now = {
                    let g = lock.lock().unwrap_or_else(|e| e.into_inner());
                    if *g || shutdown.load(Ordering::Acquire) {
                        Some(*g)
                    } else {
                        None
                    }
                };
                if let Some(a) = state_now {
                    break a;
                }
                if is_started {
                    if let Some((ref client, _, _, _, _)) = bound {
                        unsafe {
                            let _ = client.Stop();
                            let _ = client.Reset();
                        }
                    }
                    is_started = false;
                }
                analyzer.reset();
                current_bands = [0.0; EQ_BANDS];
                publish_bands(&eq_bands, &current_bands);
                silent_polls = 0;

                let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
                while !*g && !shutdown.load(Ordering::Acquire) {
                    g = cv.wait(g).unwrap_or_else(|e| e.into_inner());
                }
                if *g || shutdown.load(Ordering::Acquire) {
                    break *g;
                }
            }
        };

        if shutdown.load(Ordering::Acquire) || !active {
            break;
        }

        let cur_epoch = device_epoch.load(Ordering::Relaxed);
        if cur_epoch != bound_epoch {
            bound = None;
            is_started = false;
            bound_epoch = cur_epoch;
            analyzer.reset();
        }

        if bound.is_none() {
            if let Some(ref enum_ref) = enumerator {
                bound = open_loopback_client(enum_ref);
                is_started = bound.is_some();
            }
            if bound.is_none() {
                current_bands = [0.0; EQ_BANDS];
                publish_bands(&eq_bands, &current_bands);
                let (lock, cv) = &*gate;
                let g = lock.lock().unwrap_or_else(|e| e.into_inner());
                if *g && !shutdown.load(Ordering::Acquire) {
                    let _ = cv.wait_timeout(g, Duration::from_millis(250));
                }
                continue;
            }
        } else if !is_started
            && let Some((ref client, _, _, _, _)) = bound
        {
            if unsafe { client.Reset().and_then(|_| client.Start()) }.is_ok() {
                is_started = true;
                silent_polls = 0;
            } else {
                bound = None;
                is_started = false;
            }
        }

        let mut got_audio = false;
        let mut drop_bound = false;
        if let Some((_, ref capture, fmt, channels, sample_rate)) = bound {
            loop {
                let packet_frames = match unsafe { capture.GetNextPacketSize() } {
                    Ok(n) => n,
                    Err(_) => {
                        drop_bound = true;
                        break;
                    }
                };
                if packet_frames == 0 {
                    break;
                }
                let mut data_ptr: *mut u8 = std::ptr::null_mut();
                let mut num_frames = 0u32;
                let mut flags = 0u32;
                if unsafe {
                    capture.GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                }
                .is_err()
                {
                    drop_bound = true;
                    break;
                }
                let silent = (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0 || data_ptr.is_null();
                if silent {
                    let zeros = num_frames.min(2048) as usize;
                    mono_scratch.clear();
                    mono_scratch.resize(zeros, 0.0);
                    analyzer.push_samples(&mono_scratch);
                } else if num_frames > 0 {
                    let bps = match fmt {
                        SampleFormat::Pcm16 => 2,
                        SampleFormat::Pcm24Packed => 3,
                        SampleFormat::Float32 | SampleFormat::Pcm24In32 | SampleFormat::Pcm32 => 4,
                    };
                    let Some(total_bytes) = (num_frames as usize)
                        .checked_mul(channels as usize)
                        .and_then(|n| n.checked_mul(bps))
                        .filter(|&n| n <= isize::MAX as usize)
                    else {
                        let _ = unsafe { capture.ReleaseBuffer(num_frames) };
                        break;
                    };
                    let slice = unsafe { std::slice::from_raw_parts(data_ptr, total_bytes) };
                    decode_frames_to_mono(
                        slice,
                        num_frames as usize,
                        channels as usize,
                        fmt,
                        &mut mono_scratch,
                    );
                    analyzer.push_samples(&mono_scratch);
                    got_audio = true;
                }
                let _ = unsafe { capture.ReleaseBuffer(num_frames) };
            }

            if !drop_bound {
                if got_audio {
                    silent_polls = 0;
                    current_bands = analyzer.compute_bands(sample_rate);
                    publish_bands(&eq_bands, &current_bands);
                } else {
                    silent_polls = silent_polls.saturating_add(1);
                    if silent_polls >= 3 {
                        for b in &mut current_bands {
                            *b *= 0.72;
                            if *b < 0.01 {
                                *b = 0.0;
                            }
                        }
                        publish_bands(&eq_bands, &current_bands);
                    }
                }
            }
        }

        if drop_bound {
            bound = None;
            is_started = false;
            analyzer.reset();
        }

        let (lock, cv) = &*gate;
        let g = lock.lock().unwrap_or_else(|e| e.into_inner());
        if *g && !shutdown.load(Ordering::Acquire) {
            let _ = cv.wait_timeout(g, Duration::from_millis(10));
        }
    }

    if let Some((client, _, _, _, _)) = bound.take() {
        unsafe {
            let _ = client.Stop();
        }
    }
}

impl AudioMonitor {
    pub fn start(hwnd_raw: isize) -> Self {
        let state = Arc::new(Mutex::new(AudioSnapshot::default()));
        let sessions = Arc::new(Mutex::new(Vec::new()));
        let eq_bands: Arc<[AtomicU32; EQ_BANDS]> = Arc::new(std::array::from_fn(|_| AtomicU32::new(0)));
        let loopback_gate = Arc::new((Mutex::new(false), Condvar::new()));
        let loopback_shutdown = Arc::new(AtomicBool::new(false));
        let device_epoch = Arc::new(AtomicU32::new(0));

        let state_bg = Arc::clone(&state);
        let sessions_bg = Arc::clone(&sessions);
        let device_epoch_cb = Arc::clone(&device_epoch);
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
                        device_epoch: device_epoch_cb,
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

        let eq_bg = Arc::clone(&eq_bands);
        let gate_bg = Arc::clone(&loopback_gate);
        let shutdown_bg = Arc::clone(&loopback_shutdown);
        let epoch_bg = Arc::clone(&device_epoch);
        let loopback_join = std::thread::Builder::new()
            .name("audio-loopback".into())
            .spawn(move || run_loopback_worker(eq_bg, gate_bg, shutdown_bg, epoch_bg))
            .ok();

        Self {
            state,
            sessions,
            eq_bands,
            loopback_gate,
            loopback_shutdown,
            tx,
            join,
            loopback_join,
        }
    }

    pub fn snapshot(&self) -> AudioSnapshot {
        *self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_loopback_active(&self, active: bool) {
        let (lock, cv) = &*self.loopback_gate;
        let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
        if *g != active {
            *g = active;
            cv.notify_all();
        }
    }

    pub fn spectrum_bands(&self) -> [f32; EQ_BANDS] {
        let mut out = [0.0_f32; EQ_BANDS];
        for (dst, src) in out.iter_mut().zip(self.eq_bands.iter()) {
            *dst = f32::from_bits(src.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        }
        out
    }

    pub fn sessions_snapshot(&self) -> Vec<AppAudioSession> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn set_volume_scalar(&self, scalar: f32) {
        let _ = self.tx.send(AudioCommand::SetVolumeScalar(scalar));
    }

    pub fn trigger_rebind(&self) {
        let _ = self.tx.send(AudioCommand::RebindDefaultDevice);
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
        {
            let _g = self.loopback_gate.0.lock().unwrap_or_else(|e| e.into_inner());
            self.loopback_shutdown.store(true, Ordering::Release);
        }
        self.loopback_gate.1.notify_all();
        let _ = self.tx.send(AudioCommand::Shutdown);
        if let Some(j) = self.loopback_join.take() {
            let _ = j.join();
        }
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

    #[test]
    fn spectrum_analyzer_tracks_real_sine_frequencies_and_silence() {
        let mut sp = SpectrumAnalyzer::new();
        let sr = 48_000u32;

        // Silence produces strictly zero equalizer energy.
        sp.push_samples(&vec![0.0; FFT_SIZE]);
        assert_eq!(sp.compute_bands(sr), [0.0; EQ_BANDS]);

        let feed_tone = |sp: &mut SpectrumAnalyzer, hz: f32| -> [f32; EQ_BANDS] {
            sp.reset();
            let mut buf = Vec::with_capacity(FFT_SIZE);
            for n in 0..FFT_SIZE {
                let t = (n as f32) / (sr as f32);
                buf.push(0.45 * (std::f32::consts::TAU * hz * t).sin());
            }
            sp.push_samples(&buf);
            sp.compute_bands(sr)
        };

        // 80 Hz sub-bass kick dominates band 0.
        let bass = feed_tone(&mut sp, 80.0);
        assert!(bass[0] > 0.6 && bass[0] > bass[3] && bass[0] > bass[5], "80Hz={bass:?}");

        // 1000 Hz vocal/lead dominates band 3.
        let mid = feed_tone(&mut sp, 1000.0);
        assert!(mid[3] > 0.6 && mid[3] > mid[0] && mid[3] > mid[5], "1000Hz={mid:?}");

        // 6000 Hz hi-hat treble dominates band 5.
        let treble = feed_tone(&mut sp, 6000.0);
        assert!(treble[5] > 0.6 && treble[5] > treble[0] && treble[5] > treble[3], "6000Hz={treble:?}");
    }

    #[test]
    fn decodes_pcm16_and_float32_stereo_to_mono_safely() {
        let mut out = Vec::new();
        let pcm16_stereo: Vec<u8> = [16384i16, -16384i16, 16384i16, 16384i16]
            .into_iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        decode_frames_to_mono(&pcm16_stereo, 2, 2, SampleFormat::Pcm16, &mut out);
        assert_eq!(out.len(), 2);
        assert!(out[0].abs() < 1e-4);
        assert!((out[1] - 0.5).abs() < 1e-3);

        let f32_stereo: Vec<u8> = [0.8f32, 0.4f32]
            .into_iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        decode_frames_to_mono(&f32_stereo, 1, 2, SampleFormat::Float32, &mut out);
        assert_eq!(out.len(), 1);
        assert!((out[0] - 0.6).abs() < 1e-4);

        // 24-bit packed stereo: (+0.5, +0.25) -> mono +0.375
        let half_24 = (4_194_304_i32 << 8).to_le_bytes();
        let qtr_24 = (2_097_152_i32 << 8).to_le_bytes();
        let packed24 = vec![half_24[1], half_24[2], half_24[3], qtr_24[1], qtr_24[2], qtr_24[3]];
        decode_frames_to_mono(&packed24, 1, 2, SampleFormat::Pcm24Packed, &mut out);
        assert_eq!(out.len(), 1);
        assert!((out[0] - 0.375).abs() < 1e-4);
    }
}
