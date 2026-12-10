use crate::config::{
    AppConfig, DockPosition, EqColorMode, QuickAppKind, ThemeStyle, UiLanguage, app_data_dir,
    legacy_app_data_dir, load_config_with_migration_info, save_config,
};
use crate::i18n::tr;
use crate::logging::log_line;
use crate::platform::apps::launch_quick_app;
use crate::platform::autostart::{
    AutostartDenyReason, AutostartOpResult, has_msix_package_identity, is_autostart_enabled,
    request_autostart_toggle, request_initial_autostart_refresh, take_pending_autostart_result,
};
use crate::platform::gamemode::{ForegroundHook, is_fullscreen_active};
use crate::platform::monitors::{
    MonitorInfo, compute_dip_grab_anchor, enable_per_monitor_dpi_v2, enumerate_monitors,
    resolve_drag_host_origin, select_monitor, select_monitor_at_point, snap_dock_from_drag,
    virtual_desktop_bounds,
};
use crate::platform::screenshot::{begin_area_screenshot, take_last_screenshot_result};
use crate::platform::tray::{
    CMD_EXIT, CMD_MONITOR_BASE, CMD_RESET_POS, CMD_SCREENSHOT, CMD_TOGGLE_AUTOSTART,
    CMD_TOGGLE_CLOCK, CMD_TOGGLE_CLOCK_CYCLE, CMD_TOGGLE_EXPAND, CMD_TOGGLE_GAMEMODE,
    CMD_TOGGLE_HIDE, CMD_TOGGLE_LANGUAGE, CMD_TOGGLE_LOCK, CMD_TOGGLE_SNOWFALL, TrayIcon,
    build_tray_tooltip, load_app_icon, show_context_menu,
};
use crate::platform::{
    SENSOR_AUDIO, SENSOR_AUTOSTART, SENSOR_BATTERY, SENSOR_GAMEMODE, SENSOR_MEDIA,
    SENSOR_NOTIFICATION, SENSOR_SHELF, WM_APP_SCREENSHOT_DONE, WM_APP_SENSOR,
    WM_APP_SHELF_DRAG_OVER, WM_APP_SHELF_DROP, WM_APP_TRAY,
};
use crate::sensors::audio::{AppAudioSession, AudioMonitor, EQ_BANDS};
use crate::sensors::battery::BatteryMonitor;
use crate::sensors::media::{MediaCommand, MediaMonitor};
use crate::sensors::notifications::{NotificationMonitor, ToastNotification};
use crate::services::arbiter::{ActivitySnapshot, Arbiter, IslandTab, IslandVisualState};
use crate::services::calendar::{
    CalendarSnapshot, build_calendar_snapshot_lang, date_key, short_date_label_lang,
};
use crate::services::clipboard::{
    ClipboardHistory, read_clipboard_text_if_allowed, write_clipboard_bgra_dib,
    write_clipboard_text,
};
use crate::services::notes::{NotesStore, load_notes, notes_file_path, save_notes};
use crate::services::shelf::{
    FileShelf, ShelfDropGuard, ShelfThumbWorker, begin_shelf_drag_out, current_unix_secs,
    decode_image_file_bgra, extract_paths_from_hdrop, open_shelf_item,
};
use crate::services::timer::{FocusPhase, FocusTimer, TimerMode};
use crate::ui::renderer::{
    HOST_H_DIP, HOST_W_DIP, HitTarget, PillLayout, RenderFrameData, Renderer,
    compute_docked_layout, compute_target_rect, filter_notes_for_date, hit_test, seek_track_rect,
    volume_track_rect,
};
use std::cell::RefCell;
use std::mem::size_of;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI32, AtomicIsize, AtomicU32, Ordering};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT,
    WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{DWM_TIMING_INFO, DwmGetCompositionTimingInfo};
use windows::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateMutexW, CreateWaitableTimerExW, SetWaitableTimer,
    TIMER_ALL_ACCESS,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, MOD_ALT, MOD_CONTROL, RegisterHotKey, ReleaseCapture, SetCapture, SetFocus,
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, UnregisterHotKey, VK_BACK, VK_CONTROL, VK_ESCAPE,
    VK_RETURN,
};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, CallNextHookEx, CreateWindowExW, DefWindowProcW,
    DestroyWindow, DispatchMessageW, GWL_EXSTYLE, GWLP_USERDATA, GetCursorPos, GetForegroundWindow,
    GetWindowLongPtrW, GetWindowLongW, HHOOK, HWND_TOPMOST, IDC_ARROW, KillTimer,
    LoadCursorW, MA_NOACTIVATE, MSG, MSLLHOOKSTRUCT, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx,
    PM_NOREMOVE, PM_REMOVE, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PeekMessageW,
    PostMessageW, PostQuitMessage, QS_ALLINPUT, RegisterClassExW,
    RegisterWindowMessageW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    SetWindowLongW, SetWindowPos, SetWindowsHookExW, ShowWindow, TranslateMessage,
    UnhookWindowsHookEx, WA_INACTIVE, WH_MOUSE_LL, WM_ACTIVATE, WM_APP, WM_CAPTURECHANGED, WM_CHAR,
    WM_CLIPBOARDUPDATE, WM_DESTROY, WM_DEVICECHANGE, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_DROPFILES,
    WM_HOTKEY, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_POWERBROADCAST, WM_QUIT, WM_RBUTTONUP,
    WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{HSTRING, w};

const TIMER_SLOW: usize = 1;
const HOTKEY_TOGGLE_HIDE: i32 = 1;
const HOTKEY_SCREENSHOT: i32 = 2;
const WM_APP_CLICK_OUTSIDE: u32 = WM_APP + 10;
const WM_MOUSELEAVE: u32 = 0x02A3;
const DEFAULT_FRAME_HZ: u32 = 144;

static CLICK_OUTSIDE_HWND: AtomicIsize = AtomicIsize::new(0);
static CLICK_HOOK_RECT_L: AtomicI32 = AtomicI32::new(0);
static CLICK_HOOK_RECT_T: AtomicI32 = AtomicI32::new(0);
static CLICK_HOOK_RECT_R: AtomicI32 = AtomicI32::new(0);
static CLICK_HOOK_RECT_B: AtomicI32 = AtomicI32::new(0);
static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn low_level_mouse_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 && (wparam.0 as u32 == WM_LBUTTONDOWN || wparam.0 as u32 == WM_RBUTTONUP) {
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        let l = CLICK_HOOK_RECT_L.load(Ordering::Relaxed);
        let t = CLICK_HOOK_RECT_T.load(Ordering::Relaxed);
        let r = CLICK_HOOK_RECT_R.load(Ordering::Relaxed);
        let b = CLICK_HOOK_RECT_B.load(Ordering::Relaxed);
        if info.pt.x < l || info.pt.x > r || info.pt.y < t || info.pt.y > b {
            let hwnd_raw = CLICK_OUTSIDE_HWND.load(Ordering::Relaxed);
            if hwnd_raw != 0 {
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(hwnd_raw as *mut _)),
                        WM_APP_CLICK_OUTSIDE,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Converts logical `PillLayout` rectangles into physical pixel `[left, top, right, bottom, corner_diam_px]` tuples.
pub fn build_rgn_coords(layout: &PillLayout, scale: f32) -> Vec<[i32; 5]> {
    let diam = (layout.radius_dip * 2.0 * scale).round().max(2.0) as i32;
    layout
        .rects
        .iter()
        .map(|r| {
            let l = (r.left * scale).round() as i32;
            let t = (r.top * scale).round() as i32;
            let right = (r.right * scale).round() as i32;
            let bottom = (r.bottom * scale).round() as i32;
            [l, t, right.max(l + 1), bottom.max(t + 1), diam]
        })
        .collect()
}

pub fn sanitize_reported_refresh_hz(hz: u32) -> u32 {
    if hz <= 1 {
        60
    } else if (24..=500).contains(&hz) {
        hz
    } else {
        DEFAULT_FRAME_HZ
    }
}

pub fn refresh_hz_to_period_100ns(hz: u32) -> i64 {
    let effective = if (24..=500).contains(&hz) {
        hz
    } else {
        DEFAULT_FRAME_HZ
    };
    (10_000_000.0_f64 / (effective as f64)).round() as i64
}

pub fn advance_deadline(now_qpc: i64, next_qpc: i64, period_qpc: i64) -> (bool, i64) {
    let p = period_qpc.max(1);
    if now_qpc < next_qpc {
        return (false, next_qpc);
    }
    let mut updated = next_qpc.saturating_add(p);
    if updated <= now_qpc {
        updated = now_qpc.saturating_add(p);
    }
    (true, updated)
}

fn query_display_period_qpc(hwnd: HWND, mon: &MonitorInfo, qpc_freq: i64) -> (u32, i64) {
    let mut dm = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let hname = HSTRING::from(mon.device_name.as_str());
    let ok = unsafe { EnumDisplaySettingsW(&hname, ENUM_CURRENT_SETTINGS, &mut dm) }.as_bool();
    let dm_hz = if ok {
        sanitize_reported_refresh_hz(dm.dmDisplayFrequency)
    } else {
        60
    };

    let _ = hwnd;
    if mon.is_primary {
        let mut ti = DWM_TIMING_INFO {
            cbSize: size_of::<DWM_TIMING_INFO>() as u32,
            ..Default::default()
        };
        // Per Win32 spec (Windows 8.1+), hwnd MUST be NULL for DwmGetCompositionTimingInfo.
        if unsafe { DwmGetCompositionTimingInfo(HWND::default(), &mut ti) }.is_ok()
            && ti.rateRefresh.uiDenominator > 0
            && ti.qpcRefreshPeriod > 0
        {
            let dwm_hz =
                (ti.rateRefresh.uiNumerator as f64) / (ti.rateRefresh.uiDenominator as f64);
            if (24.0..=500.0).contains(&dwm_hz)
                && (dm_hz <= 60 || (dwm_hz - dm_hz as f64).abs() <= 2.5)
            {
                let period_qpc = ((qpc_freq as f64) / dwm_hz).round().max(1.0) as i64;
                return (dwm_hz.round() as u32, period_qpc);
            }
        }
    }

    let period_qpc = ((qpc_freq as f64) / (dm_hz as f64)).round().max(1.0) as i64;
    (dm_hz, period_qpc)
}

struct QpcClock {
    freq_i64: i64,
    freq: f64,
    start_qpc: i64,
    start_tick_ms: u64,
    prev_elapsed_secs: f64,
}

impl QpcClock {
    fn new() -> Self {
        let mut f = 0i64;
        let mut c = 0i64;
        unsafe {
            let _ = QueryPerformanceFrequency(&mut f);
            let _ = QueryPerformanceCounter(&mut c);
        }
        let start_tick_ms = unsafe { GetTickCount64() };
        Self {
            freq_i64: f.max(1),
            freq: (f.max(1) as f64),
            start_qpc: c,
            start_tick_ms,
            prev_elapsed_secs: 0.0,
        }
    }

    fn now_qpc(&self) -> i64 {
        let mut c = 0i64;
        unsafe {
            let _ = QueryPerformanceCounter(&mut c);
        }
        c
    }

    fn sample_at_qpc(&mut self, c: i64) -> (u64, f32) {
        let elapsed_secs = ((c.saturating_sub(self.start_qpc)) as f64 / self.freq).max(0.0);
        let dt_secs = (elapsed_secs - self.prev_elapsed_secs).clamp(0.0, 0.05) as f32;
        self.prev_elapsed_secs = elapsed_secs;
        let now_ms = self
            .start_tick_ms
            .saturating_add((elapsed_secs * 1000.0) as u64);
        (now_ms, dt_secs)
    }

    fn now_ms(&self) -> u64 {
        let c = self.now_qpc();
        let elapsed_secs = ((c.saturating_sub(self.start_qpc)) as f64 / self.freq).max(0.0);
        self.start_tick_ms
            .saturating_add((elapsed_secs * 1000.0) as u64)
    }
}

fn local_clock_hms() -> (i32, u32, u32, String, String, u16) {
    let st = unsafe { GetLocalTime() };
    let hh_mm = format!("{:02}:{:02}", st.wHour, st.wMinute);
    let ss = format!("{:02}", st.wSecond);
    (st.wYear as i32, st.wMonth as u32, st.wDay as u32, hh_mm, ss, st.wSecond)
}

fn pointer_dip(lparam: LPARAM, scale: f32) -> (f32, f32) {
    let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
    let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    (x_px / scale.max(0.5), y_px / scale.max(0.5))
}

pub fn volume_scalar_from_hit(
    x_dip: f32,
    visual: IslandVisualState,
    layout: &PillLayout,
    mixer_open: bool,
    media_cover_zoom: bool,
) -> Option<f32> {
    let pill = layout.rects.first()?;
    let track = volume_track_rect(*pill, visual, mixer_open, media_cover_zoom)?;
    Some(((x_dip - track.left) / track.width().max(1.0)).clamp(0.0, 1.0))
}

struct HandleGuard(Option<HANDLE>);
impl Drop for HandleGuard {
    fn drop(&mut self) {
        if let Some(h) = self.0.take()
            && !h.is_invalid()
        {
            unsafe {
                let _ = CloseHandle(h);
            }
        }
    }
}

struct OleGuard(bool);
impl Drop for OleGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                OleUninitialize();
            }
        }
    }
}

struct ClipboardListenerGuard(Option<HWND>);
impl Drop for ClipboardListenerGuard {
    fn drop(&mut self) {
        if let Some(hwnd) = self.0.take() {
            unsafe {
                let _ = RemoveClipboardFormatListener(hwnd);
            }
        }
    }
}

struct WindowGuard {
    hwnd: Option<HWND>,
    hotkey_ids: [Option<i32>; 2],
}
impl Drop for WindowGuard {
    fn drop(&mut self) {
        if let Some(hwnd) = self.hwnd.take() {
            for hk in self.hotkey_ids.iter().flatten() {
                unsafe {
                    let _ = UnregisterHotKey(Some(hwnd), *hk);
                }
            }
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}

struct MenuSnapshot {
    user_hidden: bool,
    expanded: bool,
    idle_show_clock: bool,
    compact_clock_cycle: bool,
    drag_locked: bool,
    auto_hide_fullscreen: bool,
    snowfall_enabled: bool,
    autostart_enabled: bool,
    language: UiLanguage,
    monitors: Vec<MonitorInfo>,
    active_device: String,
}

enum DeferredModal {
    OpenMenu(MenuSnapshot),
    DragShelf(PathBuf),
}

struct PillDragState {
    start_cursor_px: [i32; 2],
    grab_from_pill_dip: [f32; 2],
    pill_local_dip: [f32; 4],
    frozen_dock: DockPosition,
    active_dragging: bool,
}

pub fn clamp_drag_host_pos(
    raw_wx: i32,
    raw_wy: i32,
    pill_local_bounds_px: [i32; 4],
    mon_rect_px: [i32; 4],
) -> [i32; 2] {
    let pad = 4;
    let min_wx = mon_rect_px[0] + pad - pill_local_bounds_px[0];
    let max_wx = (mon_rect_px[2] - pad - pill_local_bounds_px[2]).max(min_wx);
    let min_wy = mon_rect_px[1] + pad - pill_local_bounds_px[1];
    let max_wy = (mon_rect_px[3] - pad - pill_local_bounds_px[3]).max(min_wy);
    [raw_wx.clamp(min_wx, max_wx), raw_wy.clamp(min_wy, max_wy)]
}

struct AppController {
    hwnd: HWND,
    cfg: AppConfig,
    cfg_path: PathBuf,
    notes: NotesStore,
    notes_path: PathBuf,
    clipboard: ClipboardHistory,
    monitors: Vec<MonitorInfo>,
    active_monitor: MonitorInfo,
    last_applied_dpi: u32,
    win_bounds_px: [i32; 4],
    frame_period_qpc: i64,
    active_refresh_hz: u32,
    arbiter: Arbiter,
    focus: FocusTimer,
    shelf: FileShelf,
    shelf_thumbs: ShelfThumbWorker,
    shelf_drop: ShelfDropGuard,
    shelf_drag_over: bool,
    shelf_page: usize,
    shelf_preview_idx: Option<usize>,
    eq_levels: [f32; EQ_BANDS],
    eq_settling: bool,
    media: MediaMonitor,
    audio: AudioMonitor,
    battery: BatteryMonitor,
    notifications: NotificationMonitor,
    latest_notif: Option<ToastNotification>,
    cached_app_sessions: Vec<AppAudioSession>,
    mixer_open: bool,
    media_cover_zoom: bool,
    autostart_enabled: bool,
    tray: TrayIcon,
    _fg_hook: ForegroundHook,
    renderer: Renderer,
    clock: QpcClock,
    hover_tracking: bool,
    hover_target: Option<HitTarget>,
    pressed_shelf_drag: Option<(usize, f32, f32)>,
    pill_drag: Option<PillDragState>,
    drag_snap_preview: Option<DockPosition>,
    drag_seek: bool,
    drag_volume: bool,
    drag_app_vol_idx: Option<usize>,
    note_draft: String,
    note_input_focused: bool,
    prev_foreground_hwnd: Option<HWND>,
    toast: Option<(String, u64)>,
    outside_hook: Option<HHOOK>,
    slow_timer_active: bool,
    battery_poll_tick_ms: u64,
    mixer_poll_tick_ms: u64,
    device_refresh_at_ms: Option<u64>,
    window_shown: bool,
    hidden_for_screenshot: bool,
    dirty: bool,
    position_dirty: bool,
    last_drawn_sec: u16,
    last_drawn_hh_mm: String,
    cached_hh_mm: String,
    cached_ss: String,
    cached_cal_key: (i32, u32, u32, i32),
    cached_calendar: CalendarSnapshot,
    selected_date: Option<(i32, u32, u32)>,
    home_calendar_open: bool,
    home_month_offset: i32,
    last_cursor_halfsec: u64,
    last_collapsed_click_expand_ms: u64,
    last_input_ms: u64,
}

impl Drop for AppController {
    fn drop(&mut self) {
        if let Some(hhk) = self.outside_hook.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(hhk);
            }
        }
        if self.slow_timer_active {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_SLOW);
            }
        }
        CLICK_OUTSIDE_HWND.store(0, Ordering::Relaxed);
    }
}

impl AppController {
    fn save_cfg(&mut self) {
        self.cfg.user_hidden = self.arbiter.user_hidden;
        self.cfg.shelf_paths = self.shelf.config_paths();
        self.cfg.focus_minutes = (self.focus.duration_secs / 60).clamp(1, 180);
        if let Err(err) = save_config(&self.cfg_path, &self.cfg) {
            log_line("WARN", &err);
        }
    }

    fn save_notes_disk(&self) {
        if let Err(err) = save_notes(&self.notes_path, &self.notes) {
            log_line("WARN", &err);
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>, now_ms: u64) {
        self.toast = Some((msg.into(), now_ms.saturating_add(1_800)));
        self.dirty = true;
    }

    fn collapse_island(&mut self) {
        let now_ms = self.clock.now_ms();
        if !self.arbiter.pinned {
            self.shelf_preview_idx = None;
            self.media_cover_zoom = false;
            self.arbiter.reset_media_cycle(now_ms);
        }
        self.arbiter.collapse();
    }

    fn toggle_user_hidden(&mut self) {
        self.arbiter.user_hidden = !self.arbiter.user_hidden;
        if self.arbiter.user_hidden {
            self.blur_note_input(true);
            self.arbiter.pinned = false;
            self.collapse_island();
        }
        self.dirty = true;
        self.save_cfg();
        self.tray.update_tooltip(&build_tray_tooltip(
            self.arbiter.user_hidden,
            Some(&self.active_monitor),
            self.cfg.language,
        ));
    }

    fn focus_note_input(&mut self) {
        if self.note_input_focused {
            return;
        }
        unsafe {
            let fg = GetForegroundWindow();
            if !fg.0.is_null() && fg != self.hwnd {
                self.prev_foreground_hwnd = Some(fg);
            }
            let ex = GetWindowLongW(self.hwnd, GWL_EXSTYLE);
            let _ = SetWindowLongW(self.hwnd, GWL_EXSTYLE, ex & !(WS_EX_NOACTIVATE.0 as i32));
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
            );
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(Some(self.hwnd));
        }
        self.note_input_focused = true;
        self.dirty = true;
    }

    fn blur_note_input(&mut self, restore_foreground: bool) {
        if !self.note_input_focused {
            return;
        }
        self.note_input_focused = false;
        unsafe {
            let ex = GetWindowLongW(self.hwnd, GWL_EXSTYLE);
            let _ = SetWindowLongW(self.hwnd, GWL_EXSTYLE, ex | (WS_EX_NOACTIVATE.0 as i32));
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED,
            );
            if restore_foreground
                && let Some(prev) = self.prev_foreground_hwnd.take()
                && !prev.0.is_null()
                && prev != self.hwnd
            {
                let _ = SetForegroundWindow(prev);
            } else {
                self.prev_foreground_hwnd = None;
            }
        }
        self.dirty = true;
    }

    fn submit_note_draft(&mut self, now_ms: u64) {
        let text = self.note_draft.trim().to_string();
        if text.is_empty() {
            return;
        }
        let today = (
            self.cached_calendar.today_year,
            self.cached_calendar.today_month,
            self.cached_calendar.today_day,
        );
        let due_date = if self.arbiter.active_tab == IslandTab::Home {
            self.selected_date
                .filter(|&d| d != today)
                .map(|(y, m, d)| date_key(y, m, d))
        } else {
            None
        };
        let is_dated = due_date.is_some();
        if self.notes.add_for_date(&text, due_date, now_ms).is_some() {
            self.note_draft.clear();
            self.save_notes_disk();
            let s = tr(self.cfg.language);
            self.show_toast(
                if is_dated { s.toast_reminder_added } else { s.toast_task_added },
                now_ms,
            );
        }
    }

    fn visible_note_ids(&self) -> Vec<u64> {
        if self.arbiter.active_tab == IslandTab::Home {
            filter_notes_for_date(&self.notes.items, &self.cached_calendar, self.selected_date)
                .into_iter()
                .map(|n| n.id)
                .collect()
        } else {
            self.notes.items.iter().map(|n| n.id).collect()
        }
    }

    fn trigger_screenshot(&mut self) {
        self.blur_note_input(false);
        self.arbiter.pinned = false;
        self.media_cover_zoom = false;
        self.arbiter.collapse();
        self.hidden_for_screenshot = true;
        if self.window_shown {
            self.window_shown = false;
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        let shots_dir = app_data_dir().join("screenshots");
        if !begin_area_screenshot(self.hwnd.0 as isize, shots_dir) {
            self.hidden_for_screenshot = false;
            self.dirty = true;
        }
    }

    fn activity_snapshot(
        &self,
    ) -> (
        crate::sensors::media::MediaSnapshot,
        crate::sensors::audio::AudioSnapshot,
        ActivitySnapshot,
    ) {
        let media_snap = self.media.snapshot();
        let audio_snap = self.audio.snapshot();
        let act = ActivitySnapshot {
            media_active: !media_snap.title.is_empty() || media_snap.is_playing,
            media_playing: media_snap.is_playing,
            media_key: media_snap.cover_key.clone(),
            focus_phase: Some(self.focus.phase),
            shelf_count: self.shelf.items().len(),
            volume_pct: audio_snap.volume_pct,
            muted: audio_snap.muted,
        };
        (media_snap, audio_snap, act)
    }

    fn current_visual_and_layout(&self, now_ms: u64, snap: &ActivitySnapshot) -> (IslandVisualState, PillLayout) {
        let visual = self.arbiter.effective_state(now_ms, snap);
        let dock = self
            .pill_drag
            .as_ref()
            .filter(|d| d.active_dragging)
            .map(|d| d.frozen_dock)
            .unwrap_or(self.cfg.dock_position);
        let layout = compute_docked_layout(&self.arbiter, visual, dock, HOST_W_DIP, HOST_H_DIP);
        (visual, layout)
    }

    fn sync_outside_click_hook(&mut self) {
        let should_hook = self.arbiter.expanded
            && !self.arbiter.pinned
            && !self.arbiter.user_hidden
            && !self.arbiter.game_hidden;
        if should_hook {
            let scale = self.active_monitor.scale();
            let dock = self
                .pill_drag
                .as_ref()
                .filter(|d| d.active_dragging)
                .map(|d| d.frozen_dock)
                .unwrap_or(self.cfg.dock_position);
            let (p, _) = compute_target_rect(
                IslandVisualState::Expanded,
                dock,
                HOST_W_DIP,
                HOST_H_DIP,
            );
            let wl = self.win_bounds_px[0];
            let wt = self.win_bounds_px[1];
            CLICK_HOOK_RECT_L.store(wl + (p.left * scale).round() as i32, Ordering::Relaxed);
            CLICK_HOOK_RECT_T.store(wt + (p.top * scale).round() as i32, Ordering::Relaxed);
            CLICK_HOOK_RECT_R.store(wl + (p.right * scale).round() as i32, Ordering::Relaxed);
            CLICK_HOOK_RECT_B.store(wt + (p.bottom * scale).round() as i32, Ordering::Relaxed);
            if self.outside_hook.is_none() {
                CLICK_OUTSIDE_HWND.store(self.hwnd.0 as isize, Ordering::Relaxed);
                if let Ok(hhk) =
                    unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(low_level_mouse_proc), None, 0) }
                {
                    self.outside_hook = Some(hhk);
                }
            }
        } else if let Some(hhk) = self.outside_hook.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(hhk);
            }
            CLICK_OUTSIDE_HWND.store(0, Ordering::Relaxed);
        }
    }

    fn sync_slow_timer(&mut self, visual: IslandVisualState) {
        let need_slow = !self.arbiter.user_hidden
            && !self.hidden_for_screenshot
            && (visual != IslandVisualState::Hidden
                || (self.arbiter.game_hidden && self.cfg.auto_hide_fullscreen));
        if need_slow == self.slow_timer_active {
            return;
        }
        unsafe {
            if need_slow {
                let _ = SetTimer(Some(self.hwnd), TIMER_SLOW, 450, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), TIMER_SLOW);
            }
        }
        self.slow_timer_active = need_slow;
    }

    fn update_refresh_period(&mut self) {
        let (hz, period_qpc) =
            query_display_period_qpc(self.hwnd, &self.active_monitor, self.clock.freq_i64);
        self.active_refresh_hz = hz;
        self.frame_period_qpc = period_qpc;
    }

    fn needs_ambient_tick(&self) -> bool {
        self.window_shown
            && !self.hidden_for_screenshot
            && (self.cfg.snowfall_enabled || self.cfg.theme_style.is_animated())
    }

    fn needs_high_rate_tick(&self, now_ms: u64) -> bool {
        if !self.window_shown || self.hidden_for_screenshot {
            return false;
        }
        if self.dirty
            || self.position_dirty
            || now_ms.saturating_sub(self.last_input_ms) < 300
            || self.arbiter.is_animating()
            || self.eq_settling
            || self.arbiter.hover_since_ms.is_some()
            || self.drag_seek
            || self.drag_volume
            || self.drag_app_vol_idx.is_some()
            || self.pill_drag.as_ref().is_some_and(|d| d.active_dragging)
        {
            return true;
        }
        let (_, audio_snap, snap) = self.activity_snapshot();
        let visual = self.arbiter.effective_state(now_ms, &snap);
        snap.media_playing
            && !audio_snap.muted
            && ((matches!(visual, IslandVisualState::Compact | IslandVisualState::Split)
                && self.arbiter.is_media_visible(&snap))
                || (visual == IslandVisualState::Expanded
                    && matches!(
                        self.arbiter.active_tab,
                        IslandTab::Home | IslandTab::NowPlaying
                    )))
    }

    fn static_wake_delay_100ns(&self, now_ms: u64) -> Option<i64> {
        let mut min_wait_ms: Option<u64> = None;
        for deadline in [
            self.arbiter.volume_hud_until_ms,
            self.arbiter.notification_until_ms,
            self.toast.as_ref().map(|(_, u)| *u),
            self.device_refresh_at_ms,
        ]
        .into_iter()
        .flatten()
        {
            let rem = deadline.saturating_sub(now_ms).max(1);
            min_wait_ms = Some(min_wait_ms.map_or(rem, |m| m.min(rem)));
        }
        if self.note_input_focused {
            let blink_rem = (500 - (now_ms % 500)).max(16);
            min_wait_ms = Some(min_wait_ms.map_or(blink_rem, |m| m.min(blink_rem)));
        }
        if self.window_shown
            && !self.hidden_for_screenshot
            && (self.cfg.idle_show_seconds || self.focus.phase == FocusPhase::Running)
        {
            min_wait_ms = Some(min_wait_ms.map_or(500, |m| m.min(500)));
        }
        let (_, _, snap) = self.activity_snapshot();
        if let Some(cycle_rem) = self.arbiter.next_media_cycle_transition_in_ms(now_ms, &snap) {
            min_wait_ms = Some(min_wait_ms.map_or(cycle_rem, |m| m.min(cycle_rem)));
        }
        min_wait_ms.map(|ms| -(ms.clamp(2, 5_000) as i64 * 10_000))
    }

    fn reposition_host_to_dock(&mut self, preserve_screen_continuity: bool) {
        let now_ms = self.clock.now_ms();
        let (_, _, snap) = self.activity_snapshot();
        let visual = self.arbiter.effective_state(now_ms, &snap);
        let old_bounds = self.win_bounds_px;
        let old_scale = (self.last_applied_dpi.max(48) as f32) / 96.0;

        let new_bounds = self.active_monitor.host_bounds_for_dock(
            self.cfg.dock_position,
            HOST_W_DIP,
            HOST_H_DIP,
        );
        let new_scale = self.active_monitor.scale();
        let size_or_dpi_changed = new_bounds[2] != old_bounds[2]
            || new_bounds[3] != old_bounds[3]
            || (new_scale - old_scale).abs() > 0.01;

        if size_or_dpi_changed {
            self.win_bounds_px[2] = new_bounds[2];
            self.win_bounds_px[3] = new_bounds[3];
            if let Err(err) = self.renderer.resize(
                new_bounds[2] as u32,
                new_bounds[3] as u32,
                self.active_monitor.dpi,
            ) {
                log_line("WARN", &err);
            } else {
                self.last_applied_dpi = self.active_monitor.dpi;
            }
        }

        let (target_rect, target_r) = compute_target_rect(
            visual,
            self.cfg.dock_position,
            HOST_W_DIP,
            HOST_H_DIP,
        );
        if preserve_screen_continuity {
            self.arbiter
                .sync_screen_target(new_bounds[0] as f32, new_bounds[1] as f32, true);
        } else {
            self.win_bounds_px = new_bounds;
            self.arbiter
                .sync_screen_target(new_bounds[0] as f32, new_bounds[1] as f32, false);
            self.arbiter.geom_initialized = false;
        }
        self.arbiter.sync_geom_targets(
            [
                target_rect.left,
                target_rect.top,
                target_rect.width(),
                target_rect.height(),
            ],
            target_r,
        );
        self.update_refresh_period();
        self.dirty = true;
        self.position_dirty = true;
    }

    fn refresh_monitors(&mut self) {
        self.monitors = enumerate_monitors();
        self.update_refresh_period();
        if self.pill_drag.is_some() {
            return;
        }
        if let Some(chosen) = select_monitor(&self.monitors, self.cfg.monitor_device.as_deref()).cloned()
        {
            let prev_dev = self.active_monitor.device_name.clone();
            let prev_dpi = self.active_monitor.dpi;
            let prev_bounds = self.win_bounds_px;
            self.active_monitor = chosen;
            let bounds = self.active_monitor.host_bounds_for_dock(
                self.cfg.dock_position,
                HOST_W_DIP,
                HOST_H_DIP,
            );
            if bounds != prev_bounds
                || self.active_monitor.dpi != prev_dpi
                || self.active_monitor.device_name != prev_dev
            {
                self.reposition_host_to_dock(false);
            } else {
                self.update_refresh_period();
            }
        }
    }

    fn refresh_gamemode(&mut self) {
        let next = self.cfg.auto_hide_fullscreen
            && is_fullscreen_active(&self.active_monitor, self.hwnd);
        if next != self.arbiter.game_hidden {
            self.arbiter.game_hidden = next;
            if next {
                self.blur_note_input(false);
            }
            self.dirty = true;
        }
    }

    fn on_frame_tick(&mut self) {
        let qpc = self.clock.now_qpc();
        self.on_frame_tick_at(qpc);
    }

    fn on_frame_tick_at(&mut self, now_qpc: i64) {
        let (now_ms, dt_secs) = self.clock.sample_at_qpc(now_qpc);

        if let Some((_, until)) = self.toast
            && now_ms >= until
        {
            self.toast = None;
            self.dirty = true;
        }
        if let Some(due) = self.device_refresh_at_ms
            && now_ms >= due
        {
            self.device_refresh_at_ms = None;
            self.battery.trigger_refresh();
        }

        if self.focus.tick(now_ms) {
            self.dirty = true;
        }

        let (media_snap, audio_snap, snap) = self.activity_snapshot();
        let active_dock = self
            .pill_drag
            .as_ref()
            .filter(|d| d.active_dragging)
            .map(|d| d.frozen_dock)
            .unwrap_or(self.cfg.dock_position);

        let pre_visual = self.arbiter.effective_state(now_ms, &snap);
        let (pre_rect, pre_r) =
            compute_target_rect(pre_visual, active_dock, HOST_W_DIP, HOST_H_DIP);
        self.arbiter.sync_geom_targets(
            [
                pre_rect.left,
                pre_rect.top,
                pre_rect.width(),
                pre_rect.height(),
            ],
            pre_r,
        );

        let prev_wx = self.win_bounds_px[0];
        let prev_wy = self.win_bounds_px[1];
        let pre_expand = self.arbiter.expand_spring.value;
        let pre_split = self.arbiter.split_spring.value;
        let pre_vol = self.arbiter.vol_expand_spring.value;
        let pre_vl = self.arbiter.vol_level_spring.value;
        let pre_gx = self.arbiter.geom_x.value;
        let pre_gy = self.arbiter.geom_y.value;
        let pre_gw = self.arbiter.geom_w.value;
        let pre_gh = self.arbiter.geom_h.value;
        let pre_gr = self.arbiter.geom_r.value;

        let _ = self.arbiter.tick(now_ms, dt_secs, &snap);
        let visual = self.arbiter.effective_state(now_ms, &snap);
        if visual != pre_visual {
            let (post_rect, post_r) =
                compute_target_rect(visual, active_dock, HOST_W_DIP, HOST_H_DIP);
            self.arbiter.sync_geom_targets(
                [
                    post_rect.left,
                    post_rect.top,
                    post_rect.width(),
                    post_rect.height(),
                ],
                post_r,
            );
            self.dirty = true;
        }
        if !self.arbiter.is_media_visible(&snap) {
            self.media_cover_zoom = false;
        }
        let shape_changed = (self.arbiter.expand_spring.value - pre_expand).abs() > 1e-4
            || (self.arbiter.split_spring.value - pre_split).abs() > 1e-4
            || (self.arbiter.vol_expand_spring.value - pre_vol).abs() > 1e-4
            || (self.arbiter.vol_level_spring.value - pre_vl).abs() > 1e-4
            || (self.arbiter.geom_x.value - pre_gx).abs() > 0.01
            || (self.arbiter.geom_y.value - pre_gy).abs() > 0.01
            || (self.arbiter.geom_w.value - pre_gw).abs() > 0.01
            || (self.arbiter.geom_h.value - pre_gh).abs() > 0.01
            || (self.arbiter.geom_r.value - pre_gr).abs() > 0.01;
        if shape_changed {
            self.dirty = true;
        }
        if self.arbiter.screen_initialized {
            let cur_wx = self.arbiter.screen_x.value.round() as i32;
            let cur_wy = self.arbiter.screen_y.value.round() as i32;
            if cur_wx != prev_wx || cur_wy != prev_wy {
                self.win_bounds_px[0] = cur_wx;
                self.win_bounds_px[1] = cur_wy;
                self.position_dirty = true;
            }
        }

        if visual != IslandVisualState::Expanded && self.note_input_focused {
            self.blur_note_input(true);
        }

        let should_show = visual != IslandVisualState::Hidden && !self.hidden_for_screenshot;
        if should_show != self.window_shown {
            self.window_shown = should_show;
            if !should_show {
                self.renderer.invalidate_surface();
            }
            unsafe {
                let _ = ShowWindow(
                    self.hwnd,
                    if should_show { SW_SHOWNOACTIVATE } else { SW_HIDE },
                );
            }
            self.dirty = true;
        }

        self.sync_slow_timer(visual);

        if !should_show {
            self.sync_outside_click_hook();
            self.audio.set_loopback_active(false);
            self.eq_levels = [0.0; EQ_BANDS];
            self.eq_settling = false;
            self.dirty = false;
            return;
        }

        let battery_interval_ms = if self.arbiter.expanded && self.arbiter.active_tab == IslandTab::Devices {
            15_000
        } else if !self.battery.snapshot().is_empty() || self.arbiter.is_media_visible(&snap) {
            25_000
        } else {
            u64::MAX
        };
        if now_ms.saturating_sub(self.battery_poll_tick_ms) >= battery_interval_ms {
            self.battery_poll_tick_ms = now_ms;
            self.battery.trigger_refresh();
        }
        if now_ms.saturating_sub(self.mixer_poll_tick_ms) >= 750
            && self.arbiter.expanded
            && self.arbiter.active_tab == IslandTab::NowPlaying
            && self.mixer_open
        {
            self.mixer_poll_tick_ms = now_ms;
            self.audio.refresh_sessions();
            self.cached_app_sessions = self.audio.sessions_snapshot();
        }

        let (cur_yr, cur_mo, cur_day, hh_mm, ss, cur_sec) = local_clock_hms();
        let cal_key = (cur_yr, cur_mo, cur_day, self.home_month_offset);
        if cal_key != self.cached_cal_key {
            self.cached_calendar = build_calendar_snapshot_lang(
                cur_yr,
                cur_mo,
                cur_day,
                self.home_month_offset,
                self.cfg.language,
            );
            self.cached_cal_key = cal_key;
            self.dirty = true;
        }
        if hh_mm != self.last_drawn_hh_mm {
            self.dirty = true;
        }
        let showing_seconds = (visual == IslandVisualState::Idle
            && self.cfg.idle_show_clock
            && self.cfg.idle_show_seconds)
            || (visual == IslandVisualState::Expanded
                && self.arbiter.active_tab == IslandTab::Home
                && self.cfg.idle_show_seconds);
        if showing_seconds && cur_sec != self.last_drawn_sec {
            self.dirty = true;
        }
        let halfsec = now_ms / 500;
        if self.note_input_focused && halfsec != self.last_cursor_halfsec {
            self.dirty = true;
        }

        let eq_visible = snap.media_playing
            && !audio_snap.muted
            && (((matches!(visual, IslandVisualState::Compact | IslandVisualState::Split)
                && self.arbiter.is_media_visible(&snap))
                || (visual == IslandVisualState::Idle
                    && self.arbiter.is_media_clock_cycle_eligible(&snap)))
                || (visual == IslandVisualState::Expanded
                    && matches!(
                        self.arbiter.active_tab,
                        IslandTab::Home | IslandTab::NowPlaying
                    )));
        self.audio.set_loopback_active(eq_visible);

        let raw_bands = if eq_visible {
            self.audio.spectrum_bands()
        } else {
            [0.0; EQ_BANDS]
        };
        let dt_eq = dt_secs.max(0.001);
        let atk = 1.0 - (-dt_eq / 0.022).exp();
        let rel = 1.0 - (-dt_eq / 0.115).exp();
        let mut eq_moving = false;
        for i in 0..EQ_BANDS {
            let target = raw_bands[i].clamp(0.0, 1.0);
            let coeff = if target > self.eq_levels[i] { atk } else { rel };
            let next = self.eq_levels[i] + (target - self.eq_levels[i]) * coeff;
            self.eq_levels[i] = if next < 0.004 && target <= 0.001 {
                0.0
            } else {
                next
            };
            if (self.eq_levels[i] - target).abs() > 0.003 || self.eq_levels[i] > 0.003 {
                eq_moving = true;
            }
        }
        self.eq_settling = eq_moving;
        if eq_visible || eq_moving {
            self.dirty = true;
        }

        if !self.dirty && !self.position_dirty {
            self.sync_outside_click_hook();
            return;
        }
        if !self.dirty && self.position_dirty {
            let (cw, ch) = (self.win_bounds_px[0], self.win_bounds_px[1]);
            if let Err(err) = self.renderer.render_position_only(cw, ch) {
                log_line("ERROR", &format!("render_position_only failed: {}", err));
                self.dirty = true;
            } else {
                self.position_dirty = false;
                self.sync_outside_click_hook();
                return;
            }
        }

        self.cached_hh_mm = hh_mm.clone();
        self.cached_ss = ss;
        self.last_drawn_hh_mm = hh_mm;
        self.last_drawn_sec = cur_sec;
        self.last_cursor_halfsec = halfsec;

        let layout = compute_docked_layout(&self.arbiter, visual, active_dock, HOST_W_DIP, HOST_H_DIP);
        let batteries = self.battery.snapshot();
        let notif_ref = if visual == IslandVisualState::Notification {
            self.latest_notif.as_ref()
        } else {
            None
        };
        let toast_str = self.toast.as_ref().map(|(s, _)| s.as_str());
        let frame = RenderFrameData {
            visual_state: visual,
            layout: &layout,
            expand_t: self.arbiter.expand_spring.value,
            vol_expand_t: self.arbiter.vol_expand_spring.value,
            vol_level_t: self.arbiter.vol_level_spring.value,
            vol_waves: [
                self.arbiter.vol_wave_springs[0].value,
                self.arbiter.vol_wave_springs[1].value,
                self.arbiter.vol_wave_springs[2].value,
            ],
            active_tab: self.arbiter.active_tab,
            dock_position: self.cfg.dock_position,
            drag_locked: self.cfg.drag_locked,
            pinned: self.arbiter.pinned,
            snap_preview: self.drag_snap_preview,
            idle_show_clock: self.cfg.idle_show_clock,
            idle_show_seconds: self.cfg.idle_show_seconds,
            compact_clock_cycle: self.cfg.compact_clock_cycle,
            auto_hide_fullscreen: self.cfg.auto_hide_fullscreen,
            autostart_enabled: self.autostart_enabled,
            monitor_label: &self.active_monitor.device_name,
            clock_hh_mm: &self.cached_hh_mm,
            clock_ss: &self.cached_ss,
            date_label: &self.cached_calendar.header_label,
            font_preset: self.cfg.font_preset,
            clock_font_preset: self.cfg.clock_font_preset,
            theme_style: self.cfg.theme_style,
            snowfall_enabled: self.cfg.snowfall_enabled,
            language: self.cfg.language,
            calendar: &self.cached_calendar,
            selected_date: self.selected_date,
            home_calendar_open: self.home_calendar_open,
            media: &media_snap,
            media_visible: self.arbiter.is_media_visible(&snap),
            eq_bands: self.eq_levels,
            eq_color_mode: self.cfg.eq_color_mode,
            audio: &audio_snap,
            app_sessions: &self.cached_app_sessions,
            mixer_open: self.mixer_open,
            media_cover_zoom: self.media_cover_zoom,
            batteries: &batteries,
            focus: &self.focus,
            shelf: self.shelf.items(),
            shelf_drag_over: self.shelf_drag_over,
            shelf_page: self.shelf_page,
            shelf_preview_idx: self.shelf_preview_idx,
            quick_apps: &self.cfg.quick_apps,
            notes: &self.notes.items,
            note_draft: &self.note_draft,
            note_input_focused: self.note_input_focused,
            clips: self.clipboard.entries(),
            notification: notif_ref,
            toast_msg: toast_str,
            now_ms,
            now_unix_secs: current_unix_secs(),
            hover_target: self.hover_target,
        };

        if let Err(err) = self
            .renderer
            .render(&frame, self.win_bounds_px[0], self.win_bounds_px[1])
        {
            log_line("ERROR", &format!("render failed (state={:?}): {}", visual, err));
        }
        self.dirty = false;
        self.position_dirty = false;
        self.sync_outside_click_hook();
    }

    fn apply_seek_at(&self, x_dip: f32, layout: &PillLayout, now_ms: u64) {
        let Some(pill) = layout.rects.first() else {
            return;
        };
        let seek = seek_track_rect(*pill, self.media_cover_zoom);
        let frac = ((x_dip - seek.left) / seek.width().max(1.0)).clamp(0.0, 1.0);
        let media = self.media.snapshot();
        if !media.is_live && media.duration_secs > 0 {
            let secs = ((media.duration_secs as f32) * frac).round() as u64;
            self.media.seek_optimistic(secs, now_ms);
        }
    }

    fn apply_volume_at(&self, x_dip: f32, visual: IslandVisualState, layout: &PillLayout) {
        if let Some(scalar) = volume_scalar_from_hit(
            x_dip,
            visual,
            layout,
            self.mixer_open,
            self.media_cover_zoom,
        ) {
            self.audio.set_volume_scalar(scalar);
        }
    }

    fn apply_app_volume_at(&mut self, idx: usize, x_dip: f32, layout: &PillLayout) {
        let Some(pill) = layout.rects.first() else {
            return;
        };
        let Some(sess) = self.cached_app_sessions.get(idx) else {
            return;
        };
        let scalar = ((x_dip - (pill.left + 178.0)) / 306.0).clamp(0.0, 1.0);
        self.audio.set_app_volume(sess.pid, scalar);
        if let Some(s) = self.cached_app_sessions.get_mut(idx) {
            s.volume_pct = (scalar * 100.0).round() as u8;
            if scalar > 0.01 {
                s.muted = false;
            }
        }
        self.dirty = true;
    }

    fn reset_position_to_top_center(&mut self, now_ms: u64) {
        self.cfg.dock_position = DockPosition::TopCenter;
        if let Some(primary) = select_monitor(&self.monitors, None).cloned() {
            self.cfg.monitor_device = Some(primary.device_name.clone());
            self.active_monitor = primary;
        }
        self.reposition_host_to_dock(true);
        self.save_cfg();
        self.tray.update_tooltip(&build_tray_tooltip(
            self.arbiter.user_hidden,
            Some(&self.active_monitor),
            self.cfg.language,
        ));
        self.show_toast(tr(self.cfg.language).toast_centered, now_ms);
    }

    fn cycle_monitor(&mut self, now_ms: u64) {
        self.monitors = enumerate_monitors();
        if self.monitors.len() <= 1 {
            self.show_toast(tr(self.cfg.language).toast_single_display, now_ms);
            return;
        }
        let cur_idx = self
            .monitors
            .iter()
            .position(|m| m.device_name == self.active_monitor.device_name)
            .unwrap_or(0);
        let next = self.monitors[(cur_idx + 1) % self.monitors.len()].clone();
        self.cfg.monitor_device = Some(next.device_name.clone());
        self.active_monitor = next;
        self.reposition_host_to_dock(false);
        self.save_cfg();
        self.tray.update_tooltip(&build_tray_tooltip(
            self.arbiter.user_hidden,
            Some(&self.active_monitor),
            self.cfg.language,
        ));
        self.show_toast(tr(self.cfg.language).toast_display_switched, now_ms);
    }

    fn handle_click_target(
        &mut self,
        target: HitTarget,
        x_dip: f32,
        now_ms: u64,
        visual: IslandVisualState,
        layout: &PillLayout,
    ) {
        if !matches!(target, HitTarget::NoteInputFocus | HitTarget::NoteAddSubmit) {
            self.blur_note_input(true);
        }
        if target != HitTarget::PillBody {
            self.last_collapsed_click_expand_ms = 0;
        }

        match target {
            HitTarget::PillBody => {
                if !self.arbiter.expanded {
                    let (_, _, snap) = self.activity_snapshot();
                    let tab = if self.arbiter.is_media_visible(&snap) {
                        IslandTab::NowPlaying
                    } else if matches!(
                        snap.focus_phase,
                        Some(FocusPhase::Running | FocusPhase::Paused)
                    ) {
                        IslandTab::Focus
                    } else if snap.shelf_count > 0 {
                        IslandTab::Shelf
                    } else {
                        IslandTab::Home
                    };
                    self.arbiter.expand_tab(tab);
                    self.last_collapsed_click_expand_ms = now_ms;
                    if tab == IslandTab::Devices {
                        self.battery_poll_tick_ms = now_ms;
                        self.battery.trigger_refresh();
                    }
                }
            }
            HitTarget::Tab(tab) => {
                self.arbiter.active_tab = tab;
                self.mixer_open = false;
                if tab != IslandTab::NowPlaying {
                    self.media_cover_zoom = false;
                }
                if tab != IslandTab::Shelf {
                    self.shelf_preview_idx = None;
                } else {
                    self.shelf_thumbs.request_missing(self.shelf.items());
                }
                if tab == IslandTab::Devices {
                    self.battery_poll_tick_ms = now_ms;
                    self.battery.trigger_refresh();
                } else if tab == IslandTab::NowPlaying {
                    self.audio.refresh_sessions();
                    self.cached_app_sessions = self.audio.sessions_snapshot();
                }
            }
            HitTarget::Collapse => self.collapse_island(),
            HitTarget::HideOverlay => self.toggle_user_hidden(),
            HitTarget::ScreenshotTrigger => self.trigger_screenshot(),
            HitTarget::PinToggle => {
                self.arbiter.pinned = !self.arbiter.pinned;
                let s = tr(self.cfg.language);
                self.show_toast(if self.arbiter.pinned { s.toast_pinned } else { s.toast_unpinned }, now_ms);
            }
            HitTarget::CycleMonitor => self.cycle_monitor(now_ms),
            HitTarget::QuickApp(idx) => {
                if let Some(entry) = self.cfg.quick_apps.get(idx).cloned() {
                    if entry.kind == QuickAppKind::BuiltinScreenshot {
                        self.trigger_screenshot();
                    } else {
                        match launch_quick_app(&entry) {
                            Ok(()) => {
                                self.arbiter.pinned = false;
                                self.collapse_island();
                            }
                            Err(err) => {
                                log_line("WARN", &err);
                                self.show_toast(tr(self.cfg.language).toast_launch_failed, now_ms);
                            }
                        }
                    }
                }
            }
            HitTarget::DismissMedia => {
                let key = self.media.snapshot().cover_key;
                self.arbiter.dismiss_media(&key);
                self.arbiter.pinned = false;
                self.media_cover_zoom = false;
                self.collapse_island();
                self.show_toast(tr(self.cfg.language).toast_media_dismissed, now_ms);
            }
            HitTarget::DismissNotification => self.arbiter.dismiss_notification(),
            HitTarget::PrevTrack => self.media.send(MediaCommand::Previous),
            HitTarget::PlayPause => self.media.send(MediaCommand::TogglePlayPause),
            HitTarget::NextTrack => self.media.send(MediaCommand::Next),
            HitTarget::SeekBar => self.apply_seek_at(x_dip, layout, now_ms),
            HitTarget::ToggleCoverArtView => {
                let m = self.media.snapshot();
                if self.media_cover_zoom || !m.title.is_empty() || m.cover.is_some() {
                    self.media_cover_zoom = !self.media_cover_zoom;
                    if self.media_cover_zoom {
                        self.mixer_open = false;
                    }
                }
            }
            HitTarget::ToggleMixer => {
                self.mixer_open = !self.mixer_open;
                if self.mixer_open {
                    self.media_cover_zoom = false;
                    self.audio.refresh_sessions();
                    self.cached_app_sessions = self.audio.sessions_snapshot();
                }
            }
            HitTarget::AppVolMute(idx) => {
                if let Some(s) = self.cached_app_sessions.get(idx as usize) {
                    let pid = s.pid;
                    self.audio.toggle_app_mute(pid);
                    self.audio.refresh_sessions();
                    self.cached_app_sessions = self.audio.sessions_snapshot();
                }
            }
            HitTarget::AppVolSlider(idx) => {
                self.apply_app_volume_at(idx as usize, x_dip, layout);
            }
            HitTarget::VolumeMute => self.audio.toggle_mute(),
            HitTarget::VolumeBar => self.apply_volume_at(x_dip, visual, layout),
            HitTarget::RefreshDevices => {
                self.battery_poll_tick_ms = now_ms;
                self.battery.trigger_refresh();
                self.show_toast(tr(self.cfg.language).devices_scanning, now_ms);
            }
            HitTarget::TimerModeToggle => {
                let mode = if let Some(pill) = layout.rects.first()
                    && x_dip < pill.left + 389.0
                {
                    TimerMode::Countdown
                } else {
                    TimerMode::Stopwatch
                };
                if mode != self.focus.mode {
                    self.focus.set_mode(mode);
                }
            }
            HitTarget::TimerAdjust(delta) => {
                self.focus.adjust_minutes(delta);
                self.save_cfg();
            }
            HitTarget::TimerToggle => self.focus.toggle(now_ms),
            HitTarget::TimerReset => self.focus.reset(),
            HitTarget::TimerPreset(mins) => {
                self.focus.set_mode(TimerMode::Countdown);
                self.focus.set_minutes(mins);
                self.save_cfg();
            }
            HitTarget::ShelfOpen(idx) => {
                if let Some(item) = self.shelf.items().get(idx) {
                    if item.is_image {
                        self.shelf_preview_idx = Some(idx);
                        self.shelf_thumbs.request_missing(self.shelf.items());
                    } else {
                        open_shelf_item(&item.path);
                    }
                }
            }
            HitTarget::ShelfRemove(idx) => {
                if self.shelf.remove_at(idx) {
                    let max_page = self.shelf.items().len().max(1).div_ceil(4).saturating_sub(1);
                    self.shelf_page = self.shelf_page.min(max_page);
                    if self.shelf_preview_idx == Some(idx) {
                        self.shelf_preview_idx = None;
                    } else if let Some(p) = self.shelf_preview_idx
                        && p > idx
                    {
                        self.shelf_preview_idx = Some(p - 1);
                    }
                    self.save_cfg();
                }
            }
            HitTarget::ShelfClear => {
                self.shelf.clear();
                self.shelf_page = 0;
                self.shelf_preview_idx = None;
                self.save_cfg();
            }
            HitTarget::ShelfPage(delta) => {
                let total_pages = self.shelf.items().len().max(1).div_ceil(4);
                let cur = self.shelf_page.min(total_pages.saturating_sub(1)) as i32;
                self.shelf_page = (cur + delta).clamp(0, total_pages.saturating_sub(1) as i32) as usize;
            }
            HitTarget::ShelfPreviewCopy(idx) => {
                if let Some(item) = self.shelf.items().get(idx).cloned()
                    && let Some(full) = decode_image_file_bgra(&item.path, 4096, 4096, false)
                    && write_clipboard_bgra_dib(self.hwnd, &full.bgra_premul, full.width, full.height)
                {
                    self.show_toast(tr(self.cfg.language).shelf_copied_img, now_ms);
                }
            }
            HitTarget::ShelfPreviewExternal(idx) => {
                if let Some(item) = self.shelf.items().get(idx) {
                    open_shelf_item(&item.path);
                }
            }
            HitTarget::ShelfPreviewClose => {
                self.shelf_preview_idx = None;
            }
            HitTarget::NoteInputFocus => self.focus_note_input(),
            HitTarget::NoteAddSubmit => {
                if !self.note_draft.trim().is_empty() {
                    self.submit_note_draft(now_ms);
                } else if self.note_input_focused {
                    self.blur_note_input(true);
                } else {
                    self.focus_note_input();
                }
            }
            HitTarget::NoteToggle(idx) => {
                if let Some(&id) = self.visible_note_ids().get(idx)
                    && self.notes.toggle_done(id)
                {
                    self.save_notes_disk();
                }
            }
            HitTarget::NoteDelete(idx) => {
                if let Some(&id) = self.visible_note_ids().get(idx)
                    && self.notes.remove(id)
                {
                    self.save_notes_disk();
                }
            }
            HitTarget::ClipCopy(idx) => {
                if let Some(entry) = self.clipboard.entries().get(idx).cloned()
                    && write_clipboard_text(self.hwnd, &entry.text)
                {
                    self.show_toast(tr(self.cfg.language).clip_copied, now_ms);
                }
            }
            HitTarget::ClipClear => {
                self.clipboard.clear();
                self.show_toast(tr(self.cfg.language).toast_history_cleared, now_ms);
            }
            HitTarget::SetDock(idx) => {
                self.cfg.dock_position = match idx {
                    1 => DockPosition::Left,
                    2 => DockPosition::Right,
                    3 => DockPosition::Bottom,
                    _ => DockPosition::TopCenter,
                };
                self.reposition_host_to_dock(false);
                self.save_cfg();
            }
            HitTarget::ResetPosition => self.reset_position_to_top_center(now_ms),
            HitTarget::ToggleDragLock => {
                self.cfg.drag_locked = !self.cfg.drag_locked;
                self.save_cfg();
            }
            HitTarget::ToggleIdleClock => {
                self.cfg.idle_show_clock = !self.cfg.idle_show_clock;
                self.arbiter.idle_show_clock = self.cfg.idle_show_clock;
                if self.cfg.idle_show_clock {
                    self.arbiter.reset_media_cycle(now_ms);
                }
                self.save_cfg();
            }
            HitTarget::ToggleCompactClockCycle => {
                self.toggle_compact_clock_cycle(now_ms);
            }
            HitTarget::ToggleIdleSeconds => {
                self.cfg.idle_show_seconds = !self.cfg.idle_show_seconds;
                self.save_cfg();
            }
            HitTarget::ToggleAutoHide => {
                self.cfg.auto_hide_fullscreen = !self.cfg.auto_hide_fullscreen;
                self.refresh_gamemode();
                self.save_cfg();
            }
            HitTarget::ToggleAutostart => {
                self.toggle_autostart(now_ms);
            }
            HitTarget::ToggleEqColor => {
                self.cfg.eq_color_mode = match self.cfg.eq_color_mode {
                    EqColorMode::Silver => EqColorMode::Rgb,
                    EqColorMode::Rgb => EqColorMode::Adaptive,
                    EqColorMode::Adaptive => EqColorMode::Silver,
                };
                self.save_cfg();
                let s = tr(self.cfg.language);
                self.show_toast(
                    match self.cfg.eq_color_mode {
                        EqColorMode::Silver => s.settings_eq_silver,
                        EqColorMode::Rgb => s.settings_eq_rgb,
                        EqColorMode::Adaptive => s.settings_eq_adaptive,
                    },
                    now_ms,
                );
            }
            HitTarget::SetClockFont(preset) => {
                self.cfg.clock_font_preset = preset;
                self.save_cfg();
                self.show_toast(
                    format!("{} {}", tr(self.cfg.language).toast_clock_font_prefix, preset.display_name()),
                    now_ms,
                );
            }
            HitTarget::SetUiFont(preset) => {
                self.cfg.font_preset = preset;
                self.renderer.set_font_preset(preset);
                self.save_cfg();
                self.show_toast(
                    format!("{} {}", tr(self.cfg.language).toast_ui_font_prefix, preset.display_name()),
                    now_ms,
                );
            }
            HitTarget::CycleThemeStyle => {
                self.cfg.theme_style = match self.cfg.theme_style {
                    ThemeStyle::Obsidian => ThemeStyle::Frost,
                    ThemeStyle::Frost => ThemeStyle::Aurora,
                    ThemeStyle::Aurora => ThemeStyle::Prism,
                    ThemeStyle::Prism => ThemeStyle::Obsidian,
                };
                self.save_cfg();
                let s = tr(self.cfg.language);
                self.show_toast(
                    match self.cfg.theme_style {
                        ThemeStyle::Obsidian => s.settings_theme_obsidian,
                        ThemeStyle::Frost => s.settings_theme_frost,
                        ThemeStyle::Aurora => s.settings_theme_aurora,
                        ThemeStyle::Prism => s.settings_theme_prism,
                    },
                    now_ms,
                );
            }
            HitTarget::ToggleSnowfall => {
                self.cfg.snowfall_enabled = !self.cfg.snowfall_enabled;
                self.save_cfg();
                let s = tr(self.cfg.language);
                self.show_toast(
                    if self.cfg.snowfall_enabled { s.toast_snow_on } else { s.toast_snow_off },
                    now_ms,
                );
            }
            HitTarget::ToggleLanguage => self.toggle_language(now_ms),
            HitTarget::HomeCalendarToggle => {
                self.home_calendar_open = !self.home_calendar_open;
                if !self.home_calendar_open {
                    self.home_month_offset = 0;
                }
            }
            HitTarget::HomeMonthNav(delta) => {
                if delta == 0 {
                    self.home_month_offset = 0;
                    self.selected_date = None;
                } else {
                    self.home_month_offset = (self.home_month_offset + delta).clamp(-24, 24);
                }
            }
            HitTarget::SelectWeekDay(idx) => {
                if let Some(wd) = self.cached_calendar.week_strip.get(idx as usize).copied() {
                    self.selected_date = if wd.is_today {
                        None
                    } else {
                        Some((wd.year, wd.month, wd.day))
                    };
                    if !wd.is_today {
                        self.show_toast(
                            short_date_label_lang(wd.year, wd.month, wd.day, self.cfg.language),
                            now_ms,
                        );
                    }
                }
            }
            HitTarget::SelectCalCell(idx) => {
                if let Some(cell) = self.cached_calendar.grid.get(idx as usize).copied() {
                    self.selected_date = if cell.is_today {
                        None
                    } else {
                        Some((cell.year, cell.month, cell.day))
                    };
                    if !cell.in_month {
                        let cell_ym = cell.year * 12 + (cell.month as i32) - 1;
                        let view_ym =
                            self.cached_calendar.view_year * 12 + (self.cached_calendar.view_month as i32) - 1;
                        let step = (cell_ym - view_ym).clamp(-1, 1);
                        self.home_month_offset = (self.home_month_offset + step).clamp(-24, 24);
                    }
                    if !cell.is_today {
                        self.show_toast(
                            short_date_label_lang(cell.year, cell.month, cell.day, self.cfg.language),
                            now_ms,
                        );
                    }
                }
            }
            HitTarget::SelectToday => {
                self.selected_date = None;
                self.home_month_offset = 0;
            }
        }
        self.dirty = true;
    }

    fn toggle_compact_clock_cycle(&mut self, now_ms: u64) {
        let s = tr(self.cfg.language);
        if !self.cfg.idle_show_clock {
            self.show_toast(s.toast_clock_cycle_need_idle, now_ms);
            return;
        }
        self.cfg.compact_clock_cycle = !self.cfg.compact_clock_cycle;
        self.arbiter.compact_clock_cycle = self.cfg.compact_clock_cycle;
        if self.cfg.compact_clock_cycle {
            self.arbiter.reset_media_cycle(now_ms);
        }
        self.save_cfg();
        let msg = if self.cfg.compact_clock_cycle {
            s.toast_clock_cycle_on
        } else {
            s.toast_clock_cycle_off
        };
        self.show_toast(msg, now_ms);
    }

    fn toggle_autostart(&mut self, now_ms: u64) {
        let next = !self.autostart_enabled;
        if let Some(res) = request_autostart_toggle(self.hwnd.0 as isize, next) {
            self.apply_autostart_result(res, now_ms);
        }
    }

    fn apply_autostart_result(&mut self, res: AutostartOpResult, now_ms: u64) {
        match res {
            AutostartOpResult::Ready(enabled) => {
                self.autostart_enabled = enabled;
            }
            AutostartOpResult::Denied(reason) => {
                self.autostart_enabled = false;
                let s = tr(self.cfg.language);
                match reason {
                    AutostartDenyReason::DisabledByUser => {
                        self.show_toast(s.toast_autostart_disabled_by_user, now_ms);
                    }
                    AutostartDenyReason::DisabledByPolicy => {
                        self.show_toast(s.toast_autostart_disabled_by_policy, now_ms);
                    }
                    AutostartDenyReason::Failed(err) => {
                        log_line("WARN", &err);
                    }
                }
            }
        }
    }

    fn toggle_language(&mut self, now_ms: u64) {
        self.cfg.language = self.cfg.language.toggle();
        let (cur_yr, cur_mo, cur_day, _, _, _) = local_clock_hms();
        self.cached_calendar = build_calendar_snapshot_lang(
            cur_yr,
            cur_mo,
            cur_day,
            self.home_month_offset,
            self.cfg.language,
        );
        self.cached_cal_key = (cur_yr, cur_mo, cur_day, self.home_month_offset);
        self.save_cfg();
        self.tray.update_tooltip(&build_tray_tooltip(
            self.arbiter.user_hidden,
            Some(&self.active_monitor),
            self.cfg.language,
        ));
        self.show_toast(tr(self.cfg.language).toast_lang_switched, now_ms);
    }

    fn menu_snapshot(&self) -> MenuSnapshot {
        MenuSnapshot {
            user_hidden: self.arbiter.user_hidden,
            expanded: self.arbiter.expanded,
            idle_show_clock: self.cfg.idle_show_clock,
            compact_clock_cycle: self.cfg.compact_clock_cycle,
            drag_locked: self.cfg.drag_locked,
            auto_hide_fullscreen: self.cfg.auto_hide_fullscreen,
            snowfall_enabled: self.cfg.snowfall_enabled,
            autostart_enabled: self.autostart_enabled,
            language: self.cfg.language,
            monitors: self.monitors.clone(),
            active_device: self.active_monitor.device_name.clone(),
        }
    }

    fn handle_tray_cmd(&mut self, cmd: u32) {
        if cmd == 0 {
            return;
        }
        let now_ms = self.clock.now_ms();
        if cmd == CMD_TOGGLE_HIDE {
            self.toggle_user_hidden();
        } else if cmd == CMD_TOGGLE_EXPAND {
            self.arbiter.user_hidden = false;
            self.arbiter.toggle_expanded();
            if !self.arbiter.expanded {
                self.shelf_preview_idx = None;
                self.media_cover_zoom = false;
            } else if self.arbiter.active_tab == IslandTab::Devices {
                self.battery.trigger_refresh();
            }
        } else if cmd == CMD_SCREENSHOT {
            self.trigger_screenshot();
        } else if cmd == CMD_TOGGLE_CLOCK {
            self.cfg.idle_show_clock = !self.cfg.idle_show_clock;
            self.arbiter.idle_show_clock = self.cfg.idle_show_clock;
            if self.cfg.idle_show_clock {
                self.arbiter.reset_media_cycle(now_ms);
            }
            self.save_cfg();
        } else if cmd == CMD_TOGGLE_CLOCK_CYCLE {
            self.toggle_compact_clock_cycle(now_ms);
        } else if cmd == CMD_TOGGLE_LOCK {
            self.cfg.drag_locked = !self.cfg.drag_locked;
            self.save_cfg();
        } else if cmd == CMD_RESET_POS {
            self.reset_position_to_top_center(now_ms);
        } else if cmd == CMD_TOGGLE_GAMEMODE {
            self.cfg.auto_hide_fullscreen = !self.cfg.auto_hide_fullscreen;
            self.refresh_gamemode();
            self.save_cfg();
        } else if cmd == CMD_TOGGLE_SNOWFALL {
            self.cfg.snowfall_enabled = !self.cfg.snowfall_enabled;
            self.save_cfg();
        } else if cmd == CMD_TOGGLE_LANGUAGE {
            self.toggle_language(now_ms);
        } else if cmd == CMD_TOGGLE_AUTOSTART {
            self.toggle_autostart(now_ms);
        } else if cmd == CMD_EXIT {
            unsafe {
                PostQuitMessage(0);
            }
            return;
        } else if cmd >= CMD_MONITOR_BASE {
            let idx = (cmd - CMD_MONITOR_BASE) as usize;
            if let Some(m) = self.monitors.get(idx).cloned() {
                self.cfg.monitor_device = Some(m.device_name);
                self.refresh_monitors();
                self.save_cfg();
                self.tray.update_tooltip(&build_tray_tooltip(
                    self.arbiter.user_hidden,
                    Some(&self.active_monitor),
                    self.cfg.language,
                ));
            }
        }
        self.dirty = true;
        self.on_frame_tick();
    }

    fn update_pill_drag(&mut self) {
        let Some(ref mut drag) = self.pill_drag else {
            return;
        };
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return;
        }
        if !drag.active_dragging {
            let dx = (pt.x - drag.start_cursor_px[0]) as f32;
            let dy = (pt.y - drag.start_cursor_px[1]) as f32;
            let thresh_px = (5.0 * self.active_monitor.scale()).max(5.0);
            if dx.hypot(dy) < thresh_px {
                return;
            }
            drag.active_dragging = true;
            self.arbiter.hover_since_ms = None;
        }

        let grab_from_pill_dip = drag.grab_from_pill_dip;
        let pill_local_dip = drag.pill_local_dip;
        let mut dpi_changed = false;

        if let Some(mon) = select_monitor_at_point(&self.monitors, [pt.x, pt.y]).cloned()
            && mon.device_name != self.active_monitor.device_name
        {
            let old_dpi = self.active_monitor.dpi;
            self.active_monitor = mon;
            if self.active_monitor.dpi != old_dpi {
                let new_scale = self.active_monitor.scale();
                let w_px = (HOST_W_DIP * new_scale).round().max(1.0) as i32;
                let h_px = (HOST_H_DIP * new_scale).round().max(1.0) as i32;
                self.win_bounds_px[2] = w_px;
                self.win_bounds_px[3] = h_px;
                if self.renderer
                    .resize(w_px as u32, h_px as u32, self.active_monitor.dpi)
                    .is_ok()
                {
                    self.last_applied_dpi = self.active_monitor.dpi;
                }
                dpi_changed = true;
            }
            self.update_refresh_period();
        }

        let scale = self.active_monitor.scale();
        let vbounds = virtual_desktop_bounds(&self.monitors);
        let ([target_wx, target_wy], pill_bounds_px) = resolve_drag_host_origin(
            [pt.x, pt.y],
            grab_from_pill_dip,
            pill_local_dip,
            scale,
            vbounds,
        );

        let moved = target_wx != self.win_bounds_px[0] || target_wy != self.win_bounds_px[1];
        self.win_bounds_px[0] = target_wx;
        self.win_bounds_px[1] = target_wy;
        self.arbiter
            .sync_screen_target(target_wx as f32, target_wy as f32, false);
        if moved {
            self.position_dirty = true;
        }

        let candidate = snap_dock_from_drag(pill_bounds_px, [pt.x, pt.y], &self.active_monitor);
        let next_snap = match candidate {
            DockPosition::Custom { .. } => None,
            edge => Some(edge),
        };
        if next_snap != self.drag_snap_preview || dpi_changed {
            self.drag_snap_preview = next_snap;
            self.dirty = true;
        }
    }

    fn finish_pill_drag(&mut self, now_ms: u64) {
        let Some(drag) = self.pill_drag.take() else {
            return;
        };
        let had_snap_rim = self.drag_snap_preview.take().is_some();
        if !drag.active_dragging {
            let (_, _, snap) = self.activity_snapshot();
            let (visual, layout) = self.current_visual_and_layout(now_ms, &snap);
            if !self.arbiter.expanded {
                self.handle_click_target(HitTarget::PillBody, 0.0, now_ms, visual, &layout);
            }
            return;
        }
        let s = self.active_monitor.scale();
        let pill_bounds_px = [
            self.win_bounds_px[0] + (drag.pill_local_dip[0] * s).round() as i32,
            self.win_bounds_px[1] + (drag.pill_local_dip[1] * s).round() as i32,
            self.win_bounds_px[0] + (drag.pill_local_dip[2] * s).round() as i32,
            self.win_bounds_px[1] + (drag.pill_local_dip[3] * s).round() as i32,
        ];
        let mut pt = POINT::default();
        let cursor_px = if unsafe { GetCursorPos(&mut pt) }.is_ok() {
            [pt.x, pt.y]
        } else {
            [
                (pill_bounds_px[0] + pill_bounds_px[2]) / 2,
                (pill_bounds_px[1] + pill_bounds_px[3]) / 2,
            ]
        };
        let final_dock = snap_dock_from_drag(pill_bounds_px, cursor_px, &self.active_monitor);
        self.cfg.dock_position = final_dock;
        self.cfg.monitor_device = Some(self.active_monitor.device_name.clone());
        self.reposition_host_to_dock(true);
        self.save_cfg();
        self.tray.update_tooltip(&build_tray_tooltip(
            self.arbiter.user_hidden,
            Some(&self.active_monitor),
            self.cfg.language,
        ));
        if had_snap_rim {
            self.dirty = true;
        }
    }

    fn handle_message(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<DeferredModal> {
        match msg {
            WM_TIMER if wparam.0 == TIMER_SLOW => {
                self.refresh_gamemode();
                self.on_frame_tick();
            }
            WM_APP_SENSOR => {
                let now_ms = self.clock.now_ms();
                match wparam.0 {
                    SENSOR_GAMEMODE => self.refresh_gamemode(),
                    SENSOR_AUDIO => {
                        self.arbiter.on_volume_event(now_ms);
                        if self.mixer_open {
                            self.cached_app_sessions = self.audio.sessions_snapshot();
                        }
                    }
                    SENSOR_NOTIFICATION => {
                        if let Some(notif) = self.notifications.latest_snapshot() {
                            self.latest_notif = Some(notif);
                            self.arbiter.on_notification_event(now_ms);
                        }
                    }
                    SENSOR_SHELF => {
                        for (path, mtime, thumb) in self.shelf_thumbs.take_ready() {
                            self.shelf.apply_thumb(&path, mtime, thumb);
                        }
                    }
                    SENSOR_AUTOSTART => {
                        if let Some(res) = take_pending_autostart_result() {
                            self.apply_autostart_result(res, now_ms);
                        }
                    }
                    SENSOR_MEDIA | SENSOR_BATTERY => {}
                    _ => {}
                }
                self.dirty = true;
                self.on_frame_tick();
            }
            WM_APP_SCREENSHOT_DONE => {
                self.hidden_for_screenshot = false;
                let now_ms = self.clock.now_ms();
                match take_last_screenshot_result() {
                    Some(Ok(Some(png_path))) => {
                        if self.shelf.add_paths(vec![png_path]) > 0 {
                            self.shelf_page = 0;
                            self.shelf_preview_idx = None;
                            self.shelf_thumbs.request_missing(self.shelf.items());
                            self.save_cfg();
                        }
                        self.arbiter.user_hidden = false;
                        self.arbiter.expand_tab(IslandTab::Shelf);
                        self.show_toast(tr(self.cfg.language).shelf_screenshot_saved, now_ms);
                    }
                    Some(Ok(None)) => {}
                    Some(Err(err)) => {
                        log_line("WARN", &err);
                        self.show_toast(tr(self.cfg.language).toast_capture_failed, now_ms);
                    }
                    None => {}
                }
                self.dirty = true;
                self.on_frame_tick();
            }
            WM_CLIPBOARDUPDATE => {
                if let Some(txt) = read_clipboard_text_if_allowed(self.hwnd)
                    && self.clipboard.push_text(&txt)
                {
                    self.dirty = true;
                    self.on_frame_tick();
                }
            }
            WM_APP_CLICK_OUTSIDE => {
                if self.pill_drag.is_some() {
                    return None;
                }
                self.blur_note_input(true);
                if self.arbiter.expanded {
                    self.collapse_island();
                    self.dirty = true;
                    self.on_frame_tick();
                }
            }
            WM_KILLFOCUS => {
                if self.note_input_focused {
                    self.blur_note_input(false);
                    self.on_frame_tick();
                }
            }
            WM_ACTIVATE => {
                let state = (wparam.0 & 0xFFFF) as u32;
                if state == WA_INACTIVE && self.note_input_focused {
                    self.blur_note_input(false);
                    self.on_frame_tick();
                }
            }
            WM_KEYDOWN if self.note_input_focused => {
                let vk = (wparam.0 & 0xFFFF) as u16;
                let now_ms = self.clock.now_ms();
                if vk == VK_ESCAPE.0 {
                    self.blur_note_input(true);
                    self.on_frame_tick();
                } else if vk == VK_RETURN.0 {
                    self.submit_note_draft(now_ms);
                    self.on_frame_tick();
                } else if vk == VK_BACK.0 {
                    self.note_draft.pop();
                    self.dirty = true;
                    self.on_frame_tick();
                } else if vk == b'V' as u16
                    && unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0
                    && let Some(clip) = read_clipboard_text_if_allowed(self.hwnd)
                {
                    let clean: String = clip.split_whitespace().collect::<Vec<_>>().join(" ");
                    for ch in clean.chars().take(120usize.saturating_sub(self.note_draft.chars().count())) {
                        self.note_draft.push(ch);
                    }
                    self.dirty = true;
                    self.on_frame_tick();
                }
            }
            WM_CHAR if self.note_input_focused => {
                if let Some(ch) = char::from_u32(wparam.0 as u32)
                    && !ch.is_control()
                    && self.note_draft.chars().count() < 120
                {
                    self.note_draft.push(ch);
                    self.dirty = true;
                    self.on_frame_tick();
                }
            }
            WM_HOTKEY => {
                let id = wparam.0 as i32;
                if id == HOTKEY_TOGGLE_HIDE {
                    self.toggle_user_hidden();
                    self.on_frame_tick();
                } else if id == HOTKEY_SCREENSHOT {
                    self.trigger_screenshot();
                    self.on_frame_tick();
                }
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                if self.pill_drag.is_none() {
                    self.refresh_monitors();
                    self.refresh_gamemode();
                    self.dirty = true;
                    self.on_frame_tick();
                } else {
                    self.update_refresh_period();
                }
            }
            WM_DPICHANGED => {
                if self.pill_drag.is_none() {
                    self.refresh_monitors();
                    self.refresh_gamemode();
                    self.dirty = true;
                    self.on_frame_tick();
                }
            }
            WM_CAPTURECHANGED => {
                self.drag_seek = false;
                self.drag_volume = false;
                self.drag_app_vol_idx = None;
                self.pressed_shelf_drag = None;
                if self.pill_drag.is_some() {
                    let now_ms = self.clock.now_ms();
                    self.finish_pill_drag(now_ms);
                }
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) as i16) as f32;
                let steps = delta / 120.0;
                let now_ms = self.clock.now_ms();
                let (_, _, snap) = self.activity_snapshot();
                let (visual, layout) = self.current_visual_and_layout(now_ms, &snap);
                let mut cur_pt = POINT::default();
                let (xd, yd) = if unsafe { GetCursorPos(&mut cur_pt) }.is_ok() {
                    let s = self.active_monitor.scale().max(0.5);
                    (
                        (cur_pt.x - self.win_bounds_px[0]) as f32 / s,
                        (cur_pt.y - self.win_bounds_px[1]) as f32 / s,
                    )
                } else {
                    (0.0, 0.0)
                };
                let target = hit_test(
                    xd,
                    yd,
                    visual,
                    &layout,
                    self.arbiter.active_tab,
                    snap.shelf_count,
                    self.shelf_page,
                    self.shelf_preview_idx,
                    self.cfg.quick_apps.len(),
                    self.visible_note_ids().len(),
                    self.clipboard.entries().len(),
                    self.mixer_open,
                    self.media_cover_zoom,
                    self.cached_app_sessions.len(),
                    self.note_input_focused,
                    self.home_calendar_open,
                    self.selected_date.is_some(),
                );
                self.last_input_ms = now_ms;
                if matches!(target, Some(HitTarget::AppVolSlider(_)))
                    && let Some(HitTarget::AppVolSlider(idx)) = target
                    && let Some(sess) = self.cached_app_sessions.get(idx as usize).cloned()
                {
                    let next = ((sess.volume_pct as f32) / 100.0 + steps * 0.05).clamp(0.0, 1.0);
                    self.audio.set_app_volume(sess.pid, next);
                    if let Some(s) = self.cached_app_sessions.get_mut(idx as usize) {
                        s.volume_pct = (next * 100.0).round() as u8;
                        if next > 0.01 {
                            s.muted = false;
                        }
                    }
                    self.dirty = true;
                } else if visual != IslandVisualState::Expanded
                    || self.arbiter.active_tab == IslandTab::NowPlaying
                    || matches!(target, Some(HitTarget::VolumeMute | HitTarget::VolumeBar))
                {
                    let cur = self.arbiter.vol_level_spring.target.clamp(0.0, 1.0);
                    let next = (cur + steps * 0.04).clamp(0.0, 1.0);
                    self.audio.set_volume_scalar(next);
                    self.arbiter.vol_level_spring.set_target(next);
                    if visual != IslandVisualState::Expanded {
                        self.arbiter.on_volume_event(now_ms);
                    }
                    self.dirty = true;
                }
            }
            WM_MOUSEMOVE => {
                let now_ms = self.clock.now_ms();
                self.last_input_ms = now_ms;
                if !self.hover_tracking {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: self.hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    self.hover_tracking = true;
                    self.arbiter.on_pointer_enter(now_ms);
                    self.dirty = true;
                }
                if self.pill_drag.is_some() {
                    self.update_pill_drag();
                    return None;
                }
                let (xd, yd) = pointer_dip(lparam, self.active_monitor.scale());
                if let Some((idx, sx, sy)) = self.pressed_shelf_drag
                    && (xd - sx).hypot(yd - sy) >= 6.0
                {
                    self.pressed_shelf_drag = None;
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    if let Some(item) = self.shelf.items().get(idx) {
                        return Some(DeferredModal::DragShelf(item.path.clone()));
                    }
                    return None;
                }

                let (_, _, snap) = self.activity_snapshot();
                let (visual, layout) = self.current_visual_and_layout(now_ms, &snap);
                if self.drag_seek {
                    self.apply_seek_at(xd, &layout, now_ms);
                    self.dirty = true;
                }
                if self.drag_volume {
                    self.apply_volume_at(xd, visual, &layout);
                    self.dirty = true;
                }
                if let Some(app_idx) = self.drag_app_vol_idx {
                    self.apply_app_volume_at(app_idx, xd, &layout);
                    self.dirty = true;
                }

                let new_hover = hit_test(
                    xd,
                    yd,
                    visual,
                    &layout,
                    self.arbiter.active_tab,
                    snap.shelf_count,
                    self.shelf_page,
                    self.shelf_preview_idx,
                    self.cfg.quick_apps.len(),
                    self.visible_note_ids().len(),
                    self.clipboard.entries().len(),
                    self.mixer_open,
                    self.media_cover_zoom,
                    self.cached_app_sessions.len(),
                    self.note_input_focused,
                    self.home_calendar_open,
                    self.selected_date.is_some(),
                );
                let over_vol_capsule = visual == IslandVisualState::Expanded
                    && self.arbiter.active_tab == IslandTab::NowPlaying
                    && !self.mixer_open
                    && (matches!(new_hover, Some(HitTarget::VolumeMute | HitTarget::VolumeBar))
                        || self.drag_volume);
                if over_vol_capsule != self.arbiter.volume_hovered {
                    self.arbiter.volume_hovered = over_vol_capsule;
                    self.dirty = true;
                }
                if new_hover != self.hover_target {
                    self.hover_target = new_hover;
                    self.dirty = true;
                }
            }
            WM_MOUSELEAVE => {
                self.hover_tracking = false;
                self.hover_target = None;
                let now_ms = self.clock.now_ms();
                let captured = self.drag_seek
                    || self.drag_volume
                    || self.drag_app_vol_idx.is_some()
                    || self.pill_drag.is_some()
                    || self.pressed_shelf_drag.is_some();
                if !captured {
                    self.arbiter.on_pointer_leave(now_ms);
                }
                self.dirty = true;
                self.on_frame_tick();
            }
            WM_LBUTTONDBLCLK => {
                let now_ms = self.clock.now_ms();
                let (xd, yd) = pointer_dip(lparam, self.active_monitor.scale());
                let (_, _, snap) = self.activity_snapshot();
                let (visual, layout) = self.current_visual_and_layout(now_ms, &snap);
                let target = hit_test(
                    xd,
                    yd,
                    visual,
                    &layout,
                    self.arbiter.active_tab,
                    snap.shelf_count,
                    self.shelf_page,
                    self.shelf_preview_idx,
                    self.cfg.quick_apps.len(),
                    self.visible_note_ids().len(),
                    self.clipboard.entries().len(),
                    self.mixer_open,
                    self.media_cover_zoom,
                    self.cached_app_sessions.len(),
                    self.note_input_focused,
                    self.home_calendar_open,
                    self.selected_date.is_some(),
                );
                if !self.cfg.drag_locked
                    && (matches!(target, Some(HitTarget::PillBody))
                        || now_ms.saturating_sub(self.last_collapsed_click_expand_ms) <= 650)
                {
                    if now_ms.saturating_sub(self.last_collapsed_click_expand_ms) <= 650 {
                        self.arbiter.pinned = false;
                        self.media_cover_zoom = false;
                        self.arbiter.collapse();
                    }
                    self.reset_position_to_top_center(now_ms);
                    self.on_frame_tick();
                }
            }
            WM_LBUTTONDOWN => {
                let now_ms = self.clock.now_ms();
                self.last_input_ms = now_ms;
                let (xd, yd) = pointer_dip(lparam, self.active_monitor.scale());
                let (_, _, snap) = self.activity_snapshot();
                let (visual, layout) = self.current_visual_and_layout(now_ms, &snap);
                if let Some(target) = hit_test(
                    xd,
                    yd,
                    visual,
                    &layout,
                    self.arbiter.active_tab,
                    snap.shelf_count,
                    self.shelf_page,
                    self.shelf_preview_idx,
                    self.cfg.quick_apps.len(),
                    self.visible_note_ids().len(),
                    self.clipboard.entries().len(),
                    self.mixer_open,
                    self.media_cover_zoom,
                    self.cached_app_sessions.len(),
                    self.note_input_focused,
                    self.home_calendar_open,
                    self.selected_date.is_some(),
                ) {
                    match target {
                        HitTarget::PillBody => {
                            self.arbiter.hover_since_ms = None;
                            if !self.cfg.drag_locked
                                && let Some(pill) = layout.rects.first()
                            {
                                let mut pt = POINT::default();
                                if unsafe { GetCursorPos(&mut pt) }.is_ok() {
                                    let s = self.active_monitor.scale();
                                    let pill_local_dip = [pill.left, pill.top, pill.right, pill.bottom];
                                    let grab_from_pill_dip = compute_dip_grab_anchor(
                                        [pt.x, pt.y],
                                        [self.win_bounds_px[0], self.win_bounds_px[1]],
                                        pill_local_dip,
                                        s,
                                    );
                                    self.pill_drag = Some(PillDragState {
                                        start_cursor_px: [pt.x, pt.y],
                                        grab_from_pill_dip,
                                        pill_local_dip,
                                        frozen_dock: self.cfg.dock_position,
                                        active_dragging: false,
                                    });
                                    unsafe {
                                        let _ = SetCapture(self.hwnd);
                                    }
                                    return None;
                                }
                            }
                            self.handle_click_target(target, xd, now_ms, visual, &layout);
                            self.on_frame_tick();
                        }
                        HitTarget::SeekBar => {
                            self.drag_seek = true;
                            unsafe {
                                let _ = SetCapture(self.hwnd);
                            }
                            self.handle_click_target(target, xd, now_ms, visual, &layout);
                            self.on_frame_tick();
                        }
                        HitTarget::VolumeBar => {
                            self.drag_volume = true;
                            unsafe {
                                let _ = SetCapture(self.hwnd);
                            }
                            self.handle_click_target(target, xd, now_ms, visual, &layout);
                            self.on_frame_tick();
                        }
                        HitTarget::AppVolSlider(idx) => {
                            self.drag_app_vol_idx = Some(idx as usize);
                            unsafe {
                                let _ = SetCapture(self.hwnd);
                            }
                            self.handle_click_target(target, xd, now_ms, visual, &layout);
                            self.on_frame_tick();
                        }
                        HitTarget::ShelfOpen(idx) => {
                            self.pressed_shelf_drag = Some((idx, xd, yd));
                            unsafe {
                                let _ = SetCapture(self.hwnd);
                            }
                        }
                        _ => {
                            self.handle_click_target(target, xd, now_ms, visual, &layout);
                            self.on_frame_tick();
                        }
                    }
                }
            }
            WM_LBUTTONUP => {
                let was_captured = self.drag_seek
                    || self.drag_volume
                    || self.drag_app_vol_idx.is_some()
                    || self.pill_drag.is_some()
                    || self.pressed_shelf_drag.is_some();
                self.drag_seek = false;
                self.drag_volume = false;
                self.drag_app_vol_idx = None;
                let now_ms = self.clock.now_ms();
                if was_captured {
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    if !self.hover_tracking {
                        self.arbiter.on_pointer_leave(now_ms);
                    }
                }
                if self.pill_drag.is_some() {
                    self.finish_pill_drag(now_ms);
                    self.on_frame_tick();
                } else if let Some((idx, _, _)) = self.pressed_shelf_drag.take() {
                    let (_, _, snap) = self.activity_snapshot();
                    let (visual, layout) = self.current_visual_and_layout(now_ms, &snap);
                    self.handle_click_target(HitTarget::ShelfOpen(idx), 0.0, now_ms, visual, &layout);
                    self.on_frame_tick();
                }
            }
            WM_RBUTTONUP => return Some(DeferredModal::OpenMenu(self.menu_snapshot())),
            WM_DEVICECHANGE => {
                if matches!(wparam.0, 0x0007 | 0x8000 | 0x8004) {
                    self.device_refresh_at_ms = Some(self.clock.now_ms().saturating_add(300));
                }
            }
            WM_POWERBROADCAST => {
                let ev = wparam.0 as u32;
                if ev == PBT_APMRESUMEAUTOMATIC || ev == PBT_APMRESUMESUSPEND {
                    self.refresh_monitors();
                    self.update_refresh_period();
                    self.audio.trigger_rebind();
                    self.device_refresh_at_ms = Some(self.clock.now_ms().saturating_add(250));
                    self.refresh_gamemode();
                    self.dirty = true;
                    self.on_frame_tick();
                }
            }
            WM_APP_SHELF_DRAG_OVER => {
                let over = wparam.0 != 0;
                if over != self.shelf_drag_over {
                    self.shelf_drag_over = over;
                    if over {
                        self.arbiter.user_hidden = false;
                        self.arbiter.expand_tab(IslandTab::Shelf);
                    }
                    self.dirty = true;
                    self.on_frame_tick();
                }
            }
            WM_DROPFILES | WM_APP_SHELF_DROP => {
                self.shelf_drag_over = false;
                let paths = if msg == WM_DROPFILES {
                    let hdrop = HDROP(wparam.0 as *mut _);
                    let list = extract_paths_from_hdrop(hdrop);
                    unsafe {
                        DragFinish(hdrop);
                    }
                    list
                } else {
                    self.shelf_drop.take_dropped_paths()
                };
                if !paths.is_empty() && self.shelf.add_paths(paths) > 0 {
                    self.shelf_page = 0;
                    self.shelf_preview_idx = None;
                    self.shelf_thumbs.request_missing(self.shelf.items());
                    self.save_cfg();
                    self.arbiter.user_hidden = false;
                    self.arbiter.expand_tab(IslandTab::Shelf);
                    self.show_toast(tr(self.cfg.language).shelf_added, self.clock.now_ms());
                }
                self.dirty = true;
                self.on_frame_tick();
            }
            WM_APP_TRAY => {
                let mouse_msg = (lparam.0 & 0xFFFF) as u32;
                if mouse_msg == WM_RBUTTONUP {
                    return Some(DeferredModal::OpenMenu(self.menu_snapshot()));
                } else if mouse_msg == WM_LBUTTONUP {
                    self.toggle_user_hidden();
                    self.on_frame_tick();
                }
            }
            _ => {}
        }
        None
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if msg == WM_DESTROY {
        unsafe {
            PostQuitMessage(0);
        }
        return LRESULT(0);
    }

    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if ptr == 0 {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let cell = unsafe { &*(ptr as *const RefCell<AppController>) };

    let tb_msg = TASKBAR_CREATED_MSG.load(Ordering::Relaxed);
    if tb_msg != 0 && msg == tb_msg {
        if let Ok(mut app) = cell.try_borrow_mut() {
            let tip = build_tray_tooltip(
                app.arbiter.user_hidden,
                Some(&app.active_monitor),
                app.cfg.language,
            );
            app.tray.recreate(&tip);
        }
        return LRESULT(0);
    }

    let modal = {
        let Ok(mut app) = cell.try_borrow_mut() else {
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        };
        app.handle_message(msg, wparam, lparam)
    };

    // Execute modal Win32 calls outside RefCell borrow so re-entrant messages never panic.
    match modal {
        Some(DeferredModal::OpenMenu(snap)) => {
            let cmd = show_context_menu(
                hwnd,
                snap.user_hidden,
                snap.expanded,
                snap.idle_show_clock,
                snap.compact_clock_cycle,
                snap.drag_locked,
                snap.auto_hide_fullscreen,
                snap.snowfall_enabled,
                snap.autostart_enabled,
                snap.language,
                &snap.monitors,
                &snap.active_device,
            );
            if cmd != 0
                && let Ok(mut app) = cell.try_borrow_mut()
            {
                app.handle_tray_cmd(cmd);
            }
        }
        Some(DeferredModal::DragShelf(path)) => {
            let _ = begin_shelf_drag_out(&path);
        }
        None => {}
    }

    if msg == WM_POWERBROADCAST {
        return LRESULT(1);
    }
    if matches!(
        msg,
        WM_TIMER
            | WM_APP_SENSOR
            | WM_APP_SCREENSHOT_DONE
            | WM_APP_CLICK_OUTSIDE
            | WM_CLIPBOARDUPDATE
            | WM_HOTKEY
            | WM_DEVICECHANGE
            | WM_DISPLAYCHANGE
            | WM_SETTINGCHANGE
            | WM_DPICHANGED
            | WM_CAPTURECHANGED
            | WM_MOUSEMOVE
            | WM_MOUSELEAVE
            | WM_MOUSEWHEEL
            | WM_LBUTTONDBLCLK
            | WM_LBUTTONDOWN
            | WM_LBUTTONUP
            | WM_RBUTTONUP
            | WM_DROPFILES
            | WM_APP_SHELF_DRAG_OVER
            | WM_APP_SHELF_DROP
            | WM_APP_TRAY
            | WM_KEYDOWN
            | WM_CHAR
    ) {
        LRESULT(0)
    } else {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

/// Runs the production Pure Rust tiny-skia + UpdateLayeredWindow overlay event loop until user exit.
pub fn run_overlay_app() -> Result<(), String> {
    enable_per_monitor_dpi_v2();

    let data_dir = app_data_dir();
    if let Err(err) = crate::logging::init_logging(&data_dir.join("logs")) {
        eprintln!("LightIsland logging init failed: {}", err);
    }
    let cfg_path = data_dir.join("settings.json");
    let legacy_cfg_path = legacy_app_data_dir().join("settings.json");
    let (mut cfg, prev_cfg_ver) = load_config_with_migration_info(&cfg_path, &legacy_cfg_path);
    let notes_path = notes_file_path(&data_dir);
    let notes = load_notes(&notes_path);

    unsafe {
        let raw_mutex = CreateMutexW(None, false, w!("Local\\LightIsland_SingleInstance"))
            .map_err(|e| format!("CreateMutexW failed: {}", e))?;
        let _mutex_guard = HandleGuard(Some(raw_mutex));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            log_line("INFO", "another Light Island instance is already running, exiting");
            return Ok(());
        }

        let _ole_guard = OleGuard(OleInitialize(None).is_ok());
        let hmod = GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW failed: {}", e))?;
        let cls_name = w!("LightIslandOverlay");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hmod.into(),
            hIcon: load_app_icon(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: cls_name,
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            return Err("RegisterClassExW failed".into());
        }

        let monitors = enumerate_monitors();
        let active_monitor = select_monitor(&monitors, cfg.monitor_device.as_deref())
            .cloned()
            .ok_or("no active monitors detected")?;
        let bounds =
            active_monitor.host_bounds_for_dock(cfg.dock_position, HOST_W_DIP, HOST_H_DIP);

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            cls_name,
            w!("Light Island"),
            WS_POPUP,
            bounds[0],
            bounds[1],
            bounds[2],
            bounds[3],
            None,
            None,
            Some(hmod.into()),
            None,
        )
        .map_err(|e| format!("CreateWindowExW failed: {}", e))?;

        let hk1_ok = RegisterHotKey(
            Some(hwnd),
            HOTKEY_TOGGLE_HIDE,
            MOD_CONTROL | MOD_ALT,
            b'H' as u32,
        )
        .is_ok();
        let hk2_ok = RegisterHotKey(
            Some(hwnd),
            HOTKEY_SCREENSHOT,
            MOD_CONTROL | MOD_ALT,
            b'X' as u32,
        )
        .is_ok();
        let _win_guard = WindowGuard {
            hwnd: Some(hwnd),
            hotkey_ids: [
                hk1_ok.then_some(HOTKEY_TOGGLE_HIDE),
                hk2_ok.then_some(HOTKEY_SCREENSHOT),
            ],
        };

        let mut dummy_msg = MSG::default();
        let _ = PeekMessageW(&mut dummy_msg, None, 0, 0, PM_NOREMOVE);
        TASKBAR_CREATED_MSG.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);
        let clip_ok = AddClipboardFormatListener(hwnd).is_ok();
        let _clip_guard = ClipboardListenerGuard(clip_ok.then_some(hwnd));

        let mut renderer =
            Renderer::new(hwnd, bounds[2] as u32, bounds[3] as u32, active_monitor.dpi)?;
        renderer.set_font_preset(cfg.font_preset);

        let shelf_drop = ShelfDropGuard::register(hwnd);
        if !shelf_drop.is_registered() {
            DragAcceptFiles(hwnd, true);
        }

        let hwnd_raw = hwnd.0 as isize;
        let mut arbiter = Arbiter::new(cfg.user_hidden);
        arbiter.idle_show_clock = cfg.idle_show_clock;
        arbiter.compact_clock_cycle = cfg.compact_clock_cycle;
        arbiter.sync_screen_target(bounds[0] as f32, bounds[1] as f32, false);
        let focus = FocusTimer::new(cfg.focus_minutes);
        let shelf = FileShelf::from_config_paths_migrated(&cfg.shelf_paths, prev_cfg_ver < 6);
        if prev_cfg_ver < 6 {
            cfg.shelf_paths = shelf.config_paths();
            let _ = save_config(&cfg_path, &cfg);
        }
        let shelf_thumbs = ShelfThumbWorker::start(hwnd_raw);
        shelf_thumbs.request_missing(shelf.items());
        let media = MediaMonitor::start(hwnd_raw);
        let audio = AudioMonitor::start(hwnd_raw);
        let battery = BatteryMonitor::start(hwnd_raw);
        let notifications = NotificationMonitor::start(hwnd_raw);
        let tray = TrayIcon::add(
            hwnd,
            &build_tray_tooltip(cfg.user_hidden, Some(&active_monitor), cfg.language),
        );
        let fg_hook = ForegroundHook::install(hwnd_raw);
        let clock = QpcClock::new();
        let (active_refresh_hz, frame_period_qpc) =
            query_display_period_qpc(hwnd, &active_monitor, clock.freq_i64);
        let (init_yr, init_mo, init_day, init_hh_mm, init_ss, init_sec) = local_clock_hms();
        let init_cal = build_calendar_snapshot_lang(init_yr, init_mo, init_day, 0, cfg.language);

        let initial_dpi = active_monitor.dpi;
        let app_cell = Box::new(RefCell::new(AppController {
            hwnd,
            cfg,
            cfg_path,
            notes,
            notes_path,
            clipboard: ClipboardHistory::default(),
            monitors,
            active_monitor,
            last_applied_dpi: initial_dpi,
            win_bounds_px: bounds,
            frame_period_qpc,
            active_refresh_hz,
            arbiter,
            focus,
            shelf,
            shelf_thumbs,
            shelf_drop,
            shelf_drag_over: false,
            shelf_page: 0,
            shelf_preview_idx: None,
            eq_levels: [0.0; EQ_BANDS],
            eq_settling: false,
            media,
            audio,
            battery,
            notifications,
            latest_notif: None,
            cached_app_sessions: Vec::new(),
            mixer_open: false,
            media_cover_zoom: false,
            autostart_enabled: !has_msix_package_identity() && is_autostart_enabled(),
            tray,
            _fg_hook: fg_hook,
            renderer,
            clock,
            hover_tracking: false,
            hover_target: None,
            pressed_shelf_drag: None,
            pill_drag: None,
            drag_snap_preview: None,
            drag_seek: false,
            drag_volume: false,
            drag_app_vol_idx: None,
            note_draft: String::new(),
            note_input_focused: false,
            prev_foreground_hwnd: None,
            toast: None,
            outside_hook: None,
            slow_timer_active: false,
            battery_poll_tick_ms: 0,
            mixer_poll_tick_ms: 0,
            device_refresh_at_ms: None,
            window_shown: false,
            hidden_for_screenshot: false,
            dirty: true,
            position_dirty: true,
            last_drawn_sec: init_sec,
            last_drawn_hh_mm: String::new(),
            cached_hh_mm: init_hh_mm,
            cached_ss: init_ss,
            cached_cal_key: (init_yr, init_mo, init_day, 0),
            cached_calendar: init_cal,
            selected_date: None,
            home_calendar_open: false,
            home_month_offset: 0,
            last_cursor_halfsec: 0,
            last_collapsed_click_expand_ms: 0,
            last_input_ms: 0,
        }));

        let app_ptr = Box::into_raw(app_cell);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, app_ptr as isize);
        request_initial_autostart_refresh(hwnd_raw);

        {
            let mut app = (*app_ptr).borrow_mut();
            app.refresh_gamemode();
            app.on_frame_tick();
            log_line(
                "INFO",
                &format!(
                    "Light Island v{} initialized cleanly ({} Hz)",
                    env!("CARGO_PKG_VERSION"),
                    app.active_refresh_hz
                ),
            );
        }

        let hi_timer = CreateWaitableTimerExW(
            None,
            None,
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS.0,
        )
        .ok();
        let _hi_guard = HandleGuard(hi_timer);

        #[derive(Copy, Clone, PartialEq, Eq)]
        enum PacingMode {
            Idle,
            Ambient60,
            HighRate,
        }
        let mut msg = MSG::default();
        let mut next_tick_qpc: i64 = 0;
        let mut armed_qpc: Option<i64> = None;
        let mut pacing_mode = PacingMode::Idle;

        'msg_loop: loop {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    break 'msg_loop;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let loop_plan = if let Ok(mut app) = (*app_ptr).try_borrow_mut() {
                let now_qpc = app.clock.now_qpc();
                let now_ms = app.clock.now_ms();
                let hi_rate = app.needs_high_rate_tick(now_ms);
                let ambient = !hi_rate && app.needs_ambient_tick();
                if hi_rate || ambient {
                    let desired_mode = if hi_rate {
                        PacingMode::HighRate
                    } else {
                        PacingMode::Ambient60
                    };
                    let target_period = if hi_rate {
                        app.frame_period_qpc
                    } else {
                        // Cap ambient shimmer + snowfall to smooth 60 Hz when idle so CPU stays negligible.
                        (app.clock.freq_i64 / 60).max(1)
                    };
                    if pacing_mode != desired_mode {
                        next_tick_qpc = now_qpc;
                        pacing_mode = desired_mode;
                        armed_qpc = None;
                    }
                    let (due, updated) =
                        advance_deadline(now_qpc, next_tick_qpc, target_period);
                    let post_qpc = if due {
                        if ambient {
                            app.dirty = true;
                        }
                        app.on_frame_tick_at(now_qpc);
                        next_tick_qpc = updated;
                        armed_qpc = None;
                        app.clock.now_qpc()
                    } else {
                        now_qpc
                    };
                    let remaining_qpc = (next_tick_qpc - post_qpc).max(1);
                    let due_100ns = -((remaining_qpc as f64 * 10_000_000.0) / app.clock.freq)
                        .round()
                        .max(1.0) as i64;
                    Ok((true, Some(due_100ns), next_tick_qpc))
                } else {
                    if pacing_mode != PacingMode::Idle {
                        pacing_mode = PacingMode::Idle;
                        armed_qpc = None;
                    }
                    if (app.dirty || app.position_dirty) && app.window_shown && !app.hidden_for_screenshot {
                        app.on_frame_tick_at(now_qpc);
                    }
                    Ok((false, app.static_wake_delay_100ns(now_ms), 0))
                }
            } else {
                Err(())
            };

            match (hi_timer, loop_plan) {
                (Some(ht), Ok((true, Some(due_100ns), deadline_qpc))) => {
                    if armed_qpc != Some(deadline_qpc) {
                        let _ = SetWaitableTimer(ht, &due_100ns, 0, None, None, false);
                        armed_qpc = Some(deadline_qpc);
                    }
                    let handles = [ht];
                    let wait_res = MsgWaitForMultipleObjectsEx(
                        Some(&handles),
                        u32::MAX,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                    if wait_res == WAIT_OBJECT_0 {
                        armed_qpc = None;
                    }
                }
                (Some(ht), Ok((false, Some(due_100ns), _))) => {
                    armed_qpc = None;
                    let _ = SetWaitableTimer(ht, &due_100ns, 0, None, None, false);
                    let handles = [ht];
                    let wait_res = MsgWaitForMultipleObjectsEx(
                        Some(&handles),
                        u32::MAX,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                    if wait_res == WAIT_OBJECT_0
                        && let Ok(mut app) = (*app_ptr).try_borrow_mut()
                    {
                        app.on_frame_tick();
                    }
                }
                (None, Ok((true, _, _))) => {
                    let _ = MsgWaitForMultipleObjectsEx(
                        None,
                        4,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                }
                (None, Ok((false, Some(due_100ns), _))) => {
                    let timeout_ms = ((-due_100ns) / 10_000).clamp(4, 5_000) as u32;
                    let wait_res = MsgWaitForMultipleObjectsEx(
                        None,
                        timeout_ms,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                    if wait_res == WAIT_TIMEOUT
                        && let Ok(mut app) = (*app_ptr).try_borrow_mut()
                    {
                        app.on_frame_tick();
                    }
                }
                _ => {
                    let _ = MsgWaitForMultipleObjectsEx(
                        None,
                        u32::MAX,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                }
            }
        }

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Box::from_raw(app_ptr));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::arbiter::IslandVisualState;
    use crate::ui::renderer::{
        EXPANDED_R_DIP, HOST_H_DIP, HOST_W_DIP, compute_pill_layout, compute_target_rect,
    };

    #[test]
    fn split_mode_produces_two_disjoint_physical_regions_at_125_dpi() {
        let layout = compute_pill_layout(IslandVisualState::Split, 0.0, 1.0, HOST_W_DIP);
        let rgns = build_rgn_coords(&layout, 1.25);
        assert_eq!(rgns.len(), 2);
        let gap_px = rgns[1][0] - rgns[0][2];
        assert_eq!(gap_px, 15, "12 DIP gap at 1.25x scale must leave 15px click-through gap");
    }

    #[test]
    fn refresh_hz_maps_cleanly_for_144hz_and_invalid_values() {
        assert_eq!(refresh_hz_to_period_100ns(144), 69_444);
        assert_eq!(refresh_hz_to_period_100ns(60), 166_667);
        assert_eq!(refresh_hz_to_period_100ns(0), 69_444);
    }

    #[test]
    fn volume_slider_mapping_handles_hud_expanded_deck_and_cover_zoom() {
        let hud_layout = compute_pill_layout(IslandVisualState::VolumeHud, 0.0, 0.0, HOST_W_DIP);
        let p = hud_layout.rects[0];
        let v_mid = volume_scalar_from_hit(
            p.left + 44.0 + (p.width() - 92.0) * 0.5,
            IslandVisualState::VolumeHud,
            &hud_layout,
            false,
            false,
        )
        .unwrap();
        assert!((v_mid - 0.5).abs() < 0.02);

        let (pill, _) = compute_target_rect(
            IslandVisualState::Expanded,
            DockPosition::TopCenter,
            HOST_W_DIP,
            HOST_H_DIP,
        );
        let exp_layout = PillLayout { rects: vec![pill], radius_dip: EXPANDED_R_DIP };
        let v_deck_max = volume_scalar_from_hit(
            pill.left + 78.0 + 390.0,
            IslandVisualState::Expanded,
            &exp_layout,
            false,
            false,
        )
        .unwrap();
        assert!((v_deck_max - 1.0).abs() < 0.01);

        let v_cz_zero = volume_scalar_from_hit(
            pill.left + 316.0,
            IslandVisualState::Expanded,
            &exp_layout,
            false,
            true,
        )
        .unwrap();
        assert!(v_cz_zero.abs() < 0.01);
        let v_cz_mid = volume_scalar_from_hit(
            pill.left + 316.0 + 83.0,
            IslandVisualState::Expanded,
            &exp_layout,
            false,
            true,
        )
        .unwrap();
        assert!((v_cz_mid - 0.5).abs() < 0.01);
    }

    #[test]
    fn drag_host_clamping_prevents_expanded_card_from_leaving_monitor_top() {
        let [wx, wy] = clamp_drag_host_pos(
            -300,
            -220,
            [28, 10, 618, 340],
            [0, 0, 1920, 1080],
        );
        assert!(wx + 28 >= 4, "pill left must stay on screen: {}", wx + 28);
        assert!(wy + 10 >= 4, "pill top must stay on screen: {}", wy + 10);
    }

    #[test]
    fn step_deadline_scheduler_under_input_flood_never_starves_or_bursts() {
        let period = 41_667_i64; // ~240 Hz in 100ns units
        let mut next_qpc = period;
        let mut fired = 0u32;
        // Simulate 1000 Hz mouse-move wakeups (every 10_000 ticks = 1 ms) for 25 ms
        for ms in 1..=25 {
            let now = ms * 10_000;
            let (due, updated_next) = advance_deadline(now, next_qpc, period);
            if due {
                fired += 1;
                next_qpc = updated_next;
            }
        }
        assert!(
            (5..=6).contains(&fired),
            "25 ms at 240 Hz under 1000 Hz input flood must fire 5-6 frames, got {fired}"
        );

        // After a 60 ms stall, scheduler snaps to now + period instead of catch-up burst
        let stalled_now = 1_000_000_i64;
        let (due, after_stall) = advance_deadline(stalled_now, period, period);
        assert!(due);
        assert_eq!(after_stall, stalled_now + period);
    }

    #[test]
    fn refresh_hz_fallback_handles_virtual_and_high_rates() {
        assert_eq!(sanitize_reported_refresh_hz(0), 60);
        assert_eq!(sanitize_reported_refresh_hz(1), 60);
        assert_eq!(sanitize_reported_refresh_hz(144), 144);
        assert_eq!(sanitize_reported_refresh_hz(240), 240);
        assert_eq!(sanitize_reported_refresh_hz(360), 360);
        assert_eq!(refresh_hz_to_period_100ns(240), 41_667);
    }
}
