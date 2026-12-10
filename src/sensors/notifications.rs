use crate::platform::{SENSOR_NOTIFICATION, post_sensor_wake};
use crate::sensors::media::CoverArt;
use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{CloseHandle, ERROR_IO_PENDING, HANDLE, WAIT_FAILED, WAIT_OBJECT_0};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ACTION_ADDED, FILE_ACTION_MODIFIED, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_FILE_NAME,
    FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FILE_NOTIFY_INFORMATION,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadDirectoryChangesW,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{
    CreateEventW, INFINITE, ResetEvent, SetEvent, WaitForMultipleObjects,
};
use windows::core::{HRESULT, HSTRING, Interface};

const MAX_SEEN_HASHES: usize = 256;
const MAX_AVATAR_DIM: u32 = 64;
const MAX_WIC_SOURCE_DIM: u32 = 8192;
const MAX_WAL_READ_BYTES: u64 = 4 * 1024 * 1024;
const WAL_HEADER_SIZE: u64 = 32;
const WAL_FRAME_HDR_SIZE: u64 = 24;

#[derive(Debug, Clone, Default)]
pub struct ToastNotification {
    pub title: String,
    pub body: String,
    pub avatar: Option<CoverArt>,
    pub arrived_ms: u64,
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325_u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn decode_xml_entities(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn percent_decode_utf8(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            )
        {
            out.push(((h << 4) | l) as u8);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedToast {
    pub title: String,
    pub body: String,
    pub image_path: Option<String>,
}

/// Parses Windows Toast XML `<toast>...<text>...</text>...</toast>` cleanly without heavy XML crates.
pub fn parse_toast_xml(xml: &str) -> Option<ParsedToast> {
    let mut texts: Vec<String> = Vec::new();
    let mut cursor = xml;
    while let Some(start) = cursor.find("<text") {
        let after_tag = &cursor[start..];
        let next_b = after_tag.as_bytes().get(5).copied();
        if !matches!(next_b, Some(b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n')) {
            cursor = &after_tag[5..];
            continue;
        }
        let Some(gt) = after_tag.find('>') else {
            break;
        };
        if after_tag[..gt].trim_end().ends_with('/') {
            cursor = &after_tag[gt + 1..];
            continue;
        }
        let content_start = &after_tag[gt + 1..];
        let Some(end) = content_start.find("</text>") else {
            break;
        };
        let clean = decode_xml_entities(content_start[..end].trim())
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !clean.is_empty() {
            texts.push(clean);
        }
        cursor = &content_start[end + 7..];
        if texts.len() >= 3 {
            break;
        }
    }
    if texts.is_empty() {
        return None;
    }

    let mut image_path = None;
    let mut img_cur = xml;
    while let Some(pos) = img_cur.find("<image") {
        let rest = &img_cur[pos..];
        let Some(tag_end) = rest.find('>') else {
            break;
        };
        let tag = &rest[..tag_end];
        if let Some(src_pos) = tag.find("src=\"") {
            let val_start = &tag[src_pos + 5..];
            if let Some(q) = val_start.find('"') {
                let raw_src = decode_xml_entities(&val_start[..q]);
                if let Some(stripped) = raw_src.strip_prefix("file:///") {
                    let decoded = percent_decode_utf8(stripped).replace('/', "\\");
                    if !decoded.is_empty() {
                        image_path = Some(decoded);
                        break;
                    }
                }
            }
        }
        img_cur = &rest[tag_end + 1..];
    }

    let title = texts.remove(0);
    let body = if texts.is_empty() {
        String::new()
    } else {
        texts.join(" · ")
    };
    if title.eq_ignore_ascii_case("Light Island") {
        return None;
    }
    Some(ParsedToast {
        title,
        body,
        image_path,
    })
}

/// Scans `bytes` for complete `<toast ...>...</toast>` UTF-8 blocks and returns newly unseen parsed toasts.
fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

pub fn extract_new_toasts_from_bytes(
    bytes: &[u8],
    seen: &mut VecDeque<u64>,
) -> Vec<ParsedToast> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    while let Some(rel_start) = find_subslice(&bytes[offset..], b"<toast") {
        let abs_start = offset + rel_start;
        let Some(rel_end) = find_subslice(&bytes[abs_start..], b"</toast>") else {
            break;
        };
        let abs_end = abs_start + rel_end + 8;
        let block = String::from_utf8_lossy(&bytes[abs_start..abs_end]);
        let block = block.as_ref();
        if let Some(parsed) = parse_toast_xml(block) {
            let key = format!("{}|{}", parsed.title, parsed.body);
            let h = fnv1a_64(key.as_bytes());
            if !seen.contains(&h) {
                if seen.len() >= MAX_SEEN_HASHES {
                    seen.pop_front();
                }
                seen.push_back(h);
                out.push(parsed);
            }
        }
        offset = abs_end;
    }
    out
}

#[derive(Debug, Clone, Default)]
pub struct WalCursor {
    pub offset: u64,
    pub salt: Option<[u8; 8]>,
}

fn active_wal_logical_len(
    file: &mut std::fs::File,
    hdr: &[u8],
    file_len: u64,
    cur_salt: [u8; 8],
) -> u64 {
    if hdr.len() < WAL_HEADER_SIZE as usize
        || (hdr[0..4] != [0x37, 0x7f, 0x06, 0x82] && hdr[0..4] != [0x37, 0x7f, 0x06, 0x83])
    {
        return file_len;
    }
    let page_size = u32::from_be_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]) as u64;
    if !(512..=65_536).contains(&page_size) || !page_size.is_power_of_two() {
        return file_len;
    }
    let frame_stride = WAL_FRAME_HDR_SIZE + page_size;
    if file_len < WAL_HEADER_SIZE + WAL_FRAME_HDR_SIZE {
        return WAL_HEADER_SIZE.min(file_len);
    }
    let max_frames = (file_len - WAL_HEADER_SIZE) / frame_stride;
    if max_frames == 0 {
        return file_len;
    }
    let frame_matches_salt = |f: &mut std::fs::File, idx: u64| -> bool {
        let salt_off = WAL_HEADER_SIZE + idx * frame_stride + 8;
        if salt_off + 8 > file_len || f.seek(SeekFrom::Start(salt_off)).is_err() {
            return false;
        }
        let mut s = [0u8; 8];
        f.read_exact(&mut s).is_ok() && s == cur_salt
    };
    if !frame_matches_salt(file, 0) {
        return WAL_HEADER_SIZE;
    }
    let mut lo = 1u64;
    let mut hi = max_frames;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if frame_matches_salt(file, mid) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    (WAL_HEADER_SIZE + lo * frame_stride).min(file_len)
}

pub fn seed_wal_cursor(wal_path: &Path) -> WalCursor {
    let Ok(mut file) = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0)
        .open(wal_path)
    else {
        return WalCursor::default();
    };
    let Ok(meta) = file.metadata() else {
        return WalCursor::default();
    };
    let len = meta.len();
    if len == 0 {
        return WalCursor::default();
    }
    let mut hdr = [0u8; WAL_HEADER_SIZE as usize];
    let hdr_n = file.read(&mut hdr).unwrap_or(0);
    let (salt, logical_len) = if hdr_n >= 24 {
        let cur_salt: [u8; 8] = hdr[16..24].try_into().unwrap_or([0; 8]);
        let l = if hdr_n == WAL_HEADER_SIZE as usize {
            active_wal_logical_len(&mut file, &hdr, len, cur_salt)
        } else {
            len
        };
        (Some(cur_salt), l)
    } else {
        (None, len)
    };
    WalCursor {
        offset: logical_len.saturating_sub(14_336),
        salt,
    }
}

pub fn read_wal_tail(wal_path: &Path, cursor: &mut WalCursor) -> Vec<u8> {
    let Ok(mut file) = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0)
        .open(wal_path)
    else {
        return Vec::new();
    };
    let Ok(meta) = file.metadata() else {
        return Vec::new();
    };
    let len = meta.len();
    if len == 0 {
        cursor.offset = 0;
        cursor.salt = None;
        return Vec::new();
    }

    let logical_len = if len >= 24 {
        let mut hdr = [0u8; WAL_HEADER_SIZE as usize];
        let hdr_n = file.read(&mut hdr).unwrap_or(0);
        if hdr_n >= 24 {
            let cur_salt: [u8; 8] = hdr[16..24].try_into().unwrap_or([0; 8]);
            if cursor.salt.is_some_and(|prev| prev != cur_salt) {
                // SQLite WAL checkpoint restarted with new salts without shrinking file size.
                cursor.offset = 0;
            }
            cursor.salt = Some(cur_salt);
            if hdr_n == WAL_HEADER_SIZE as usize {
                active_wal_logical_len(&mut file, &hdr, len, cur_salt)
            } else {
                len
            }
        } else {
            len
        }
    } else {
        len
    };

    // Checkpointed/truncated WAL resets cursor cleanly.
    if logical_len < cursor.offset {
        cursor.offset = 0;
    }
    // Overlap by 2048 bytes so <toast> spanning write chunks is still matched cleanly.
    let start = cursor.offset.saturating_sub(2048);
    if start >= logical_len {
        return Vec::new();
    }
    if file.seek(SeekFrom::Start(start)).is_err() {
        return Vec::new();
    }
    let max_bytes = (logical_len - start).min(MAX_WAL_READ_BYTES);
    let mut buf = Vec::with_capacity(max_bytes as usize);
    if file.take(max_bytes).read_to_end(&mut buf).is_ok() {
        cursor.offset = start + (buf.len() as u64);
        buf
    } else {
        Vec::new()
    }
}

fn is_safe_local_avatar_path(path_str: &str) -> bool {
    let b = path_str.as_bytes();
    b.len() >= 3
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && (b[2] == b'\\' || b[2] == b'/')
        && !path_str.starts_with(r"\\")
}

fn load_avatar_wic(wic: &IWICImagingFactory, path_str: &str) -> Option<CoverArt> {
    if !is_safe_local_avatar_path(path_str) {
        return None;
    }
    let meta = std::fs::metadata(path_str).ok()?;
    if meta.len() == 0 || meta.len() > 12 * 1024 * 1024 {
        return None;
    }
    let wide = HSTRING::from(path_str);
    unsafe {
        let decoder = wic
            .CreateDecoderFromFilename(
                &wide,
                None,
                windows::Win32::Foundation::GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 || w > MAX_WIC_SOURCE_DIM || h > MAX_WIC_SOURCE_DIM {
            return None;
        }
        let max_d = w.max(h);
        let (dst_w, dst_h) = if max_d > MAX_AVATAR_DIM {
            let s = (MAX_AVATAR_DIM as f32) / (max_d as f32);
            ((w as f32 * s).round().max(1.0) as u32, (h as f32 * s).round().max(1.0) as u32)
        } else {
            (w, h)
        };
        let src: IWICBitmapSource = if (dst_w, dst_h) != (w, h) {
            let scaler = wic.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(&frame, dst_w, dst_h, WICBitmapInterpolationModeFant)
                .ok()?;
            scaler.cast().ok()?
        } else {
            frame.cast().ok()?
        };
        let conv = wic.CreateFormatConverter().ok()?;
        conv.Initialize(
            &src,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
        let stride = dst_w * 4;
        let mut buf = vec![0u8; (stride * dst_h) as usize];
        conv.CopyPixels(std::ptr::null(), stride, &mut buf).ok()?;
        Some(CoverArt {
            width: dst_w,
            height: dst_h,
            bgra_premul: buf,
        })
    }
}

struct OwnedHandle(HANDLE);
unsafe impl Send for OwnedHandle {}
unsafe impl Sync for OwnedHandle {}
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

pub struct NotificationMonitor {
    latest: Arc<Mutex<Option<ToastNotification>>>,
    stop: Arc<AtomicBool>,
    stop_event: Option<Arc<OwnedHandle>>,
    join: Option<std::thread::JoinHandle<()>>,
}

fn parse_wal_notify_events(buf: &[u32], returned_bytes: usize) -> bool {
    let max_bytes = buf.len().saturating_mul(std::mem::size_of::<u32>());
    let returned = returned_bytes.min(max_bytes);
    if returned == 0 {
        // Buffer overflowed: ReadDirectoryChangesW reports 0 bytes returned -> force WAL re-scan.
        return true;
    }
    let base = buf.as_ptr() as *const u8;
    let hdr_size = std::mem::size_of::<FILE_NOTIFY_INFORMATION>();
    let name_off = std::mem::offset_of!(FILE_NOTIFY_INFORMATION, FileName);
    let mut touched_wal = false;
    let mut off = 0usize;
    while off.checked_add(hdr_size).is_some_and(|end| end <= returned) && off.is_multiple_of(4) {
        let info = unsafe { &*(base.add(off) as *const FILE_NOTIFY_INFORMATION) };
        let name_bytes = info.FileNameLength as usize;
        let Some(name_end) = off.checked_add(name_off).and_then(|s| s.checked_add(name_bytes)) else {
            break;
        };
        if name_end > returned {
            break;
        }
        let name_len = name_bytes / 2;
        let name_ptr = info.FileName.as_ptr();
        let name = unsafe {
            String::from_utf16_lossy(std::slice::from_raw_parts(name_ptr, name_len))
        };
        if matches!(info.Action, FILE_ACTION_MODIFIED | FILE_ACTION_ADDED)
            && name.eq_ignore_ascii_case("wpndatabase.db-wal")
        {
            touched_wal = true;
        }
        if info.NextEntryOffset == 0 {
            break;
        }
        off = match off.checked_add(info.NextEntryOffset as usize) {
            Some(next) if next > off => next,
            _ => break,
        };
    }
    touched_wal
}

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

impl NotificationMonitor {
    pub fn start(hwnd_raw: isize) -> Self {
        let latest = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let stop_event = unsafe { CreateEventW(None, true, false, None) }
            .ok()
            .map(|h| Arc::new(OwnedHandle(h)));

        let latest_bg = Arc::clone(&latest);
        let stop_bg = Arc::clone(&stop);
        let stop_ev_bg = stop_event.as_ref().map(Arc::clone);

        let join = std::thread::Builder::new()
            .name("notif-sensor".into())
            .spawn(move || {
                let _com = ComGuard::init_mta();
                let mut wic: Option<IWICImagingFactory> = None;

                let Some(local) = std::env::var_os("LOCALAPPDATA") else {
                    return;
                };
                let notif_dir = PathBuf::from(local)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Notifications");
                let wal_path = notif_dir.join("wpndatabase.db-wal");
                if !notif_dir.exists() {
                    return;
                }

                let mut seen = VecDeque::with_capacity(MAX_SEEN_HASHES);
                // Seed hashes strictly from the last 16 KB of active WAL frames so startup
                // neither replays old history nor allocates multi-megabyte temporary buffers.
                let mut wal_cursor = seed_wal_cursor(&wal_path);
                let init_bytes = read_wal_tail(&wal_path, &mut wal_cursor);
                let _ = extract_new_toasts_from_bytes(&init_bytes, &mut seen);
                drop(init_bytes);

                let Some(stop_ev) = stop_ev_bg else {
                    return;
                };
                let Ok(io_ev_raw) = (unsafe { CreateEventW(None, true, false, None) }) else {
                    return;
                };
                let io_ev = OwnedHandle(io_ev_raw);

                let wide_dir = HSTRING::from(notif_dir.as_os_str());
                let dir_res = unsafe {
                    CreateFileW(
                        &wide_dir,
                        FILE_LIST_DIRECTORY.0,
                        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                        None,
                        OPEN_EXISTING,
                        FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                        None,
                    )
                };
                let Ok(dir_raw) = dir_res else {
                    return;
                };
                let dir_h = OwnedHandle(dir_raw);

                let mut buf = vec![0u32; 1024];
                let buf_bytes = (buf.len() * std::mem::size_of::<u32>()) as u32;
                let wait_handles = [stop_ev.0, io_ev.0];

                while !stop_bg.load(Ordering::Acquire) {
                    unsafe {
                        let _ = ResetEvent(io_ev.0);
                    }
                    let mut overlapped = OVERLAPPED {
                        hEvent: io_ev.0,
                        ..Default::default()
                    };
                    let issue = unsafe {
                        ReadDirectoryChangesW(
                            dir_h.0,
                            buf.as_mut_ptr() as *mut _,
                            buf_bytes,
                            false,
                            FILE_NOTIFY_CHANGE_FILE_NAME
                                | FILE_NOTIFY_CHANGE_LAST_WRITE
                                | FILE_NOTIFY_CHANGE_SIZE,
                            None,
                            Some(&mut overlapped),
                            None,
                        )
                    };
                    if let Err(err) = issue
                        && err.code() != HRESULT::from_win32(ERROR_IO_PENDING.0)
                    {
                        break;
                    }

                    let wait = unsafe { WaitForMultipleObjects(&wait_handles, false, INFINITE) };
                    if wait == WAIT_OBJECT_0 || wait == WAIT_FAILED || stop_bg.load(Ordering::Acquire) {
                        unsafe {
                            let _ = CancelIoEx(dir_h.0, Some(&overlapped));
                            let mut drained = 0u32;
                            let _ = GetOverlappedResult(dir_h.0, &overlapped, &mut drained, true);
                        }
                        break;
                    }
                    if wait.0 != WAIT_OBJECT_0.0 + 1 {
                        unsafe {
                            let _ = CancelIoEx(dir_h.0, Some(&overlapped));
                            let mut drained = 0u32;
                            let _ = GetOverlappedResult(dir_h.0, &overlapped, &mut drained, true);
                        }
                        break;
                    }

                    let mut returned = 0u32;
                    if unsafe { GetOverlappedResult(dir_h.0, &overlapped, &mut returned, false) }
                        .is_err()
                    {
                        unsafe {
                            let _ = CancelIoEx(dir_h.0, Some(&overlapped));
                            let mut drained = 0u32;
                            let _ = GetOverlappedResult(dir_h.0, &overlapped, &mut drained, true);
                        }
                        break;
                    }
                    if stop_bg.load(Ordering::Acquire) {
                        break;
                    }

                    let touched_wal = parse_wal_notify_events(&buf, returned as usize);

                    if touched_wal {
                        let chunk = read_wal_tail(&wal_path, &mut wal_cursor);
                        let new_toasts = extract_new_toasts_from_bytes(&chunk, &mut seen);
                        if let Some(last) = new_toasts.into_iter().last() {
                            let avatar = last.image_path.as_deref().and_then(|p| {
                                if wic.is_none() {
                                    wic = unsafe {
                                        CoCreateInstance(
                                            &CLSID_WICImagingFactory,
                                            None,
                                            CLSCTX_INPROC_SERVER,
                                        )
                                        .ok()
                                    };
                                }
                                wic.as_ref().and_then(|f| load_avatar_wic(f, p))
                            });
                            let now_ms = unsafe {
                                windows::Win32::System::SystemInformation::GetTickCount64()
                            };
                            *latest_bg.lock().unwrap_or_else(|e| e.into_inner()) =
                                Some(ToastNotification {
                                    title: last.title,
                                    body: last.body,
                                    avatar,
                                    arrived_ms: now_ms,
                                });
                            post_sensor_wake(hwnd_raw, SENSOR_NOTIFICATION);
                        }
                    }
                }
            })
            .ok();

        Self {
            latest,
            stop,
            stop_event,
            join,
        }
    }

    pub fn latest_snapshot(&self) -> Option<ToastNotification> {
        self.latest.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for NotificationMonitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(ref ev) = self.stop_event {
            unsafe {
                let _ = SetEvent(ev.0);
            }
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
    fn parses_zapfast_and_antigravity_toast_xml_cleanly() {
        let zap = r#"<toast><visual><binding template="ToastGeneric"><text>Данчо Айфон &amp; Work</text><text>Photo</text><image placement="appLogoOverride" hint-crop="circle" src="file:///C:/Users/Test/avatar%201.png"/></binding></visual></toast>"#;
        let parsed = parse_toast_xml(zap).expect("zapfast toast should parse");
        assert_eq!(parsed.title, "Данчо Айфон & Work");
        assert_eq!(parsed.body, "Photo");
        assert_eq!(parsed.image_path.as_deref(), Some(r"C:\Users\Test\avatar 1.png"));

        let mut seen = VecDeque::new();
        let wal_chunk = format!("garbage-wal-bytes{}{}", zap, zap);
        let items = extract_new_toasts_from_bytes(wal_chunk.as_bytes(), &mut seen);
        assert_eq!(items.len(), 1, "duplicate B-tree page rewrites in WAL must dedup");
    }

    #[test]
    fn xml_self_closing_text_entities_and_wal_salt_reset_work() {
        assert_eq!(decode_xml_entities("&amp;lt;tag&amp;gt;"), "&lt;tag&gt;");
        let xml = r#"<toast><visual><binding template="ToastGeneric"><text/><text placement="attribution"/><text>Real Title</text><text>Body</text></binding></visual></toast>"#;
        let parsed = parse_toast_xml(xml).expect("self-closing text tags must not swallow subsequent elements");
        assert_eq!(parsed.title, "Real Title");
        assert_eq!(parsed.body, "Body");

        let zero_buf = [0u32; 8];
        assert!(parse_wal_notify_events(&zero_buf, 0), "0-byte overflow must force WAL rescan");

        let mut bad_buf = [0u32; 16];
        bad_buf[0] = 0; // NextEntryOffset
        bad_buf[1] = FILE_ACTION_MODIFIED.0;
        bad_buf[2] = u32::MAX; // overflowed FileNameLength
        assert!(!parse_wal_notify_events(&bad_buf, 64), "truncated FileNameLength must bail cleanly");

        let dir = std::env::temp_dir().join(format!("islanddanik_wal_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let wal = dir.join("test.db-wal");

        let mut raw = vec![0u8; 4096];
        raw[16..24].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        let toast1 = b"<toast><visual><binding><text>First</text></binding></visual></toast>";
        raw[64..64 + toast1.len()].copy_from_slice(toast1);
        std::fs::write(&wal, &raw).unwrap();

        let mut cursor = WalCursor::default();
        let b1 = read_wal_tail(&wal, &mut cursor);
        assert!(!b1.is_empty());
        assert_eq!(cursor.offset, 4096);

        // Simulate WAL checkpoint restart changing salt1/salt2 without shrinking file
        raw.fill(0);
        raw[16..24].copy_from_slice(&[9, 8, 7, 6, 5, 4, 3, 2]);
        let toast2 = b"<toast><visual><binding><text>AfterReset</text></binding></visual></toast>";
        raw[64..64 + toast2.len()].copy_from_slice(toast2);
        std::fs::write(&wal, &raw).unwrap();

        let b2 = read_wal_tail(&wal, &mut cursor);
        let s2 = String::from_utf8_lossy(&b2);
        assert!(s2.contains("AfterReset"), "salt change must reset WAL offset to 0");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
