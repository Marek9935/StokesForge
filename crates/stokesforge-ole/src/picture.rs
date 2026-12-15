//! The picture of the graph the document shows: an enhanced metafile (EMF).
//!
//! The server never draws: the application makes the EMF (lot L2 of #579,
//! `stokesforge_render_svg::document_to_emf`) and sends it as `preview.emf`
//! of an update; an object without a picture answers `DV_E_FORMATETC` to the
//! picture formats and the container keeps the picture it already holds.
//!
//! The classic metafile (`CF_METAFILEPICT`, which PowerPoint asks for next to
//! the EMF) is built without any screen: its window extent is
//! [`window_ext_96`] of the extent (HIMETRIC at 96 dpi), because a reader takes
//! the units of a classic metafile for 96-dpi pixels whatever the screen
//! declares (one that declares 92.5 dpi shrank the width by 3.2 %). The pure
//! readers here ([`emf_header`], [`wmf_window_ext`]) serve the log that lets a
//! trial check what was handed out.

use crate::extent::Extent;

/// Size of the frame of an EMF in HIMETRIC (the header's `rclFrame`, which is
/// in 0.01 mm), `None` when the bytes are not an EMF header or the frame is empty.
pub fn emf_frame(bytes: &[u8]) -> Option<Extent> {
    const EMR_HEADER: u32 = 1;
    const SIGNATURE: u32 = 0x464D_4520; // " EMF"
    let word = |at: usize| -> Option<i32> {
        Some(i32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
    };
    if word(0)? != EMR_HEADER as i32 || word(40)? != SIGNATURE as i32 {
        return None;
    }
    let (left, top, right, bottom) = (word(24)?, word(28)?, word(32)?, word(36)?);
    let cx = right.checked_sub(left)?;
    let cy = bottom.checked_sub(top)?;
    (cx > 0 && cy > 0).then_some(Extent { cx, cy })
}

/// The fields of an EMF header the log reports: `rclBounds` and `rclFrame`
/// as (left, top, right, bottom), `szlDevice` (pixels), `szlMillimeters`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmfHeader {
    pub bounds: [i32; 4],
    pub frame: [i32; 4],
    pub device: (i32, i32),
    pub millimeters: (i32, i32),
}

/// The header of an EMF, `None` when the bytes are not one (or are cut).
pub fn emf_header(bytes: &[u8]) -> Option<EmfHeader> {
    let word = |at: usize| -> Option<i32> {
        Some(i32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
    };
    if word(0)? != 1 || word(40)? != 0x464D_4520 {
        return None;
    }
    let rect = |at: usize| Some([word(at)?, word(at + 4)?, word(at + 8)?, word(at + 12)?]);
    Some(EmfHeader {
        bounds: rect(8)?,
        frame: rect(24)?,
        device: (word(72)?, word(76)?),
        millimeters: (word(80)?, word(84)?),
    })
}

/// The window extent a classic metafile is drawn with for `extent` (HIMETRIC,
/// 0.01 mm): the same size in 96-dpi units, rounded, each side kept in 1..=32767
/// (a window extent is 16 bits wide in a classic metafile). Independent of any
/// screen.
pub fn window_ext_96(extent: Extent) -> (i32, i32) {
    let convert = |himetric: i32| -> i32 {
        let value = (f64::from(himetric) * 96.0 / 2540.0).round();
        value.clamp(1.0, f64::from(i16::MAX)) as i32
    };
    (convert(extent.cx), convert(extent.cy))
}

/// The window extent (x, y) a classic metafile sets with its META_SETWINDOWEXT
/// record (function 0x020C, parameters stored y then x), read from WMF bytes
/// with or without a placeable header; the last such record wins. `None` when
/// there is none or the bytes are cut.
pub fn wmf_window_ext(bytes: &[u8]) -> Option<(i32, i32)> {
    const SET_WINDOW_EXT: u16 = 0x020C;
    let half = |at: usize| -> Option<u16> {
        Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
    };
    let long = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
    };
    // Placeable header: 22 bytes, key 0x9AC6CDD7.
    let mut at = if long(0)? == 0x9AC6_CDD7 { 22 } else { 0 };
    // Standard header: HeaderSize in 16-bit words at +2.
    at += usize::from(half(at + 2)?) * 2;
    let mut found = None;
    while let (Some(size), Some(function)) = (long(at), half(at + 4)) {
        if size < 3 {
            break;
        }
        if function == SET_WINDOW_EXT {
            let y = half(at + 6)? as i16;
            let x = half(at + 8)? as i16;
            found = Some((i32::from(x), i32::from(y)));
        }
        at += size as usize * 2;
    }
    found
}

/// The same WMF with every META_SETWINDOWEXT record set to `ext` (x, y),
/// with or without a placeable header; the length never changes. `None` when
/// the bytes hold no such record or are cut before one.
pub fn set_wmf_window_ext(bytes: &[u8], ext: (i32, i32)) -> Option<Vec<u8>> {
    const SET_WINDOW_EXT: u16 = 0x020C;
    let half = |at: usize| -> Option<u16> {
        Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
    };
    let long = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
    };
    let clamp = |v: i32| v.clamp(1, i32::from(i16::MAX)) as i16;
    let mut out = bytes.to_vec();
    let mut at = if long(0)? == 0x9AC6_CDD7 { 22 } else { 0 };
    at += usize::from(half(at + 2)?) * 2;
    let mut found = false;
    while let (Some(size), Some(function)) = (long(at), half(at + 4)) {
        if size < 3 {
            break;
        }
        if function == SET_WINDOW_EXT {
            out.get_mut(at + 6..at + 10)?;
            out[at + 6..at + 8].copy_from_slice(&clamp(ext.1).to_le_bytes());
            out[at + 8..at + 10].copy_from_slice(&clamp(ext.0).to_le_bytes());
            found = true;
        }
        at += size as usize * 2;
    }
    found.then_some(out)
}

/// The same EMF reframed to `extent`: `rclFrame` becomes (0, 0, cx, cy) and
/// `szlDevice` is scaled (x by old_cx / new_cx, y by old_cy / new_cy, rounded,
/// at least 1) so that the drawing fills the new frame exactly: a player maps
/// the device pixels of the bounds to 0.01 mm through `szlDevice` over
/// `szlMillimeters`. Both millimetre fields (`szlMillimeters`, and
/// `szlMicrometers` when the header has it) are left alone. Not an EMF, or an
/// empty extent: the bytes unchanged. The length never changes.
pub fn with_extent(emf: &[u8], extent: Extent) -> Vec<u8> {
    let mut out = emf.to_vec();
    let (Some(old), true) = (emf_frame(emf), extent.cx > 0 && extent.cy > 0) else {
        return out;
    };
    let word = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(emf.get(at..at + 4)?.try_into().ok()?))
    };
    let (Some(dev_x), Some(dev_y)) = (word(72), word(76)) else {
        return out;
    };
    if dev_x == 0 || dev_y == 0 {
        return out;
    }
    let scale = |dev: u32, old: i32, new: i32| -> u32 {
        let value = (f64::from(dev) * f64::from(old) / f64::from(new)).round();
        value.clamp(1.0, f64::from(u32::MAX)) as u32
    };
    let frame = [0, 0, extent.cx, extent.cy];
    for (i, v) in frame.into_iter().enumerate() {
        out[24 + 4 * i..28 + 4 * i].copy_from_slice(&v.to_le_bytes());
    }
    out[72..76].copy_from_slice(&scale(dev_x, old.cx, extent.cx).to_le_bytes());
    out[76..80].copy_from_slice(&scale(dev_y, old.cy, extent.cy).to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(frame: (i32, i32, i32, i32)) -> Vec<u8> {
        let mut v = vec![0u8; 88];
        v[0..4].copy_from_slice(&1u32.to_le_bytes());
        v[4..8].copy_from_slice(&88u32.to_le_bytes());
        for (i, x) in [frame.0, frame.1, frame.2, frame.3].into_iter().enumerate() {
            v[24 + 4 * i..28 + 4 * i].copy_from_slice(&x.to_le_bytes());
        }
        v[40..44].copy_from_slice(&0x464D_4520u32.to_le_bytes());
        v
    }

    #[test]
    fn the_frame_of_a_header_is_its_extent() {
        assert_eq!(
            emf_frame(&header((0, 0, 8467, 5292))),
            Some(Extent { cx: 8467, cy: 5292 })
        );
        assert_eq!(
            emf_frame(&header((100, 50, 8567, 5342))),
            Some(Extent { cx: 8467, cy: 5292 })
        );
    }

    #[test]
    fn anything_else_has_no_frame() {
        assert_eq!(emf_frame(&[]), None);
        assert_eq!(emf_frame(&header((0, 0, 0, 100))), None);
        assert_eq!(emf_frame(&header((0, 0, 100, -5))), None);
        let mut not_emf = header((0, 0, 10, 10));
        not_emf[40] = 0;
        assert_eq!(emf_frame(&not_emf), None);
        assert_eq!(emf_frame(&header((i32::MIN, 0, i32::MAX, 10))), None);
    }

    /// A WMF with a standard header and one SetWindowExt record (x = 624,
    /// y = 497; stored y then x), then EOF; `placeable` puts the 22-byte header first.
    fn wmf(placeable: bool) -> Vec<u8> {
        let mut v = Vec::new();
        if placeable {
            v.extend_from_slice(&0x9AC6_CDD7u32.to_le_bytes());
            v.resize(22, 0);
        }
        v.extend_from_slice(&[1, 0, 9, 0, 0, 3]); // type, header size (words), version
        v.extend_from_slice(&0u32.to_le_bytes()); // size
        v.extend_from_slice(&[0; 8]); // objects, max record, members
        v.extend_from_slice(&5u32.to_le_bytes());
        v.extend_from_slice(&0x020Cu16.to_le_bytes());
        v.extend_from_slice(&497i16.to_le_bytes());
        v.extend_from_slice(&624i16.to_le_bytes());
        v.extend_from_slice(&3u32.to_le_bytes());
        v.extend_from_slice(&[0, 0]);
        v
    }

    #[test]
    fn the_window_extent_is_the_extent_at_96_dpi() {
        let at = |cx, cy| window_ext_96(Extent { cx, cy });
        assert_eq!(at(16_510, 13_150), (624, 497));
        assert_eq!(at(8_467, 6_350), (320, 240));
        // 14400 pt, the largest side: stays in 16 bits.
        assert_eq!(at(508_000, 508_000), (19_200, 19_200));
        assert_eq!(at(2_000_000, 1), (32_767, 1));
    }

    #[test]
    fn the_window_extent_is_read_back_from_the_bits() {
        assert_eq!(wmf_window_ext(&wmf(false)), Some((624, 497)));
        assert_eq!(wmf_window_ext(&wmf(true)), Some((624, 497)));
        let mut cut = wmf(false);
        cut.truncate(cut.len() - 8);
        assert_eq!(wmf_window_ext(&cut), None);
        assert_eq!(wmf_window_ext(&[]), None);
    }

    #[test]
    fn the_window_extent_is_rewritten_in_place() {
        for placeable in [false, true] {
            let before = wmf(placeable);
            let after = set_wmf_window_ext(&before, (640, 480)).unwrap();
            assert_eq!(after.len(), before.len());
            assert_eq!(wmf_window_ext(&after), Some((640, 480)));
        }
        // Kept in 16 bits.
        let big = set_wmf_window_ext(&wmf(false), (100_000, 0)).unwrap();
        assert_eq!(wmf_window_ext(&big), Some((32_767, 1)));
        let mut cut = wmf(false);
        cut.truncate(cut.len() - 8);
        assert_eq!(set_wmf_window_ext(&cut, (1, 1)), None);
        assert_eq!(set_wmf_window_ext(&[], (1, 1)), None);
    }

    #[test]
    fn the_header_fields_are_read() {
        let mut v = vec![0u8; 108];
        v[0] = 1;
        v[40..44].copy_from_slice(&0x464D_4520u32.to_le_bytes());
        for (at, x) in [
            (16usize, 799i32),
            (20, 599),
            (32, 8467),
            (36, 5292),
            (72, 12_800),
        ] {
            v[at..at + 4].copy_from_slice(&x.to_le_bytes());
        }
        v[76..80].copy_from_slice(&7_200i32.to_le_bytes());
        v[80..84].copy_from_slice(&128i32.to_le_bytes());
        v[84..88].copy_from_slice(&72i32.to_le_bytes());
        let h = emf_header(&v).unwrap();
        assert_eq!(h.bounds, [0, 0, 799, 599]);
        assert_eq!(h.frame, [0, 0, 8467, 5292]);
        assert_eq!((h.device, h.millimeters), ((12_800, 7_200), (128, 72)));
        assert_eq!(emf_header(&v[..60]), None);
    }

    /// A header the way `render-svg/src/emf.rs` writes it: device
    /// 12800 x 7200 over 128 x 72 mm, bounds one unit per pixel.
    fn full_header(frame_w: i32, frame_h: i32) -> Vec<u8> {
        let mut v = header((0, 0, frame_w, frame_h));
        v.resize(108, 0);
        let put =
            |v: &mut Vec<u8>, at: usize, x: i32| v[at..at + 4].copy_from_slice(&x.to_le_bytes());
        put(&mut v, 8, 0);
        put(&mut v, 12, 0);
        put(&mut v, 16, frame_w - 1);
        put(&mut v, 20, frame_h - 1);
        put(&mut v, 72, 12_800);
        put(&mut v, 76, 7_200);
        put(&mut v, 80, 128);
        put(&mut v, 84, 72);
        put(&mut v, 100, 128_000);
        put(&mut v, 104, 72_000);
        v
    }

    fn field(v: &[u8], at: usize) -> i32 {
        i32::from_le_bytes(v[at..at + 4].try_into().unwrap())
    }

    /// The drawn size in HIMETRIC, the way a player computes it: bounds
    /// (inclusive) times millimetres over device pixels, in 0.01 mm.
    fn drawn(v: &[u8]) -> (f64, f64) {
        let w = f64::from(field(v, 16) - field(v, 8) + 1);
        let h = f64::from(field(v, 20) - field(v, 12) + 1);
        (
            w * f64::from(field(v, 80)) * 100.0 / f64::from(field(v, 72)),
            h * f64::from(field(v, 84)) * 100.0 / f64::from(field(v, 76)),
        )
    }

    fn close(a: f64, b: i32) -> bool {
        (a - f64::from(b)).abs() <= f64::from(b) / 1000.0
    }

    #[test]
    fn the_reframed_picture_has_the_extent_for_frame_and_drawn_size() {
        let emf = full_header(8467, 5292);
        let target = Extent {
            cx: 10_000,
            cy: 3_000,
        };
        let out = with_extent(&emf, target);
        assert_eq!(out.len(), emf.len());
        assert_eq!(emf_frame(&out), Some(target));
        let (w, h) = drawn(&out);
        assert!(close(w, 10_000) && close(h, 3_000), "{w} x {h}");
        // The millimetre fields are left alone.
        assert_eq!((field(&out, 80), field(&out, 84)), (128, 72));
        assert_eq!((field(&out, 100), field(&out, 104)), (128_000, 72_000));
    }

    #[test]
    fn reframing_twice_does_not_drift() {
        let emf = full_header(8467, 5292);
        let once = with_extent(
            &emf,
            Extent {
                cx: 9_000,
                cy: 4_000,
            },
        );
        let twice = with_extent(
            &once,
            Extent {
                cx: 7_777,
                cy: 5_555,
            },
        );
        let (w, h) = drawn(&twice);
        assert!(close(w, 7_777) && close(h, 5_555), "{w} x {h}");
        let same = with_extent(
            &twice,
            Extent {
                cx: 7_777,
                cy: 5_555,
            },
        );
        assert_eq!(same, twice);
    }

    #[test]
    fn not_an_emf_or_an_empty_extent_is_left_alone() {
        let emf = full_header(8467, 5292);
        assert_eq!(with_extent(&emf, Extent { cx: 0, cy: 100 }), emf);
        assert_eq!(with_extent(&emf, Extent { cx: 100, cy: -1 }), emf);
        assert_eq!(with_extent(b"nope", Extent { cx: 10, cy: 10 }), b"nope");
        // A header cut before the device fields.
        let mut short = header((0, 0, 100, 100));
        short.truncate(60);
        assert_eq!(with_extent(&short, Extent { cx: 10, cy: 10 }), short);
    }
}
