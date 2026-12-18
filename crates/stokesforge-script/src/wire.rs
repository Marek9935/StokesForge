//! The messages between the host and the script runner (#639).
//!
//! The framing is **protocol 1** of `stokesforge-extensions` (`frame.rs`): a
//! UTF-8 JSON header with no non-finite number, then a block of little-endian
//! `f64`, bit for bit. Nothing here knows what a column is: an operation is a
//! name and a JSON object, and the values travel in the block.
//!
//! ```text
//! child -> host                      host -> child
//! hello{protocol}                    hello{protocol}
//! started{generation}                run{generation, source, path?, len} + bytes
//! call{id, op, args, len} + f64      reply{id, ok, result?|kind,message, warnings, len} + f64
//! done{generation, *_len, ...}       interrupt{generation}
//! error{kind, message}               shutdown
//! ```
//!
//! # Text in the block
//!
//! A script's source, a file's bytes, the captured output and a traceback have
//! no size limit and are not always UTF-8 (a file may carry a byte order mark
//! or an encoding declaration), so they never travel in the header (capped at 1
//! MiB). They travel as **bytes in the block**: packed into whole `f64` values
//! ([`pack_bytes`]), the header giving the length in bytes. The bytes are never
//! converted to numbers: they are reinterpreted, and read back bit for bit.
//!
//! # Large blocks: chunks
//!
//! A frame's block is capped (`MAX_BLOCK_F64`, 32M values) while a column may
//! hold up to the model's cap (100M rows). A `call` or a `reply` whose block is
//! larger than [`chunk_f64`] is sent as **several frames**: every one but the last
//! has `more: true`, they all carry the same `id`, and the receiver concatenates
//! their blocks in order. The header content (`result`, `args`, ...) is read from
//! the last frame. A small block stays a single frame, with no `more`. The frame
//! caps and [`PROTOCOL`] are untouched.
//!
//! # Generations
//!
//! The host numbers every `run`; the number comes back in `started` and `done`,
//! and an `interrupt` carries the number of the run it targets. The runner acts
//! on an `interrupt` only while that very run is in progress, so a Stop that
//! arrives after the end of a run never hits the next one.

use serde::{Deserialize, Serialize};
use stokesforge_extensions::frame::WireMessage;

/// Version of the framed protocol: the one of `stokesforge-extensions`.
pub use stokesforge_extensions::handshake::PROTOCOL;

/// The variable that lowers the chunk size, for tests: both sides read it, so a
/// test does not have to move gigabytes to cross a chunk boundary.
pub const CHUNK_VARIABLE: &str = "STOKESFORGE_SCRIPT_CHUNK_F64";

/// Largest number of `f64` values a single frame of a `call` or `reply` carries:
/// the frame cap, or the value of [`CHUNK_VARIABLE`] when it is a smaller positive
/// number.
#[must_use]
pub fn chunk_f64() -> usize {
    std::env::var(CHUNK_VARIABLE)
        .ok()
        .and_then(|text| text.parse::<usize>().ok())
        .filter(|size| *size > 0)
        .map_or(MAX_CHUNK_F64, |size| size.min(MAX_CHUNK_F64))
}

/// The frame cap of protocol 1, in `f64` values.
const MAX_CHUNK_F64: usize = stokesforge_extensions::frame::MAX_BLOCK_F64;

/// The pieces a block is sent in: slices of at most [`chunk_f64`] values, at least
/// one (an empty block is one empty piece).
pub fn chunks(block: &[f64]) -> impl Iterator<Item = &[f64]> {
    let size = chunk_f64();
    let count = block.len().div_ceil(size).max(1);
    (0..count).map(move |index| {
        let start = index * size;
        &block[start..(start + size).min(block.len())]
    })
}

/// Number of `f64` values that hold `bytes` bytes.
#[must_use]
pub const fn block_len_for_bytes(bytes: usize) -> usize {
    bytes.div_ceil(8)
}

/// Packs bytes into `f64` values (the last one padded with zeros). Bit for bit:
/// [`unpack_bytes`] gives the same bytes back.
#[must_use]
pub fn pack_bytes(bytes: &[u8]) -> Vec<f64> {
    bytes
        .chunks(8)
        .map(|chunk| {
            let mut word = [0_u8; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            f64::from_le_bytes(word)
        })
        .collect()
}

/// The first `len` bytes held by a block made by [`pack_bytes`] (fewer if the
/// block is shorter).
#[must_use]
pub fn unpack_bytes(block: &[f64], len: usize) -> Vec<u8> {
    let mut bytes: Vec<u8> = block.iter().flat_map(|value| value.to_le_bytes()).collect();
    bytes.truncate(len);
    bytes
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// What a `run` carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Python text, run in the console's persistent namespace.
    Text,
    /// The bytes of a Python file, run in a fresh namespace.
    File,
}

/// Host to child.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostMessage {
    /// First message of the host.
    Hello {
        /// Protocol version of the host.
        protocol: u32,
    },
    /// Run a script. The block holds `len` bytes: the text or the file.
    Run {
        /// Number of this run.
        generation: u64,
        /// Text or file.
        source: Source,
        /// The path of a file, as the caller gave it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        /// Length in bytes of the source.
        len: usize,
    },
    /// The answer to a `call`. The block holds `len` values.
    Reply {
        /// The `id` of the call.
        id: u64,
        /// True: `result` and the block are the answer.
        ok: bool,
        /// The answer, a JSON value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<serde_json::Value>,
        /// Why not (`ok` false): `unknown_path`, `broken_reference`,
        /// `invalid_value`, `concurrent_write`, `unknown_theme`, `interrupted`,
        /// or anything else for a plain runtime error.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<String>,
        /// The message of the error.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
        /// Warnings the script must see through `warnings.warn`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        warnings: Vec<String>,
        /// Number of `f64` values in the block (of this frame).
        #[serde(default)]
        len: usize,
        /// More frames of this reply follow: this one is a chunk of the block.
        #[serde(default, skip_serializing_if = "is_false")]
        more: bool,
    },
    /// Stop the run of this generation, if it is still the one in progress.
    Interrupt {
        /// The run targeted.
        generation: u64,
    },
    /// End the process.
    Shutdown,
}

/// Child to host.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChildMessage {
    /// First message of the child.
    Hello {
        /// Protocol version of the child.
        protocol: u32,
    },
    /// The run is set up and the script is about to start: from now on a Stop is
    /// accepted.
    Started {
        /// The run.
        generation: u64,
    },
    /// The script calls an operation of the host.
    Call {
        /// Number of the call, chosen by the child.
        id: u64,
        /// The operation.
        op: String,
        /// Its arguments, a JSON value.
        #[serde(default)]
        args: serde_json::Value,
        /// Number of `f64` values in the block (of this frame).
        #[serde(default)]
        len: usize,
        /// More frames of this call follow: this one is a chunk of the block.
        #[serde(default, skip_serializing_if = "is_false")]
        more: bool,
    },
    /// The run ended. The block holds, in this order and in bytes, the standard
    /// output, the error output and (if `has_error`) the traceback.
    Done {
        /// The run.
        generation: u64,
        /// Length in bytes of what the script wrote to standard output.
        stdout_len: usize,
        /// Length in bytes of what it wrote to the error output.
        stderr_len: usize,
        /// The script raised an exception (not a clean `exit`).
        has_error: bool,
        /// Length in bytes of the traceback.
        #[serde(default)]
        error_len: usize,
        /// An interrupt was accepted for this run.
        interrupted: bool,
    },
    /// The process cannot go on.
    Error {
        /// A short machine word.
        kind: String,
        /// What happened, raw English.
        message: String,
    },
}

impl WireMessage for HostMessage {
    fn block_len(&self) -> usize {
        match self {
            HostMessage::Run { len, .. } => block_len_for_bytes(*len),
            HostMessage::Reply { len, .. } => *len,
            HostMessage::Hello { .. } | HostMessage::Interrupt { .. } | HostMessage::Shutdown => 0,
        }
    }
}

impl WireMessage for ChildMessage {
    fn block_len(&self) -> usize {
        match self {
            ChildMessage::Call { len, .. } => *len,
            ChildMessage::Done {
                stdout_len,
                stderr_len,
                error_len,
                ..
            } => block_len_for_bytes(stdout_len + stderr_len + error_len),
            ChildMessage::Hello { .. }
            | ChildMessage::Started { .. }
            | ChildMessage::Error { .. } => 0,
        }
    }
}

/// What a `done` held, split.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DoneText {
    /// Standard output.
    pub stdout: String,
    /// Error output.
    pub stderr: String,
    /// The traceback, if the script raised.
    pub error: Option<String>,
}

/// Splits the block of a `done`. Text is decoded as UTF-8, lossily: the runner
/// encodes with `errors="replace"`, so this only protects against a bad child.
#[must_use]
pub fn split_done(
    block: &[f64],
    stdout_len: usize,
    stderr_len: usize,
    has_error: bool,
    error_len: usize,
) -> DoneText {
    let bytes = unpack_bytes(block, stdout_len + stderr_len + error_len);
    let text = |range: std::ops::Range<usize>| {
        String::from_utf8_lossy(bytes.get(range).unwrap_or_default()).into_owned()
    };
    DoneText {
        stdout: text(0..stdout_len),
        stderr: text(stdout_len..stdout_len + stderr_len),
        error: has_error
            .then(|| text(stdout_len + stderr_len..stdout_len + stderr_len + error_len)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_extensions::frame::{read_message, write_message};

    #[test]
    fn bytes_survive_the_block_bit_for_bit() {
        for len in [0_usize, 1, 7, 8, 9, 1000] {
            // Every byte value, including the ones that make NaN payloads.
            let bytes: Vec<u8> = (0..len).map(|i| (i * 37 % 256) as u8).collect();
            let block = pack_bytes(&bytes);
            assert_eq!(block.len(), block_len_for_bytes(len));
            assert_eq!(unpack_bytes(&block, len), bytes, "{len}");
        }
        let nan_bytes = [0xff_u8, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f];
        let block = pack_bytes(&nan_bytes);
        assert_eq!(unpack_bytes(&block, 8), nan_bytes);
    }

    #[test]
    fn messages_round_trip_through_the_frame() {
        let messages = vec![
            HostMessage::Hello { protocol: PROTOCOL },
            HostMessage::Run {
                generation: 3,
                source: Source::File,
                path: Some("/tmp/a.py".into()),
                len: 11,
            },
            HostMessage::Reply {
                id: 5,
                ok: false,
                result: None,
                kind: Some("unknown_path".into()),
                message: Some("no such path".into()),
                warnings: vec!["careful".into()],
                len: 0,
                more: false,
            },
            HostMessage::Reply {
                id: 6,
                ok: true,
                result: None,
                kind: None,
                message: None,
                warnings: Vec::new(),
                len: 4,
                more: true,
            },
            HostMessage::Interrupt { generation: 9 },
            HostMessage::Shutdown,
        ];
        for message in messages {
            let block = vec![1.0; message.block_len()];
            let mut bytes = Vec::new();
            write_message(&mut bytes, &message, &block).unwrap();
            let (back, got): (HostMessage, _) = read_message(&mut bytes.as_slice()).unwrap();
            assert_eq!(back, message);
            assert_eq!(got, block);
        }
    }

    #[test]
    fn a_block_is_cut_into_whole_chunks_that_join_back() {
        std::env::set_var(CHUNK_VARIABLE, "4");
        let block: Vec<f64> = (0..10).map(f64::from).collect();
        let pieces: Vec<&[f64]> = chunks(&block).collect();
        assert_eq!(
            pieces.iter().map(|p| p.len()).collect::<Vec<_>>(),
            [4, 4, 2]
        );
        assert_eq!(pieces.concat(), block);
        // A multiple of the size does not end with an empty piece; an empty block is one piece.
        assert_eq!(chunks(&block[..8]).count(), 2);
        assert_eq!(chunks(&[]).count(), 1);
        std::env::remove_var(CHUNK_VARIABLE);
        assert_eq!(chunk_f64(), MAX_CHUNK_F64);
    }

    #[test]
    fn a_done_is_split_into_its_three_texts() {
        let bytes = b"outerrtrace";
        let block = pack_bytes(bytes);
        let split = split_done(&block, 3, 3, true, 5);
        assert_eq!(split.stdout, "out");
        assert_eq!(split.stderr, "err");
        assert_eq!(split.error.as_deref(), Some("trace"));
        assert_eq!(split_done(&[], 0, 0, false, 0).error, None);
    }
}
