use crate::platform::{SENSOR_MEDIA, post_sensor_wake};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
};

pub const MAX_COVER_CACHE: usize = 5;
pub const MAX_COVER_DIM: u32 = 128;

const KNOWN_PLAYERS: &[&str] = &[
    "spotify", "music", "yandex", "chrome", "msedge", "edge", "firefox", "opera", "brave",
    "vivaldi", "vlc", "aimp", "foobar", "itunes", "deezer", "soundcloud", "vk", "zune",
    "winamp", "musicbee", "tidal", "amazon", "youtube", "mpc", "potplayer", "telegram",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverArt {
    pub width: u32,
    pub height: u32,
    pub bgra_premul: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct CoverLruCache {
    entries: VecDeque<(String, CoverArt)>,
}

impl CoverLruCache {
    pub fn get_mut_promote(&mut self, key: &str) -> Option<&CoverArt> {
        let pos = self.entries.iter().position(|(k, _)| k == key)?;
        if let Some(entry) = self.entries.remove(pos) {
            self.entries.push_back(entry);
        }
        self.entries.back().map(|(_, v)| v)
    }

    pub fn insert(&mut self, key: String, art: CoverArt) {
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == &key) {
            self.entries.remove(pos);
        }
        self.entries.push_back((key, art));
        while self.entries.len() > MAX_COVER_CACHE {
            self.entries.pop_front();
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

#[derive(Debug, Clone)]
pub struct SessionCandidate {
    pub app_id: String,
    pub title: String,
    pub artist: String,
    pub is_playing: bool,
    pub has_playback: bool,
}

#[derive(Debug, Clone, Default)]
pub struct MediaSnapshot {
    pub app_id: String,
    pub title: String,
    pub artist: String,
    pub is_playing: bool,
    pub position_secs: u64,
    pub duration_secs: u64,
    pub is_live: bool,
    pub cover_key: String,
    pub cover: Option<CoverArt>,
    pub updated_ms: u64,
}

impl MediaSnapshot {
    pub fn effective_position_secs(&self, now_ms: u64) -> u64 {
        if !self.is_playing || self.is_live {
            return self.position_secs;
        }
        let extra = now_ms.saturating_sub(self.updated_ms) / 1000;
        let raw = self.position_secs.saturating_add(extra);
        if self.duration_secs > 0 {
            raw.min(self.duration_secs)
        } else {
            raw
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum MediaCommand {
    TogglePlayPause,
    Next,
    Previous,
    SeekToSecs(u64),
}

fn is_known_player(app_id: &str) -> bool {
    let lower = app_id.to_ascii_lowercase();
    KNOWN_PLAYERS.iter().any(|p| lower.contains(p))
}

/// Chooses the highest-priority SMTC session among active apps and known players.
pub fn select_best_session_idx(
    candidates: &[SessionCandidate],
    last_app_id: Option<&str>,
) -> Option<usize> {
    if candidates.is_empty() {
        return None;
    }
    let mut best: Option<(i32, usize)> = None;
    for (idx, c) in candidates.iter().enumerate() {
        let has_meta = !c.title.trim().is_empty() || !c.artist.trim().is_empty();
        let known = is_known_player(&c.app_id);
        let same_as_last = last_app_id
            .map(|last| !last.is_empty() && last.eq_ignore_ascii_case(&c.app_id))
            .unwrap_or(false);

        let mut score = 0;
        if c.is_playing {
            score += 100;
        }
        if known {
            score += 30;
        }
        if has_meta {
            score += 20;
        }
        if same_as_last {
            score += 15;
        }
        if c.has_playback {
            score += 5;
        }
        if !has_meta && !c.is_playing {
            score -= 50;
        }

        if best.map(|(bs, _)| score > bs).unwrap_or(true) {
            best = Some((score, idx));
        }
    }
    best.map(|(_, idx)| idx)
}

fn monotonic_ms() -> u64 {
    unsafe { windows::Win32::System::SystemInformation::GetTickCount64() }
}

fn send_media_vk(vk: VIRTUAL_KEY) {
    unsafe {
        let inputs = [
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        dwFlags: KEYEVENTF_EXTENDEDKEY,
                        ..Default::default()
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        dwFlags: KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
                        ..Default::default()
                    },
                },
            },
        ];
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

fn decode_thumbnail_wic(
    wic: &IWICImagingFactory,
    thumb_ref: &IRandomAccessStreamReference,
) -> Option<CoverArt> {
    let stream = thumb_ref.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()? as u32;
    if size == 0 || size > 12 * 1024 * 1024 {
        return None;
    }
    let input_stream = stream.GetInputStreamAt(0).ok()?;
    let reader = DataReader::CreateDataReader(&input_stream).ok()?;
    let loaded = reader.LoadAsync(size).ok()?.join().ok()? as usize;
    if loaded == 0 {
        return None;
    }
    let mut encoded = vec![0u8; loaded];
    reader.ReadBytes(&mut encoded).ok()?;

    unsafe {
        let wic_stream = wic.CreateStream().ok()?;
        wic_stream.InitializeFromMemory(&encoded).ok()?;
        let decoder = wic
            .CreateDecoderFromStream(
                &wic_stream,
                std::ptr::null(),
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 {
            return None;
        }

        let max_side = w.max(h);
        let (dst_w, dst_h) = if max_side > MAX_COVER_DIM {
            let scale = (MAX_COVER_DIM as f32) / (max_side as f32);
            (
                (w as f32 * scale).round().max(1.0) as u32,
                (h as f32 * scale).round().max(1.0) as u32,
            )
        } else {
            (w, h)
        };

        let converter = wic.CreateFormatConverter().ok()?;
        if dst_w != w || dst_h != h {
            let scaler = wic.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(&frame, dst_w, dst_h, WICBitmapInterpolationModeFant)
                .ok()?;
            converter
                .Initialize(
                    &scaler,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )
                .ok()?;
        } else {
            converter
                .Initialize(
                    &frame,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )
                .ok()?;
        }

        let stride = dst_w * 4;
        let mut bgra_premul = vec![0u8; (stride * dst_h) as usize];
        converter
            .CopyPixels(std::ptr::null(), stride, &mut bgra_premul)
            .ok()?;

        Some(CoverArt {
            width: dst_w,
            height: dst_h,
            bgra_premul,
        })
    }
}

enum MediaMsg {
    Refresh,
    Command(MediaCommand),
    Shutdown,
}

pub struct MediaMonitor {
    state: Arc<Mutex<MediaSnapshot>>,
    tx: mpsc::Sender<MediaMsg>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl MediaMonitor {
    pub fn start(hwnd_raw: isize) -> Self {
        let state = Arc::new(Mutex::new(MediaSnapshot::default()));
        let state_bg = Arc::clone(&state);
        let (tx, rx) = mpsc::channel::<MediaMsg>();
        let tx_worker = tx.clone();

        let join = std::thread::Builder::new()
            .name("smtc-sensor".into())
            .spawn(move || unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let wic: Option<IWICImagingFactory> =
                    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok();
                let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                    .ok()
                    .and_then(|op| op.join().ok());

                let dirty = Arc::new(AtomicBool::new(true));
                let notify_refresh = |tx_ref: &mpsc::Sender<MediaMsg>, flag: &AtomicBool| {
                    if !flag.swap(true, Ordering::AcqRel) {
                        let _ = tx_ref.send(MediaMsg::Refresh);
                    }
                };

                if let Some(mgr) = manager.as_ref() {
                    let tx_s = tx_worker.clone();
                    let d_s = Arc::clone(&dirty);
                    let _ = mgr.SessionsChanged(&TypedEventHandler::<
                        GlobalSystemMediaTransportControlsSessionManager,
                        _,
                    >::new(move |_, _| {
                        notify_refresh(&tx_s, &d_s);
                        Ok(())
                    }));
                }

                let mut cover_cache = CoverLruCache::default();
                let mut last_app_id: Option<String> = None;
                let mut hooked_sessions: Vec<(String, i64, i64, i64, GlobalSystemMediaTransportControlsSession)> =
                    Vec::new();

                let read_all = |mgr: &GlobalSystemMediaTransportControlsSessionManager,
                                wic_opt: &Option<IWICImagingFactory>,
                                cache: &mut CoverLruCache,
                                last_app: &mut Option<String>,
                                hooks: &mut Vec<(String, i64, i64, i64, GlobalSystemMediaTransportControlsSession)>|
                 -> (Option<GlobalSystemMediaTransportControlsSession>, MediaSnapshot, i64) {
                    let Ok(vec) = mgr.GetSessions() else {
                        return (None, MediaSnapshot::default(), 0);
                    };
                    let count = vec.Size().unwrap_or(0);
                    let mut sessions = Vec::with_capacity(count as usize);
                    let mut candidates = Vec::with_capacity(count as usize);

                    for i in 0..count {
                        let Ok(s) = vec.GetAt(i) else { continue };
                        let app_id = s
                            .SourceAppUserModelId()
                            .map(|h| h.to_string_lossy())
                            .unwrap_or_default();
                        let pb = s.GetPlaybackInfo().ok();
                        let is_playing = pb
                            .as_ref()
                            .and_then(|p| p.PlaybackStatus().ok())
                            .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
                            .unwrap_or(false);
                        let props = s.TryGetMediaPropertiesAsync().ok().and_then(|op| op.join().ok());
                        let title = props
                            .as_ref()
                            .and_then(|p| p.Title().ok())
                            .map(|h| h.to_string_lossy())
                            .unwrap_or_default();
                        let artist = props
                            .as_ref()
                            .and_then(|p| p.Artist().ok())
                            .map(|h| h.to_string_lossy())
                            .unwrap_or_default();
                        candidates.push(SessionCandidate {
                            app_id,
                            title,
                            artist,
                            is_playing,
                            has_playback: pb.is_some(),
                        });
                        sessions.push((s, props));
                    }

                    // Ensure newly seen sessions have change hooks attached once
                    for (idx, c) in candidates.iter().enumerate() {
                        if !hooks.iter().any(|(id, ..)| id == &c.app_id) {
                            let s = sessions[idx].0.clone();
                            let tx1 = tx_worker.clone();
                            let d1 = Arc::clone(&dirty);
                            let t1 = s
                                .MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                                    if !d1.swap(true, Ordering::AcqRel) {
                                        let _ = tx1.send(MediaMsg::Refresh);
                                    }
                                    Ok(())
                                }))
                                .unwrap_or(0);
                            let tx2 = tx_worker.clone();
                            let d2 = Arc::clone(&dirty);
                            let t2 = s
                                .PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                                    if !d2.swap(true, Ordering::AcqRel) {
                                        let _ = tx2.send(MediaMsg::Refresh);
                                    }
                                    Ok(())
                                }))
                                .unwrap_or(0);
                            let tx3 = tx_worker.clone();
                            let d3 = Arc::clone(&dirty);
                            let t3 = s
                                .TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                                    if !d3.swap(true, Ordering::AcqRel) {
                                        let _ = tx3.send(MediaMsg::Refresh);
                                    }
                                    Ok(())
                                }))
                                .unwrap_or(0);
                            hooks.push((c.app_id.clone(), t1, t2, t3, s));
                        }
                    }

                    let Some(chosen) = select_best_session_idx(&candidates, last_app.as_deref()) else {
                        return (None, MediaSnapshot::default(), 0);
                    };

                    let c = &candidates[chosen];
                    let (ref session, ref props_opt) = sessions[chosen];
                    *last_app = Some(c.app_id.clone());

                    let tl = session.GetTimelineProperties().ok();
                    let start_100ns = tl
                        .as_ref()
                        .and_then(|t| t.StartTime().ok())
                        .map(|ts| ts.Duration)
                        .unwrap_or(0);
                    let end_100ns = tl
                        .as_ref()
                        .and_then(|t| t.EndTime().ok())
                        .map(|ts| ts.Duration)
                        .unwrap_or(0);
                    let pos_100ns = tl
                        .as_ref()
                        .and_then(|t| t.Position().ok())
                        .map(|ts| ts.Duration)
                        .unwrap_or(0);

                    let dur_100ns = (end_100ns - start_100ns).max(0);
                    let cur_100ns = (pos_100ns - start_100ns).max(0);
                    let duration_secs = (dur_100ns / 10_000_000) as u64;
                    let position_secs = (cur_100ns / 10_000_000) as u64;
                    let is_live = (!c.title.is_empty() || c.is_playing) && duration_secs == 0;

                    let cover_key = format!("{}|{}|{}", c.app_id, c.title, c.artist);
                    let cover = if !c.title.is_empty() || !c.artist.is_empty() {
                        if let Some(hit) = cache.get_mut_promote(&cover_key) {
                            Some(hit.clone())
                        } else if let (Some(wic), Some(props)) = (wic_opt.as_ref(), props_opt.as_ref()) {
                            let decoded = props
                                .Thumbnail()
                                .ok()
                                .and_then(|tref| decode_thumbnail_wic(wic, &tref));
                            if let Some(art) = decoded {
                                cache.insert(cover_key.clone(), art.clone());
                                Some(art)
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    };

                    let snap = MediaSnapshot {
                        app_id: c.app_id.clone(),
                        title: c.title.clone(),
                        artist: c.artist.clone(),
                        is_playing: c.is_playing,
                        position_secs,
                        duration_secs,
                        is_live,
                        cover_key,
                        cover,
                        updated_ms: monotonic_ms(),
                    };
                    (Some(session.clone()), snap, start_100ns)
                };

                let mut active_session: Option<GlobalSystemMediaTransportControlsSession> = None;
                let mut active_start_100ns: i64 = 0;

                if let Some(mgr) = manager.as_ref() {
                    dirty.store(false, Ordering::Release);
                    let (sess, snap, st) =
                        read_all(mgr, &wic, &mut cover_cache, &mut last_app_id, &mut hooked_sessions);
                    active_session = sess;
                    active_start_100ns = st;
                    *state_bg.lock().unwrap_or_else(|e| e.into_inner()) = snap;
                    post_sensor_wake(hwnd_raw, SENSOR_MEDIA);
                }

                while let Ok(msg) = rx.recv() {
                    match msg {
                        MediaMsg::Refresh => {
                            dirty.store(false, Ordering::Release);
                            if let Some(mgr) = manager.as_ref() {
                                let (sess, snap, st) = read_all(
                                    mgr,
                                    &wic,
                                    &mut cover_cache,
                                    &mut last_app_id,
                                    &mut hooked_sessions,
                                );
                                active_session = sess;
                                active_start_100ns = st;
                                *state_bg.lock().unwrap_or_else(|e| e.into_inner()) = snap;
                                post_sensor_wake(hwnd_raw, SENSOR_MEDIA);
                            }
                        }
                        MediaMsg::Command(cmd) => {
                            let ok = if let Some(s) = active_session.as_ref() {
                                match cmd {
                                    MediaCommand::TogglePlayPause => s
                                        .TryTogglePlayPauseAsync()
                                        .ok()
                                        .and_then(|op| op.join().ok())
                                        .unwrap_or(false),
                                    MediaCommand::Next => s
                                        .TrySkipNextAsync()
                                        .ok()
                                        .and_then(|op| op.join().ok())
                                        .unwrap_or(false),
                                    MediaCommand::Previous => s
                                        .TrySkipPreviousAsync()
                                        .ok()
                                        .and_then(|op| op.join().ok())
                                        .unwrap_or(false),
                                    MediaCommand::SeekToSecs(secs) => {
                                        let target_100ns = active_start_100ns
                                            .saturating_add((secs as i64).saturating_mul(10_000_000));
                                        s.TryChangePlaybackPositionAsync(target_100ns)
                                            .ok()
                                            .and_then(|op| op.join().ok())
                                            .unwrap_or(false)
                                    }
                                }
                            } else {
                                false
                            };
                            if !ok {
                                match cmd {
                                    MediaCommand::TogglePlayPause => send_media_vk(VK_MEDIA_PLAY_PAUSE),
                                    MediaCommand::Next => send_media_vk(VK_MEDIA_NEXT_TRACK),
                                    MediaCommand::Previous => send_media_vk(VK_MEDIA_PREV_TRACK),
                                    MediaCommand::SeekToSecs(_) => {}
                                }
                            }
                            if let Some(mgr) = manager.as_ref() {
                                let (sess, snap, st) = read_all(
                                    mgr,
                                    &wic,
                                    &mut cover_cache,
                                    &mut last_app_id,
                                    &mut hooked_sessions,
                                );
                                active_session = sess;
                                active_start_100ns = st;
                                *state_bg.lock().unwrap_or_else(|e| e.into_inner()) = snap;
                                post_sensor_wake(hwnd_raw, SENSOR_MEDIA);
                            }
                        }
                        MediaMsg::Shutdown => break,
                    }
                }

                for (_, t1, t2, t3, s) in hooked_sessions {
                    let _ = s.RemoveMediaPropertiesChanged(t1);
                    let _ = s.RemovePlaybackInfoChanged(t2);
                    let _ = s.RemoveTimelinePropertiesChanged(t3);
                }
                CoUninitialize();
            })
            .ok();

        Self { state, tx, join }
    }

    pub fn snapshot(&self) -> MediaSnapshot {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn send(&self, cmd: MediaCommand) {
        let _ = self.tx.send(MediaMsg::Command(cmd));
    }
}

impl Drop for MediaMonitor {
    fn drop(&mut self) {
        let _ = self.tx.send(MediaMsg::Shutdown);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_best_session_prefers_active_known_player() {
        let cands = vec![
            SessionCandidate {
                app_id: "chrome.exe".into(),
                title: "News Video".into(),
                artist: "YouTube".into(),
                is_playing: false,
                has_playback: true,
            },
            SessionCandidate {
                app_id: "Spotify.exe".into(),
                title: "Midnight City".into(),
                artist: "M83".into(),
                is_playing: true,
                has_playback: true,
            },
            SessionCandidate {
                app_id: "SomeUnknownApp.exe".into(),
                title: "Clip".into(),
                artist: "".into(),
                is_playing: true,
                has_playback: true,
            },
        ];
        assert_eq!(select_best_session_idx(&cands, Some("chrome.exe")), Some(1));
    }

    #[test]
    fn cover_lru_evicts_oldest_beyond_5() {
        let mut cache = CoverLruCache::default();
        for i in 0..7 {
            cache.insert(
                format!("k{i}"),
                CoverArt {
                    width: 2,
                    height: 2,
                    bgra_premul: vec![i as u8; 16],
                },
            );
            if i == 5 {
                assert!(cache.get_mut_promote("k1").is_some());
            }
        }
        assert_eq!(cache.len(), 5);
        assert!(cache.get_mut_promote("k0").is_none());
        assert!(cache.get_mut_promote("k2").is_none());
        assert!(cache.get_mut_promote("k1").is_some());
        assert!(cache.get_mut_promote("k6").is_some());
    }
}
