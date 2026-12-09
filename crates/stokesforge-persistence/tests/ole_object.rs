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

use stokesforge_persistence::clipboard::MAX_OBJECT_CLIPBOARD_BYTES;
use stokesforge_persistence::graph_payload::{decode, extract, GraphPayloadError, PAYLOAD_VERSION};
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

// ---- Damaged and foreign files, built from the written layout ----
//
// `write` of a 8192-byte payload puts: header, FAT (sector 0), directory
// (1), mini FAT (2), mini stream (3), `Native` from sector 4 on; the
// directory holds the root (0), `\x01Ole` (1), `Native` (2), `\x01CompObj`
// (3). A 3000-byte payload lives in the mini stream instead.

const BIG: usize = 8192;
const SMALL: usize = 3000;
const NO_STREAM: u32 = 0xFFFF_FFFF;
const END: u32 = 0xFFFF_FFFE;

fn entry_at(id: usize) -> usize {
    1024 + 128 * id
}

fn get32(file: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(file[at..at + 4].try_into().expect("4 bytes"))
}

fn put32(file: &mut [u8], at: usize, value: u32) {
    file[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put64(file: &mut [u8], at: usize, value: u64) {
    file[at..at + 8].copy_from_slice(&value.to_le_bytes());
}

fn put16(file: &mut [u8], at: usize, value: u16) {
    file[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

/// `write` of a payload of `len` bytes, after checking the layout this
/// section relies on (a changed layout fails here, not in a hostile case).
fn written(len: usize) -> Vec<u8> {
    let file = write(&payload_of(len)).expect("write");
    assert_eq!(&file[entry_at(2)..entry_at(2) + 2], b"N\0", "Native entry");
    assert_eq!(read(&file).expect("read").map(|p| p.len()), Some(len));
    file
}

fn native_start(file: &[u8]) -> u32 {
    get32(file, entry_at(2) + 116)
}

fn native_size_at() -> usize {
    entry_at(2) + 120
}

/// The reason of a `Malformed`: every hostile case pins its own, so that a
/// file damaged elsewhere than intended cannot pass.
fn malformed(file: &[u8]) -> &'static str {
    match read(file) {
        Err(GraphPayloadError::Malformed(why)) => why,
        other => panic!("expected Malformed, got {other:?}"),
    }
}

fn rename_entry(file: &mut [u8], id: usize, name: &str) {
    let at = entry_at(id);
    file[at..at + 64].fill(0);
    for (i, unit) in name.encode_utf16().chain([0]).enumerate() {
        put16(file, at + 2 * i, unit);
        put16(file, at + 64, (2 * (i + 1)) as u16);
    }
}

#[test]
fn an_envelope_of_a_newer_version_is_still_read_and_decode_refuses_it() {
    // A mini stream (the figure) and a regular one.
    for mut payload in [figure_payload(), payload_of(8192)] {
        payload[4..8].copy_from_slice(&(PAYLOAD_VERSION + 1).to_le_bytes());
        let file = write(&payload).expect("write");
        let read_back = read(&file).expect("read").expect("ours");
        assert_eq!(read_back, payload);
        assert!(matches!(
            decode(&read_back),
            Err(GraphPayloadError::NewerVersion { found, supported })
                if found == PAYLOAD_VERSION + 1 && supported == PAYLOAD_VERSION
        ));
    }
}

#[test]
fn write_refuses_what_is_not_an_envelope_or_is_over_the_cap() {
    assert!(matches!(
        write(b"hello"),
        Err(GraphPayloadError::Malformed(_))
    ));
    assert!(matches!(write(b""), Err(GraphPayloadError::Malformed(_))));
    let mut huge = vec![0u8; MAX_OBJECT_CLIPBOARD_BYTES / 4 * 3 + 1];
    huge[..4].copy_from_slice(b"SFGP");
    assert!(matches!(
        write(&huge),
        Err(GraphPayloadError::TooLarge { .. })
    ));
}

#[test]
fn files_that_are_not_ours_give_none() {
    let svg = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/witnesses/graph-payload-v1/figure.svg"),
    )
    .expect("svg");
    let png = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/witnesses/graph-payload-v1/figure.png"),
    )
    .expect("png");
    for (what, file) in [
        ("plain bytes", b"hello world, not a compound file".to_vec()),
        ("svg", svg),
        ("png", png),
        ("empty", Vec::new()),
        (
            "signature only",
            vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1][..4].to_vec(),
        ),
    ] {
        assert_eq!(read(&file).expect(what), None, "{what}");
    }
    // A compound file cut inside its header is damaged, not foreign.
    assert_eq!(
        malformed(&written(BIG)[..300]),
        "truncated compound file header"
    );

    for len in [BIG, SMALL] {
        // A compound file without `Native`.
        let mut file = written(len);
        rename_entry(&mut file, 2, "Nativf");
        assert_eq!(read(&file).expect("no Native"), None, "{len}");

        // A `Native` that is not an envelope, even declaring 100 MB.
        let mut file = written(len);
        let at = if len == BIG {
            512 * (native_start(&file) as usize + 1)
        } else {
            512 * 4 + 64 * native_start(&file) as usize
        };
        file[at] = b'X';
        assert_eq!(read(&file).expect("foreign Native"), None, "{len}");
        put64(&mut file, native_size_at(), 100_000_000);
        assert_eq!(read(&file).expect("foreign and huge"), None, "{len} huge");
    }

    // `Native` only inside a sub-storage: the root has none.
    let mut file = written(BIG);
    put32(&mut file, entry_at(0) + 76, 1);
    file[entry_at(1) + 66] = 1;
    put32(&mut file, entry_at(1) + 76, 2);
    put32(&mut file, entry_at(1) + 68, NO_STREAM);
    put32(&mut file, entry_at(1) + 72, NO_STREAM);
    put32(&mut file, entry_at(2) + 68, NO_STREAM);
    put32(&mut file, entry_at(2) + 72, NO_STREAM);
    assert_eq!(read(&file).expect("sub-storage"), None);
}

#[test]
fn our_native_over_the_cap_is_too_large_even_when_the_file_is_small() {
    let mut file = written(BIG);
    put64(&mut file, native_size_at(), 100_000_000);
    assert!(matches!(
        read(&file),
        Err(GraphPayloadError::TooLarge { limit }) if limit == MAX_OBJECT_CLIPBOARD_BYTES
    ));
}

#[test]
fn identity_is_never_required() {
    for len in [BIG, SMALL] {
        let payload = payload_of(len);
        let mut file = written(len);
        // No CLSID, and no CompObj: unlinked from the tree and erased.
        file[entry_at(0) + 80..entry_at(0) + 96].fill(0);
        put32(&mut file, entry_at(2) + 72, NO_STREAM);
        file[entry_at(3)..entry_at(3) + 128].fill(0);
        assert_eq!(
            read(&file).expect("no identity").as_deref(),
            Some(&payload[..]),
            "{len}"
        );
    }

    // Version 3 sizes: the high half is garbage.
    let mut file = written(BIG);
    put32(&mut file, native_size_at() + 4, 0xDEAD_BEEF);
    assert_eq!(read(&file).expect("masked").map(|p| p.len()), Some(BIG));

    // The last sector cut short (a rewriter that does not pad).
    let payload = payload_of(5000);
    let mut file = write(&payload).expect("write");
    let padding = 10 * 512 - 5000;
    file.truncate(file.len() - padding);
    assert_eq!(file.len() % 512, 512 - padding % 512);
    assert_eq!(
        read(&file).expect("unpadded").as_deref(),
        Some(&payload[..])
    );
}

/// A version 4 file written by hand: 4096-byte sectors, the header being the
/// first one, a root and `Native` in the directory, no mini stream.
fn v4_file(payload: &[u8]) -> Vec<u8> {
    let sector = 4096;
    let count = payload.len().div_ceil(sector);
    let mut file = vec![0u8; sector * (3 + count)];
    file[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    put16(&mut file, 24, 0x3E);
    put16(&mut file, 26, 4);
    put16(&mut file, 28, 0xFFFE);
    put16(&mut file, 30, 12);
    put16(&mut file, 32, 6);
    put32(&mut file, 40, 1);
    put32(&mut file, 44, 1);
    put32(&mut file, 48, 1);
    put32(&mut file, 56, 4096);
    put32(&mut file, 60, END);
    put32(&mut file, 68, END);
    for i in 0..109 {
        put32(&mut file, 76 + 4 * i, if i == 0 { 0 } else { NO_STREAM });
    }
    // FAT in sector 0, directory in 1, Native from 2.
    let fat = sector;
    for i in 0..1024 {
        put32(&mut file, fat + 4 * i, NO_STREAM);
    }
    put32(&mut file, fat, 0xFFFF_FFFD);
    put32(&mut file, fat + 4, END);
    for i in 0..count {
        let next = if i + 1 < count { 3 + i as u32 } else { END };
        put32(&mut file, fat + 4 * (2 + i), next);
    }
    let dir = 2 * sector;
    file[dir..dir + 128 * 32].fill(0);
    for id in 0..32 {
        for off in [68, 72, 76] {
            put32(&mut file, dir + 128 * id + off, NO_STREAM);
        }
    }
    rename_at(&mut file, dir, "Root Entry");
    file[dir + 66] = 5;
    put32(&mut file, dir + 76, 1);
    put32(&mut file, dir + 116, END);
    rename_at(&mut file, dir + 128, "Native");
    file[dir + 128 + 66] = 2;
    put32(&mut file, dir + 128 + 116, 2);
    put64(&mut file, dir + 128 + 120, payload.len() as u64);
    file[3 * sector..3 * sector + payload.len()].copy_from_slice(payload);
    file
}

fn rename_at(file: &mut [u8], at: usize, name: &str) {
    for (i, unit) in name.encode_utf16().chain([0]).enumerate() {
        put16(file, at + 2 * i, unit);
        put16(file, at + 64, (2 * (i + 1)) as u16);
    }
}

#[test]
fn a_hand_made_version_4_file_is_read() {
    let payload = payload_of(5000);
    let file = v4_file(&payload);
    assert_eq!(read(&file).expect("v4").as_deref(), Some(&payload[..]));
}

#[test]
fn hostile_compound_files_are_refused_quickly_for_the_intended_reason() {
    // (file, why) pairs; the stream is ours (its first sector holds SFGP)
    // wherever the fault is after it.
    let mut cases: Vec<(&str, Vec<u8>, &str)> = Vec::new();
    let mut add = |name, len: usize, damage: &dyn Fn(&mut Vec<u8>), why| {
        let mut file = written(len);
        damage(&mut file);
        cases.push((name, file, why));
    };

    add("FAT loop", BIG, &|f| put32(f, 512 + 4 * 5, 4), "chain loop");
    add(
        "FAT free link",
        BIG,
        &|f| put32(f, 512 + 4 * 5, NO_STREAM),
        "broken chain",
    );
    add(
        "FAT link out of range",
        BIG,
        &|f| put32(f, 512 + 4 * 7, 0x7000),
        "sector out of range",
    );
    add(
        "chain too short",
        BIG,
        &|f| put32(f, 512 + 4 * 6, END),
        "stream shorter than its size",
    );
    add(
        "size over the file",
        BIG,
        &|f| put64(f, native_size_at(), 10_000_000),
        "stream larger than the file",
    );
    add(
        "mini FAT loop",
        SMALL,
        &|f| {
            let start = native_start(f) as usize;
            put32(f, 1536 + 4 * (start + 1), start as u32);
        },
        "chain loop",
    );
    add(
        "mini FAT link out of range",
        SMALL,
        &|f| {
            let start = native_start(f) as usize;
            put32(f, 1536 + 4 * (start + 1), 0x6000);
        },
        "sector out of range",
    );
    add(
        "mini stream cut short",
        SMALL,
        &|f| put64(f, entry_at(0) + 120, 5120),
        "stream shorter than its size",
    );
    add(
        "mini stream over the file",
        SMALL,
        &|f| put64(f, entry_at(0) + 120, 10_000_000),
        "mini stream larger than the file",
    );
    add(
        "directory loop",
        BIG,
        &|f| put32(f, entry_at(2) + 68, 2),
        "directory loop",
    );
    add(
        "directory sibling cycle",
        BIG,
        &|f| put32(f, entry_at(3) + 68, 2),
        "directory loop",
    );
    add(
        "child out of range",
        BIG,
        &|f| put32(f, entry_at(2) + 68, 999),
        "directory entry out of range",
    );
    add(
        "directory chain loop",
        BIG,
        &|f| put32(f, 512 + 4, 1),
        "chain loop",
    );
    add(
        "two Native",
        BIG,
        &|f| rename_entry(f, 1, "native"),
        "two Native streams",
    );
    add(
        "FAT count u32::MAX",
        BIG,
        &|f| put32(f, 44, u32::MAX),
        "sector count beyond the file",
    );
    add(
        "DIFAT count u32::MAX",
        BIG,
        &|f| put32(f, 72, u32::MAX),
        "sector count beyond the file",
    );
    add(
        "sector shift 10",
        BIG,
        &|f| put16(f, 30, 10),
        "unsupported sector size",
    );
    add(
        "sector shift 13",
        BIG,
        &|f| put16(f, 30, 13),
        "unsupported sector size",
    );
    add(
        "mini shift 7",
        BIG,
        &|f| put16(f, 32, 7),
        "unsupported sector size",
    );
    add(
        "version 5",
        BIG,
        &|f| put16(f, 26, 5),
        "unsupported compound file version",
    );
    add(
        "byte order",
        BIG,
        &|f| put16(f, 28, 0xFFFF),
        "unsupported compound file version",
    );
    add(
        "empty directory",
        BIG,
        &|f| put32(f, 48, END),
        "empty directory",
    );

    // Header says 300 FAT sectors, 109 in the header and the rest behind a
    // DIFAT sector that links to itself.
    let mut difat = write(&payload_of(300_000)).expect("write");
    put32(&mut difat, 44, 300);
    for i in 1..109 {
        put32(&mut difat, 76 + 4 * i, 0);
    }
    put32(&mut difat, 68, 20);
    put32(&mut difat, 72, 3);
    for i in 0..127 {
        put32(&mut difat, 512 * 21 + 4 * i, 0);
    }
    put32(&mut difat, 512 * 21 + 4 * 127, 20);
    cases.push(("DIFAT loop", difat, "DIFAT loop"));

    let started = std::time::Instant::now();
    for (name, file, why) in &cases {
        assert_eq!(malformed(file), *why, "{name}");
    }
    assert!(
        started.elapsed().as_secs() < 5,
        "slow: {:?}",
        started.elapsed()
    );
}

#[test]
fn no_cut_or_flipped_file_panics_and_a_cut_one_never_gives_another_payload() {
    for name in ["probe.bin", "powerpoint.bin", "word.bin", "object.bin"] {
        let (file, expected) = if name == "object.bin" {
            (
                std::fs::read(witness(name)).expect("witness"),
                figure_payload(),
            )
        } else {
            patched(name)
        };
        for len in 0..file.len() {
            if let Ok(Some(payload)) = read(&file[..len]) {
                assert!(payload == expected, "{name} cut at {len}");
            }
        }
        let mut flipped = file.clone();
        for at in 0..flipped.len() {
            for bit in 0..8 {
                flipped[at] ^= 1 << bit;
                let _ = read(&flipped);
                flipped[at] ^= 1 << bit;
            }
        }
        assert_eq!(
            read(&flipped).expect("restored").as_deref(),
            Some(&expected[..]),
            "{name}"
        );
    }
}
