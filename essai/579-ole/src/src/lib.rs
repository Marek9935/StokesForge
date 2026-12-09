//! Shared pieces of the throwaway OLE trial for StokesForge issue #579:
//! identity, payload helpers, log, registry values used by the tests, GDI picture.
use std::io::Write;
use windows::core::{GUID, PCWSTR};
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Registry::*;

pub const CLSID: GUID = GUID::from_u128(0x5A3F9C10_7B2E_4D18_9E6A_0C5F2B7D1E44);
pub const CLSID_STR: &str = "{5A3F9C10-7B2E-4D18-9E6A-0C5F2B7D1E44}";
pub const PROGID: &str = "StokesForge.Graph.1";
pub const PROGID_VI: &str = "StokesForge.Graph";
pub const USER_TYPE: &str = "StokesForge Graph";
pub const STREAM: &str = "Native";
pub const EXTRA_STREAM: &str = "EssaiCouleur";
pub const MARK: &[u8] = b"STOKESFORGE-OLE-PAYLOAD-v1\0";
pub const EXTENT_W: i32 = 8467;
pub const EXTENT_H: i32 = 5292;
pub const EXTENT_H_TALL: i32 = 7938;

pub fn extent_h(tall: bool) -> i32 {
    if tall {
        EXTENT_H_TALL
    } else {
        EXTENT_H
    }
}
pub const SFGP: &[u8] = b"SFGP";
pub const SMALL: usize = 4096;
pub const BIG: usize = 20 * 1024 * 1024;
pub const AUTO_KEY: &str = "Software\\StokesForgeOleEssai";
pub const AUTO_ENV: &str = "STOKESFORGE_OLE_ESSAI_AUTO";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Color {
    Red,
    Blue,
    Green,
}

impl Color {
    pub fn name(self) -> &'static str {
        match self {
            Color::Red => "red",
            Color::Blue => "blue",
            Color::Green => "green",
        }
    }
    pub fn parse(s: &str) -> Option<Color> {
        match s.trim().to_ascii_lowercase().as_str() {
            "red" => Some(Color::Red),
            "blue" => Some(Color::Blue),
            "green" => Some(Color::Green),
            _ => None,
        }
    }
    pub fn rgb(self) -> (u8, u8, u8) {
        match self {
            Color::Red => (255, 0, 0),
            Color::Blue => (0, 0, 255),
            Color::Green => (0, 200, 0),
        }
    }
    pub fn colorref(self) -> COLORREF {
        let (r, g, b) = self.rgb();
        COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
    }
}

pub fn prefix(c: Color) -> Vec<u8> {
    format!("COLOR={};", c.name()).into_bytes()
}

/// MARK + `COLOR=x;` + filler + MARK, `total` bytes. Random filler is deterministic and incompressible.
pub fn default_payload(total: usize, c: Color, random: bool) -> Vec<u8> {
    let mut v = Vec::with_capacity(total);
    v.extend_from_slice(MARK);
    v.extend_from_slice(&prefix(c));
    let end = total - MARK.len();
    if random {
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        while v.len() < end {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let b = x.to_le_bytes();
            let n = (end - v.len()).min(8);
            v.extend_from_slice(&b[..n]);
        }
    } else {
        v.resize(end, b'x');
    }
    v.extend_from_slice(MARK);
    v
}

pub fn is_sfgp(p: &[u8]) -> bool {
    p.starts_with(SFGP)
}

/// (marker present at both ends, colour prefix if any)
pub fn payload_info(p: &[u8]) -> (bool, Option<Color>) {
    let ok = p.len() >= 2 * MARK.len() && p.starts_with(MARK) && p.ends_with(MARK);
    (ok, prefix_range(p).and_then(|(a, b, _)| std::str::from_utf8(&p[a + 6..b - 1]).ok().and_then(Color::parse)))
}

/// `TALL;` right after the colour prefix of a MARK payload.
pub fn payload_tall(p: &[u8]) -> bool {
    prefix_range(p).map(|(_, b, e)| e > b).unwrap_or(false)
}

/// (start, end of `COLOR=xxx;`, end of the optional `TALL;` that follows) right after the leading MARK.
fn prefix_range(p: &[u8]) -> Option<(usize, usize, usize)> {
    if !p.starts_with(MARK) {
        return None;
    }
    let a = MARK.len();
    let rest = &p[a..p.len().min(a + 24)];
    if !rest.starts_with(b"COLOR=") {
        return None;
    }
    let b = a + rest.iter().position(|&b| b == b';')? + 1;
    let e = if p[b..].starts_with(b"TALL;") { b + 5 } else { b };
    Some((a, b, e))
}

/// Sets, replaces or removes (None) the COLOR (and TALL) prefix in place; the rest of the bytes is kept.
pub fn apply_color(p: &mut Vec<u8>, c: Option<Color>, tall: bool) {
    if !p.starts_with(MARK) {
        *p = default_payload(SMALL, c.unwrap_or(Color::Red), false);
        return;
    }
    let mut new = c.map(prefix).unwrap_or_default();
    if c.is_some() && tall {
        new.extend_from_slice(b"TALL;");
    }
    let range = prefix_range(p).map(|(a, _, e)| (a, e)).unwrap_or((MARK.len(), MARK.len()));
    p.splice(range.0..range.1, new);
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn log_path() -> std::path::PathBuf {
    // Next to the program, in the folder the user brings back; else the temporary folder.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent().map(|d| d.join("retour")) {
            if d.is_dir() {
                return d.join("journal.txt");
            }
        }
    }
    std::env::temp_dir().join("stokesforge-ole-essai.log")
}

pub fn log(msg: &str) {
    let _ = (|| -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(log_path())?;
        let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let s = d.as_secs() % 86400;
        writeln!(
            f,
            "[{:02}:{:02}:{:02}.{:03} UTC pid {}] {}",
            s / 3600,
            s / 60 % 60,
            s % 60,
            d.subsec_millis(),
            std::process::id(),
            msg
        )
    })();
}

pub fn res<T>(r: &windows::core::Result<T>) -> String {
    match r {
        Ok(_) => "OK".into(),
        Err(e) => format!("0x{:08X}", e.code().0 as u32),
    }
}

// ---- registry values used by the tests (HKCU\Software\StokesForgeOleEssai) ----

pub fn reg_set_str(sub: &str, name: Option<&str>, data: &str, view: REG_SAM_FLAGS) -> bool {
    unsafe {
        let mut hk = HKEY::default();
        let s = wide(sub);
        let e = RegCreateKeyExW(HKEY_CURRENT_USER, PCWSTR(s.as_ptr()), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE | view, None, &mut hk, None);
        if e.0 != 0 {
            return false;
        }
        let n = name.map(wide);
        let d = wide(data);
        let bytes = std::slice::from_raw_parts(d.as_ptr() as *const u8, d.len() * 2);
        let e = RegSetValueExW(hk, n.as_ref().map(|v| PCWSTR(v.as_ptr())).unwrap_or(PCWSTR::null()), None, REG_SZ, Some(bytes));
        let _ = RegCloseKey(hk);
        e.0 == 0
    }
}

fn reg_open_read() -> Option<HKEY> {
    unsafe {
        let mut hk = HKEY::default();
        let s = wide(AUTO_KEY);
        (RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(s.as_ptr()), None, KEY_READ, &mut hk).0 == 0).then_some(hk)
    }
}

pub fn reg_get_str(name: &str) -> Option<String> {
    unsafe {
        let hk = reg_open_read()?;
        let n = wide(name);
        let mut buf = [0u16; 64];
        let mut len = (buf.len() * 2) as u32;
        let e = RegQueryValueExW(hk, PCWSTR(n.as_ptr()), None, None, Some(buf.as_mut_ptr() as *mut u8), Some(&mut len));
        let _ = RegCloseKey(hk);
        if e.0 != 0 {
            return None;
        }
        let k = (len as usize / 2).min(buf.len());
        Some(String::from_utf16_lossy(&buf[..k]).trim_end_matches('\0').to_string())
    }
}

pub fn reg_get_dword(name: &str) -> Option<u32> {
    unsafe {
        let hk = reg_open_read()?;
        let n = wide(name);
        let mut v = 0u32;
        let mut len = 4u32;
        let e = RegQueryValueExW(hk, PCWSTR(n.as_ptr()), None, None, Some(&mut v as *mut u32 as *mut u8), Some(&mut len));
        let _ = RegCloseKey(hk);
        (e.0 == 0).then_some(v)
    }
}

pub fn reg_set_dword(name: &str, v: u32) {
    unsafe {
        let mut hk = HKEY::default();
        let s = wide(AUTO_KEY);
        if RegCreateKeyExW(HKEY_CURRENT_USER, PCWSTR(s.as_ptr()), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut hk, None).0 == 0 {
            let n = wide(name);
            let _ = RegSetValueExW(hk, PCWSTR(n.as_ptr()), None, REG_DWORD, Some(&v.to_le_bytes()));
            let _ = RegCloseKey(hk);
        }
    }
}

pub fn reg_del_value(name: &str) {
    unsafe {
        let mut hk = HKEY::default();
        let s = wide(AUTO_KEY);
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(s.as_ptr()), None, KEY_WRITE, &mut hk).0 == 0 {
            let n = wide(name);
            let _ = RegDeleteValueW(hk, PCWSTR(n.as_ptr()));
            let _ = RegCloseKey(hk);
        }
    }
}

/// Automatic mode: env var first, then the HKCU value (COM starts the server without our environment).
pub fn auto_color() -> Option<Color> {
    std::env::var(AUTO_ENV).ok().and_then(|s| Color::parse(&s)).or_else(|| reg_get_str("Auto").and_then(|s| Color::parse(&s)))
}

pub fn set_auto(c: Option<Color>) {
    match c {
        Some(c) => {
            reg_set_str(AUTO_KEY, Some("Auto"), c.name(), REG_SAM_FLAGS(0));
        }
        None => reg_del_value("Auto"),
    }
}

// ---- picture ----

/// Draws the graph into the rectangle (x, y, w, h) of `hdc`, whatever its mapping mode.
pub unsafe fn draw_graph(hdc: HDC, x: i32, y: i32, w: i32, h: i32, color: Color) {
    // Own scaling: no mapping mode recorded, so the same calls suit a window, an EMF and a WMF.
    let px = |v: i32| x + (v as i64 * w as i64 / 1000) as i32;
    let py = |v: i32| y + (v as i64 * h as i64 / 625) as i32;
    let pw = |v: i32| ((v as i64 * w as i64 / 1000) as i32).max(1);
    let white = CreateSolidBrush(COLORREF(0x00FF_FFFF));
    let black = CreatePen(PS_SOLID, pw(6), COLORREF(0));
    let old_b = SelectObject(hdc, white.into());
    let old_p = SelectObject(hdc, black.into());
    let _ = Rectangle(hdc, px(3), py(3), px(997), py(622));
    let axis = CreatePen(PS_SOLID, pw(5), COLORREF(0));
    SelectObject(hdc, axis.into());
    let _ = MoveToEx(hdc, px(100), py(560), None);
    let _ = LineTo(hdc, px(100), py(110));
    let _ = MoveToEx(hdc, px(100), py(560), None);
    let _ = LineTo(hdc, px(930), py(560));
    let curve = CreatePen(PS_SOLID, pw(18), color.colorref());
    SelectObject(hdc, curve.into());
    let pts: Vec<windows::Win32::Foundation::POINT> = (0..=40)
        .map(|i| {
            let t = i as f64 / 40.0;
            windows::Win32::Foundation::POINT { x: px((100.0 + 830.0 * t) as i32), y: py((480.0 - 300.0 * (t * 3.0).sin().abs() - 60.0 * t) as i32) }
        })
        .collect();
    let _ = Polyline(hdc, &pts);
    let font = CreateFontW(-pw(70), 0, 0, 0, 700, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, DEFAULT_QUALITY, 0, PCWSTR(wide("Arial").as_ptr()));
    let old_f = SelectObject(hdc, font.into());
    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, COLORREF(0));
    let t: Vec<u16> = "StokesForge".encode_utf16().collect();
    let _ = TextOutW(hdc, px(330), py(20), &t);
    SelectObject(hdc, old_f);
    SelectObject(hdc, old_p);
    SelectObject(hdc, old_b);
    let _ = DeleteObject(font.into());
    let _ = DeleteObject(curve.into());
    let _ = DeleteObject(axis.into());
    let _ = DeleteObject(black.into());
    let _ = DeleteObject(white.into());
}

pub unsafe fn screen_px_for_extent(tall: bool) -> (i32, i32) {
    let dc = GetDC(None);
    let hr = GetDeviceCaps(Some(dc), HORZRES).max(1);
    let hs = GetDeviceCaps(Some(dc), HORZSIZE).max(1);
    let vr = GetDeviceCaps(Some(dc), VERTRES).max(1);
    let vs = GetDeviceCaps(Some(dc), VERTSIZE).max(1);
    ReleaseDC(None, dc);
    (((EXTENT_W as i64 * hr as i64) / (hs as i64 * 100)).max(8) as i32, ((extent_h(tall) as i64 * vr as i64) / (vs as i64 * 100)).max(8) as i32)
}

pub unsafe fn make_emf(color: Color, tall: bool) -> HENHMETAFILE {
    let (w, h) = screen_px_for_extent(tall);
    let rc = RECT { left: 0, top: 0, right: EXTENT_W, bottom: extent_h(tall) };
    let desc: Vec<u16> = "StokesForge\0Graph\0\0".encode_utf16().collect();
    let hdc = CreateEnhMetaFileW(None, PCWSTR::null(), Some(&rc), PCWSTR(desc.as_ptr()));
    draw_graph(hdc, 0, 0, w, h, color);
    CloseEnhMetaFile(hdc)
}

/// Test switches in HKCU: `KeepOpen` ("1"/"0": initial state of the edit-window checkbox) and `AutoNoClose` ("1": automatic mode does not close).
pub fn set_switch(name: &str, v: Option<&str>) {
    match v {
        Some(v) => {
            reg_set_str(AUTO_KEY, Some(name), v, REG_SAM_FLAGS(0));
        }
        None => reg_del_value(name),
    }
}
