use crate::config::UiLanguage;
use crate::i18n::tr;
use crate::platform::WM_APP_TRAY;
use crate::platform::monitors::MonitorInfo;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, HICON, IDI_APPLICATION, LoadIconW,
    MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, PostMessageW, SetForegroundWindow,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, TrackPopupMenuEx, WM_NULL,
};
use windows::core::{HSTRING, PCWSTR};

pub const CMD_TOGGLE_HIDE: u32 = 1001;
pub const CMD_TOGGLE_EXPAND: u32 = 1002;
pub const CMD_TOGGLE_CLOCK: u32 = 1003;
pub const CMD_TOGGLE_AUTOSTART: u32 = 1004;
pub const CMD_EXIT: u32 = 1005;
pub const CMD_SCREENSHOT: u32 = 1006;
pub const CMD_TOGGLE_LOCK: u32 = 1007;
pub const CMD_RESET_POS: u32 = 1008;
pub const CMD_TOGGLE_GAMEMODE: u32 = 1009;
pub const CMD_TOGGLE_SNOWFALL: u32 = 1010;
pub const CMD_TOGGLE_LANGUAGE: u32 = 1011;
pub const CMD_TOGGLE_CLOCK_CYCLE: u32 = 1012;
pub const CMD_MONITOR_BASE: u32 = 1100;

pub fn build_tray_tooltip(user_hidden: bool, monitor: Option<&MonitorInfo>, lang: UiLanguage) -> String {
    let s = tr(lang);
    let state = if user_hidden { s.tray_hidden } else { s.tray_active };
    let mon = monitor.map(|m| m.device_name.as_str()).unwrap_or(s.tray_primary);
    format!("Light Island — {} ({})", state, mon)
}

fn fill_tip(buf: &mut [u16; 128], text: &str) {
    buf.fill(0);
    for (i, ch) in text.encode_utf16().take(127).enumerate() {
        buf[i] = ch;
    }
}

pub fn load_app_icon() -> HICON {
    unsafe {
        if let Ok(hmod) = GetModuleHandleW(None)
            && let Ok(icon) = LoadIconW(Some(hmod.into()), PCWSTR(std::ptr::without_provenance::<u16>(1)))
            && !icon.is_invalid()
        {
            return icon;
        }
        LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
    }
}

fn make_notify_data(hwnd: HWND, flags: windows::Win32::UI::Shell::NOTIFY_ICON_DATA_FLAGS, tooltip: Option<&str>) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: flags,
        uCallbackMessage: WM_APP_TRAY,
        hIcon: load_app_icon(),
        ..Default::default()
    };
    if let Some(tip) = tooltip {
        fill_tip(&mut nid.szTip, tip);
    }
    nid
}

pub struct TrayIcon {
    hwnd: HWND,
    added: bool,
}

impl TrayIcon {
    pub fn add(hwnd: HWND, tooltip: &str) -> Self {
        let nid = make_notify_data(hwnd, NIF_MESSAGE | NIF_ICON | NIF_TIP, Some(tooltip));
        let added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
        Self { hwnd, added }
    }

    pub fn recreate(&mut self, tooltip: &str) {
        self.remove();
        let nid = make_notify_data(self.hwnd, NIF_MESSAGE | NIF_ICON | NIF_TIP, Some(tooltip));
        self.added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
    }

    pub fn update_tooltip(&self, tooltip: &str) {
        if !self.added {
            return;
        }
        let nid = make_notify_data(self.hwnd, NIF_TIP, Some(tooltip));
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    pub fn remove(&mut self) {
        if self.added {
            let nid = make_notify_data(self.hwnd, Default::default(), None);
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            self.added = false;
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        self.remove();
    }
}

/// Shows native Win32 context menu at cursor and returns chosen command ID (`0` if cancelled).
#[allow(clippy::too_many_arguments)]
pub fn show_context_menu(
    hwnd: HWND,
    user_hidden: bool,
    expanded: bool,
    idle_show_clock: bool,
    compact_clock_cycle: bool,
    drag_locked: bool,
    auto_hide_fullscreen: bool,
    snowfall_enabled: bool,
    autostart_enabled: bool,
    lang: UiLanguage,
    monitors: &[MonitorInfo],
    active_device: &str,
) -> u32 {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return 0;
        };
        let s = tr(lang);

        let show_lbl = HSTRING::from(if user_hidden { s.tray_show } else { s.tray_hide });
        let exp_lbl = HSTRING::from(if expanded { s.tray_collapse } else { s.tray_expand });
        let shot_lbl = HSTRING::from(s.tray_screenshot);
        let clock_lbl = HSTRING::from(s.tray_idle_clock);
        let cycle_lbl = HSTRING::from(s.tray_clock_cycle);
        let lock_lbl = HSTRING::from(s.tray_lock_pos);
        let reset_lbl = HSTRING::from(s.tray_reset_pos);
        let game_lbl = HSTRING::from(s.tray_fullscreen);
        let snow_lbl = HSTRING::from(s.tray_snowfall);
        let start_lbl = HSTRING::from(s.tray_autostart);
        let lang_lbl = HSTRING::from(s.tray_language);
        let exit_lbl = HSTRING::from(s.tray_exit);

        let _ = AppendMenuW(menu, MF_STRING, CMD_TOGGLE_HIDE as usize, &show_lbl);
        let _ = AppendMenuW(menu, MF_STRING, CMD_TOGGLE_EXPAND as usize, &exp_lbl);
        let _ = AppendMenuW(menu, MF_STRING, CMD_SCREENSHOT as usize, &shot_lbl);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(
            menu,
            MF_STRING | if idle_show_clock { MF_CHECKED } else { MF_UNCHECKED },
            CMD_TOGGLE_CLOCK as usize,
            &clock_lbl,
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING | if compact_clock_cycle { MF_CHECKED } else { MF_UNCHECKED },
            CMD_TOGGLE_CLOCK_CYCLE as usize,
            &cycle_lbl,
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING | if drag_locked { MF_CHECKED } else { MF_UNCHECKED },
            CMD_TOGGLE_LOCK as usize,
            &lock_lbl,
        );
        let _ = AppendMenuW(menu, MF_STRING, CMD_RESET_POS as usize, &reset_lbl);
        let _ = AppendMenuW(
            menu,
            MF_STRING | if auto_hide_fullscreen { MF_CHECKED } else { MF_UNCHECKED },
            CMD_TOGGLE_GAMEMODE as usize,
            &game_lbl,
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING | if snowfall_enabled { MF_CHECKED } else { MF_UNCHECKED },
            CMD_TOGGLE_SNOWFALL as usize,
            &snow_lbl,
        );

        let sub = CreatePopupMenu().ok();
        if let Some(sub_menu) = sub {
            for (idx, m) in monitors.iter().enumerate() {
                let title = HSTRING::from(format!(
                    "{}{} ({}x{} @ {}%)",
                    m.device_name,
                    if m.is_primary { format!(" [{}]", s.tray_primary) } else { String::new() },
                    m.width_px(),
                    m.height_px(),
                    (m.scale() * 100.0).round() as u32
                ));
                let chk = if m.device_name == active_device {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
                let _ = AppendMenuW(
                    sub_menu,
                    MF_STRING | chk,
                    (CMD_MONITOR_BASE as usize) + idx,
                    &title,
                );
            }
            let mon_title = HSTRING::from(s.tray_display_monitor);
            let _ = AppendMenuW(menu, MF_POPUP, sub_menu.0 as usize, &mon_title);
        }

        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, CMD_TOGGLE_LANGUAGE as usize, &lang_lbl);
        let _ = AppendMenuW(
            menu,
            MF_STRING | if autostart_enabled { MF_CHECKED } else { MF_UNCHECKED },
            CMD_TOGGLE_AUTOSTART as usize,
            &start_lbl,
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT as usize, &exit_lbl);

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenuEx(
            menu,
            (TPM_RETURNCMD | TPM_LEFTALIGN | TPM_BOTTOMALIGN).0,
            pt.x,
            pt.y,
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        cmd.0.max(0) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_tooltip_describes_visibility_cleanly() {
        assert!(build_tray_tooltip(false, None, UiLanguage::En).contains("Light Island"));
        assert!(build_tray_tooltip(true, None, UiLanguage::En).contains("Hidden"));
        assert!(build_tray_tooltip(true, None, UiLanguage::Ru).contains("Скрыт"));
    }
}
