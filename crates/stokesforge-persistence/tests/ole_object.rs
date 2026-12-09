//! OLE object (#610): a graph payload inside a compound file, read back from
//! the files the suites rewrite.
//!
//! `witnesses/ole-object-v1/`:
//! - `object.bin`: written by [`write`] from the payload of `figure.svg`;
//! - `probe.bin`: the reference writer of the study (4096-byte `Native` whose
//!   content is not ours);
//! - `powerpoint.bin`, `word.bin`: the embedded object as PowerPoint and Word
//!   saved it back (an extra `\x03ObjInfo` stream for Word). Their `Native`
//!   is the same 4096 bytes at offset 2560 as the probe's; the tests patch the
//!   start of those bytes into an envelope (`patched`).
//!
//! Regenerate `object.bin` (explicit gesture, additive format changes only):
//! `STOKESFORGE_REGENERATE_WITNESSES=1 cargo test -p stokesforge-persistence --test ole_object regenerate -- --ignored`

use std::path::PathBuf;

use stokesforge_persistence::graph_payload::{decode, extract};
use stokesforge_persistence::ole_object::{read, write};

/// Where the 4096-byte `Native` of the three foreign witnesses starts.
const NATIVE_AT: usize = 2560;
const NATIVE_LEN: usize = 4096;

fn witness(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/witnesses/ole-object-v1")
        .join(name)
}

fn figure_payload() -> Vec<u8> {
    let svg = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/witnesses/graph-payload-v1/figure.svg"),
    )
    .expect("figure");
    extract(&svg).expect("svg").expect("payload")
}

/// A witness whose `Native` now starts with an envelope header (`SFGP`,
/// version 1), and that `Native`.
fn patched(name: &str) -> (Vec<u8>, Vec<u8>) {
    let mut file = std::fs::read(witness(name)).expect("witness present");
    file[NATIVE_AT..NATIVE_AT + 8].copy_from_slice(b"SFGP\x01\0\0\0");
    let native = file[NATIVE_AT..NATIVE_AT + NATIVE_LEN].to_vec();
    (file, native)
}

/// `len` bytes of an envelope header followed by a pattern that tells every
/// 512-byte sector from its neighbours.
fn payload_of(len: usize) -> Vec<u8> {
    let mut bytes: Vec<u8> = (0..len)
        .map(|i| (i.wrapping_mul(31) ^ (i >> 9) ^ (i >> 17)) as u8)
        .collect();
    let head = b"SFGP\x01\0\0\0";
    let n = head.len().min(len);
    bytes[..n].copy_from_slice(&head[..n]);
    bytes
}

#[test]
fn the_reference_writer_file_is_reproduced_byte_for_byte() {
    let (file, native) = patched("probe.bin");
    assert_eq!(read(&file).expect("read"), Some(native.clone()));
    assert!(
        write(&native).expect("write") == file,
        "write differs from the reference writer"
    );
}

#[test]
fn files_saved_back_by_powerpoint_and_word_give_their_payload() {
    for name in ["powerpoint.bin", "word.bin"] {
        let (file, native) = patched(name);
        assert_eq!(read(&file).expect(name), Some(native), "{name}");
        let original = std::fs::read(witness(name)).expect("witness");
        assert_eq!(read(&original).expect(name), None, "{name} unpatched");
    }
}

#[test]
fn the_committed_object_reads_back_to_the_figure() {
    let file = std::fs::read(witness("object.bin")).expect("witness present");
    let payload = read(&file).expect("read").expect("ours");
    assert_eq!(payload, figure_payload());
    let (project, report) = decode(&payload).expect("decode");
    assert!(report.is_clean(), "{report:?}");
    let (expected, _) = decode(&figure_payload()).expect("expected");
    assert!(*project.tree() == *expected.tree());
}

#[test]
fn written_today_object_is_the_committed_one() {
    let committed = std::fs::read(witness("object.bin")).expect("witness present");
    assert!(
        write(&figure_payload()).expect("write") == committed,
        "the writer changed its bytes: objects already in documents would differ"
    );
}

#[test]
#[ignore = "explicit gesture: regenerates the witness of the current format"]
fn regenerate() {
    assert!(
        std::env::var_os("STOKESFORGE_REGENERATE_WITNESSES").is_some(),
        "set STOKESFORGE_REGENERATE_WITNESSES=1"
    );
    std::fs::create_dir_all(witness("")).expect("creation");
    std::fs::write(
        witness("object.bin"),
        write(&figure_payload()).expect("write"),
    )
    .expect("write");
}

#[test]
fn payloads_of_every_size_round_trip_and_writing_is_deterministic() {
    // Around the 4096-byte limit of the mini stream, the sector sizes and
    // the smallest envelope.
    for len in [8, 9, 63, 64, 65, 511, 512, 513, 4095, 4096, 4097, 100_000] {
        let payload = payload_of(len);
        let file = write(&payload).expect("write");
        assert_eq!(
            read(&file).expect("read").as_deref(),
            Some(&payload[..]),
            "{len}"
        );
        assert!(
            write(&payload).expect("again") == file,
            "{len} not deterministic"
        );
    }
}

/// 7.2 MB needs more than the 109 FAT sectors of the header (one DIFAT
/// sector); 16 MB needs two.
#[test]
fn payloads_past_the_header_fat_round_trip_through_difat_sectors() {
    for len in [7_200_000, 16_000_000] {
        let payload = payload_of(len);
        let file = write(&payload).expect("write");
        assert_eq!(
            u32::from_le_bytes(file[72..76].try_into().expect("count")),
            if len < 10_000_000 { 1 } else { 2 },
            "DIFAT sectors"
        );
        assert!(
            read(&file).expect("read").as_deref() == Some(&payload[..]),
            "{len}"
        );
    }
}

#[test]
#[ignore = "explicit gesture: the big files the orchestrator opens in the suites"]
fn write_the_big_files() {
    let dir = std::env::var_os("STOKESFORGE_BIG_OLE_DIR").expect("set STOKESFORGE_BIG_OLE_DIR");
    let dir = PathBuf::from(dir);
    std::fs::write(
        dir.join("big7.bin"),
        write(&payload_of(7_200_000)).expect("write"),
    )
    .expect("w");
    std::fs::write(
        dir.join("big16.bin"),
        write(&payload_of(16_000_000)).expect("write"),
    )
    .expect("w");
}
