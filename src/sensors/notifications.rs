use crate::platform::{SENSOR_NOTIFICATION, post_sensor_wake};
use crate::sensors::media::CoverArt;
use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ACTION_MODIFIED, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY,
    FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FILE_NOTIFY_INFORMATION,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadDirectoryChangesW,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::IO::CancelIoEx;
use windows::core::{HSTRING, Interface};

const MAX_SEEN_HASHES: usize = 256;
const MAX_AVATAR_DIM: u32 = 64;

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
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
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
        let Some(gt) = after_tag.find('>') else {
            break;
        };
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
pub fn extract_new_toasts_from_bytes(
    bytes: &[u8],
    seen: &mut VecDeque<u64>,
) -> Vec<ParsedToast> {
    let mut out = Vec::new();
    let text = String::from_utf8_lossy(bytes);
    let mut offset = 0usize;
    while let Some(rel_start) = text[offset..].find("<toast") {
        let abs_start = offset + rel_start;
        let Some(rel_end) = text[abs_start..].find("</toast>") else {
            break;
        };
        let abs_end = abs_start + rel_end + 8;
        let block = &text[abs_start..abs_end];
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

fn read_wal_tail(wal_path: &Path, last_len: &mut u64) -> Vec<u8> {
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
        *last_len = 0;
        return Vec::new();
    }
    // Checkpointed/truncated WAL resets cursor cleanly.
    if len < *last_len {
        *last_len = 0;
    }
    // Overlap by 2048 bytes so <toast> spanning write chunks is still matched cleanly.
    let start = last_len.saturating_sub(2048);
    if file.seek(SeekFrom::Start(start)).is_err() {
        return Vec::new();
    }
    let mut buf = Vec::with_capacity((len - start).min(4 * 1024 * 1024) as usize);
    if file.read_to_end(&mut buf).is_ok() {
        *last_len = len;
        buf
    } else {
        Vec::new()
    }
}

fn load_avatar_wic(wic: &IWICImagingFactory, path_str: &str) -> Option<CoverArt> {
    if path_str.is_empty() || !Path::new(path_str).exists() {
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
        if w == 0 || h == 0 {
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

pub struct NotificationMonitor {
    latest: Arc<Mutex<Option<ToastNotification>>>,
    stop: Arc<AtomicBool>,
    dir_handle: Arc<Mutex<isize>>,
    join: Option<std::thread::JoinHandle<()>>,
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
        let dir_handle = Arc::new(Mutex::new(0isize));

        let latest_bg = Arc::clone(&latest);
        let stop_bg = Arc::clone(&stop);
        let dir_bg = Arc::clone(&dir_handle);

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
                // Seed hashes strictly from the last 16 KB of WAL so startup neither replays old history
                // nor allocates multi-megabyte temporary scan buffers.
                let mut wal_cursor = std::fs::metadata(&wal_path)
                    .map(|m| m.len().saturating_sub(14_336))
                    .unwrap_or(0);
                let init_bytes = read_wal_tail(&wal_path, &mut wal_cursor);
                let _ = extract_new_toasts_from_bytes(&init_bytes, &mut seen);
                drop(init_bytes);

                let wide_dir = HSTRING::from(notif_dir.as_os_str());
                let dir_h = unsafe {
                    CreateFileW(
                        &wide_dir,
                        FILE_LIST_DIRECTORY.0,
                        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                        None,
                        OPEN_EXISTING,
                        FILE_FLAG_BACKUP_SEMANTICS,
                        None,
                    )
                };
                let Ok(dir_h) = dir_h else {
                    return;
                };
                *dir_bg.lock().unwrap_or_else(|e| e.into_inner()) = dir_h.0 as isize;

                let mut buf = vec![0u8; 4096];
                while !stop_bg.load(Ordering::Relaxed) {
                    let mut returned = 0u32;
                    let ok = unsafe {
                        ReadDirectoryChangesW(
                            dir_h,
                            buf.as_mut_ptr() as *mut _,
                            buf.len() as u32,
                            false,
                            FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE,
                            Some(&mut returned),
                            None,
                            None,
                        )
                    };
                    if ok.is_err() || stop_bg.load(Ordering::Relaxed) {
                        break;
                    }

                    let mut touched_wal = false;
                    let mut off = 0usize;
                    while off + std::mem::size_of::<FILE_NOTIFY_INFORMATION>() <= returned as usize {
                        let info = unsafe {
                            &*(buf.as_ptr().add(off) as *const FILE_NOTIFY_INFORMATION)
                        };
                        let name_len = (info.FileNameLength as usize) / 2;
                        let name_ptr = info.FileName.as_ptr();
                        let name = unsafe {
                            String::from_utf16_lossy(std::slice::from_raw_parts(name_ptr, name_len))
                        };
                        if info.Action == FILE_ACTION_MODIFIED
                            && name.eq_ignore_ascii_case("wpndatabase.db-wal")
                        {
                            touched_wal = true;
                        }
                        if info.NextEntryOffset == 0 {
                            break;
                        }
                        off += info.NextEntryOffset as usize;
                    }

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

                *dir_bg.lock().unwrap_or_else(|e| e.into_inner()) = 0;
                unsafe {
                    let _ = CloseHandle(dir_h);
                }
            })
            .ok();

        Self {
            latest,
            stop,
            dir_handle,
            join,
        }
    }

    pub fn latest_snapshot(&self) -> Option<ToastNotification> {
        self.latest.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for NotificationMonitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let raw = *self.dir_handle.lock().unwrap_or_else(|e| e.into_inner());
        if raw != 0 {
            unsafe {
                let _ = CancelIoEx(HANDLE(raw as *mut _), None);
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
}
