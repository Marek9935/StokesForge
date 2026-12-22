//! Office document scan (#578): objects and pictures with data found in a zip
//! whatever the entries are called. The zips are built here.
//!
//! The real documents of the study (outside the repository) are read by the
//! `#[ignore]` test at the end, which skips when they are absent.

use std::io::{Cursor, Write};
use std::path::PathBuf;

use stokesforge_persistence::graph_payload::{decode, embed_png, extract, GraphPayloadError};
use stokesforge_persistence::office_document::{entry_names, scan, Carrier, MAX_ENTRY_BYTES};
use stokesforge_persistence::ole_object;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const DEFLATE: CompressionMethod = CompressionMethod::Deflated;
const STORE: CompressionMethod = CompressionMethod::Stored;

fn options(method: CompressionMethod) -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(method)
}

/// A zip of `(path, bytes, method)` entries, made by the `zip` crate.
fn zip(entries: &[(&str, &[u8], CompressionMethod)]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data, method) in entries {
        writer.start_file(*name, options(*method)).unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// Overwrite a field of the headers of entry `name`: `local` and `central` are
/// (offset in the header, new bytes). Used to make what the writer will not.
fn patch(doc: &mut [u8], name: &str, local: (usize, &[u8]), central: (usize, &[u8])) {
    let mut hits = 0;
    for at in 0..doc.len().saturating_sub(46) {
        let (signature, name_at, field) = match &doc[at..at + 4] {
            b"PK\x03\x04" => (true, at + 30, local),
            b"PK\x01\x02" => (true, at + 46, central),
            _ => (false, 0, local),
        };
        if signature && doc.get(name_at..name_at + name.len()) == Some(name.as_bytes()) {
            let len_at = if name_at == at + 30 { at + 26 } else { at + 28 };
            if usize::from(u16::from_le_bytes([doc[len_at], doc[len_at + 1]])) == name.len() {
                doc[at + field.0..at + field.0 + field.1.len()].copy_from_slice(field.1);
                hits += 1;
            }
        }
    }
    assert_eq!(hits, 2, "both headers of {name} patched");
}

/// Local header offsets: flags 6, method 8, CRC 14, sizes 18 and 22. Central
/// directory offsets: flags 8, method 10, CRC 16, sizes 20 and 24.
fn set_crc(doc: &mut [u8], name: &str, crc: u32) {
    patch(
        doc,
        name,
        (14, &crc.to_le_bytes()),
        (16, &crc.to_le_bytes()),
    );
}

fn set_size(doc: &mut [u8], name: &str, size: u32) {
    patch(
        doc,
        name,
        (22, &size.to_le_bytes()),
        (24, &size.to_le_bytes()),
    );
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

/// Another graph: the same envelope with one more byte (the object writer
/// only checks the magic).
fn other_object() -> Vec<u8> {
    let mut other = payload();
    other.push(0);
    ole_object::write(&other).unwrap()
}

#[test]
fn a_deflated_object_in_a_presentation_is_found() {
    let bin = object();
    let doc = zip(&[
        ("[Content_Types].xml", b"<Types/>", DEFLATE),
        ("ppt/embeddings/oleObject1.bin", &bin, DEFLATE),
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
    let doc = zip(&[("mimetype", b"x", STORE), ("Object 1", &bin, STORE)]);
    let rows = scan(&doc).unwrap().found;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].entry, "Object 1");
}

#[test]
fn a_compound_file_without_our_stream_is_not_found() {
    // The right layout, a Native that is not ours: patch the envelope magic.
    let mut fake = object();
    let at = fake
        .windows(4)
        .position(|w| w == b"SFGP")
        .expect("magic in the mini stream or sectors");
    fake[at..at + 4].copy_from_slice(b"XXXX");
    let doc = zip(&[
        ("word/embeddings/oleObject1.bin", &fake, DEFLATE),
        ("word/embeddings/random.bin", &[7u8; 5000], DEFLATE),
    ]);
    assert!(scan(&doc).unwrap().found.is_empty());
}

#[test]
fn an_entry_with_a_data_descriptor_is_found() {
    // The streaming writer leaves the local header sizes at zero and writes a
    // data descriptor after the data.
    let bin = object();
    let mut writer = ZipWriter::new_stream(Vec::new());
    writer.start_file("Object 1", options(DEFLATE)).unwrap();
    writer.write_all(&bin).unwrap();
    let doc = writer.finish().unwrap().into_inner();
    assert_ne!(doc[6] & 8, 0, "the entry has a data descriptor");
    let rows = scan(&doc).unwrap().found;
    assert_eq!(rows.len(), 1);
    assert!(rows[0].payload.is_ok());
}

#[test]
fn a_zip_bomb_is_unreadable_and_the_scan_goes_on() {
    let bin = object();
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let fast = options(DEFLATE).compression_level(Some(1));
    for name in ["bomb1.bin", "bomb2.bin"] {
        writer.start_file(name, fast).unwrap();
        let zeros = vec![0u8; 1 << 20];
        for _ in 0..100 {
            writer.write_all(&zeros).unwrap();
        }
    }
    writer.start_file("Object 1", options(DEFLATE)).unwrap();
    writer.write_all(&bin).unwrap();
    let mut doc = writer.finish().unwrap().into_inner();
    // Declared small: the read stops at the declared size.
    set_size(&mut doc, "bomb1.bin", 1000);
    // Declared over the cap: refused before any inflate.
    set_size(&mut doc, "bomb2.bin", MAX_ENTRY_BYTES as u32 + 1);
    let started = std::time::Instant::now();
    let scanned = scan(&doc).unwrap();
    assert_eq!(scanned.unreadable, ["bomb1.bin", "bomb2.bin"]);
    assert_eq!(scanned.found.len(), 1);
    assert!(scanned.found[0].payload.is_ok());
    // A full inflate of 100 MB takes far longer than the 1 KB limit does.
    assert!(started.elapsed() < std::time::Duration::from_millis(500));
}

#[test]
fn identical_objects_collapse_into_one_row() {
    let bin = object();
    let doc = zip(&[
        ("ppt/embeddings/oleObject1.bin", &bin, DEFLATE),
        ("ppt/embeddings/oleObject2.bin", &bin, STORE),
    ]);
    let rows = scan(&doc).unwrap().found;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].copies, 2);
    assert_eq!(rows[0].entry, "ppt/embeddings/oleObject1.bin");
}

#[test]
fn an_entry_of_ours_with_a_bad_crc_is_an_error_row() {
    let bin = object();
    let mut doc = zip(&[
        ("ppt/embeddings/oleObject1.bin", &bin, STORE),
        ("ppt/media/a.xml", b"<a/>", STORE),
        ("ppt/embeddings/oleObject2.bin", &bin, DEFLATE),
    ]);
    set_crc(&mut doc, "ppt/embeddings/oleObject1.bin", 1);
    // A foreign entry with a bad CRC gives nothing.
    set_crc(&mut doc, "ppt/media/a.xml", 1);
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
    let mut doc = zip(&[
        ("a.bin", &bin, STORE),
        ("b.bin", &bin, STORE),
        ("Object 1", &bin, DEFLATE),
    ]);
    // Encrypted flag, and a compression method the build does not read.
    patch(&mut doc, "a.bin", (6, &[1, 0]), (8, &[1, 0]));
    patch(&mut doc, "b.bin", (8, &[12, 0]), (10, &[12, 0]));
    let scanned = scan(&doc).unwrap();
    assert_eq!(scanned.unreadable, ["a.bin", "b.bin"]);
    assert_eq!(scanned.found.len(), 1);
    assert!(scanned.found[0].payload.is_ok());
}

#[test]
fn a_zip64_entry_is_read() {
    let bin = object();
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .start_file("a.bin", options(DEFLATE).large_file(true))
        .unwrap();
    writer.write_all(&bin).unwrap();
    let doc = writer.finish().unwrap().into_inner();
    let scanned = scan(&doc).unwrap();
    assert!(scanned.unreadable.is_empty());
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
        ("xl/embeddings/oleObject1.bin", &cfb, DEFLATE),
        ("xl/media/image1.png", &png, DEFLATE),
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
    let doc = zip(&[("Object 1", &object(), DEFLATE)]);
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
        ("ppt/media/image1.png", &with_data, DEFLATE),
        ("ppt/media/image2.png", &png, DEFLATE),
    ]);
    let rows = scan(&doc).unwrap().found;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].carrier, Carrier::Picture);
    assert_eq!(rows[0].entry, "ppt/media/image1.png");
    // The same graph as an object and as a picture: one row, the object wins.
    let both = zip(&[
        ("ppt/media/image1.png", &with_data, DEFLATE),
        ("ppt/embeddings/oleObject1.bin", &object(), DEFLATE),
    ]);
    let rows = scan(&both).unwrap().found;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].carrier, Carrier::Object);
    assert_eq!(rows[0].copies, 2);
    assert_eq!(rows[0].entry, "ppt/media/image1.png");
}

// ----------------------------------------------------------------- slides ---

const PRESENTATION: &str = r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst>
<p:sldId id="256" r:id="rId7"/><p:sldId id="257" r:id="rId5"/><p:sldId id="258" r:id="rId6"/>
</p:sldIdLst></p:presentation>"#;

/// The order is slide2.xml, slide1.xml, slide3.xml.
const PRESENTATION_RELS: &str = r#"<Relationships>
<Relationship Id="rId5" Type="t" Target="slides/slide1.xml"/>
<Relationship Id="rId6" Type="t" Target="slides/slide3.xml"/>
<Relationship Id="rId7" Type="t" Target="slides/slide2.xml"/>
</Relationships>"#;

fn rels(targets: &[&str]) -> String {
    let items: String = targets
        .iter()
        .enumerate()
        .map(|(i, t)| format!(r#"<Relationship Id="rId{i}" Type="t" Target="{t}"/>"#))
        .collect();
    format!("<Relationships>{items}</Relationships>")
}

#[test]
fn the_slide_is_its_order_in_the_presentation_not_its_file_number() {
    let (a, b) = (object(), other_object());
    let slide2 = rels(&["../embeddings/oleObject1.bin", "../media/image3.png"]);
    let slide1 = rels(&["../embeddings/oleObject2.bin"]);
    let doc = zip(&[
        ("ppt/presentation.xml", PRESENTATION.as_bytes(), DEFLATE),
        (
            "ppt/_rels/presentation.xml.rels",
            PRESENTATION_RELS.as_bytes(),
            DEFLATE,
        ),
        (
            "ppt/slides/_rels/slide1.xml.rels",
            slide1.as_bytes(),
            DEFLATE,
        ),
        (
            "ppt/slides/_rels/slide2.xml.rels",
            slide2.as_bytes(),
            DEFLATE,
        ),
        ("ppt/embeddings/oleObject1.bin", &a, DEFLATE),
        ("ppt/embeddings/oleObject2.bin", &b, DEFLATE),
    ]);
    let rows = scan(&doc).unwrap().found;
    assert_eq!(rows.len(), 2);
    // oleObject1 is used by slide2.xml, shown first: slide 1.
    assert_eq!(rows[0].entry, "ppt/embeddings/oleObject1.bin");
    assert_eq!(rows[0].slide, Some(1));
    // oleObject2 is used by slide1.xml, shown second: slide 2.
    assert_eq!(rows[1].slide, Some(2));
}

#[test]
fn without_a_slide_list_the_file_number_is_used() {
    let slide3 = rels(&["../embeddings/oleObject1.bin"]);
    let doc = zip(&[
        (
            "ppt/slides/_rels/slide3.xml.rels",
            slide3.as_bytes(),
            DEFLATE,
        ),
        ("ppt/embeddings/oleObject1.bin", &object(), DEFLATE),
    ]);
    assert_eq!(scan(&doc).unwrap().found[0].slide, Some(3));
}

#[test]
fn a_copy_on_several_slides_takes_the_lowest() {
    let bin = object();
    let slide3 = rels(&["../embeddings/oleObject1.bin"]);
    let slide1 = rels(&["../embeddings/oleObject2.bin"]);
    let doc = zip(&[
        (
            "ppt/slides/_rels/slide3.xml.rels",
            slide3.as_bytes(),
            DEFLATE,
        ),
        (
            "ppt/slides/_rels/slide1.xml.rels",
            slide1.as_bytes(),
            DEFLATE,
        ),
        ("ppt/embeddings/oleObject1.bin", &bin, DEFLATE),
        ("ppt/embeddings/oleObject2.bin", &bin, DEFLATE),
    ]);
    let rows = scan(&doc).unwrap().found;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].copies, 2);
    assert_eq!(rows[0].slide, Some(1));
    // One entry shared by two slides: the lowest as well.
    let shared = rels(&["../embeddings/oleObject1.bin"]);
    let doc = zip(&[
        (
            "ppt/slides/_rels/slide3.xml.rels",
            shared.as_bytes(),
            DEFLATE,
        ),
        (
            "ppt/slides/_rels/slide1.xml.rels",
            shared.as_bytes(),
            DEFLATE,
        ),
        ("ppt/embeddings/oleObject1.bin", &bin, DEFLATE),
    ]);
    assert_eq!(scan(&doc).unwrap().found[0].slide, Some(1));
}

#[test]
fn an_external_target_or_a_broken_rels_gives_no_slide_and_no_failure() {
    let external = r#"<Relationships><Relationship Id="r" Type="t" TargetMode="External" Target="../embeddings/oleObject1.bin"/></Relationships>"#;
    let doc = zip(&[
        (
            "ppt/slides/_rels/slide1.xml.rels",
            external.as_bytes(),
            DEFLATE,
        ),
        (
            "ppt/slides/_rels/slide2.xml.rels",
            b"<<< not xml \"",
            DEFLATE,
        ),
        ("ppt/embeddings/oleObject1.bin", &object(), DEFLATE),
    ]);
    let rows = scan(&doc).unwrap().found;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].slide, None);
}

#[test]
fn an_odp_object_takes_the_number_of_its_page() {
    let content = r#"<office:document-content><office:body><office:presentation>
<draw:page draw:name="page1"><draw:frame><draw:image xlink:href="Pictures/a.png"/></draw:frame></draw:page>
<draw:page draw:name="page2"><draw:frame><draw:object-ole xlink:href="./Object 1" xlink:type="simple"/></draw:frame></draw:page>
</office:presentation></office:body></office:document-content>"#;
    let doc = zip(&[
        (
            "mimetype",
            b"application/vnd.oasis.opendocument.presentation",
            STORE,
        ),
        ("content.xml", content.as_bytes(), DEFLATE),
        ("Object 1", &object(), DEFLATE),
    ]);
    assert_eq!(scan(&doc).unwrap().found[0].slide, Some(2));
}

#[test]
fn a_word_document_has_no_slide() {
    let doc = zip(&[
        ("word/document.xml", b"<w:document/>", DEFLATE),
        ("word/embeddings/oleObject1.bin", &object(), DEFLATE),
    ]);
    assert_eq!(scan(&doc).unwrap().found[0].slide, None);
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
        eprintln!(
            "{path}: {} row(s) in {:?}, slides {:?}",
            rows.len(),
            t.elapsed(),
            rows.iter().map(|r| r.slide).collect::<Vec<_>>()
        );
        assert_eq!(rows.len(), found, "{path}");
        assert!(rows.iter().all(|r| r.payload.is_ok()));
    }
}

/// #688: a row read from PNG pictures only is flagged as an old PNG; an SVG
/// picture, an object, or any non-PNG copy of the same graph clears the flag.
/// Witness: `old_png: true` for every picture.
#[test]
fn only_a_png_picture_is_flagged_as_an_old_png() {
    use stokesforge_persistence::graph_payload::embed_svg;
    let png = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/witnesses/graph-payload-v1/figure.png"),
    )
    .unwrap();
    let svg = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/witnesses/graph-payload-v1/figure.svg"),
    )
    .unwrap();
    let with_png = embed_png(&png, &payload()).unwrap();
    let with_svg = embed_svg(&svg, &payload()).unwrap();
    let flag = |entries: &[(&str, &[u8])]| {
        let entries: Vec<_> = entries.iter().map(|(n, b)| (*n, *b, DEFLATE)).collect();
        let rows = scan(&zip(&entries)).unwrap().found;
        assert_eq!(rows.len(), 1);
        rows[0].old_png
    };
    assert!(flag(&[("a.png", &with_png)]));
    assert!(!flag(&[("a.svg", &with_svg)]));
    assert!(!flag(&[("a.png", &with_png), ("b.svg", &with_svg)]));
}
