//! Framing of the channel between the host and an extension process.
//!
//! # Why this shape
//!
//! The channel is the child's stdin (host to child) and stdout (child to host):
//! a byte stream with no message boundary, shared by two different kinds of
//! content. A small **JSON header** says what the message is (it is easy to
//! write from Python and to evolve); the **column values** travel next to it as
//! a raw block of little-endian `f64`, because JSON would cost a parse and a
//! decimal round trip per value, and cannot carry `NaN` nor `-0.0` faithfully.
//!
//! ```text
//! +-----------------+-----------------+-------------+--------------------+
//! | header_len: u32 | block_len: u32  | header JSON | block: f64 LE * n  |
//! |   (LE, bytes)   | (LE, f64 count) | (UTF-8)     | (n = block_len)    |
//! +-----------------+-----------------+-------------+--------------------+
//! ```
//!
//! - Both lengths are **capped** and checked before any allocation: a child
//!   that writes garbage (a stray `print` on a bad day) must not make the host
//!   allocate gigabytes. Over the cap is [`FrameError::TooLarge`], and the host
//!   kills the child.
//! - The header must hold **no non-finite number** (`NaN`, `Infinity`): they are
//!   not JSON, and a header is data the host acts on. Values that may be `NaN`
//!   (empty cells) go in the block. [`FrameError::NonFiniteHeader`].
//! - The block is **bytes**, never text: no newline translation, so the bytes
//!   `0x1A` and `0x0D 0x0A` survive on Windows (the child puts its channel in
//!   binary mode; the host side uses pipes through `std`, which never translates).
//! - The header declares the length of every part of the block (`len` fields);
//!   [`read_message`] refuses a block whose size is not the declared sum
//!   ([`FrameError::Malformed`]).
//! - A stream that ends, cleanly or in the middle of a frame, is
//!   [`FrameError::Eof`]: the peer is gone. It is distinct from `Malformed`,
//!   where the peer is alive and wrong.
//!
//! A Python implementation needs only `struct.pack("<II", ...)`, `json.dumps(...,
//! allow_nan=False)` and `array("d")`/`numpy.tobytes()` on a little-endian
//! machine (`sys.byteorder == "little"`; every supported platform is).

use std::io::{self, Read, Write};

use serde::de::DeserializeOwned;
use serde::Serialize;

/// Largest header, in bytes.
pub const MAX_HEADER_BYTES: usize = 1 << 20;
/// Largest block, in `f64` values (32 Mi values, 256 MiB).
pub const MAX_BLOCK_F64: usize = 1 << 25;
const PREFIX_BYTES: usize = 8;

/// What can go wrong reading or writing a frame. Raw English: the application
/// puts it into sentences.
#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    /// The other end closed the channel (cleanly, or in the middle of a frame).
    #[error("the other end closed the channel")]
    Eof,
    /// The operating system refused a read or a write.
    #[error("channel I/O error: {0}")]
    Io(io::Error),
    /// A declared length is over its cap.
    #[error("{what} of {len} exceeds the cap of {cap}")]
    TooLarge {
        /// `"header"` or `"block"`.
        what: &'static str,
        /// The declared length.
        len: u64,
        /// The cap.
        cap: u64,
    },
    /// The header holds `NaN` or an infinite number.
    #[error("the header holds a number that is not finite")]
    NonFiniteHeader,
    /// The frame is not what the protocol allows (bad JSON, unknown message,
    /// block of the wrong size).
    #[error("malformed frame: {0}")]
    Malformed(String),
    /// The other end speaks another protocol version.
    #[error("protocol version {theirs} against ours {ours}")]
    ProtocolMismatch {
        /// Version of this side.
        ours: u32,
        /// Version announced by the other side.
        theirs: u32,
    },
}

impl From<io::Error> for FrameError {
    fn from(err: io::Error) -> Self {
        match err.kind() {
            io::ErrorKind::UnexpectedEof | io::ErrorKind::BrokenPipe => FrameError::Eof,
            _ => FrameError::Io(err),
        }
    }
}

/// One frame: a JSON header and a block of values.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// The decoded header (always checked finite).
    pub header: serde_json::Value,
    /// The values of the block, bit for bit.
    pub block: Vec<f64>,
}

/// A message whose header declares the length of its block.
pub trait WireMessage: Serialize + DeserializeOwned {
    /// Number of `f64` the block must hold.
    fn block_len(&self) -> usize;
}

/// Encodes a frame from already serialized header bytes. Public to the crate
/// so tests can craft frames the typed API refuses.
pub(crate) fn encode_raw(header: &[u8], block: &[f64]) -> Result<Vec<u8>, FrameError> {
    if header.len() > MAX_HEADER_BYTES {
        return Err(FrameError::TooLarge {
            what: "header",
            len: header.len() as u64,
            cap: MAX_HEADER_BYTES as u64,
        });
    }
    if block.len() > MAX_BLOCK_F64 {
        return Err(FrameError::TooLarge {
            what: "block",
            len: block.len() as u64,
            cap: MAX_BLOCK_F64 as u64,
        });
    }
    let mut out = Vec::with_capacity(PREFIX_BYTES + header.len() + block.len() * 8);
    out.extend_from_slice(&(header.len() as u32).to_le_bytes());
    out.extend_from_slice(&(block.len() as u32).to_le_bytes());
    out.extend_from_slice(header);
    for value in block {
        out.extend_from_slice(&value.to_le_bytes());
    }
    Ok(out)
}

/// Writes one frame, in a single `write_all` and a flush.
pub fn write_frame<W: Write>(
    out: &mut W,
    header: &serde_json::Value,
    block: &[f64],
) -> Result<(), FrameError> {
    let bytes = serde_json::to_vec(header).map_err(|e| FrameError::Malformed(e.to_string()))?;
    let frame = encode_raw(&bytes, block)?;
    out.write_all(&frame)?;
    out.flush()?;
    Ok(())
}

/// Writes a typed message; the block must be the size the message declares.
pub fn write_message<W: Write, T: WireMessage>(
    out: &mut W,
    message: &T,
    block: &[f64],
) -> Result<(), FrameError> {
    if block.len() != message.block_len() {
        return Err(FrameError::Malformed(format!(
            "block of {} values, the header declares {}",
            block.len(),
            message.block_len()
        )));
    }
    let header = serde_json::to_value(message).map_err(|e| FrameError::Malformed(e.to_string()))?;
    write_frame(out, &header, block)
}

/// Reads exactly `n` bytes, growing the buffer as data arrives (so a lying
/// length costs nothing until the bytes are really there).
fn read_bytes<R: Read>(input: &mut R, n: usize) -> Result<Vec<u8>, FrameError> {
    let mut buf = Vec::new();
    input.take(n as u64).read_to_end(&mut buf)?;
    if buf.len() < n {
        return Err(FrameError::Eof);
    }
    Ok(buf)
}

/// True if the (invalid) JSON text uses a non-finite token outside a string.
fn mentions_non_finite(bytes: &[u8]) -> bool {
    let mut in_string = false;
    let mut escaped = false;
    let mut outside = Vec::with_capacity(bytes.len());
    for &b in bytes {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
        } else if b == b'"' {
            in_string = true;
        } else {
            outside.push(b);
        }
    }
    let has = |needle: &[u8]| outside.windows(needle.len()).any(|w| w == needle);
    has(b"NaN") || has(b"Infinity")
}

/// Reads one frame.
pub fn read_frame<R: Read>(input: &mut R) -> Result<Frame, FrameError> {
    let prefix = read_bytes(input, PREFIX_BYTES)?;
    let header_len = u32::from_le_bytes([prefix[0], prefix[1], prefix[2], prefix[3]]) as usize;
    let block_len = u32::from_le_bytes([prefix[4], prefix[5], prefix[6], prefix[7]]) as usize;
    if header_len > MAX_HEADER_BYTES {
        return Err(FrameError::TooLarge {
            what: "header",
            len: header_len as u64,
            cap: MAX_HEADER_BYTES as u64,
        });
    }
    if block_len > MAX_BLOCK_F64 {
        return Err(FrameError::TooLarge {
            what: "block",
            len: block_len as u64,
            cap: MAX_BLOCK_F64 as u64,
        });
    }
    let header_bytes = read_bytes(input, header_len)?;
    let block_bytes = read_bytes(input, block_len * 8)?;
    let header = match serde_json::from_slice::<serde_json::Value>(&header_bytes) {
        Ok(value) => value,
        Err(err) => {
            return Err(
                if mentions_non_finite(&header_bytes) || err.to_string().contains("out of range") {
                    FrameError::NonFiniteHeader
                } else {
                    FrameError::Malformed(format!("header is not JSON: {err}"))
                },
            )
        }
    };
    let block = block_bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|c| f64::from_le_bytes(*c))
        .collect();
    Ok(Frame { header, block })
}

/// Reads one typed message and checks its block against the declared length.
pub fn read_message<R: Read, T: WireMessage>(input: &mut R) -> Result<(T, Vec<f64>), FrameError> {
    let frame = read_frame(input)?;
    let message: T = serde_json::from_value(frame.header)
        .map_err(|e| FrameError::Malformed(format!("unknown or incomplete message: {e}")))?;
    if frame.block.len() != message.block_len() {
        return Err(FrameError::Malformed(format!(
            "block of {} values, the header declares {}",
            frame.block.len(),
            message.block_len()
        )));
    }
    Ok((message, frame.block))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn encode(header: &serde_json::Value, block: &[f64]) -> Vec<u8> {
        let mut out = Vec::new();
        write_frame(&mut out, header, block).unwrap();
        out
    }

    #[test]
    fn a_block_of_64k_values_round_trips_bit_for_bit() {
        let mut block: Vec<f64> = (0..65_536).map(|i| i as f64 * 0.1 - 3.0).collect();
        block[0] = f64::NAN;
        block[1] = -0.0;
        block[2] = f64::from_bits(0x7ff8_dead_beef_0001); // a NaN with a payload
        block[3] = f64::INFINITY;
        block[4] = f64::from_bits(0x0A0D_1A00_0A0D_1A00); // bytes 0x1A and 0x0D 0x0A
        let header = json!({"type": "t", "n": 1});
        let bytes = encode(&header, &block);
        let frame = read_frame(&mut bytes.as_slice()).unwrap();
        assert_eq!(frame.header, header);
        assert_eq!(frame.block.len(), block.len());
        for (a, b) in frame.block.iter().zip(&block) {
            assert_eq!(a.to_bits(), b.to_bits());
        }
    }

    #[test]
    fn the_block_is_little_endian_on_the_wire() {
        let bytes = encode(&json!({}), &[1.0]);
        assert_eq!(&bytes[bytes.len() - 8..], &1.0f64.to_le_bytes());
    }

    #[test]
    fn a_nan_in_the_header_is_refused_as_non_finite() {
        for text in [
            r#"{"type":"x","v":NaN}"#,
            r#"{"type":"x","v":-Infinity}"#,
            r#"{"type":"x","v":1e999}"#,
        ] {
            let bytes = encode_raw(text.as_bytes(), &[]).unwrap();
            assert!(
                matches!(
                    read_frame(&mut bytes.as_slice()),
                    Err(FrameError::NonFiniteHeader)
                ),
                "{text}"
            );
        }
    }

    #[test]
    fn nan_inside_a_string_is_only_text() {
        let bytes = encode_raw(br#"{"type":"x","v":"NaN"}"#, &[]).unwrap();
        assert!(read_frame(&mut bytes.as_slice()).is_ok());
    }

    #[test]
    fn broken_json_is_malformed_not_non_finite() {
        let bytes = encode_raw(b"{not json", &[]).unwrap();
        assert!(matches!(
            read_frame(&mut bytes.as_slice()),
            Err(FrameError::Malformed(_))
        ));
    }

    /// A reader that fails the test if asked for more than a few bytes: the cap
    /// must be checked on the prefix, before any body is read or allocated.
    struct PrefixOnly(Vec<u8>);
    impl Read for PrefixOnly {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = buf.len().min(self.0.len());
            assert!(n > 0, "the reader went past the prefix");
            buf[..n].copy_from_slice(&self.0[..n]);
            self.0.drain(..n);
            Ok(n)
        }
    }

    #[test]
    fn a_length_over_the_cap_is_refused_before_reading_the_body() {
        let mut huge_header = Vec::new();
        huge_header.extend_from_slice(&u32::MAX.to_le_bytes());
        huge_header.extend_from_slice(&0u32.to_le_bytes());
        assert!(matches!(
            read_frame(&mut PrefixOnly(huge_header)),
            Err(FrameError::TooLarge { what: "header", .. })
        ));
        let mut huge_block = Vec::new();
        huge_block.extend_from_slice(&2u32.to_le_bytes());
        huge_block.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            read_frame(&mut PrefixOnly(huge_block)),
            Err(FrameError::TooLarge { what: "block", .. })
        ));
    }

    #[test]
    fn writing_over_the_cap_is_refused() {
        let big = vec![0.0; MAX_BLOCK_F64 + 1];
        assert!(matches!(
            write_frame(&mut Vec::new(), &json!({}), &big),
            Err(FrameError::TooLarge { what: "block", .. })
        ));
    }

    #[test]
    fn a_stream_cut_anywhere_is_eof_never_malformed() {
        let bytes = encode(&json!({"type":"t"}), &[1.0, 2.0, 3.0]);
        for cut in 0..bytes.len() {
            let result = read_frame(&mut &bytes[..cut]);
            assert!(matches!(result, Err(FrameError::Eof)), "cut at {cut}");
        }
        assert!(read_frame(&mut bytes.as_slice()).is_ok());
    }

    #[derive(serde::Serialize, serde::Deserialize)]
    struct Probe {
        len: usize,
    }
    impl WireMessage for Probe {
        fn block_len(&self) -> usize {
            self.len
        }
    }

    #[test]
    fn a_block_that_differs_from_the_declared_length_is_malformed() {
        let bytes = encode(&json!({"len": 3}), &[1.0, 2.0]);
        assert!(matches!(
            read_message::<_, Probe>(&mut bytes.as_slice()),
            Err(FrameError::Malformed(_))
        ));
        let ok = encode(&json!({"len": 2}), &[1.0, 2.0]);
        assert!(read_message::<_, Probe>(&mut ok.as_slice()).is_ok());
        assert!(matches!(
            write_message(&mut Vec::new(), &Probe { len: 3 }, &[1.0]),
            Err(FrameError::Malformed(_))
        ));
    }
}
