//! Program icons for the Uninstaller. The icon location comes only from the registry's
//! `DisplayIcon` value, never from the UI; extraction is read-only.

pub trait IconBackend: Send + Sync {
    /// PNG bytes of the icon at `path` (an `.exe`, `.dll` or `.ico`), or `None`.
    fn icon_png(&self, path: &str, index: i32) -> Option<Vec<u8>>;
}

/// Splits a `DisplayIcon` value (`"C:\App\a.exe",0` / `C:\App\a.exe,-101`) into path and index.
/// Only absolute paths to `.exe`, `.dll` or `.ico` files are accepted; values with environment
/// variables or control characters are rejected.
pub fn parse_icon_ref(raw: &str) -> Option<(String, i32)> {
    let raw = raw.trim();
    if raw.is_empty()
        || raw.len() > 1024
        || raw.contains('%')
        || raw.chars().any(|c| c.is_control())
    {
        return None;
    }
    let (path_part, index) = match raw.rsplit_once(',') {
        Some((p, i)) if i.trim().parse::<i32>().is_ok() => (p, i.trim().parse::<i32>().ok()?),
        _ => (raw, 0),
    };
    let path = path_part.trim().trim_matches('"').to_string();
    let b = path.as_bytes();
    let absolute = b.len() > 3
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && (b[2] == b'\\' || b[2] == b'/');
    let ext_ok = {
        let l = path.to_lowercase();
        l.ends_with(".exe") || l.ends_with(".dll") || l.ends_with(".ico")
    };
    (absolute && ext_ok).then_some((path, index))
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + u32::from(x)) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// Encodes 8-bit RGBA pixels (`w * h * 4` bytes) as an (uncompressed) PNG.
pub fn rgba_to_png(w: u32, h: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || w > 512 || h > 512 || rgba.len() != (w * h * 4) as usize {
        return None;
    }
    let mut raw = Vec::with_capacity(rgba.len() + h as usize);
    for row in rgba.chunks((w * 4) as usize) {
        raw.push(0); // filter: none
        raw.extend_from_slice(row);
    }
    let mut z = vec![0x78, 0x01];
    let mut blocks = raw.chunks(65_535).peekable();
    while let Some(b) = blocks.next() {
        z.push(u8::from(blocks.peek().is_none()));
        z.extend_from_slice(&(b.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(b.len() as u16)).to_le_bytes());
        z.extend_from_slice(b);
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    Some(out)
}

/// Windows delivers BGRA with premultiplied or missing alpha; convert to straight RGBA. Icons
/// that carry no alpha channel at all are made fully opaque.
pub fn bgra_to_rgba(bgra: &[u8]) -> Vec<u8> {
    let any_alpha = bgra.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
    let mut out = Vec::with_capacity(bgra.len());
    for p in bgra.as_chunks::<4>().0 {
        out.extend_from_slice(&[p[2], p[1], p[0], if any_alpha { p[3] } else { 255 }]);
    }
    out
}

#[cfg(not(windows))]
#[derive(Debug, Default)]
pub struct SystemIcons;

#[cfg(not(windows))]
impl IconBackend for SystemIcons {
    fn icon_png(&self, _: &str, _: i32) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(windows)]
pub use win::SystemIcons;

#[cfg(windows)]
mod win {
    use super::*;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Graphics::Gdi::{
        BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, ReleaseDC,
    };
    use windows_sys::Win32::UI::Shell::ExtractIconExW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

    #[derive(Debug, Default)]
    pub struct SystemIcons;

    impl IconBackend for SystemIcons {
        fn icon_png(&self, path: &str, index: i32) -> Option<Vec<u8>> {
            let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
            let mut large = null_mut();
            // SAFETY: `wide` is NUL-terminated and outlives the call; `large` receives at most
            // one handle, which is destroyed below.
            let n = unsafe { ExtractIconExW(wide.as_ptr(), index, &mut large, null_mut(), 1) };
            if n == 0 || large.is_null() {
                return None;
            }
            let png = unsafe { render(large) };
            unsafe { DestroyIcon(large) };
            png
        }
    }

    unsafe fn render(icon: windows_sys::Win32::UI::WindowsAndMessaging::HICON) -> Option<Vec<u8>> {
        let mut info: ICONINFO = unsafe { std::mem::zeroed() };
        if unsafe { GetIconInfo(icon, &mut info) } == 0 {
            return None;
        }
        let result = (|| {
            if info.hbmColor.is_null() {
                return None;
            }
            let hdc = unsafe { GetDC(null_mut()) };
            if hdc.is_null() {
                return None;
            }
            let mut bmi: BITMAPINFO = unsafe { std::mem::zeroed() };
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            // First call fills in the bitmap size.
            let ok = unsafe {
                GetDIBits(
                    hdc,
                    info.hbmColor,
                    0,
                    0,
                    null_mut(),
                    &mut bmi,
                    DIB_RGB_COLORS,
                )
            };
            let (w, h) = (bmi.bmiHeader.biWidth, bmi.bmiHeader.biHeight.abs());
            let png = if ok != 0 && w > 0 && h > 0 && w <= 512 && h <= 512 {
                bmi.bmiHeader.biPlanes = 1;
                bmi.bmiHeader.biBitCount = 32;
                bmi.bmiHeader.biCompression = 0; // BI_RGB
                bmi.bmiHeader.biHeight = -h; // top-down
                let mut buf = vec![0u8; (w * h * 4) as usize];
                let got = unsafe {
                    GetDIBits(
                        hdc,
                        info.hbmColor,
                        0,
                        h as u32,
                        buf.as_mut_ptr().cast(),
                        &mut bmi,
                        DIB_RGB_COLORS,
                    )
                };
                (got != 0)
                    .then(|| rgba_to_png(w as u32, h as u32, &bgra_to_rgba(&buf)))
                    .flatten()
            } else {
                None
            };
            unsafe { ReleaseDC(null_mut(), hdc) };
            png
        })();
        unsafe {
            DeleteObject(info.hbmColor);
            DeleteObject(info.hbmMask);
        }
        let _ = null::<u8>();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_references_are_parsed_strictly() {
        assert_eq!(
            parse_icon_ref(r#""C:\Program Files\App\app.exe",0"#),
            Some((r"C:\Program Files\App\app.exe".into(), 0))
        );
        assert_eq!(
            parse_icon_ref(r"C:\App\a.exe,-101"),
            Some((r"C:\App\a.exe".into(), -101))
        );
        assert_eq!(
            parse_icon_ref(r"D:\x\y.ico"),
            Some((r"D:\x\y.ico".into(), 0))
        );
        assert_eq!(parse_icon_ref(r"%SystemRoot%\x.exe"), None);
        assert_eq!(parse_icon_ref(r"relative\x.exe"), None);
        assert_eq!(parse_icon_ref(r"C:\x\notes.txt"), None);
        assert_eq!(parse_icon_ref(""), None);
    }

    #[test]
    fn png_has_valid_structure_and_checksums() {
        let rgba = [255u8, 0, 0, 255, 0, 255, 0, 128];
        let png = rgba_to_png(2, 1, &rgba).unwrap();
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        // Walk the chunks and verify every CRC.
        let mut i = 8;
        let mut kinds = Vec::new();
        while i < png.len() {
            let len = u32::from_be_bytes(png[i..i + 4].try_into().unwrap()) as usize;
            let body = &png[i + 4..i + 8 + len];
            let crc = u32::from_be_bytes(png[i + 8 + len..i + 12 + len].try_into().unwrap());
            assert_eq!(crc32(body), crc);
            kinds.push(String::from_utf8_lossy(&body[..4]).into_owned());
            i += 12 + len;
        }
        assert_eq!(kinds, ["IHDR", "IDAT", "IEND"]);
        assert!(rgba_to_png(2, 2, &rgba).is_none());
        assert!(rgba_to_png(0, 1, &[]).is_none());
    }

    #[test]
    fn known_checksum_values() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn bgra_is_swapped_and_opaque_when_no_alpha_exists() {
        assert_eq!(bgra_to_rgba(&[1, 2, 3, 0]), vec![3, 2, 1, 255]);
        assert_eq!(
            bgra_to_rgba(&[1, 2, 3, 0, 4, 5, 6, 9]),
            vec![3, 2, 1, 0, 6, 5, 4, 9]
        );
    }
}
