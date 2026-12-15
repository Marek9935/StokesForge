//! The bytes of the clipboard formats that describe an OLE object (#579, lot
//! L4). Pure functions with no system call, so that Linux tests check them.
//!
//! - `Object Descriptor` (Windows, [`object_descriptor`]): the `OBJECTDESCRIPTOR`
//!   structure, then two UTF-16 strings. Word, PowerPoint and Excel read the
//!   class and the size before they ask for the object.
//! - `Star Object Descriptor (XML)` ([`star_object_descriptor`]): LibreOffice's
//!   `TransferableObjectDescriptor`, little endian, whose layout was checked
//!   against an 80-byte capture of LibreOffice copying an OLE object
//!   (`star_descriptor_reproduces_the_captured_bytes`).
//!
//! Sizes are in HIMETRIC (0.01 mm), the unit of an EMF header's frame.

/// Size of the frame of an enhanced metafile (the header's `rclFrame`, in
/// 0.01 mm), `None` when the bytes are not an EMF header or the frame is empty.
pub(crate) fn emf_extent(bytes: &[u8]) -> Option<(i32, i32)> {
    const EMR_HEADER: i32 = 1;
    const SIGNATURE: i32 = 0x464D_4520; // " EMF"
    let word = |at: usize| -> Option<i32> {
        Some(i32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
    };
    if word(0)? != EMR_HEADER || word(40)? != SIGNATURE {
        return None;
    }
    let cx = word(32)?.checked_sub(word(24)?)?;
    let cy = word(36)?.checked_sub(word(28)?)?;
    (cx > 0 && cy > 0).then_some((cx, cy))
}

/// The user type recorded in a `\x01CompObj` stream: after the 28-byte header
/// (reserved words, then the class) comes a `u32` length and that many bytes of
/// text, terminated by a zero. `None` for a stream that does not hold one.
pub(crate) fn user_type_of_comp_obj(stream: &[u8]) -> Option<String> {
    const HEADER: usize = 28;
    let length = u32::from_le_bytes(stream.get(HEADER..HEADER + 4)?.try_into().ok()?) as usize;
    if !(2..=512).contains(&length) {
        return None;
    }
    let text = stream.get(HEADER + 4..HEADER + 4 + length)?;
    let text = text.strip_suffix(&[0]).unwrap_or(text);
    let text = String::from_utf8_lossy(text).into_owned();
    (!text.is_empty()).then_some(text)
}

/// Bytes of a `OBJECTDESCRIPTOR` (52 bytes) followed by the user type and the
/// source of the copy, UTF-16 with a terminating zero. `clsid` is in the
/// order of a GUID in memory (and on disk).
pub(crate) fn object_descriptor(
    clsid: [u8; 16],
    extent: (i32, i32),
    user_type: &str,
    source: &str,
) -> Vec<u8> {
    const HEAD: usize = 52;
    // OLEMISC_CANTLINKINSIDE | OLEMISC_RENDERINGISDEVICEINDEPENDENT: what the
    // registration of the class says (`MiscStatus\1` = 528).
    const STATUS: u32 = 0x210;
    const DVASPECT_CONTENT: u32 = 1;
    let wide = |text: &str| -> Vec<u8> {
        text.encode_utf16()
            .chain(Some(0))
            .flat_map(u16::to_le_bytes)
            .collect()
    };
    let user_type = wide(user_type);
    let source = wide(source);
    let mut out = Vec::with_capacity(HEAD + user_type.len() + source.len());
    out.extend_from_slice(&((HEAD + user_type.len() + source.len()) as u32).to_le_bytes());
    out.extend_from_slice(&clsid);
    out.extend_from_slice(&DVASPECT_CONTENT.to_le_bytes());
    out.extend_from_slice(&extent.0.to_le_bytes());
    out.extend_from_slice(&extent.1.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&STATUS.to_le_bytes());
    out.extend_from_slice(&(HEAD as u32).to_le_bytes());
    out.extend_from_slice(&((HEAD + user_type.len()) as u32).to_le_bytes());
    out.extend_from_slice(&user_type);
    out.extend_from_slice(&source);
    out
}

/// Bytes of LibreOffice's `Star Object Descriptor (XML)`: total size, class as
/// on disk, view aspect, size and position in 1/100 mm, the type name and the
/// display name (each a `u16` byte length and UTF-8 bytes, no terminator), then
/// the two signature words `0x01234567` and `0x89ABCDEF`.
pub(crate) fn star_object_descriptor(
    clsid: [u8; 16],
    extent: (i32, i32),
    type_name: &str,
    display_name: &str,
) -> Vec<u8> {
    const SIGNATURE_1: u32 = 0x0123_4567;
    const SIGNATURE_2: u32 = 0x89AB_CDEF;
    const DVASPECT_CONTENT: u32 = 1;
    let text = |out: &mut Vec<u8>, text: &str| {
        let bytes = text.as_bytes();
        let length = bytes.len().min(u16::MAX as usize);
        out.extend_from_slice(&(length as u16).to_le_bytes());
        out.extend_from_slice(&bytes[..length]);
    };
    let mut out = vec![0u8; 4];
    out.extend_from_slice(&clsid);
    out.extend_from_slice(&DVASPECT_CONTENT.to_le_bytes());
    out.extend_from_slice(&extent.0.to_le_bytes());
    out.extend_from_slice(&extent.1.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    text(&mut out, type_name);
    text(&mut out, display_name);
    out.extend_from_slice(&SIGNATURE_1.to_le_bytes());
    out.extend_from_slice(&SIGNATURE_2.to_le_bytes());
    let total = out.len() as u32;
    out[..4].copy_from_slice(&total.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What LibreOffice put on the clipboard (`Star Object Descriptor (XML)`)
    /// when copying an OLE object from an invisible Impress, 2026-12-09, class
    /// all zeros, 5000 x 5000: `xxd` of the capture.
    const CAPTURED: [u8; 80] = [
        0x50, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x88, 0x13, 0x00, 0x00, 0x88, 0x13,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1c, 0x00, 0x53, 0x74, 0x61,
        0x72, 0x20, 0x4f, 0x62, 0x6a, 0x65, 0x63, 0x74, 0x20, 0x44, 0x65, 0x73, 0x63, 0x72, 0x69,
        0x70, 0x74, 0x6f, 0x72, 0x20, 0x28, 0x58, 0x4d, 0x4c, 0x29, 0x00, 0x00, 0x67, 0x45, 0x23,
        0x01, 0xef, 0xcd, 0xab, 0x89,
    ];

    fn header(frame: (i32, i32, i32, i32)) -> Vec<u8> {
        let mut v = vec![0u8; 88];
        v[0..4].copy_from_slice(&1u32.to_le_bytes());
        for (i, x) in [frame.0, frame.1, frame.2, frame.3].into_iter().enumerate() {
            v[24 + 4 * i..28 + 4 * i].copy_from_slice(&x.to_le_bytes());
        }
        v[40..44].copy_from_slice(&0x464D_4520u32.to_le_bytes());
        v
    }

    #[test]
    fn star_descriptor_reproduces_the_captured_bytes() {
        let made =
            star_object_descriptor([0; 16], (5000, 5000), "Star Object Descriptor (XML)", "");
        assert_eq!(made, CAPTURED);
    }

    #[test]
    fn star_descriptor_of_the_graph_object_has_its_class_size_and_names() {
        let clsid = [
            0x10, 0x9C, 0x3F, 0x5A, 0x2E, 0x7B, 0x18, 0x4D, 0x9E, 0x6A, 0x0C, 0x5F, 0x2B, 0x7D,
            0x1E, 0x44,
        ];
        let bytes = star_object_descriptor(clsid, (8467, 5292), "StokesForge Graph", "");
        assert_eq!(
            u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize,
            bytes.len()
        );
        assert_eq!(&bytes[4..20], &clsid);
        assert_eq!(&bytes[20..24], &1u32.to_le_bytes());
        assert_eq!(&bytes[24..28], &8467i32.to_le_bytes());
        assert_eq!(&bytes[28..32], &5292i32.to_le_bytes());
        assert_eq!(&bytes[40..42], &17u16.to_le_bytes());
        assert_eq!(&bytes[42..59], b"StokesForge Graph");
        assert_eq!(&bytes[59..61], &0u16.to_le_bytes());
        assert_eq!(
            &bytes[bytes.len() - 8..bytes.len() - 4],
            &0x0123_4567u32.to_le_bytes()
        );
    }

    #[test]
    fn object_descriptor_points_at_its_two_strings() {
        let bytes = object_descriptor([7; 16], (8467, 5292), "StokesForge Graph", "StokesForge");
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(word(0), bytes.len());
        assert_eq!(&bytes[4..20], &[7; 16]);
        assert_eq!(word(20), 1);
        assert_eq!(word(24), 8467);
        assert_eq!(word(28), 5292);
        let (user_type, source) = (word(44), word(48));
        assert_eq!(user_type, 52);
        let wide = |from: usize| -> String {
            let units: Vec<u16> = bytes[from..]
                .chunks(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|&u| u != 0)
                .collect();
            String::from_utf16(&units).unwrap()
        };
        assert_eq!(wide(user_type), "StokesForge Graph");
        assert_eq!(wide(source), "StokesForge");
        assert_eq!(source, 52 + 2 * ("StokesForge Graph".len() + 1));
    }

    /// The `CompObj` of an object written by `stokesforge_persistence::ole_object`.
    const COMP_OBJ: &str = "0100feff030a0000ffffffff109c3f5a2e7b184d9e6a0c5f2b7d1e441200000053746f6b6573466f72676520477261706800000000001400000053746f6b6573466f7267652e47726170682e310000000000";

    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn the_user_type_comes_out_of_the_comp_obj_stream() {
        let stream = unhex(COMP_OBJ);
        assert_eq!(
            user_type_of_comp_obj(&stream).as_deref(),
            Some("StokesForge Graph")
        );
        // Not a CompObj, or a length that points outside it: nothing.
        assert_eq!(user_type_of_comp_obj(&stream[..30]), None);
        assert_eq!(user_type_of_comp_obj(&[]), None);
        let mut lying = stream.clone();
        lying[28..32].copy_from_slice(&900u32.to_le_bytes());
        assert_eq!(user_type_of_comp_obj(&lying), None);
        let mut empty = stream;
        empty[28..32].copy_from_slice(&1u32.to_le_bytes());
        assert_eq!(user_type_of_comp_obj(&empty[..33]), None);
    }

    #[test]
    fn the_extent_of_an_emf_is_its_frame() {
        assert_eq!(emf_extent(&header((0, 0, 8467, 5292))), Some((8467, 5292)));
        assert_eq!(
            emf_extent(&header((100, 50, 8567, 5342))),
            Some((8467, 5292))
        );
        assert_eq!(emf_extent(&header((0, 0, 0, 5))), None);
        assert_eq!(emf_extent(&[]), None);
        let mut not_emf = header((0, 0, 10, 10));
        not_emf[40] = 0;
        assert_eq!(emf_extent(&not_emf), None);
        assert_eq!(emf_extent(&header((i32::MIN, 0, i32::MAX, 10))), None);
    }
}
