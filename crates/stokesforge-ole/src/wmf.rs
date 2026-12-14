//! The classic metafile (`CF_METAFILEPICT`) made from the preview EMF, for
//! the containers that ask for it (PowerPoint, #579). Windows only.
//!
//! The EMF of the application draws with paths (`BeginPath`, `FillPath`,
//! `SelectClipPath`, Béziers). A classic metafile cannot record a path: played
//! into a metafile DC those records fail and nothing is drawn (measured on
//! Windows 11: `PlayEnhMetaFile` returns FALSE and the metafile is empty;
//! Wine does not show it). `GetWinMetaFileBits` converts them instead
//! (flattened outlines), so both modes go through it.
//!
//! It writes the window extent in the device units of its reference DC
//! (`HORZRES / HORZSIZE` pixels per millimetre), and PowerPoint takes those
//! units for 96-dpi pixels: a screen declaring 92.5 dpi made the object 3.6 %
//! too small. [`classic_metafile`] therefore converts a copy of the EMF
//! reframed by 96 dpi over the reference's resolution, so that the window
//! extent comes out as the extent at 96 dpi (`picture::window_ext_96`), then
//! sets it exactly (a rounding of GDI may leave one unit off).

use windows::Win32::Graphics::Gdi::*;

use crate::extent::Extent;
use crate::picture;

/// `GetWinMetaFileBits` of `emf` with `reference`, `None` on failure.
unsafe fn convert(emf: &[u8], reference: HDC) -> Option<Vec<u8>> {
    let enhanced = SetEnhMetaFileBits(emf);
    if enhanced.is_invalid() {
        return None;
    }
    let size = GetWinMetaFileBits(enhanced, None, MM_ANISOTROPIC.0, reference);
    let mut bits = vec![0u8; size as usize];
    let written = if size > 0 {
        GetWinMetaFileBits(enhanced, Some(&mut bits), MM_ANISOTROPIC.0, reference)
    } else {
        0
    };
    let _ = DeleteEnhMetaFile(Some(enhanced));
    (written > 0).then(|| {
        bits.truncate(written as usize);
        bits
    })
}

/// The bits of the classic metafile of `emf` drawn at `extent`, window extent
/// the extent at 96 dpi whatever the screen declares. `None` when GDI fails.
pub fn classic_metafile(emf: &[u8], extent: Extent) -> Option<Vec<u8>> {
    unsafe {
        let reference = CreateCompatibleDC(None);
        if reference.is_invalid() {
            return None;
        }
        let caps = |index| GetDeviceCaps(Some(reference), index);
        let per_mm = |pixels: i32, mm: i32| {
            (pixels > 0 && mm > 0).then(|| f64::from(pixels) / f64::from(mm))
        };
        let wanted = 96.0 / 25.4;
        let scale = |value: i32, per_mm: Option<f64>| -> i32 {
            let factor = per_mm.map_or(1.0, |p| wanted / p);
            (f64::from(value) * factor)
                .round()
                .clamp(1.0, f64::from(i32::MAX)) as i32
        };
        let source_extent = Extent {
            cx: scale(extent.cx, per_mm(caps(HORZRES), caps(HORZSIZE))),
            cy: scale(extent.cy, per_mm(caps(VERTRES), caps(VERTSIZE))),
        };
        let source = picture::with_extent(emf, source_extent);
        let bits = convert(&source, reference);
        let _ = DeleteDC(reference);
        let bits = bits?;
        let target = picture::window_ext_96(extent);
        if picture::wmf_window_ext(&bits) == Some(target) {
            return Some(bits);
        }
        Some(picture::set_wmf_window_ext(&bits, target).unwrap_or(bits))
    }
}

/// The earlier path, kept for an A/B trial (`OleMetafilePict` = `screen`):
/// `GetWinMetaFileBits` with the screen as reference, window extent as GDI makes it.
pub fn screen_metafile(emf: &[u8]) -> Option<Vec<u8>> {
    unsafe {
        let reference = GetDC(None);
        let bits = convert(emf, reference);
        ReleaseDC(None, reference);
        bits
    }
}
