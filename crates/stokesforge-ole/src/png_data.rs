//! The graph data inside a PNG (#576), as much of it as the OnlyOffice bridge
//! needs (#611): the base64 text of an envelope, and a PNG that carries one.
//!
//! The format is frozen in `docs/persistence.md` § Graph payload: one `iTXt`
//! chunk, keyword `StokesForge Graph`, uncompressed, text = base64(envelope),
//! just before `IEND`. This crate depends on no workspace crate, so the few lines
//! are here; `tests/png_data.rs` checks them against `stokesforge-persistence`.

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const KEYWORD: &[u8] = b"StokesForge Graph\0";
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64, padded.
pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let n = group
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= group.len() {
                out.push(char::from(ALPHABET[(n >> (18 - 6 * i) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Standard base64, padded; `None` for anything else (no whitespace allowed).
pub fn base64_decode(text: &[u8]) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    for (index, quad) in text.chunks(4).enumerate() {
        let last = (index + 1) * 4 == text.len();
        let pad = quad.iter().rev().take_while(|b| **b == b'=').count();
        if pad > 2 || (pad > 0 && !last) {
            return None;
        }
        let mut n = 0u32;
        for byte in &quad[..4 - pad] {
            let value = ALPHABET.iter().position(|a| a == byte)? as u32;
            n = n << 6 | value;
        }
        n <<= 6 * pad as u32;
        out.extend_from_slice(&n.to_be_bytes()[1..4 - pad]);
    }
    Some(out)
}

/// CRC-32 of the PNG standard (polynomial 0xEDB88320).
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                crc >> 1 ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// `png` with `envelope` in the data chunk; a chunk already there is replaced,
/// the others are untouched. `None` when `png` is not a well-formed PNG.
pub fn embed_png(png: &[u8], envelope: &[u8]) -> Option<Vec<u8>> {
    let mut rest = png.strip_prefix(SIGNATURE)?;
    let text = base64_encode(envelope);
    let mut data = Vec::with_capacity(KEYWORD.len() + 4 + text.len());
    data.extend_from_slice(KEYWORD);
    data.extend_from_slice(&[0, 0, 0, 0]);
    data.extend_from_slice(text.as_bytes());
    let mut out = Vec::with_capacity(png.len() + data.len() + 12);
    out.extend_from_slice(SIGNATURE);
    loop {
        let length = u32::from_be_bytes(*rest.first_chunk::<4>()?) as usize;
        let size = length.checked_add(12).filter(|size| *size <= rest.len())?;
        let (whole, after) = rest.split_at(size);
        rest = after;
        let kind = &whole[4..8];
        if kind == b"IEND" {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let start = out.len();
            out.extend_from_slice(b"iTXt");
            out.extend_from_slice(&data);
            let crc = crc32(&out[start..]);
            out.extend_from_slice(&crc.to_be_bytes());
            out.extend_from_slice(whole);
            out.extend_from_slice(rest);
            return Some(out);
        }
        if !(kind == b"iTXt" && whole[8..size - 4].starts_with(KEYWORD)) {
            out.extend_from_slice(whole);
        }
    }
}
