//! Office document scan (#578): objects and pictures with data found in a zip
//! whatever the entries are called. The zips are built here.
//!
//! The real documents of the study (outside the repository) are read by the
//! `#[ignore]` test at the end, which skips when they are absent.

use std::path::PathBuf;

use miniz_oxide::deflate::compress_to_vec;
use stokesforge_persistence::graph_payload::{
    crc32, decode, embed_png, extract, GraphPayloadError,
};
use stokesforge_persistence::office_document::{entry_names, scan, Carrier, MAX_ENTRY_BYTES};
use stokesforge_persistence::ole_object;

struct Spec<'a> {
    name: &'a str,
    data: &'a [u8],
    method: u16,
    flags: u16,
    /// Bytes to deflate / store as they are, when not the plain deflate of `data`.
    raw: Option<Vec<u8>>,
    declared: Option<u32>,
    crc: Option<u32>,
    descriptor: bool,
    zip64: bool,
}

fn spec<'a>(name: &'a str, data: &'a [u8], method: u16) -> Spec<'a> {
    Spec {
        name,
        data,
        method,
        flags: 0,
        raw: None,
        declared: None,
        crc: None,
        descriptor: false,
        zip64: false,
    }
}

fn zip(specs: &[Spec]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for s in specs {
        let body = match (&s.raw, s.method) {
            (Some(raw), _) => raw.clone(),
            (None, 8) => compress_to_vec(s.data, 6),
            _ => s.data.to_vec(),
        };
        let crc = s.crc.unwrap_or_else(|| crc32(s.data));
        let size = s.declared.unwrap_or(s.data.len() as u32);
        let flags = s.flags | if s.descriptor { 8 } else { 0 };
        let at = out.len() as u32;
        out.extend_from_slice(&[b'P', b'K', 3, 4, 20, 0]);
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&s.method.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        let (lc, ls, lu) = if s.descriptor {
            (0, 0, 0)
        } else {
            (crc, body.len() as u32, size)
        };
        for v in [lc, ls, lu] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&(s.name.len() as u16).to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(s.name.as_bytes());
        out.extend_from_slice(&body);
        if s.descriptor {
            for v in [crc, body.len() as u32, size] {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        let (cs, us) = if s.zip64 {
            (0xFFFF_FFFF, 0xFFFF_FFFF)
        } else {
            (body.len() as u32, size)
        };
        central.extend_from_slice(&[b'P', b'K', 1, 2, 20, 0, 20, 0]);
        central.extend_from_slice(&flags.to_le_bytes());
        central.extend_from_slice(&s.method.to_le_bytes());
        central.extend_from_slice(&[0; 4]);
        for v in [crc, cs, us] {
            central.extend_from_slice(&v.to_le_bytes());
        }
        central.extend_from_slice(&(s.name.len() as u16).to_le_bytes());
        central.extend_from_slice(&[0; 12]);
        central.extend_from_slice(&at.to_le_bytes());
        central.extend_from_slice(s.name.as_bytes());
    }
    let offset = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&[b'P', b'K', 5, 6, 0, 0, 0, 0]);
    out.extend_from_slice(&(specs.len() as u16).to_le_bytes());
    out.extend_from_slice(&(specs.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&offset.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out
}

fn payload() -> Vec<u8> {
    let svg = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/witnesses/graph-payload-v1/figure.svg"),
    )
    .unwrap();
    extract(&svg).unwrap().unwrap()
}

fn object() -> Vec<u8> {
    ole_object::write(&payload()).unwrap()
}

#[test]
fn a_deflated_object_in_a_presentation_is_found() {
    let bin = object();
    let doc = zip(&[
        spec("[Content_Types].xml", b"<Types/>", 8),
        spec("ppt/embeddings/oleObject1.bin", &bin, 8),
    ]);
    let rows = scan(&doc).unwrap().found;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].entry, "ppt/embeddings/oleObject1.bin");
    assert_eq!(rows[0].carrier, Carrier::Object);
    let got = rows[0].payload.as_ref().unwrap();
    assert_eq!(got, &payload());
    decode(got).unwrap();
    assert_eq!(
        entry_names(&doc).unwrap(),
        ["[Content_Types].xml", "ppt/embeddings/oleObject1.bin"]
    );
}

#[test]
fn an_odf_object_at_the_zip_root_is_found() {
    let bin = object();
    let doc = zip(&[spec("mimetype", b"x", 0), spec("Object 1", &bin, 0)]);
    let rows = scan(&doc).unwrap().found;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].entry, "Object 1");
}

#[test]
fn a_compound_file_without_our_stream_is_not_found() {
    // The right CLSID and ProgID, a Native that is not ours.
    let mut other = payload();
    other[..4].copy_from_slice(b"XXXX");
    let mut fake = object();
    // Same layout, so the Native bytes are in place: patch the envelope magic.
    let at = fake
        .windows(4)
        .position(|w| w == b"SFGP")
        .expect("magic in the mini stream or sectors");
    fake[at..at + 4].copy_from_slice(b"XXXX");
    let doc = zip(&[
        spec("word/embeddings/oleObject1.bin", &fake, 8),
        spec("word/embeddings/random.bin", &[7u8; 5000], 8),
    ]);
    assert!(scan(&doc).unwrap().found.is_empty());
}

#[test]
fn sizes_come_from_the_central_directory_not_the_local_header() {
    let bin = object();
    let mut s = spec("Object 1", &bin, 8);
    s.descriptor = true;
    let rows = scan(&zip(&[s])).unwrap().found;
    assert_eq!(rows.len(), 1);
    assert!(rows[0].payload.is_ok());
}

#[test]
fn a_zip_bomb_is_unreadable_and_the_scan_goes_on() {
    let bin = object();
    let zeros = vec![0u8; 200 << 20];
    let bomb = compress_to_vec(&zeros, 1);
    drop(zeros);
    // Declared small: the inflate stops at the declared size.
    let mut small = spec("bomb1.bin", b"", 8);
    small.raw = Some(bomb.clone());
    small.declared = Some(1000);
    small.crc = Some(0);
    // Declared over the cap: refused before any inflate.
    let mut big = spec("bomb2.bin", b"", 8);
    big.raw = Some(bomb);
    big.declared = Some(MAX_ENTRY_BYTES as u32 + 1);
    big.crc = Some(0);
    let started = std::time::Instant::now();
    let scanned = scan(&zip(&[small, big, spec("Object 1", &bin, 8)])).unwrap();
    assert_eq!(scanned.unreadable, ["bomb1.bin", "bomb2.bin"]);
    assert_eq!(scanned.found.len(), 1);
    assert!(scanned.found[0].payload.is_ok());
    // A full inflate of 200 MB takes far longer than the 1 KB limit does.
    assert!(started.elapsed() < std::time::Duration::from_millis(500));
}

#[test]
fn identical_objects_collapse_into_one_row() {
    let bin = object();
    let doc = zip(&[
        spec("ppt/embeddings/oleObject1.bin", &bin, 8),
        spec("ppt/embeddings/oleObject2.bin", &bin, 0),
    ]);
    let rows = scan(&doc).unwrap().found;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].copies, 2);
    assert_eq!(rows[0].entry, "ppt/embeddings/oleObject1.bin");
}

#[test]
fn an_entry_of_ours_with_a_bad_crc_is_an_error_row() {
    let bin = object();
    let mut broken = spec("ppt/embeddings/oleObject1.bin", &bin, 0);
    broken.crc = Some(1);
    // A foreign entry with a bad CRC gives nothing.
    let mut foreign = spec("ppt/media/a.xml", b"<a/>", 0);
    foreign.crc = Some(1);
    let doc = zip(&[
        broken,
        foreign,
        spec("ppt/embeddings/oleObject2.bin", &bin, 8),
    ]);
    let scanned = scan(&doc).unwrap();
    assert!(scanned.unreadable.is_empty());
    let rows = scanned.found;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].carrier, Carrier::Object);
    assert!(rows[0].payload.is_err());
    assert!(rows[1].payload.is_ok());
}

#[test]
fn unreadable_foreign_entries_are_listed_without_a_row() {
    let bin = object();
    let mut encrypted = spec("a.bin", &bin, 0);
    encrypted.flags = 1;
    let method = spec("b.bin", &bin, 12);
    let mut big = spec("c.bin", &bin, 0);
    big.zip64 = true;
    let doc = zip(&[encrypted, method, big, spec("Object 1", &bin, 8)]);
    let scanned = scan(&doc).unwrap();
    assert_eq!(scanned.unreadable, ["a.bin", "b.bin", "c.bin"]);
    assert_eq!(scanned.found.len(), 1);
    assert!(scanned.found[0].payload.is_ok());
}

#[test]
fn a_foreign_damaged_compound_file_or_picture_gives_no_row() {
    let mut cfb = object();
    cfb.truncate(700);
    let at = cfb.windows(4).position(|w| w == b"SFGP");
    assert!(at.is_none(), "the magic is cut off");
    let png = [&b"\x89PNG\r\n\x1a\n"[..], &[0, 0, 0, 13, b'I', b'H', 1]].concat();
    let doc = zip(&[
        spec("xl/embeddings/oleObject1.bin", &cfb, 8),
        spec("xl/media/image1.png", &png, 8),
    ]);
    let scanned = scan(&doc).unwrap();
    assert!(scanned.found.is_empty() && scanned.unreadable.is_empty());
}

#[test]
fn not_a_zip_or_a_truncated_one_is_malformed() {
    assert!(matches!(
        scan(b"plain text, nothing like a zip"),
        Err(GraphPayloadError::Malformed(_))
    ));
    assert!(matches!(scan(&[]), Err(GraphPayloadError::Malformed(_))));
    let doc = zip(&[spec("Object 1", &object(), 8)]);
    assert!(matches!(
        scan(&doc[..doc.len() - 30]),
        Err(GraphPayloadError::Malformed(_))
    ));
}

#[test]
fn a_picture_with_data_is_found() {
    let png = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/witnesses/graph-payload-v1/figure.png"),
    )
    .unwrap();
    let with_data = embed_png(&png, &payload()).unwrap();
    let doc = zip(&[
        spec("ppt/media/image1.png", &with_data, 8),
        spec("ppt/media/image2.png", &png, 8),
    ]);
    let rows = scan(&doc).unwrap().found;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].carrier, Carrier::Picture);
    assert_eq!(rows[0].entry, "ppt/media/image1.png");
    // The same graph as an object and as a picture: one row, the object wins.
    let both = zip(&[
        spec("ppt/media/image1.png", &with_data, 8),
        spec("ppt/embeddings/oleObject1.bin", &object(), 8),
    ]);
    let rows = scan(&both).unwrap().found;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].carrier, Carrier::Object);
    assert_eq!(rows[0].copies, 2);
    assert_eq!(rows[0].entry, "ppt/media/image1.png");
}

/// Timings on the real documents of the study; skips when absent.
#[test]
#[ignore = "needs documents outside the repository"]
fn real_documents_of_the_study() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    for (path, found) in [
        ("579-essai-ole/fichiers/1-objet-petit.pptx", 1),
        ("579-essai-ole/fichiers/2-objet-gros.pptx", 1),
        ("558-kit-ole (2)/retour/w1.docx", 0),
    ] {
        let Ok(bytes) = std::fs::read(base.join(path)) else {
            eprintln!("skipped: {path}");
            continue;
        };
        let t = std::time::Instant::now();
        let rows = scan(&bytes).unwrap().found;
        eprintln!("{path}: {} row(s) in {:?}", rows.len(), t.elapsed());
        assert_eq!(rows.len(), found, "{path}");
        assert!(rows.iter().all(|r| r.payload.is_ok()));
    }
}
