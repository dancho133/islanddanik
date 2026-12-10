use crate::platform::{SENSOR_MEDIA, post_sensor_wake};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionMediaProperties,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory,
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
use windows_core::Interface;

pub const MAX_COVER_CACHE: usize = 2;
pub const MAX_COVER_DIM: u32 = 320;
const MAX_FAILED_COVER_CACHE: usize = 32;
const MAX_WIC_SOURCE_DIM: u32 = 8192;
const WINRT_ASYNC_TIMEOUT_MS: u64 = 1_500;

const KNOWN_PLAYERS: &[&str] = &[
    "spotifast", "zapfast", "spotify", "music", "yandex", "chrome", "msedge", "edge", "firefox",
    "opera", "brave", "vivaldi", "vlc", "aimp", "foobar", "itunes", "deezer", "soundcloud", "vk",
    "zune", "winamp", "musicbee", "tidal", "amazon", "youtube", "mpc", "potplayer", "telegram",
];

struct ComGuard(bool);

impl ComGuard {
    fn init_mta() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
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
pub struct CoverArt {
    pub width: u32,
    pub height: u32,
    pub bgra_premul: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct CoverLruCache {
    entries: VecDeque<(String, Arc<CoverArt>)>,
}

impl CoverLruCache {
    pub fn get_mut_promote(&mut self, key: &str) -> Option<Arc<CoverArt>> {
        let pos = self.entries.iter().position(|(k, _)| k == key)?;
        if let Some(entry) = self.entries.remove(pos) {
            self.entries.push_back(entry);
        }
        self.entries.back().map(|(_, v)| Arc::clone(v))
    }

    pub fn insert(&mut self, key: String, art: Arc<CoverArt>) {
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

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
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
    pub cover: Option<Arc<CoverArt>>,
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

fn wait_until_done_or_cancel(
    mut status_fn: impl FnMut() -> Option<i32>,
    mut cancel_fn: impl FnMut(),
    timeout_ms: u64,
    shutdown: &AtomicBool,
) -> bool {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let mut step_ms = 1u64;
    loop {
        match status_fn() {
            Some(1) => return true,  // AsyncStatus::Completed
            Some(0) => {}            // AsyncStatus::Started
            _ => return false,
        }
        if shutdown.load(Ordering::Acquire) || Instant::now() >= deadline {
            cancel_fn();
            return false;
        }
        std::thread::sleep(Duration::from_millis(step_ms));
        step_ms = (step_ms * 2).min(20);
    }
}

macro_rules! await_op {
    ($op_expr:expr, $timeout_ms:expr, $shutdown:expr) => {{
        match $op_expr {
            Ok(op) => {
                if wait_until_done_or_cancel(
                    || op.Status().ok().map(|s| s.0),
                    || {
                        let _ = op.Cancel();
                    },
                    $timeout_ms,
                    $shutdown,
                ) {
                    op.GetResults().ok()
                } else {
                    None
                }
            }
            Err(_) => None,
        }
    }};
}

fn decode_thumbnail_wic(
    wic: &IWICImagingFactory,
    thumb_ref: &IRandomAccessStreamReference,
    shutdown: &AtomicBool,
) -> Option<CoverArt> {
    let stream = await_op!(thumb_ref.OpenReadAsync(), WINRT_ASYNC_TIMEOUT_MS, shutdown)?;
    let size_u64 = stream.Size().ok()?;
    if size_u64 == 0 || size_u64 > 12 * 1024 * 1024 {
        return None;
    }
    let size = size_u64 as u32;
    let input_stream = stream.GetInputStreamAt(0).ok()?;
    let reader = DataReader::CreateDataReader(&input_stream).ok()?;
    let loaded = await_op!(reader.LoadAsync(size), WINRT_ASYNC_TIMEOUT_MS, shutdown)? as usize;
    if loaded == 0 || loaded > 12 * 1024 * 1024 {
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
        if w == 0 || h == 0 || w > MAX_WIC_SOURCE_DIM || h > MAX_WIC_SOURCE_DIM {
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
        let src_bitmap: IWICBitmapSource = if dst_w != w || dst_h != h {
            let scaler = wic.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(&frame, dst_w, dst_h, WICBitmapInterpolationModeFant)
                .ok()?;
            scaler.into()
        } else {
            frame.into()
        };
        converter
            .Initialize(
                &src_bitmap,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;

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

struct HookedSession {
    raw_ptr: usize,
    t_props: i64,
    t_pb: i64,
    t_tl: i64,
    session: GlobalSystemMediaTransportControlsSession,
}

impl Drop for HookedSession {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.t_props);
        let _ = self.session.RemovePlaybackInfoChanged(self.t_pb);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.t_tl);
    }
}

fn make_session_handler<A: windows_core::RuntimeType>(
    tx: &mpsc::Sender<MediaMsg>,
    dirty: &Arc<AtomicBool>,
) -> TypedEventHandler<GlobalSystemMediaTransportControlsSession, A> {
    let tx_c = tx.clone();
    let d_c = Arc::clone(dirty);
    TypedEventHandler::new(move |_, _| {
        if !d_c.swap(true, Ordering::AcqRel) {
            let _ = tx_c.send(MediaMsg::Refresh);
        }
        Ok(())
    })
}

struct WorkerState {
    wic: Option<IWICImagingFactory>,
    cover_cache: CoverLruCache,
    failed_covers: VecDeque<String>,
    last_app_id: Option<String>,
    hooks: Vec<HookedSession>,
    active_session: Option<GlobalSystemMediaTransportControlsSession>,
    active_start_100ns: i64,
    tx_worker: mpsc::Sender<MediaMsg>,
    dirty: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
}

impl WorkerState {
    fn record_failed_cover(&mut self, key: &str) {
        if self.failed_covers.iter().any(|k| k == key) {
            return;
        }
        if self.failed_covers.len() >= MAX_FAILED_COVER_CACHE {
            self.failed_covers.pop_front();
        }
        self.failed_covers.push_back(key.to_string());
    }

    fn is_failed_cover(&self, key: &str) -> bool {
        self.failed_covers.iter().any(|k| k == key)
    }

    fn clear_failed_cover(&mut self, key: &str) {
        self.failed_covers.retain(|k| k != key);
    }

    fn reconcile_hooks(&mut self, sessions: &[(GlobalSystemMediaTransportControlsSession, Option<GlobalSystemMediaTransportControlsSessionMediaProperties>)]) {
        // Remove closed/gone sessions cleanly so restarts of the same player re-hook fresh instances
        self.hooks
            .retain(|h| sessions.iter().any(|(s, _)| (s.as_raw() as usize) == h.raw_ptr));

        for (s, _) in sessions {
            let raw_ptr = s.as_raw() as usize;
            if self.hooks.iter().any(|h| h.raw_ptr == raw_ptr) {
                continue;
            }
            let t_props = s
                .MediaPropertiesChanged(&make_session_handler(&self.tx_worker, &self.dirty))
                .unwrap_or(0);
            let t_pb = s
                .PlaybackInfoChanged(&make_session_handler(&self.tx_worker, &self.dirty))
                .unwrap_or(0);
            let t_tl = s
                .TimelinePropertiesChanged(&make_session_handler(&self.tx_worker, &self.dirty))
                .unwrap_or(0);
            self.hooks.push(HookedSession {
                raw_ptr,
                t_props,
                t_pb,
                t_tl,
                session: s.clone(),
            });
        }
    }

    fn sync_and_publish(
        &mut self,
        mgr_opt: &Option<GlobalSystemMediaTransportControlsSessionManager>,
        shared_state: &Arc<Mutex<MediaSnapshot>>,
        hwnd_raw: isize,
    ) {
        self.dirty.store(false, Ordering::Release);
        let snap = if let Some(mgr) = mgr_opt.as_ref() {
            self.read_best_snapshot(mgr)
        } else {
            self.active_session = None;
            MediaSnapshot::default()
        };
        *shared_state.lock().unwrap_or_else(|e| e.into_inner()) = snap;
        post_sensor_wake(hwnd_raw, SENSOR_MEDIA);
    }

    fn read_best_snapshot(&mut self, mgr: &GlobalSystemMediaTransportControlsSessionManager) -> MediaSnapshot {
        let Ok(vec) = mgr.GetSessions() else {
            self.active_session = None;
            return MediaSnapshot::default();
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
            let props = await_op!(
                s.TryGetMediaPropertiesAsync(),
                WINRT_ASYNC_TIMEOUT_MS,
                &self.shutdown
            );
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

        self.reconcile_hooks(&sessions);

        let Some(chosen) = select_best_session_idx(&candidates, self.last_app_id.as_deref()) else {
            self.active_session = None;
            return MediaSnapshot::default();
        };

        let c = &candidates[chosen];
        let (ref session, ref props_opt) = sessions[chosen];
        self.last_app_id = Some(c.app_id.clone());
        self.active_session = Some(session.clone());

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

        self.active_start_100ns = start_100ns;
        let dur_100ns = end_100ns.saturating_sub(start_100ns).max(0);
        let cur_100ns = pos_100ns.saturating_sub(start_100ns).max(0);
        let duration_secs = (dur_100ns / 10_000_000) as u64;
        let position_secs = (cur_100ns / 10_000_000) as u64;
        let is_live = (!c.title.is_empty() || c.is_playing) && duration_secs == 0;

        let cover_key = format!("{}|{}|{}", c.app_id, c.title, c.artist);
        let cover = if !c.title.is_empty() || !c.artist.is_empty() {
            if let Some(hit) = self.cover_cache.get_mut_promote(&cover_key) {
                Some(hit)
            } else if self.is_failed_cover(&cover_key) {
                None
            } else if let Some(props) = props_opt.as_ref() {
                if let Ok(tref) = props.Thumbnail() {
                    if self.wic.is_none() {
                        self.wic = unsafe {
                            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                                .ok()
                        };
                    }
                    if let Some(art) = self
                        .wic
                        .as_ref()
                        .and_then(|wic| decode_thumbnail_wic(wic, &tref, &self.shutdown))
                    {
                        let shared = Arc::new(art);
                        self.clear_failed_cover(&cover_key);
                        self.cover_cache.insert(cover_key.clone(), Arc::clone(&shared));
                        Some(shared)
                    } else {
                        self.record_failed_cover(&cover_key);
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        MediaSnapshot {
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
        }
    }

    fn execute_command(&self, cmd: MediaCommand) {
        let ok = if let Some(s) = self.active_session.as_ref() {
            match cmd {
                MediaCommand::TogglePlayPause => await_op!(
                    s.TryTogglePlayPauseAsync(),
                    WINRT_ASYNC_TIMEOUT_MS,
                    &self.shutdown
                )
                .unwrap_or(false),
                MediaCommand::Next => await_op!(
                    s.TrySkipNextAsync(),
                    WINRT_ASYNC_TIMEOUT_MS,
                    &self.shutdown
                )
                .unwrap_or(false),
                MediaCommand::Previous => await_op!(
                    s.TrySkipPreviousAsync(),
                    WINRT_ASYNC_TIMEOUT_MS,
                    &self.shutdown
                )
                .unwrap_or(false),
                MediaCommand::SeekToSecs(secs) => {
                    let target_100ns = self
                        .active_start_100ns
                        .saturating_add((secs as i64).saturating_mul(10_000_000));
                    await_op!(
                        s.TryChangePlaybackPositionAsync(target_100ns),
                        WINRT_ASYNC_TIMEOUT_MS,
                        &self.shutdown
                    )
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
    }
}

pub struct MediaMonitor {
    state: Arc<Mutex<MediaSnapshot>>,
    tx: mpsc::Sender<MediaMsg>,
    shutdown: Arc<AtomicBool>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl MediaMonitor {
    pub fn start(hwnd_raw: isize) -> Self {
        let state = Arc::new(Mutex::new(MediaSnapshot::default()));
        let state_bg = Arc::clone(&state);
        let (tx, rx) = mpsc::channel::<MediaMsg>();
        let tx_worker = tx.clone();
        let shutdown = Arc::new(AtomicBool::new(false));
        let shutdown_bg = Arc::clone(&shutdown);

        let join = std::thread::Builder::new()
            .name("smtc-sensor".into())
            .spawn(move || {
                // `_com` must outlive all COM/WinRT objects in this thread so Release runs prior to CoUninitialize().
                let _com = ComGuard::init_mta();
                let wic: Option<IWICImagingFactory> = None;
                let mut manager = None;
                let mut pending_cmds = Vec::new();
                for delay_ms in [0u64, 500, 1_000, 2_000, 4_000] {
                    if shutdown_bg.load(Ordering::Acquire) {
                        return;
                    }
                    if delay_ms > 0 {
                        let deadline = Instant::now() + Duration::from_millis(delay_ms);
                        loop {
                            let rem = deadline.saturating_duration_since(Instant::now());
                            if rem.is_zero() {
                                break;
                            }
                            match rx.recv_timeout(rem) {
                                Ok(MediaMsg::Shutdown)
                                | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                                Ok(MediaMsg::Command(c)) => pending_cmds.push(c),
                                Ok(MediaMsg::Refresh) => {}
                                Err(mpsc::RecvTimeoutError::Timeout) => break,
                            }
                        }
                    }
                    if let Some(mgr) = await_op!(
                        GlobalSystemMediaTransportControlsSessionManager::RequestAsync(),
                        WINRT_ASYNC_TIMEOUT_MS,
                        &shutdown_bg
                    ) {
                        manager = Some(mgr);
                        break;
                    }
                }

                let dirty = Arc::new(AtomicBool::new(false));
                let sessions_token = manager.as_ref().and_then(|mgr| {
                    let tx_s = tx_worker.clone();
                    let d_s = Arc::clone(&dirty);
                    mgr.SessionsChanged(&TypedEventHandler::<
                        GlobalSystemMediaTransportControlsSessionManager,
                        _,
                    >::new(move |_, _| {
                        if !d_s.swap(true, Ordering::AcqRel) {
                            let _ = tx_s.send(MediaMsg::Refresh);
                        }
                        Ok(())
                    }))
                    .ok()
                });

                let mut worker = WorkerState {
                    wic,
                    cover_cache: CoverLruCache::default(),
                    failed_covers: VecDeque::with_capacity(MAX_FAILED_COVER_CACHE),
                    last_app_id: None,
                    hooks: Vec::new(),
                    active_session: None,
                    active_start_100ns: 0,
                    tx_worker,
                    dirty,
                    shutdown: Arc::clone(&shutdown_bg),
                };
                worker.sync_and_publish(&manager, &state_bg, hwnd_raw);
                for cmd in pending_cmds {
                    worker.execute_command(cmd);
                    worker.sync_and_publish(&manager, &state_bg, hwnd_raw);
                }

                while !shutdown_bg.load(Ordering::Acquire) {
                    let Ok(msg) = rx.recv() else {
                        break;
                    };
                    match msg {
                        MediaMsg::Refresh => worker.sync_and_publish(&manager, &state_bg, hwnd_raw),
                        MediaMsg::Command(cmd) => {
                            worker.execute_command(cmd);
                            worker.sync_and_publish(&manager, &state_bg, hwnd_raw);
                        }
                        MediaMsg::Shutdown => break,
                    }
                }

                if let (Some(mgr), Some(tok)) = (manager.as_ref(), sessions_token) {
                    let _ = mgr.RemoveSessionsChanged(tok);
                }
                worker.hooks.clear();
            })
            .ok();

        Self {
            state,
            tx,
            shutdown,
            join,
        }
    }

    pub fn snapshot(&self) -> MediaSnapshot {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn send(&self, cmd: MediaCommand) {
        let _ = self.tx.send(MediaMsg::Command(cmd));
    }

    /// Updates local timeline state immediately for 144Hz scrubbing feedback while dispatching SMTC seek.
    pub fn seek_optimistic(&self, secs: u64, now_ms: u64) {
        if let Ok(mut guard) = self.state.lock()
            && !guard.is_live
            && guard.duration_secs > 0
        {
            guard.position_secs = secs.min(guard.duration_secs);
            guard.updated_ms = now_ms;
        }
        let _ = self.tx.send(MediaMsg::Command(MediaCommand::SeekToSecs(secs)));
    }
}

impl Drop for MediaMonitor {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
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
    fn cover_lru_evicts_oldest_beyond_cache_cap() {
        let mut cache = CoverLruCache::default();
        for i in 0..4 {
            cache.insert(
                format!("k{i}"),
                Arc::new(CoverArt {
                    width: 2,
                    height: 2,
                    bgra_premul: vec![i as u8; 16],
                }),
            );
            if i == 1 {
                assert!(cache.get_mut_promote("k0").is_some());
            }
        }
        assert_eq!(cache.len(), MAX_COVER_CACHE);
        assert!(cache.get_mut_promote("k0").is_none());
        assert!(cache.get_mut_promote("k1").is_none());
        assert!(cache.get_mut_promote("k2").is_some());
        assert!(cache.get_mut_promote("k3").is_some());
    }

    #[test]
    fn recognizes_spotifast_and_zapfast_as_known_players() {
        assert!(is_known_player("spotifast.exe"));
        assert!(is_known_player("ZapFast"));
    }
}
