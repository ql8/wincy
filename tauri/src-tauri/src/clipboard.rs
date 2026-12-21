use std::ffi::c_void;
use std::iter::once;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};

const CF_UNICODETEXT: u32 = 13;
const CF_DIB: u32 = 8;
const CF_DIBV5: u32 = 17;
const CF_HDROP: u32 = 15;
const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;
const MAX_IMAGE_BYTES: usize = 12 * 1024 * 1024;

pub struct Clipboard;

impl Clipboard {
    pub fn open() -> Option<Self> {
        unsafe { OpenClipboard(None).ok()? };
        Some(Self)
    }

    pub fn empty(&self) {
        unsafe {
            let _ = EmptyClipboard();
        }
    }

    pub fn raw(&self, format: u32) -> Option<Vec<u8>> {
        unsafe {
            if !IsClipboardFormatAvailable(format).is_ok() {
                return None;
            }
            let handle = GetClipboardData(format).ok()?;
            let global = HGLOBAL(handle.0 as *mut c_void);
            let ptr = GlobalLock(global) as *const u8;
            if ptr.is_null() {
                return None;
            }
            let len = GlobalSize(global);
            let out = std::slice::from_raw_parts(ptr, len).to_vec();
            let _ = GlobalUnlock(global);
            Some(out)
        }
    }

    pub fn text(&self) -> Option<String> {
        let raw = self.raw(CF_UNICODETEXT)?;
        if raw.len() < 2 {
            return None;
        }
        let units: Vec<u16> = raw
            .chunks_exact(2)
            .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
            .collect();
        Some(String::from_utf16_lossy(&units).trim_end_matches('\0').to_string())
    }

    pub fn set_text(&self, text: &str) {
        let wide: Vec<u16> = text.encode_utf16().chain(once(0)).collect();
        let bytes: Vec<u8> = wide.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        self.set_raw(CF_UNICODETEXT, &bytes);
    }

    pub fn set_raw(&self, format: u32, data: &[u8]) {
        unsafe {
            let Ok(global) = GlobalAlloc(GMEM_MOVEABLE, data.len()) else {
                return;
            };
            let ptr = GlobalLock(global) as *mut u8;
            if ptr.is_null() {
                return;
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
            let _ = GlobalUnlock(global);
            let _ = SetClipboardData(format, Some(HANDLE(global.0 as *mut c_void)));
        }
    }

    // 浏览器复制内容带的 HTML / RTF 片段
    pub fn html_format_id(&self) -> u32 {
        self.register("HTML Format")
    }

    pub fn rtf_format_id(&self) -> u32 {
        self.register("Rich Text Format")
    }

    pub fn register(&self, name: &str) -> u32 {
        let wide: Vec<u16> = name.encode_utf16().chain(once(0)).collect();
        unsafe { RegisterClipboardFormatW(PCWSTR(wide.as_ptr())) }
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

#[derive(Clone)]
pub struct Payload {
    pub hash: String,
    pub is_image: bool,
    pub text: String,
    pub html: String,
    pub rtf: String,
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

pub fn read() -> Option<Payload> {
    let clipboard = Clipboard::open()?;
    // 有些工具只给 PNG，优先用它，省一次转换
    if let Some(png) = clipboard
        .raw(clipboard.register("PNG"))
        .filter(|bytes| bytes.starts_with(&[0x89, b'P', b'N', b'G']))
    {
        if png.len() <= MAX_IMAGE_BYTES {
            if let Ok(decoded) = image::load_from_memory(&png) {
                return Some(Payload {
                    hash: format!("image:{}", hash_hex(&png)),
                    is_image: true,
                    text: String::new(),
                    html: String::new(),
                    rtf: String::new(),
                    png,
                    width: decoded.width(),
                    height: decoded.height(),
                });
            }
        }
    }
    // DIBV5 信息更全，拿不到再退到 DIB
    for format in [CF_DIBV5, CF_DIB] {
        if let Some(dib) = clipboard.raw(format) {
            if let Some((png, width, height)) = dib_to_png(&dib) {
                if png.len() <= MAX_IMAGE_BYTES {
                    return Some(Payload {
                        hash: format!("image:{}", hash_hex(&png)),
                        is_image: true,
                        text: String::new(),
                        html: String::new(),
                        rtf: String::new(),
                        png,
                        width,
                        height,
                    });
                }
            }
        }
    }

    // 在资源管理器里复制文件时只有 CF_HDROP，把路径记成文本
    let mut text = clipboard.text().unwrap_or_default();
    if text.trim().is_empty() {
        if let Some(paths) = clipboard.raw(CF_HDROP).and_then(|raw| drop_files_to_text(&raw)) {
            text = paths;
        }
    }
    if text.trim().is_empty() {
        return None;
    }
    let html = clipboard
        .raw(clipboard.html_format_id())
        .map(|raw| String::from_utf8_lossy(&raw).into_owned())
        .unwrap_or_default();
    let rtf = clipboard
        .raw(clipboard.rtf_format_id())
        .map(|raw| String::from_utf8_lossy(&raw).into_owned())
        .unwrap_or_default();
    Some(Payload {
        hash: format!("text:{}", hash_hex(text.as_bytes())),
        is_image: false,
        text,
        html,
        rtf,
        png: Vec::new(),
        width: 0,
        height: 0,
    })
}

pub fn hash_hex(data: &[u8]) -> String {
    use sha1::{Digest, Sha1};
    let mut hasher = Sha1::new();
    hasher.update(data);
    format!("{:x}", hasher.finalize())
}

pub fn dib_to_png(dib: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    if dib.len() < 40 {
        return None;
    }
    let header_size = u32::from_le_bytes(dib[0..4].try_into().ok()?) as usize;
    // BITMAPINFOHEADER / V2 / V3 / V4 / V5
    if ![40usize, 52, 56, 108, 124].contains(&header_size) {
        return None;
    }
    let width = i32::from_le_bytes(dib[4..8].try_into().ok()?);
    let height = i32::from_le_bytes(dib[8..12].try_into().ok()?);
    let bpp = u16::from_le_bytes(dib[14..16].try_into().ok()?);
    let compression = u32::from_le_bytes(dib[16..20].try_into().ok()?);
    let clr_used = u32::from_le_bytes(dib[32..36].try_into().ok()?);
    if width <= 0 || height == 0 {
        return None;
    }

    // 位域掩码：V2 及以上在头里，BITMAPINFOHEADER 则紧跟在头后面
    let mut offset = header_size;
    let mut masks: Option<(u32, u32, u32, u32)> = None;
    if compression == BI_BITFIELDS {
        if header_size >= 52 {
            masks = Some((
                u32::from_le_bytes(dib.get(40..44)?.try_into().ok()?),
                u32::from_le_bytes(dib.get(44..48)?.try_into().ok()?),
                u32::from_le_bytes(dib.get(48..52)?.try_into().ok()?),
                if header_size >= 56 {
                    u32::from_le_bytes(dib.get(52..56)?.try_into().ok()?)
                } else {
                    0
                },
            ));
        } else {
            masks = Some((
                u32::from_le_bytes(dib.get(offset..offset + 4)?.try_into().ok()?),
                u32::from_le_bytes(dib.get(offset + 4..offset + 8)?.try_into().ok()?),
                u32::from_le_bytes(dib.get(offset + 8..offset + 12)?.try_into().ok()?),
                0,
            ));
            offset += 12;
        }
    } else if compression != BI_RGB {
        // RLE / JPEG / PNG 压缩的 DIB 先不支持
        return None;
    }
    offset += clr_used as usize * 4;

    let w = width as usize;
    let h = height.unsigned_abs() as usize;
    let bytes_per_pixel = (bpp as usize + 7) / 8;
    let stride = ((w * bpp as usize + 31) / 32) * 4;
    if dib.len() < offset + stride * h {
        return None;
    }

    let mut rgba = Vec::with_capacity(w * h * 4);
    for row in 0..h {
        let src_row = if height > 0 { h - 1 - row } else { row };
        let base = offset + src_row * stride;
        for col in 0..w {
            let at = base + col * bytes_per_pixel;
            let (r, g, b, a) = match (bpp, masks) {
                (32, Some((rm, gm, bm, am))) => {
                    let value = u32::from_le_bytes(dib.get(at..at + 4)?.try_into().ok()?);
                    (
                        channel(value, rm),
                        channel(value, gm),
                        channel(value, bm),
                        if am == 0 { 255 } else { channel(value, am) },
                    )
                }
                (32, None) => (dib[at + 2], dib[at + 1], dib[at], 255),
                (24, _) => (dib[at + 2], dib[at + 1], dib[at], 255),
                (16, Some((rm, gm, bm, am))) => {
                    let value = u16::from_le_bytes(dib.get(at..at + 2)?.try_into().ok()?) as u32;
                    (
                        channel(value, rm),
                        channel(value, gm),
                        channel(value, bm),
                        if am == 0 { 255 } else { channel(value, am) },
                    )
                }
                // 16bpp 无掩码按 555 处理
                (16, None) => {
                    let value = u16::from_le_bytes(dib.get(at..at + 2)?.try_into().ok()?);
                    (
                        ((value >> 10) & 0x1f) as u8 * 255 / 31,
                        ((value >> 5) & 0x1f) as u8 * 255 / 31,
                        (value & 0x1f) as u8 * 255 / 31,
                        255,
                    )
                }
                _ => return None,
            };
            rgba.extend_from_slice(&[r, g, b, a]);
        }
    }

    let image = image::RgbaImage::from_raw(w as u32, h as u32, rgba)?;
    let mut out: Vec<u8> = Vec::new();
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some((out, w as u32, h as u32))
}

/// 解析 CF_HDROP：DROPFILES 头 + 以双空字符结尾的路径列表
fn drop_files_to_text(raw: &[u8]) -> Option<String> {
    if raw.len() < 20 {
        return None;
    }
    let offset = u32::from_le_bytes(raw[0..4].try_into().ok()?) as usize;
    let wide = raw[16] != 0;
    let data = raw.get(offset..)?;
    let mut paths: Vec<String> = Vec::new();

    if wide {
        let units: Vec<u16> = data
            .chunks_exact(2)
            .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
            .collect();
        let mut start = 0usize;
        while start < units.len() {
            if units[start] == 0 {
                break;
            }
            let end = (start..units.len()).find(|index| units[*index] == 0)?;
            paths.push(String::from_utf16_lossy(&units[start..end]));
            start = end + 1;
        }
    } else {
        let mut start = 0usize;
        while start < data.len() {
            if data[start] == 0 {
                break;
            }
            let end = (start..data.len()).find(|index| data[*index] == 0)?;
            paths.push(String::from_utf8_lossy(&data[start..end]).into_owned());
            start = end + 1;
        }
    }

    if paths.is_empty() {
        return None;
    }
    Some(paths.join("\n"))
}

/// 按掩码取一个颜色通道，并线性拉伸到 8 位
fn channel(value: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 255;
    }
    let shift = mask.trailing_zeros();
    let bits = mask >> shift;
    let raw = (value & mask) >> shift;
    ((raw * 255 + (bits >> 1)) / bits) as u8
}

pub fn png_to_dib(png: &[u8]) -> Option<Vec<u8>> {
    let decoded = image::load_from_memory(png).ok()?.to_rgba8();
    let (w, h) = (decoded.width() as usize, decoded.height() as usize);
    let mut dib: Vec<u8> = Vec::with_capacity(40 + w * h * 4);
    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&(w as i32).to_le_bytes());
    dib.extend_from_slice(&(h as i32).to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    for _ in 0..6 {
        dib.extend_from_slice(&0u32.to_le_bytes());
    }
    let raw = decoded.as_raw();
    for row in (0..h).rev() {
        let base = row * w * 4;
        for col in 0..w {
            let at = base + col * 4;
            dib.extend_from_slice(&[raw[at + 2], raw[at + 1], raw[at], raw[at + 3]]);
        }
    }
    Some(dib)
}
