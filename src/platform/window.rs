use crate::config::{AppConfig, app_data_dir, load_config, save_config};
use crate::logging::log_line;
use crate::platform::autostart::{is_autostart_enabled, set_autostart_enabled};
use crate::platform::gamemode::{ForegroundHook, is_fullscreen_active};
use crate::platform::monitors::{MonitorInfo, enable_per_monitor_dpi_v2, enumerate_monitors, select_monitor};
use crate::platform::tray::{
    CMD_EXIT, CMD_MONITOR_BASE, CMD_TOGGLE_AUTOSTART, CMD_TOGGLE_CLOCK, CMD_TOGGLE_EXPAND,
    CMD_TOGGLE_HIDE, TrayIcon, build_tray_tooltip, load_app_icon, show_context_menu,
};
use crate::platform::{SENSOR_AUDIO, SENSOR_BATTERY, SENSOR_GAMEMODE, SENSOR_MEDIA, WM_APP_SENSOR, WM_APP_TRAY};
use crate::sensors::audio::AudioMonitor;
use crate::sensors::battery::BatteryMonitor;
use crate::sensors::media::{MediaCommand, MediaMonitor};
use crate::services::arbiter::{ActivitySnapshot, Arbiter, IslandTab, IslandVisualState};
use crate::services::shelf::{FileShelf, begin_shelf_drag_out, open_shelf_item};
use crate::services::timer::FocusTimer;
use crate::ui::renderer::{
    HOST_H_DIP, HOST_W_DIP, HitTarget, PillLayout, RenderFrameData, Renderer, SEEK_W_DIP,
    SEEK_X_DIP, TOP_MARGIN_DIP, VOL_W_DIP, VOL_X_DIP, compute_pill_layout, hit_test,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI32, AtomicIsize, AtomicU32, Ordering};
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, RegisterHotKey, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    UnregisterHotKey,
};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, GWLP_USERDATA, GetMessageW, GetWindowLongPtrW, GetWindowRect, HHOOK,
    HWND_TOPMOST, IDC_ARROW, KillTimer, LoadCursorW, MA_NOACTIVATE, MSG, MSLLHOOKSTRUCT,
    PM_NOREMOVE, PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SetTimer,
    SetWindowLongPtrW, SetWindowPos, SetWindowsHookExW, ShowWindow, TranslateMessage,
    UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_DROPFILES, WM_HOTKEY, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
    WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::w;

const TIMER_FRAME: usize = 1;
const HOTKEY_TOGGLE_HIDE: i32 = 1;
const WM_APP_CLICK_OUTSIDE: u32 = WM_APP + 10;
const WM_MOUSELEAVE: u32 = 0x02A3;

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

fn format_local_hh_mm() -> String {
    let st = unsafe { GetLocalTime() };
    format!("{:02}:{:02}", st.wHour, st.wMinute)
}

fn pointer_dip(lparam: LPARAM, scale: f32) -> (f32, f32) {
    let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
    let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    (x_px / scale.max(0.5), y_px / scale.max(0.5))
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

struct WindowGuard {
    hwnd: Option<HWND>,
    hotkey_id: Option<i32>,
}
impl Drop for WindowGuard {
    fn drop(&mut self) {
        if let Some(hwnd) = self.hwnd.take() {
            if let Some(hk) = self.hotkey_id.take() {
                unsafe {
                    let _ = UnregisterHotKey(Some(hwnd), hk);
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
    monitors: Vec<MonitorInfo>,
    active_device: String,
}

enum DeferredModal {
    OpenMenu(MenuSnapshot),
    DragShelf(PathBuf),
}

struct AppController {
    hwnd: HWND,
    cfg: AppConfig,
    cfg_path: PathBuf,
    monitors: Vec<MonitorInfo>,
    active_monitor: MonitorInfo,
    win_bounds_px: [i32; 4],
    arbiter: Arbiter,
    focus: FocusTimer,
    shelf: FileShelf,
    media: MediaMonitor,
    audio: AudioMonitor,
    battery: BatteryMonitor,
    tray: TrayIcon,
    _fg_hook: ForegroundHook,
    renderer: Renderer,
    last_tick_ms: u64,
    hover_tracking: bool,
    hover_target: Option<HitTarget>,
    pressed_shelf_drag: Option<(usize, f32, f32)>,
    drag_seek: bool,
    drag_volume: bool,
    outside_hook: Option<HHOOK>,
    timer_ms: u32,
    battery_poll_tick_ms: u64,
    window_shown: bool,
}

impl Drop for AppController {
    fn drop(&mut self) {
        if let Some(hhk) = self.outside_hook.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(hhk);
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

    fn toggle_user_hidden(&mut self) {
        self.arbiter.user_hidden = !self.arbiter.user_hidden;
        if self.arbiter.user_hidden {
            self.arbiter.collapse();
        }
        self.save_cfg();
        self.tray.update_tooltip(&build_tray_tooltip(
            self.arbiter.user_hidden,
            Some(&self.active_monitor),
        ));
    }

    fn activity_snapshot(&self) -> (crate::sensors::media::MediaSnapshot, crate::sensors::audio::AudioSnapshot, ActivitySnapshot) {
        let media_snap = self.media.snapshot();
        let audio_snap = self.audio.snapshot();
        let act = ActivitySnapshot {
            media_active: !media_snap.title.is_empty() || media_snap.is_playing,
            media_playing: media_snap.is_playing,
            focus_phase: Some(self.focus.phase),
            shelf_count: self.shelf.items().len(),
        };
        (media_snap, audio_snap, act)
    }

    fn sync_outside_click_hook(&mut self) {
        let should_hook =
            self.arbiter.expanded && !self.arbiter.user_hidden && !self.arbiter.game_hidden;
        if should_hook {
            let mut wr = RECT::default();
            if unsafe { GetWindowRect(self.hwnd, &mut wr) }.is_ok() {
                let scale = self.active_monitor.scale();
                let exp_layout = compute_pill_layout(IslandVisualState::Expanded, 1.0, 0.0, HOST_W_DIP);
                if let Some(p) = exp_layout.rects.first() {
                    CLICK_HOOK_RECT_L.store(wr.left + (p.left * scale).round() as i32, Ordering::Relaxed);
                    CLICK_HOOK_RECT_T.store(wr.top + (p.top * scale).round() as i32, Ordering::Relaxed);
                    CLICK_HOOK_RECT_R.store(wr.left + (p.right * scale).round() as i32, Ordering::Relaxed);
                    CLICK_HOOK_RECT_B.store(wr.top + (p.bottom * scale).round() as i32, Ordering::Relaxed);
                }
            }
            if self.outside_hook.is_none() {
                CLICK_OUTSIDE_HWND.store(self.hwnd.0 as isize, Ordering::Relaxed);
                if let Ok(hhk) = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(low_level_mouse_proc), None, 0) } {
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

    fn update_timer_cadence(&mut self, visual: IslandVisualState, media_playing: bool) {
        let desired_ms = if visual == IslandVisualState::Hidden {
            0
        } else if self.arbiter.is_animating()
            || self.arbiter.hover_since_ms.is_some()
            || media_playing
            || matches!(visual, IslandVisualState::VolumeHud)
        {
            16
        } else {
            500
        };
        if desired_ms == self.timer_ms {
            return;
        }
        unsafe {
            if self.timer_ms != 0 {
                let _ = KillTimer(Some(self.hwnd), TIMER_FRAME);
            }
            if desired_ms != 0 {
                let _ = SetTimer(Some(self.hwnd), TIMER_FRAME, desired_ms, None);
            }
        }
        self.timer_ms = desired_ms;
    }

    fn refresh_monitors(&mut self) {
        self.monitors = enumerate_monitors();
        if let Some(chosen) = select_monitor(&self.monitors, self.cfg.monitor_device.as_deref()) {
            let new_mon = chosen.clone();
            let bounds = new_mon.overlay_bounds_px(HOST_W_DIP, HOST_H_DIP, TOP_MARGIN_DIP);
            if bounds != self.win_bounds_px || new_mon.dpi != self.active_monitor.dpi {
                self.win_bounds_px = bounds;
                self.active_monitor = new_mon;
                unsafe {
                    let _ = SetWindowPos(
                        self.hwnd,
                        Some(HWND_TOPMOST),
                        bounds[0],
                        bounds[1],
                        bounds[2],
                        bounds[3],
                        SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                }
                if let Err(err) = self.renderer.resize(bounds[2] as u32, bounds[3] as u32, self.active_monitor.dpi) {
                    log_line("WARN", &err);
                }
            }
        }
    }

    fn refresh_gamemode(&mut self) {
        self.arbiter.game_hidden = is_fullscreen_active(&self.active_monitor, self.hwnd);
    }

    fn render_now(&mut self) {
        let now_ms = unsafe { GetTickCount64() };
        let dt_secs = ((now_ms.saturating_sub(self.last_tick_ms)) as f32) * 0.001;
        self.last_tick_ms = now_ms;

        let _ = self.focus.tick(now_ms);
        let (media_snap, audio_snap, snap) = self.activity_snapshot();
        let _ = self.arbiter.tick(now_ms, dt_secs, snap);
        let visual = self.arbiter.effective_state(now_ms, snap);

        let should_show = visual != IslandVisualState::Hidden;
        if should_show != self.window_shown {
            self.window_shown = should_show;
            unsafe {
                let _ = ShowWindow(self.hwnd, if should_show { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }

        if !should_show {
            self.sync_outside_click_hook();
            self.update_timer_cadence(visual, false);
            return;
        }

        if now_ms.saturating_sub(self.battery_poll_tick_ms) >= 15_000
            && self.arbiter.expanded
            && self.arbiter.active_tab == IslandTab::Devices
        {
            self.battery_poll_tick_ms = now_ms;
            self.battery.trigger_refresh();
        }

        let layout = compute_pill_layout(
            visual,
            self.arbiter.expand_spring.value,
            self.arbiter.split_spring.value,
            HOST_W_DIP,
        );
        self.sync_outside_click_hook();
        self.update_timer_cadence(visual, media_snap.is_playing);

        let batteries = self.battery.snapshot();
        let clock = format_local_hh_mm();
        let frame = RenderFrameData {
            visual_state: visual,
            layout: &layout,
            expand_t: self.arbiter.expand_spring.value,
            active_tab: self.arbiter.active_tab,
            idle_show_clock: self.cfg.idle_show_clock,
            clock_hh_mm: &clock,
            media: &media_snap,
            audio: &audio_snap,
            batteries: &batteries,
            focus: &self.focus,
            shelf: self.shelf.items(),
            now_ms,
            hover_target: self.hover_target,
        };
        if let Err(err) = self.renderer.render(&frame, self.win_bounds_px[0], self.win_bounds_px[1]) {
            log_line("ERROR", &format!("render failed (state={:?}): {}", visual, err));
        }
    }

    fn apply_seek_at(&self, x_dip: f32) {
        let frac = ((x_dip - SEEK_X_DIP) / SEEK_W_DIP).clamp(0.0, 1.0);
        let media = self.media.snapshot();
        if !media.is_live && media.duration_secs > 0 {
            let secs = ((media.duration_secs as f32) * frac).round() as u64;
            self.media.send(MediaCommand::SeekToSecs(secs));
        }
    }

    fn apply_volume_at(&self, x_dip: f32) {
        let scalar = ((x_dip - VOL_X_DIP) / VOL_W_DIP).clamp(0.0, 1.0);
        self.audio.set_volume_scalar(scalar);
    }

    fn handle_click_target(&mut self, target: HitTarget, x_dip: f32, now_ms: u64) {
        match target {
            HitTarget::PillBody => {
                if !self.arbiter.expanded {
                    self.arbiter.toggle_expanded();
                    if self.arbiter.active_tab == IslandTab::Devices {
                        self.battery.trigger_refresh();
                    }
                }
            }
            HitTarget::Tab(tab) => {
                self.arbiter.active_tab = tab;
                if tab == IslandTab::Devices {
                    self.battery_poll_tick_ms = now_ms;
                    self.battery.trigger_refresh();
                }
            }
            HitTarget::Collapse => self.arbiter.collapse(),
            HitTarget::HideOverlay => self.toggle_user_hidden(),
            HitTarget::PrevTrack => self.media.send(MediaCommand::Previous),
            HitTarget::PlayPause => self.media.send(MediaCommand::TogglePlayPause),
            HitTarget::NextTrack => self.media.send(MediaCommand::Next),
            HitTarget::SeekBar => self.apply_seek_at(x_dip),
            HitTarget::VolumeMute => self.audio.toggle_mute(),
            HitTarget::VolumeBar => self.apply_volume_at(x_dip),
            HitTarget::RefreshDevices => {
                self.battery_poll_tick_ms = now_ms;
                self.battery.trigger_refresh();
            }
            HitTarget::TimerToggle => self.focus.toggle(now_ms),
            HitTarget::TimerReset => self.focus.reset(),
            HitTarget::TimerPreset(mins) => {
                self.focus.set_minutes(mins);
                self.save_cfg();
            }
            HitTarget::ShelfOpen(idx) => {
                if let Some(item) = self.shelf.items().get(idx) {
                    open_shelf_item(&item.path);
                }
            }
            HitTarget::ShelfRemove(idx) => {
                if self.shelf.remove_at(idx) {
                    self.save_cfg();
                }
            }
            HitTarget::ShelfClear => {
                self.shelf.clear();
                self.save_cfg();
            }
        }
    }

    fn menu_snapshot(&self) -> MenuSnapshot {
        MenuSnapshot {
            user_hidden: self.arbiter.user_hidden,
            expanded: self.arbiter.expanded,
            idle_show_clock: self.cfg.idle_show_clock,
            monitors: self.monitors.clone(),
            active_device: self.active_monitor.device_name.clone(),
        }
    }

    fn handle_tray_cmd(&mut self, cmd: u32) {
        if cmd == 0 {
            return;
        }
        if cmd == CMD_TOGGLE_HIDE {
            self.toggle_user_hidden();
        } else if cmd == CMD_TOGGLE_EXPAND {
            self.arbiter.user_hidden = false;
            self.arbiter.toggle_expanded();
            if self.arbiter.active_tab == IslandTab::Devices {
                self.battery.trigger_refresh();
            }
        } else if cmd == CMD_TOGGLE_CLOCK {
            self.cfg.idle_show_clock = !self.cfg.idle_show_clock;
            self.save_cfg();
        } else if cmd == CMD_TOGGLE_AUTOSTART {
            let next = !is_autostart_enabled();
            if let Err(err) = set_autostart_enabled(next) {
                log_line("WARN", &err);
            }
        } else if cmd == CMD_EXIT {
            unsafe {
                PostQuitMessage(0);
            }
        } else if cmd >= CMD_MONITOR_BASE {
            let idx = (cmd - CMD_MONITOR_BASE) as usize;
            if let Some(m) = self.monitors.get(idx).cloned() {
                self.cfg.monitor_device = Some(m.device_name);
                self.refresh_monitors();
                self.save_cfg();
                self.tray.update_tooltip(&build_tray_tooltip(
                    self.arbiter.user_hidden,
                    Some(&self.active_monitor),
                ));
            }
        }
        self.render_now();
    }

    fn handle_message(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<DeferredModal> {
        match msg {
            WM_TIMER if wparam.0 == TIMER_FRAME => self.render_now(),
            WM_APP_SENSOR => {
                match wparam.0 {
                    SENSOR_GAMEMODE => self.refresh_gamemode(),
                    SENSOR_AUDIO => self.arbiter.on_volume_event(unsafe { GetTickCount64() }),
                    SENSOR_MEDIA | SENSOR_BATTERY => {}
                    _ => {}
                }
                self.render_now();
            }
            WM_APP_CLICK_OUTSIDE => {
                if self.arbiter.expanded {
                    self.arbiter.collapse();
                    self.render_now();
                }
            }
            WM_HOTKEY if wparam.0 as i32 == HOTKEY_TOGGLE_HIDE => {
                self.toggle_user_hidden();
                self.render_now();
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                self.refresh_monitors();
                self.refresh_gamemode();
                self.render_now();
            }
            WM_MOUSEMOVE => {
                let now_ms = unsafe { GetTickCount64() };
                if !self.hover_tracking {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: self.hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    self.hover_tracking = true;
                    self.arbiter.on_pointer_enter(now_ms);
                }
                let (xd, yd) = pointer_dip(lparam, self.active_monitor.scale());
                if let Some((idx, sx, sy)) = self.pressed_shelf_drag
                    && (xd - sx).hypot(yd - sy) >= 6.0
                {
                    self.pressed_shelf_drag = None;
                    if let Some(item) = self.shelf.items().get(idx) {
                        return Some(DeferredModal::DragShelf(item.path.clone()));
                    }
                    return None;
                }
                if self.drag_seek {
                    self.apply_seek_at(xd);
                }
                if self.drag_volume {
                    self.apply_volume_at(xd);
                }
                let (_, _, snap) = self.activity_snapshot();
                let visual = self.arbiter.effective_state(now_ms, snap);
                let layout = compute_pill_layout(visual, self.arbiter.expand_spring.value, self.arbiter.split_spring.value, HOST_W_DIP);
                let new_hover = hit_test(xd, yd, visual, &layout, self.arbiter.active_tab, snap.shelf_count);
                if new_hover != self.hover_target || self.arbiter.hover_since_ms.is_some() {
                    self.hover_target = new_hover;
                    self.render_now();
                }
            }
            WM_MOUSELEAVE => {
                self.hover_tracking = false;
                self.hover_target = None;
                self.drag_seek = false;
                self.drag_volume = false;
                self.pressed_shelf_drag = None;
                self.arbiter.on_pointer_leave();
                self.render_now();
            }
            WM_LBUTTONDOWN => {
                let now_ms = unsafe { GetTickCount64() };
                let (xd, yd) = pointer_dip(lparam, self.active_monitor.scale());
                let (_, _, snap) = self.activity_snapshot();
                let visual = self.arbiter.effective_state(now_ms, snap);
                let layout = compute_pill_layout(visual, self.arbiter.expand_spring.value, self.arbiter.split_spring.value, HOST_W_DIP);
                if let Some(target) = hit_test(xd, yd, visual, &layout, self.arbiter.active_tab, snap.shelf_count) {
                    match target {
                        HitTarget::SeekBar => self.drag_seek = true,
                        HitTarget::VolumeBar => self.drag_volume = true,
                        HitTarget::ShelfOpen(idx) => self.pressed_shelf_drag = Some((idx, xd, yd)),
                        _ => {}
                    }
                    if !matches!(target, HitTarget::ShelfOpen(_)) {
                        self.handle_click_target(target, xd, now_ms);
                        self.render_now();
                    }
                }
            }
            WM_LBUTTONUP => {
                self.drag_seek = false;
                self.drag_volume = false;
                if let Some((idx, _, _)) = self.pressed_shelf_drag.take() {
                    let now_ms = unsafe { GetTickCount64() };
                    self.handle_click_target(HitTarget::ShelfOpen(idx), 0.0, now_ms);
                    self.render_now();
                }
            }
            WM_RBUTTONUP => return Some(DeferredModal::OpenMenu(self.menu_snapshot())),
            WM_DROPFILES => {
                let hdrop = HDROP(wparam.0 as *mut _);
                unsafe {
                    let count = DragQueryFileW(hdrop, u32::MAX, None);
                    let mut paths = Vec::with_capacity(count as usize);
                    for i in 0..count {
                        let needed = DragQueryFileW(hdrop, i, None);
                        if needed > 0 && needed < 32768 {
                            let mut buf = vec![0u16; (needed + 1) as usize];
                            let written = DragQueryFileW(hdrop, i, Some(&mut buf));
                            if written > 0 {
                                paths.push(PathBuf::from(String::from_utf16_lossy(&buf[..written as usize])));
                            }
                        }
                    }
                    DragFinish(hdrop);
                    if self.shelf.add_paths(paths) > 0 {
                        self.save_cfg();
                        self.arbiter.user_hidden = false;
                        self.arbiter.expanded = true;
                        self.arbiter.active_tab = IslandTab::Shelf;
                        self.render_now();
                    }
                }
            }
            WM_APP_TRAY => {
                let mouse_msg = (lparam.0 & 0xFFFF) as u32;
                if mouse_msg == WM_RBUTTONUP {
                    return Some(DeferredModal::OpenMenu(self.menu_snapshot()));
                } else if mouse_msg == WM_LBUTTONUP {
                    self.toggle_user_hidden();
                    self.render_now();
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
            let tip = build_tray_tooltip(app.arbiter.user_hidden, Some(&app.active_monitor));
            app.tray.recreate(&tip);
        }
        return LRESULT(0);
    }

    let modal = {
        let Ok(mut app) = cell.try_borrow_mut() else {
            // Re-entrant nested message during modal TrackPopupMenuEx/DoDragDrop/ShowWindow safely defers to Windows.
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        };
        app.handle_message(msg, wparam, lparam)
    };

    // Execute modal nested Win32 loops strictly OUTSIDE RefCell borrow so re-entrant messages never alias `&mut`.
    match modal {
        Some(DeferredModal::OpenMenu(snap)) => {
            let cmd = show_context_menu(
                hwnd,
                snap.user_hidden,
                snap.expanded,
                snap.idle_show_clock,
                is_autostart_enabled(),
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

    if matches!(
        msg,
        WM_TIMER
            | WM_APP_SENSOR
            | WM_APP_CLICK_OUTSIDE
            | WM_HOTKEY
            | WM_DISPLAYCHANGE
            | WM_DPICHANGED
            | WM_MOUSEMOVE
            | WM_MOUSELEAVE
            | WM_LBUTTONDOWN
            | WM_LBUTTONUP
            | WM_RBUTTONUP
            | WM_DROPFILES
            | WM_APP_TRAY
    ) {
        LRESULT(0)
    } else {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

/// Runs the production Pure Rust Direct2D + UpdateLayeredWindow overlay event loop until user exit.
pub fn run_overlay_app() -> Result<(), String> {
    enable_per_monitor_dpi_v2();

    let data_dir = app_data_dir();
    if let Err(err) = crate::logging::init_logging(&data_dir.join("logs")) {
        eprintln!("IslandDanik logging init failed: {}", err);
    }
    let cfg_path = data_dir.join("settings.json");
    let cfg = load_config(&cfg_path);

    unsafe {
        let raw_mutex = CreateMutexW(None, false, w!("Local\\IslandDanik_SingleInstance"))
            .map_err(|e| format!("CreateMutexW failed: {}", e))?;
        let _mutex_guard = HandleGuard(Some(raw_mutex));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            log_line("INFO", "another instance is already running, exiting");
            return Ok(());
        }

        let _ole_guard = OleGuard(OleInitialize(None).is_ok());
        let hmod = GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW failed: {}", e))?;
        let cls_name = w!("IslandDanikOverlay");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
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
        let bounds = active_monitor.overlay_bounds_px(HOST_W_DIP, HOST_H_DIP, TOP_MARGIN_DIP);

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            cls_name,
            w!("IslandDanik"),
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

        let hotkey_ok = RegisterHotKey(
            Some(hwnd),
            HOTKEY_TOGGLE_HIDE,
            MOD_CONTROL | MOD_ALT,
            b'H' as u32,
        )
        .is_ok();
        let _win_guard = WindowGuard {
            hwnd: Some(hwnd),
            hotkey_id: hotkey_ok.then_some(HOTKEY_TOGGLE_HIDE),
        };

        let mut dummy_msg = MSG::default();
        let _ = PeekMessageW(&mut dummy_msg, None, 0, 0, PM_NOREMOVE);
        TASKBAR_CREATED_MSG.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);
        DragAcceptFiles(hwnd, true);

        let renderer = Renderer::new(hwnd, bounds[2] as u32, bounds[3] as u32, active_monitor.dpi)?;
        let hwnd_raw = hwnd.0 as isize;
        let arbiter = Arbiter::new(cfg.user_hidden);
        let focus = FocusTimer::new(cfg.focus_minutes);
        let shelf = FileShelf::from_config_paths(&cfg.shelf_paths);
        let media = MediaMonitor::start(hwnd_raw);
        let audio = AudioMonitor::start(hwnd_raw);
        let battery = BatteryMonitor::start(hwnd_raw);
        let tray = TrayIcon::add(hwnd, &build_tray_tooltip(cfg.user_hidden, Some(&active_monitor)));
        let fg_hook = ForegroundHook::install(hwnd_raw);

        let app_cell = Box::new(RefCell::new(AppController {
            hwnd,
            cfg,
            cfg_path,
            monitors,
            active_monitor,
            win_bounds_px: bounds,
            arbiter,
            focus,
            shelf,
            media,
            audio,
            battery,
            tray,
            _fg_hook: fg_hook,
            renderer,
            last_tick_ms: GetTickCount64(),
            hover_tracking: false,
            hover_target: None,
            pressed_shelf_drag: None,
            drag_seek: false,
            drag_volume: false,
            outside_hook: None,
            timer_ms: 0,
            battery_poll_tick_ms: 0,
            window_shown: false,
        }));

        let app_ptr = Box::into_raw(app_cell);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, app_ptr as isize);

        {
            let mut app = (*app_ptr).borrow_mut();
            app.refresh_gamemode();
            app.render_now();
        }
        log_line("INFO", "IslandDanik overlay initialized cleanly");

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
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
    use crate::ui::renderer::{HOST_W_DIP, compute_pill_layout};

    #[test]
    fn split_mode_produces_two_disjoint_physical_regions_at_125_dpi() {
        let layout = compute_pill_layout(IslandVisualState::Split, 0.0, 1.0, HOST_W_DIP);
        let rgns = build_rgn_coords(&layout, 1.25);
        assert_eq!(rgns.len(), 2);
        let gap_px = rgns[1][0] - rgns[0][2];
        assert_eq!(gap_px, 15, "12 DIP gap at 1.25x scale must leave 15px click-through gap");
    }
}
