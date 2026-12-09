//! The picture of the graph the document shows: an enhanced metafile (EMF).
//!
//! `emf` is written by lot L2 of #579 and returns `None` until then: an object
//! without a picture answers `DV_E_FORMATETC` to the picture formats and the
//! container keeps the picture it already holds.

use crate::extent::Extent;

/// The EMF of a figure, from the SVG and the PNG the application made and its
/// size in points. `None`: no picture available.
pub fn emf(_svg: &[u8], _png: &[u8], _size: (f64, f64)) -> Option<Vec<u8>> {
    None
}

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
    fn emf_is_not_written_yet() {
        assert_eq!(emf(b"<svg/>", b"png", (10.0, 10.0)), None);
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
}
