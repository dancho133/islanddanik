use crate::config::{AppConfig, app_data_dir, load_config, save_config};
use crate::logging::log_line;
use crate::platform::autostart::{is_autostart_enabled, set_autostart_enabled};
use crate::platform::gamemode::{ForegroundHook, is_fullscreen_active};
use crate::platform::monitors::{MonitorInfo, enable_per_monitor_dpi_v2, enumerate_monitors, select_monitor};
use crate::platform::tray::{
    CMD_EXIT, CMD_MONITOR_BASE, CMD_TOGGLE_AUTOSTART, CMD_TOGGLE_CLOCK, CMD_TOGGLE_EXPAND,
    CMD_TOGGLE_HIDE, TrayIcon, build_tray_tooltip, load_app_icon, show_context_menu,
};
use crate::platform::{SENSOR_BATTERY, SENSOR_GAMEMODE, SENSOR_MEDIA, SENSOR_AUDIO, WM_APP_SENSOR, WM_APP_TRAY};
use crate::sensors::audio::AudioMonitor;
use crate::sensors::battery::BatteryMonitor;
use crate::sensors::media::{MediaCommand, MediaMonitor};
use crate::services::arbiter::{ActivitySnapshot, Arbiter, IslandTab, IslandVisualState};
use crate::services::shelf::{FileShelf, begin_shelf_drag_out, open_shelf_item};
use crate::services::timer::FocusTimer;
use crate::ui::renderer::{
    HOST_H_DIP, HOST_W_DIP, HitTarget, PillLayout, RenderFrameData, Renderer, TOP_MARGIN_DIP,
    compute_pill_layout, hit_test,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRoundRectRgn, DeleteObject, HRGN, RGN_OR, SetWindowRgn,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, RegisterHotKey, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    UnregisterHotKey,
};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, GetMessageW, GetWindowRect, HHOOK, HWND_TOPMOST, KillTimer,
    LoadCursorW, MA_NOACTIVATE, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, PeekMessageW, PostMessageW,
    PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SW_HIDE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOZORDER, SetTimer, SetWindowPos, SetWindowsHookExW, ShowWindow,
    TranslateMessage, UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP, WM_DESTROY, WM_DISPLAYCHANGE,
    WM_DPICHANGED, WM_DROPFILES, WM_HOTKEY, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE,
    WM_MOUSEMOVE, WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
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
static TASKBAR_CREATED_MSG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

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
        let inside = info.pt.x >= l && info.pt.x <= r && info.pt.y >= t && info.pt.y <= b;
        if !inside {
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

/// Converts logical `PillLayout` rectangles into physical pixel `[left, top, right, bottom, corner_diam_px]` tuples for `CreateRoundRectRgn`.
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
    last_rgn: Vec<[i32; 5]>,
    outside_hook: Option<HHOOK>,
    timer_ms: u32,
    battery_poll_tick_ms: u64,
}

impl AppController {
    fn save_cfg(&self) {
        let mut out = self.cfg.clone();
        out.user_hidden = self.arbiter.user_hidden;
        out.shelf_paths = self.shelf.config_paths();
        out.focus_minutes = (self.focus.duration_secs / 60).clamp(1, 180);
        out.monitor_device = Some(self.active_monitor.device_name.clone());
        let _ = save_config(&self.cfg_path, &out);
    }

    fn apply_window_region(&mut self, coords: &[[i32; 5]]) {
        if self.last_rgn == coords {
            return;
        }
        self.last_rgn = coords.to_vec();
        unsafe {
            if coords.is_empty() {
                let empty = CreateRoundRectRgn(0, 0, 1, 1, 1, 1);
                let _ = SetWindowRgn(self.hwnd, Some(empty), false);
                return;
            }
            let r0 = coords[0];
            let acc: HRGN = CreateRoundRectRgn(r0[0], r0[1], r0[2] + 1, r0[3] + 1, r0[4], r0[4]);
            for &rc in &coords[1..] {
                let extra = CreateRoundRectRgn(rc[0], rc[1], rc[2] + 1, rc[3] + 1, rc[4], rc[4]);
                let _ = CombineRgn(Some(acc), Some(acc), Some(extra), RGN_OR);
                let _ = DeleteObject(extra.into());
            }
            // Window owns `acc` after SetWindowRgn succeeds
            if SetWindowRgn(self.hwnd, Some(acc), false) == 0 {
                let _ = DeleteObject(acc.into());
            }
        }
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
                let _ = self.renderer.resize(
                    bounds[2] as u32,
                    bounds[3] as u32,
                    self.active_monitor.dpi,
                );
                self.last_rgn.clear();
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
        let media_snap = self.media.snapshot();
        let audio_snap = self.audio.snapshot();
        let snap = ActivitySnapshot {
            media_active: !media_snap.title.is_empty() || media_snap.is_playing,
            media_playing: media_snap.is_playing,
            focus_phase: Some(self.focus.phase),
            shelf_count: self.shelf.items().len(),
        };

        let _ = self.arbiter.tick(now_ms, dt_secs, snap);
        let visual = self.arbiter.effective_state(now_ms, snap);

        unsafe {
            if visual == IslandVisualState::Hidden {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            } else {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
        }

        if visual == IslandVisualState::Hidden {
            self.sync_outside_click_hook();
            self.update_timer_cadence(visual, false);
            return;
        }

        if now_ms.saturating_sub(self.battery_poll_tick_ms) >= 15_000
            && (self.arbiter.expanded && self.arbiter.active_tab == IslandTab::Devices)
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
        let rgn_coords = build_rgn_coords(&layout, self.active_monitor.scale());
        self.apply_window_region(&rgn_coords);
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
        let _ = self.renderer.render(&frame);
    }

    fn apply_seek_at(&self, x_dip: f32) {
        let seek_x = (HOST_W_DIP - 384.0) * 0.5 + 94.0;
        let seek_w = 272.0;
        let frac = ((x_dip - seek_x) / seek_w).clamp(0.0, 1.0);
        let media = self.media.snapshot();
        if !media.is_live && media.duration_secs > 0 {
            let secs = ((media.duration_secs as f32) * frac).round() as u64;
            self.media.send(MediaCommand::SeekToSecs(secs));
        }
    }

    fn apply_volume_at(&self, x_dip: f32) {
        let vx = (HOST_W_DIP - 384.0) * 0.5 + 194.0;
        let vw = 172.0;
        let scalar = ((x_dip - vx) / vw).clamp(0.0, 1.0);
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
            HitTarget::HideOverlay => {
                self.arbiter.user_hidden = true;
                self.arbiter.collapse();
                self.save_cfg();
                self.tray
                    .update_tooltip(&build_tray_tooltip(true, &[self.active_monitor.clone()]));
            }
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

    fn handle_tray_cmd(&mut self, cmd: u32) {
        if cmd == 0 {
            return;
        }
        if cmd == CMD_TOGGLE_HIDE {
            self.arbiter.user_hidden = !self.arbiter.user_hidden;
            if self.arbiter.user_hidden {
                self.arbiter.collapse();
            }
            self.save_cfg();
            self.tray.update_tooltip(&build_tray_tooltip(
                self.arbiter.user_hidden,
                &[self.active_monitor.clone()],
            ));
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
                self.save_cfg();
                self.refresh_monitors();
            }
        }
        self.render_now();
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA) };
    if ptr == 0 {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let app = unsafe { &mut *(ptr as *mut AppController) };

    let tb_msg = TASKBAR_CREATED_MSG.load(Ordering::Relaxed);
    if tb_msg != 0 && msg == tb_msg {
        app.tray.recreate(&build_tray_tooltip(
            app.arbiter.user_hidden,
            &[app.active_monitor.clone()],
        ));
        return LRESULT(0);
    }

    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_TIMER => {
            if wparam.0 == TIMER_FRAME {
                app.render_now();
            }
            LRESULT(0)
        }
        WM_APP_SENSOR => {
            let sid = wparam.0;
            if sid == SENSOR_GAMEMODE {
                app.refresh_gamemode();
            } else if sid == SENSOR_AUDIO {
                let now_ms = unsafe { GetTickCount64() };
                app.arbiter.on_volume_event(now_ms);
            } else if sid == SENSOR_MEDIA || sid == SENSOR_BATTERY {
                // Re-render smoothly on fresh data
            }
            app.render_now();
            LRESULT(0)
        }
        WM_APP_CLICK_OUTSIDE => {
            if app.arbiter.expanded {
                app.arbiter.collapse();
                app.render_now();
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            if wparam.0 as i32 == HOTKEY_TOGGLE_HIDE {
                app.arbiter.user_hidden = !app.arbiter.user_hidden;
                if app.arbiter.user_hidden {
                    app.arbiter.collapse();
                }
                app.save_cfg();
                app.tray.update_tooltip(&build_tray_tooltip(
                    app.arbiter.user_hidden,
                    &[app.active_monitor.clone()],
                ));
                app.render_now();
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            app.refresh_monitors();
            app.refresh_gamemode();
            app.render_now();
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let now_ms = unsafe { GetTickCount64() };
            if !app.hover_tracking {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    let _ = TrackMouseEvent(&mut tme);
                }
                app.hover_tracking = true;
                app.arbiter.on_pointer_enter(now_ms);
            }
            let (xd, yd) = pointer_dip(lparam, app.active_monitor.scale());
            if let Some((idx, sx, sy)) = app.pressed_shelf_drag
                && ((xd - sx).hypot(yd - sy) >= 6.0)
            {
                app.pressed_shelf_drag = None;
                if let Some(item) = app.shelf.items().get(idx).cloned() {
                    let _ = begin_shelf_drag_out(&item.path);
                }
                return LRESULT(0);
            }
            if app.drag_seek {
                app.apply_seek_at(xd);
            }
            if app.drag_volume {
                app.apply_volume_at(xd);
            }
            let visual = app.arbiter.effective_state(
                now_ms,
                ActivitySnapshot {
                    media_active: !app.media.snapshot().title.is_empty(),
                    media_playing: app.media.snapshot().is_playing,
                    focus_phase: Some(app.focus.phase),
                    shelf_count: app.shelf.items().len(),
                },
            );
            let layout = compute_pill_layout(
                visual,
                app.arbiter.expand_spring.value,
                app.arbiter.split_spring.value,
                HOST_W_DIP,
            );
            let new_hover = hit_test(
                xd,
                yd,
                visual,
                &layout,
                app.arbiter.active_tab,
                app.shelf.items().len(),
            );
            if new_hover != app.hover_target || app.arbiter.hover_since_ms.is_some() {
                app.hover_target = new_hover;
                app.render_now();
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            app.hover_tracking = false;
            app.hover_target = None;
            app.drag_seek = false;
            app.drag_volume = false;
            app.pressed_shelf_drag = None;
            app.arbiter.on_pointer_leave();
            app.render_now();
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let now_ms = unsafe { GetTickCount64() };
            let (xd, yd) = pointer_dip(lparam, app.active_monitor.scale());
            let visual = app.arbiter.effective_state(
                now_ms,
                ActivitySnapshot {
                    media_active: !app.media.snapshot().title.is_empty(),
                    media_playing: app.media.snapshot().is_playing,
                    focus_phase: Some(app.focus.phase),
                    shelf_count: app.shelf.items().len(),
                },
            );
            let layout = compute_pill_layout(
                visual,
                app.arbiter.expand_spring.value,
                app.arbiter.split_spring.value,
                HOST_W_DIP,
            );
            if let Some(target) = hit_test(
                xd,
                yd,
                visual,
                &layout,
                app.arbiter.active_tab,
                app.shelf.items().len(),
            ) {
                match target {
                    HitTarget::SeekBar => app.drag_seek = true,
                    HitTarget::VolumeBar => app.drag_volume = true,
                    HitTarget::ShelfOpen(idx) => app.pressed_shelf_drag = Some((idx, xd, yd)),
                    _ => {}
                }
                if !matches!(target, HitTarget::ShelfOpen(_)) {
                    app.handle_click_target(target, xd, now_ms);
                    app.render_now();
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            app.drag_seek = false;
            app.drag_volume = false;
            if let Some((idx, _, _)) = app.pressed_shelf_drag.take() {
                let now_ms = unsafe { GetTickCount64() };
                app.handle_click_target(HitTarget::ShelfOpen(idx), 0.0, now_ms);
                app.render_now();
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let monitors = app.monitors.clone();
            let cmd = show_context_menu(
                hwnd,
                app.arbiter.user_hidden,
                app.arbiter.expanded,
                app.cfg.idle_show_clock,
                is_autostart_enabled(),
                &monitors,
                &app.active_monitor.device_name,
            );
            app.handle_tray_cmd(cmd);
            LRESULT(0)
        }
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
                            paths.push(PathBuf::from(String::from_utf16_lossy(
                                &buf[..written as usize],
                            )));
                        }
                    }
                }
                DragFinish(hdrop);
                if app.shelf.add_paths(paths) > 0 {
                    app.save_cfg();
                    app.arbiter.user_hidden = false;
                    app.arbiter.expanded = true;
                    app.arbiter.active_tab = IslandTab::Shelf;
                    app.render_now();
                }
            }
            LRESULT(0)
        }
        WM_APP_TRAY => {
            let mouse_msg = (lparam.0 & 0xFFFF) as u32;
            if mouse_msg == WM_RBUTTONUP {
                let monitors = app.monitors.clone();
                let cmd = show_context_menu(
                    hwnd,
                    app.arbiter.user_hidden,
                    app.arbiter.expanded,
                    app.cfg.idle_show_clock,
                    is_autostart_enabled(),
                    &monitors,
                    &app.active_monitor.device_name,
                );
                app.handle_tray_cmd(cmd);
            } else if mouse_msg == WM_LBUTTONUP {
                app.arbiter.user_hidden = !app.arbiter.user_hidden;
                app.save_cfg();
                app.tray.update_tooltip(&build_tray_tooltip(
                    app.arbiter.user_hidden,
                    &[app.active_monitor.clone()],
                ));
                app.render_now();
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = unsafe { UnregisterHotKey(Some(hwnd), HOTKEY_TOGGLE_HIDE) };
            unsafe {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Runs the production Pure Rust DirectComposition overlay event loop until user exit.
pub fn run_overlay_app() -> Result<(), String> {
    enable_per_monitor_dpi_v2();

    let data_dir = app_data_dir();
    let _ = crate::logging::init_logging(&data_dir.join("logs"));
    let cfg_path = data_dir.join("settings.json");
    let cfg = load_config(&cfg_path);

    unsafe {
        // Ensure single instance per Windows desktop session
        let _mutex = windows::Win32::System::Threading::CreateMutexW(
            None,
            false,
            w!("Local\\IslandDanik_SingleInstance"),
        );
        if windows::Win32::Foundation::GetLastError()
            == windows::Win32::Foundation::ERROR_ALREADY_EXISTS
        {
            log_line("INFO", "another instance is already running, exiting");
            return Ok(());
        }

        let _ = OleInitialize(None);
        let hmod = GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW failed: {}", e))?;
        let cls_name = w!("IslandDanikOverlay");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hmod.into(),
            hIcon: load_app_icon(),
            hCursor: LoadCursorW(None, windows::Win32::UI::WindowsAndMessaging::IDC_ARROW)
                .unwrap_or_default(),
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
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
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

        let mut dummy_msg = MSG::default();
        let _ = PeekMessageW(&mut dummy_msg, None, 0, 0, PM_NOREMOVE);

        TASKBAR_CREATED_MSG.store(
            RegisterWindowMessageW(w!("TaskbarCreated")),
            Ordering::Relaxed,
        );
        DragAcceptFiles(hwnd, true);
        let _ = RegisterHotKey(
            Some(hwnd),
            HOTKEY_TOGGLE_HIDE,
            MOD_CONTROL | MOD_ALT,
            b'H' as u32,
        );

        let renderer = Renderer::new(hwnd, bounds[2] as u32, bounds[3] as u32, active_monitor.dpi)?;
        let hwnd_raw = hwnd.0 as isize;
        let arbiter = Arbiter::new(cfg.user_hidden);
        let focus = FocusTimer::new(cfg.focus_minutes);
        let shelf = FileShelf::from_config_paths(&cfg.shelf_paths);
        let media = MediaMonitor::start(hwnd_raw);
        let audio = AudioMonitor::start(hwnd_raw);
        let battery = BatteryMonitor::start(hwnd_raw);
        let tray = TrayIcon::add(hwnd, &build_tray_tooltip(cfg.user_hidden, &[active_monitor.clone()]));
        let fg_hook = ForegroundHook::install(hwnd_raw);

        let app = Box::new(AppController {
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
            last_rgn: Vec::new(),
            outside_hook: None,
            timer_ms: 0,
            battery_poll_tick_ms: 0,
        });

        let app_ptr = Box::into_raw(app);
        windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            app_ptr as isize,
        );

        (&mut *app_ptr).refresh_gamemode();
        (&mut *app_ptr).render_now();
        log_line("INFO", "IslandDanik overlay initialized cleanly");

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            0,
        );
        let mut owned = Box::from_raw(app_ptr);
        if let Some(hhk) = owned.outside_hook.take() {
            let _ = UnhookWindowsHookEx(hhk);
        }
        drop(owned);
        let _ = DestroyWindow(hwnd);
        OleUninitialize();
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
