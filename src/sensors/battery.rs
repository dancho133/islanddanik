use crate::platform::{SENSOR_BATTERY, post_sensor_wake};
use crate::ui::icons::IconId;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_ALLCLASSES, DIGCF_PRESENT, HDEVINFO, SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList,
    SetupDiEnumDeviceInfo, SetupDiGetClassDevsW, SetupDiGetDeviceInstanceIdW,
    SetupDiGetDevicePropertyW,
};
use windows::Win32::Devices::Properties::{
    DEVPROP_TYPE_BOOLEAN, DEVPROP_TYPE_BYTE, DEVPROP_TYPE_FILETIME, DEVPROP_TYPE_GUID,
    DEVPROP_TYPE_INT32, DEVPROP_TYPE_STRING, DEVPROP_TYPE_UINT32, DEVPROPTYPE,
};
use windows::Win32::Foundation::DEVPROPKEY;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::core::{GUID, w};

/// Exact Windows SetupAPI property key `{104EA319-6EE2-4701-BD47-8DDBF425BBE5}, 2` for Bluetooth battery percentage.
pub const PKEY_BT_BATTERY_GUID_U128: u128 = 0x104EA319_6EE2_4701_BD47_8DDBF425BBE5;
pub const PKEY_BT_BATTERY_PID: u32 = 2;

const PKEY_BT_BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(PKEY_BT_BATTERY_GUID_U128),
    pid: PKEY_BT_BATTERY_PID,
};
const PKEY_BT_BATTERY_TIMESTAMP: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(PKEY_BT_BATTERY_GUID_U128),
    pid: 7,
};
const DEVPKEY_CONTAINER_ID: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c),
    pid: 2,
};
const DEVPKEY_FRIENDLY_NAME: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};
const DEVPKEY_DEVICE_DESC: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 2,
};
const DEVPKEY_DEVICE_IS_CONNECTED: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29),
    pid: 15,
};
const DEVPKEY_BT_DEVICE_ADDRESS: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x2bd67d8b_8beb_48d5_87e0_6cda3428040a),
    pid: 1,
};
const PKEY_BT_ASSOC_ID: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x3b2ce006_5e61_4fde_bab8_9b8aac9b26df),
    pid: 8,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    AirPods,
    Headphones,
    Mouse,
    Keyboard,
    Gamepad,
    Display,
}

impl DeviceKind {
    pub fn icon(self) -> IconId {
        match self {
            DeviceKind::AirPods => IconId::AirPods,
            DeviceKind::Headphones => IconId::Headphones,
            DeviceKind::Mouse => IconId::Mouse,
            DeviceKind::Keyboard => IconId::Keyboard,
            DeviceKind::Gamepad => IconId::Gamepad,
            DeviceKind::Display => IconId::Display,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceBattery {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub percent: u8,
}

#[derive(Debug, Clone)]
pub struct RawBtBattery {
    pub container_id: String,
    pub raw_name: String,
    pub percent: u8,
    pub timestamp_100ns: u64,
    pub connected: bool,
}

/// Parses a 48-bit Bluetooth MAC address from `DEVPKEY_Bluetooth_DeviceAddress`,
/// `{3b2ce006...}[8]` association strings, or `BTHENUM` PnP instance IDs.
pub fn parse_bt_mac_from_str(s: &str) -> Option<u64> {
    let trimmed = s.trim();
    if trimmed.len() == 12 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        return u64::from_str_radix(trimmed, 16).ok();
    }
    if let Some((_, rhs)) = trimmed.rsplit_once('-')
        && rhs.chars().all(|c| c.is_ascii_hexdigit() || c == ':')
    {
        let hex: String = rhs.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        if hex.len() == 12 {
            return u64::from_str_radix(&hex, 16).ok();
        }
    }
    for prefix in ["BLUETOOTHDEVICE_", "DEV_"] {
        if let Some(pos) = trimmed.to_ascii_uppercase().find(prefix) {
            let cand: String = trimmed[pos + prefix.len()..]
                .chars()
                .take_while(|c| c.is_ascii_hexdigit())
                .collect();
            if cand.len() == 12
                && let Ok(mac) = u64::from_str_radix(&cand, 16)
            {
                return Some(mac);
            }
        }
    }
    for seg in trimmed.split(['\\', '&', '_']) {
        if seg.len() == 12
            && seg.chars().all(|c| c.is_ascii_hexdigit())
            && let Ok(mac) = u64::from_str_radix(seg, 16)
        {
            return Some(mac);
        }
    }
    None
}

/// Strips noisy Windows Bluetooth profile suffixes so multiple PnP nodes merge cleanly.
pub fn clean_bt_device_name(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    let prefixes_ci = [
        "Hands-Free AG Audio",
        "Hands-Free",
        "Stereo",
        "Avrcp Transport",
        "A2DP SNK",
        "A2DP SRC",
        "A2DP",
        "AG Audio",
        "HFP",
        "LE",
    ];
    loop {
        let lower = s.to_ascii_lowercase();
        let mut trimmed = false;
        for pat in prefixes_ci {
            let pat_l = pat.to_ascii_lowercase();
            if lower.ends_with(&pat_l) {
                let cut = s.len() - pat.len();
                let boundary_ok = cut > 0
                    && s[..cut]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_whitespace() || matches!(c, '-' | '_' | '|' | ':' | '(' | '/'));
                if boundary_ok {
                    let before = s[..cut].trim_end_matches(|c: char| c.is_whitespace() || c == '-' || c == '_');
                    if !before.is_empty() {
                        s = before.to_string();
                        trimmed = true;
                        break;
                    }
                }
            }
        }
        if !trimmed {
            break;
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Classifies a cleaned wireless device name into an Apple SF Hierarchical device icon category.
pub fn classify_device_kind(name: &str) -> DeviceKind {
    let l = name.to_ascii_lowercase();
    if l.contains("airpods") || l.contains("buds") || l.contains("earbud") || l.contains("tws") || l.contains("pods") {
        DeviceKind::AirPods
    } else if l.contains("mouse") || l.contains("mx master") || l.contains("mx anywhere") || l.contains("viper") || l.contains("deathadder") || l.contains("g pro") || l.contains("superlight") {
        DeviceKind::Mouse
    } else if l.contains("keyboard") || l.contains("keychron") || l.contains("клавиатур") {
        DeviceKind::Keyboard
    } else if l.contains("controller") || l.contains("gamepad") || l.contains("xbox") || l.contains("dualsense") || l.contains("dualshock") || l.contains("8bitdo") {
        DeviceKind::Gamepad
    } else if l.contains("display") || l.contains("monitor") || l.contains("pen") {
        DeviceKind::Display
    } else {
        DeviceKind::Headphones
    }
}

/// Deduplicates connected SetupAPI Bluetooth battery nodes by `container_id`, selecting the newest timestamp.
pub fn deduplicate_bt_devices(raw: Vec<RawBtBattery>) -> Vec<DeviceBattery> {
    let mut order: Vec<String> = Vec::new();
    let mut map: HashMap<String, (DeviceBattery, u64)> = HashMap::new();

    for item in raw {
        if !item.connected {
            continue;
        }
        let cleaned = clean_bt_device_name(&item.raw_name);
        if cleaned.is_empty() {
            continue;
        }
        let pct = item.percent.min(100);
        let key = if !item.container_id.trim().is_empty() {
            item.container_id.trim().to_ascii_lowercase()
        } else {
            cleaned.to_ascii_lowercase()
        };

        if let Some((existing, best_ts)) = map.get_mut(&key) {
            if item.timestamp_100ns >= *best_ts {
                existing.percent = pct;
                *best_ts = item.timestamp_100ns;
            }
            let raw_lower = item.raw_name.to_ascii_lowercase();
            let incoming_generic = is_generic_bt_label(&cleaned)
                || raw_lower.contains("audiogateway")
                || raw_lower.contains("peripheral device");
            let existing_generic = is_generic_bt_label(&existing.name);
            if !incoming_generic
                && (existing_generic
                    || (!raw_lower.contains("hands-free") && cleaned.len() > existing.name.len()))
            {
                existing.name = cleaned;
                existing.kind = classify_device_kind(&existing.name);
            }
        } else {
            let kind = classify_device_kind(&cleaned);
            order.push(key.clone());
            map.insert(
                key.clone(),
                (
                    DeviceBattery {
                        id: key,
                        name: cleaned,
                        kind,
                        percent: pct,
                    },
                    item.timestamp_100ns,
                ),
            );
        }
    }

    order.into_iter().filter_map(|k| map.remove(&k).map(|(d, _)| d)).collect()
}

pub fn xinput_level_to_percent(level: u8) -> u8 {
    match level {
        0 => 5,
        1 => 35,
        2 => 65,
        _ => 100,
    }
}

#[repr(C)]
#[derive(Default)]
struct XInputBatteryInformation {
    battery_type: u8,
    battery_level: u8,
}

type FnXInputGetBatteryInfo = unsafe extern "system" fn(u32, u8, *mut XInputBatteryInformation) -> u32;

static XINPUT_FN: OnceLock<Option<FnXInputGetBatteryInfo>> = OnceLock::new();

fn get_xinput_battery_fn() -> Option<FnXInputGetBatteryInfo> {
    *XINPUT_FN.get_or_init(|| unsafe {
        for dll in [w!("xinput1_4.dll"), w!("xinput1_3.dll"), w!("xinput9_1_0.dll")] {
            if let Ok(module) = LoadLibraryW(dll)
                && !module.is_invalid()
                && let Some(sym) = GetProcAddress(module, windows::core::s!("XInputGetBatteryInformation"))
            {
                let func: FnXInputGetBatteryInfo = std::mem::transmute(sym);
                return Some(func);
            }
        }
        None
    })
}

unsafe fn read_devprop_string(hdev: HDEVINFO, dev: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<String> {
    let mut ptype = DEVPROPTYPE::default();
    let mut req: u32 = 0;
    let _ = unsafe { SetupDiGetDevicePropertyW(hdev, dev, key, &mut ptype, None, Some(&mut req), 0) };
    if !(2..=4096).contains(&req) {
        return None;
    }
    let mut buf = vec![0u8; req as usize];
    if unsafe {
        SetupDiGetDevicePropertyW(hdev, dev, key, &mut ptype, Some(&mut buf), None, 0)
    }
    .is_err()
        || ptype != DEVPROP_TYPE_STRING
    {
        return None;
    }
    let utf16: Vec<u16> = buf
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .take_while(|&ch| ch != 0)
        .collect();
    let s = String::from_utf16_lossy(&utf16);
    if s.trim().is_empty() { None } else { Some(s) }
}

unsafe fn read_devprop_container(hdev: HDEVINFO, dev: &SP_DEVINFO_DATA) -> String {
    let mut ptype = DEVPROPTYPE::default();
    let mut buf = [0u8; 16];
    if unsafe {
        SetupDiGetDevicePropertyW(hdev, dev, &DEVPKEY_CONTAINER_ID, &mut ptype, Some(&mut buf), None, 0)
    }
    .is_ok()
        && ptype == DEVPROP_TYPE_GUID
    {
        return buf.iter().map(|b| format!("{:02x}", b)).collect();
    }
    String::new()
}

#[repr(C)]
#[derive(Clone, Copy)]
struct BtSystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct BluetoothDeviceSearchParams {
    dw_size: u32,
    f_return_authenticated: i32,
    f_return_remembered: i32,
    f_return_unknown: i32,
    f_return_connected: i32,
    f_issue_inquiry: i32,
    c_timeout_multiplier: u8,
    h_radio: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct BluetoothDeviceInfo {
    dw_size: u32,
    address: u64,
    ul_class_of_device: u32,
    f_connected: i32,
    f_remembered: i32,
    f_authenticated: i32,
    st_last_seen: BtSystemTime,
    st_last_used: BtSystemTime,
    sz_name: [u16; 248],
}

type FnBtFindFirst =
    unsafe extern "system" fn(*const BluetoothDeviceSearchParams, *mut BluetoothDeviceInfo) -> *mut c_void;
type FnBtFindNext = unsafe extern "system" fn(*mut c_void, *mut BluetoothDeviceInfo) -> i32;
type FnBtFindClose = unsafe extern "system" fn(*mut c_void) -> i32;

struct BtApiFns {
    find_first: FnBtFindFirst,
    find_next: FnBtFindNext,
    find_close: FnBtFindClose,
}

static BT_API_FNS: OnceLock<Option<BtApiFns>> = OnceLock::new();

fn get_bt_api_fns() -> Option<&'static BtApiFns> {
    BT_API_FNS
        .get_or_init(|| unsafe {
            for dll in [w!("BluetoothAPIs.dll"), w!("bthprops.cpl")] {
                if let Ok(module) = LoadLibraryW(dll)
                    && !module.is_invalid()
                    && let Some(s1) = GetProcAddress(module, windows::core::s!("BluetoothFindFirstDevice"))
                    && let Some(s2) = GetProcAddress(module, windows::core::s!("BluetoothFindNextDevice"))
                    && let Some(s3) = GetProcAddress(module, windows::core::s!("BluetoothFindDeviceClose"))
                {
                    return Some(BtApiFns {
                        find_first: std::mem::transmute::<unsafe extern "system" fn() -> isize, FnBtFindFirst>(s1),
                        find_next: std::mem::transmute::<unsafe extern "system" fn() -> isize, FnBtFindNext>(s2),
                        find_close: std::mem::transmute::<unsafe extern "system" fn() -> isize, FnBtFindClose>(s3),
                    });
                }
            }
            None
        })
        .as_ref()
}

fn query_connected_bt_macs() -> HashMap<u64, String> {
    let mut connected = HashMap::new();
    let Some(api) = get_bt_api_fns() else {
        return connected;
    };
    let params = BluetoothDeviceSearchParams {
        dw_size: size_of::<BluetoothDeviceSearchParams>() as u32,
        f_return_authenticated: 1,
        f_return_remembered: 1,
        f_return_unknown: 0,
        f_return_connected: 1,
        f_issue_inquiry: 0,
        c_timeout_multiplier: 0,
        h_radio: std::ptr::null_mut(),
    };
    let mut info: BluetoothDeviceInfo = unsafe { std::mem::zeroed() };
    info.dw_size = size_of::<BluetoothDeviceInfo>() as u32;
    let handle = unsafe { (api.find_first)(&params, &mut info) };
    if handle.is_null() {
        return connected;
    }
    loop {
        if info.f_connected != 0 && info.address != 0 {
            let end = info
                .sz_name
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.sz_name.len());
            let name = String::from_utf16_lossy(&info.sz_name[..end]).trim().to_string();
            connected.insert(info.address, name);
        }
        if unsafe { (api.find_next)(handle, &mut info) } == 0 {
            break;
        }
    }
    unsafe {
        let _ = (api.find_close)(handle);
    }
    connected
}

unsafe fn read_devprop_bool(hdev: HDEVINFO, dev: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<bool> {
    let mut ptype = DEVPROPTYPE::default();
    let mut buf = [0u8; 4];
    let mut req: u32 = 0;
    if unsafe {
        SetupDiGetDevicePropertyW(hdev, dev, key, &mut ptype, Some(&mut buf), Some(&mut req), 0)
    }
    .is_ok()
        && ptype == DEVPROP_TYPE_BOOLEAN
        && req >= 1
    {
        return Some(buf[0] != 0);
    }
    None
}

unsafe fn read_devprop_filetime(hdev: HDEVINFO, dev: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<u64> {
    let mut ptype = DEVPROPTYPE::default();
    let mut buf = [0u8; 8];
    let mut req: u32 = 0;
    if unsafe {
        SetupDiGetDevicePropertyW(hdev, dev, key, &mut ptype, Some(&mut buf), Some(&mut req), 0)
    }
    .is_ok()
        && ptype == DEVPROP_TYPE_FILETIME
        && req == 8
    {
        return Some(u64::from_le_bytes(buf));
    }
    None
}

unsafe fn read_dev_instance_id(hdev: HDEVINFO, dev: &SP_DEVINFO_DATA) -> Option<String> {
    let mut req: u32 = 0;
    let _ = unsafe { SetupDiGetDeviceInstanceIdW(hdev, dev, None, Some(&mut req)) };
    if !(2..=2048).contains(&req) {
        return None;
    }
    let mut buf = vec![0u16; req as usize];
    if unsafe { SetupDiGetDeviceInstanceIdW(hdev, dev, Some(&mut buf), None) }.is_err() {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}

unsafe fn read_devprop_battery(hdev: HDEVINFO, dev: &SP_DEVINFO_DATA) -> Option<u8> {
    let mut ptype = DEVPROPTYPE::default();
    let mut buf = [0u8; 4];
    let mut req: u32 = 0;
    if unsafe {
        SetupDiGetDevicePropertyW(
            hdev,
            dev,
            &PKEY_BT_BATTERY,
            &mut ptype,
            Some(&mut buf),
            Some(&mut req),
            0,
        )
    }
    .is_ok()
        && req >= 1
    {
        if ptype == DEVPROP_TYPE_BYTE && buf[0] <= 100 {
            return Some(buf[0]);
        }
        if ptype == DEVPROP_TYPE_INT32 && req == 4 {
            let val = i32::from_le_bytes(buf);
            if (0..=100).contains(&val) {
                return Some(val as u8);
            }
        } else if ptype == DEVPROP_TYPE_UINT32 && req == 4 {
            let val = u32::from_le_bytes(buf);
            if val <= 100 {
                return Some(val as u8);
            }
        }
    }
    None
}

fn is_generic_bt_label(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l == "bluetooth device"
        || l.contains("bluetooth peripheral")
        || l.contains("audiogateway")
        || l.contains("hands-free audio")
}

/// Scans connected Bluetooth PnP battery properties (`SetupDiGetDevicePropertyW` + `BluetoothFindFirstDevice`) and wireless XInput gamepads.
pub fn poll_wireless_batteries() -> Vec<DeviceBattery> {
    let connected_macs = query_connected_bt_macs();
    let mut raw_bt: Vec<RawBtBattery> = Vec::new();
    unsafe {
        for (enumerator, is_ble) in [
            (w!("BTHENUM"), false),
            (w!("BTHLE"), true),
            (w!("BTHLEDevice"), true),
            (w!("BTHHFENUM"), false),
        ] {
            if let Ok(hdev) = SetupDiGetClassDevsW(None, enumerator, None, DIGCF_PRESENT | DIGCF_ALLCLASSES) {
                let mut idx = 0u32;
                loop {
                    let mut dev = SP_DEVINFO_DATA {
                        cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
                        ..Default::default()
                    };
                    if SetupDiEnumDeviceInfo(hdev, idx, &mut dev).is_err() {
                        break;
                    }
                    idx += 1;

                    let Some(pct) = read_devprop_battery(hdev, &dev) else {
                        continue;
                    };
                    let mac = read_devprop_string(hdev, &dev, &DEVPKEY_BT_DEVICE_ADDRESS)
                        .and_then(|s| parse_bt_mac_from_str(&s))
                        .or_else(|| {
                            read_devprop_string(hdev, &dev, &PKEY_BT_ASSOC_ID)
                                .and_then(|s| parse_bt_mac_from_str(&s))
                        })
                        .or_else(|| {
                            read_dev_instance_id(hdev, &dev).and_then(|s| parse_bt_mac_from_str(&s))
                        });
                    let prop_connected = read_devprop_bool(hdev, &dev, &DEVPKEY_DEVICE_IS_CONNECTED);
                    let is_connected = match mac {
                        Some(m) => {
                            if connected_macs.contains_key(&m) {
                                true
                            } else if is_ble {
                                prop_connected == Some(true)
                            } else {
                                false
                            }
                        }
                        None => prop_connected == Some(true),
                    };
                    if !is_connected {
                        continue;
                    }

                    let ts = read_devprop_filetime(hdev, &dev, &PKEY_BT_BATTERY_TIMESTAMP).unwrap_or(0);
                    let pnp_name = read_devprop_string(hdev, &dev, &DEVPKEY_FRIENDLY_NAME)
                        .or_else(|| read_devprop_string(hdev, &dev, &DEVPKEY_DEVICE_DESC))
                        .unwrap_or_else(|| "Bluetooth Device".to_string());
                    let bt_name = mac
                        .and_then(|m| connected_macs.get(&m))
                        .filter(|s| !s.is_empty());
                    let name = match bt_name {
                        Some(real_name) if is_generic_bt_label(&pnp_name) => real_name.clone(),
                        _ => pnp_name,
                    };
                    let container_id = read_devprop_container(hdev, &dev);
                    raw_bt.push(RawBtBattery {
                        container_id,
                        raw_name: name,
                        percent: pct,
                        timestamp_100ns: ts,
                        connected: true,
                    });
                }
                let _ = SetupDiDestroyDeviceInfoList(hdev);
            }
        }
    }

    let mut out = deduplicate_bt_devices(raw_bt);

    if let Some(xinput_fn) = get_xinput_battery_fn() {
        for user_idx in 0..4u32 {
            let mut info = XInputBatteryInformation::default();
            // BATTERY_DEVTYPE_GAMEPAD = 0x00; wireless battery types are Alkaline (2) or NiMH (3)
            let rc = unsafe { xinput_fn(user_idx, 0, &mut info) };
            if rc == 0 && matches!(info.battery_type, 2 | 3) {
                out.push(DeviceBattery {
                    id: format!("xinput-{}", user_idx),
                    name: format!("Xbox Controller #{}", user_idx + 1),
                    kind: DeviceKind::Gamepad,
                    percent: xinput_level_to_percent(info.battery_level),
                });
            }
        }
    }

    out
}

pub struct BatteryMonitor {
    state: Arc<Mutex<Vec<DeviceBattery>>>,
    tx: mpsc::Sender<bool>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl BatteryMonitor {
    pub fn start(hwnd_raw: isize) -> Self {
        let state = Arc::new(Mutex::new(Vec::new()));
        let state_bg = Arc::clone(&state);
        let (tx, rx) = mpsc::channel::<bool>();

        let join = std::thread::Builder::new()
            .name("battery-sensor".into())
            .spawn(move || {
                let do_scan = || {
                    let fresh = poll_wireless_batteries();
                    let changed = {
                        let mut g = state_bg.lock().unwrap_or_else(|e| e.into_inner());
                        if *g != fresh {
                            *g = fresh;
                            true
                        } else {
                            false
                        }
                    };
                    if changed {
                        post_sensor_wake(hwnd_raw, SENSOR_BATTERY);
                    }
                };
                do_scan();
                while let Ok(keep_going) = rx.recv() {
                    if !keep_going {
                        break;
                    }
                    do_scan();
                }
            })
            .ok();

        Self { state, tx, join }
    }

    pub fn snapshot(&self) -> Vec<DeviceBattery> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn trigger_refresh(&self) {
        let _ = self.tx.send(true);
    }
}

impl Drop for BatteryMonitor {
    fn drop(&mut self) {
        let _ = self.tx.send(false);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkey_bluetooth_battery_matches_exact_windows_guid() {
        assert_eq!(PKEY_BT_BATTERY_GUID_U128, 0x104EA319_6EE2_4701_BD47_8DDBF425BBE5);
        assert_eq!(PKEY_BT_BATTERY_PID, 2);
    }

    #[test]
    fn cleans_bluetooth_suffixes_and_dedups_by_container_id() {
        let items = deduplicate_bt_devices(vec![
            RawBtBattery {
                container_id: "cont-1".into(),
                raw_name: "AirPods Pro Hands-Free AG Audio".into(),
                percent: 84,
                timestamp_100ns: 1_000,
                connected: true,
            },
            RawBtBattery {
                container_id: "cont-1".into(),
                raw_name: "AirPods Pro Stereo".into(),
                percent: 85,
                timestamp_100ns: 1_200,
                connected: true,
            },
            RawBtBattery {
                container_id: "cont-2".into(),
                raw_name: "MX Master 3S Avrcp Transport".into(),
                percent: 70,
                timestamp_100ns: 1_000,
                connected: true,
            },
        ]);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "AirPods Pro");
        assert_eq!(items[0].kind, DeviceKind::AirPods);
        assert_eq!(items[0].percent, 85);
        assert_eq!(items[1].name, "MX Master 3S");
        assert_eq!(items[1].kind, DeviceKind::Mouse);
    }

    #[test]
    fn bluetooth_ffi_structs_match_win64_abi_sizes() {
        assert_eq!(size_of::<BluetoothDeviceSearchParams>(), 40);
        assert_eq!(size_of::<BluetoothDeviceInfo>(), 560);
    }

    #[test]
    fn xinput_maps_four_hardware_steps() {
        assert_eq!(xinput_level_to_percent(0), 5);
        assert_eq!(xinput_level_to_percent(1), 35);
        assert_eq!(xinput_level_to_percent(2), 65);
        assert_eq!(xinput_level_to_percent(3), 100);
    }

    #[test]
    fn clean_bt_device_name_preserves_word_boundaries() {
        assert_eq!(clean_bt_device_name("Apple"), "Apple");
        assert_eq!(clean_bt_device_name("Google"), "Google");
        assert_eq!(clean_bt_device_name("AirPods Pro LE"), "AirPods Pro");
        assert_eq!(clean_bt_device_name("JBL Flip-LE"), "JBL Flip");
        assert_eq!(clean_bt_device_name("Sony WH-1000XM5 Stereo"), "Sony WH-1000XM5");
    }

    #[test]
    fn filters_disconnected_devices_and_prefers_newest_timestamp() {
        let items = deduplicate_bt_devices(vec![
            RawBtBattery {
                container_id: "cont-charge".into(),
                raw_name: "CHARGE MINI Hands-Free".into(),
                percent: 10,
                timestamp_100ns: 1_000,
                connected: false,
            },
            RawBtBattery {
                container_id: "cont-lamp".into(),
                raw_name: "NEO MusicLamp Hands-Free".into(),
                percent: 100,
                timestamp_100ns: 2_000,
                connected: false,
            },
            RawBtBattery {
                container_id: "cont-buds".into(),
                raw_name: "Redmi Buds 6 Lite Hands-Free".into(),
                percent: 60,
                timestamp_100ns: 1_000,
                connected: true,
            },
            RawBtBattery {
                container_id: "cont-buds".into(),
                raw_name: "Redmi Buds 6 Lite".into(),
                percent: 50,
                timestamp_100ns: 3_000,
                connected: true,
            },
        ]);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "Redmi Buds 6 Lite");
        assert_eq!(items[0].percent, 50);

        let generic_check = deduplicate_bt_devices(vec![
            RawBtBattery {
                container_id: "cont-air".into(),
                raw_name: "Bluetooth Device".into(),
                percent: 90,
                timestamp_100ns: 1_000,
                connected: true,
            },
            RawBtBattery {
                container_id: "cont-air".into(),
                raw_name: "AirPods".into(),
                percent: 88,
                timestamp_100ns: 2_000,
                connected: true,
            },
        ]);
        assert_eq!(generic_check.len(), 1);
        assert_eq!(generic_check[0].name, "AirPods");
    }

    #[test]
    fn parses_bt_mac_from_pnp_instance_id_and_address_strings() {
        assert_eq!(
            parse_bt_mac_from_str(r"BTHENUM\DEV_948B93B29EB8\7&35A2E243&0&BLUETOOTHDEVICE_948B93B29EB8"),
            Some(0x948B_93B2_9EB8)
        );
        assert_eq!(
            parse_bt_mac_from_str("Bluetooth#Bluetooth70:08:94:51:10:12-94:8b:93:b2:9e:b8"),
            Some(0x948B_93B2_9EB8)
        );
        assert_eq!(
            parse_bt_mac_from_str(r"BTHENUM\{0000111e-0000-1000-8000-00805f9b34fb}_LOCALMFG&005d\7&35a2e243&0&23EBB95E6910_C00000000"),
            Some(0x23EB_B95E_6910)
        );
        assert_eq!(
            parse_bt_mac_from_str("{0000111e-0000-1000-8000-00805f9b34fb}"),
            None
        );
    }
}
