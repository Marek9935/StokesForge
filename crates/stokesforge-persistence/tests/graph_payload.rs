//! Graph payload (#576): what a copied figure carries, read back.
//!
//! `witnesses/graph-payload-v1/` holds an SVG and a PNG written by envelope
//! version 1. They live in documents for years: they must always read back.
//!
//! Regenerate (explicit gesture, additive format changes only):
//! `STOKESFORGE_REGENERATE_WITNESSES=1 cargo test -p stokesforge-persistence --test graph_payload regenerate -- --ignored`

use std::path::PathBuf;

use stokesforge_analysis::fit::FitSpec;
use stokesforge_analysis::model::Model;
use stokesforge_analysis::ops::Operation;
use stokesforge_core::{
    CalculationDraft, Column, ColumnMeta, ColumnValues, NodeId, NodeKind, OutputDraft, Project,
    ResultValue, SeriesRef, SeriesResult,
};
use stokesforge_persistence::clipboard::MAX_OBJECT_CLIPBOARD_BYTES;
use stokesforge_persistence::graph_payload::{
    build, build_with_limit, decode, embed_png, embed_svg, extract, GraphPayloadError,
    PAYLOAD_VERSION,
};
use stokesforge_persistence::PersistenceError;
use stokesforge_plot::{GraphTheme, PanelSpec, PlotSpec, SeriesSpec, THEMES};

const SVG: &[u8] =
    b"<?xml version=\"1.0\"?>\n<!-- a > b -->\n<svg xmlns=\"http://www.w3.org/2000/svg\" \
data-note=\"a>b\" width=\"2\" height=\"2\"><rect width=\"2\" height=\"2\"/></svg>\n";

/// A real 2 x 2 RGB image.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x08, 0x02, 0x00, 0x00, 0x00, 0xfd, 0xd4, 0x9a,
    0x73, 0x00, 0x00, 0x00, 0x12, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xc0,
    0x00, 0xc2, 0x0c, 0xff, 0x81, 0x00, 0x00, 0x1f, 0xee, 0x05, 0xfb, 0x0b, 0xd9, 0x68, 0x8b, 0x00,
    0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// A project with a book (unplotted column, formula, Fit), a graph of it, a
/// project theme and an unrelated book. Returns the ids of the graph and book.
fn source() -> (Project, [NodeId; 2]) {
    let mut project = Project::new("Source").expect("project");
    let root = project.root();
    project.add_workbook(root, Some("Other")).expect("book");
    let book = project.add_workbook(root, Some("Data")).expect("book");
    let sheet = project.tree().children(book).expect("sheet")[0];
    let mut add = |name: &str, values: &[f64]| {
        project
            .add_column(sheet, None, Some(name), Column::from_f64(values))
            .expect("column")
    };
    let x = add("Time", &[0.0, 1.0, 2.0]);
    let y = add("Signal", &[1.0, 3.0, 5.0]);
    add("Unplotted", &[7.0, 8.0, 9.0]);
    let sum = add("Sum", &[1.0, 4.0, 7.0]);
    let formula = project
        .tree()
        .formula_from_letters(sum, "A+B")
        .expect("formula");
    project
        .set_column_meta(
            sum,
            ColumnMeta {
                formula: Some(formula),
                ..Default::default()
            },
        )
        .expect("formula set");
    project
        .add_calculation(CalculationDraft {
            operation: fit(),
            series: vec![SeriesRef {
                x: Some(x),
                y,
                sigma: None,
            }],
            aux: None,
            outputs: vec![OutputDraft {
                series: 0,
                key: "fit".into(),
                index: None,
                meta: ColumnMeta::default(),
                data: vec![1.0, 3.0, 5.0],
            }],
            results: vec![SeriesResult {
                values: vec![ResultValue {
                    key: "param.a".into(),
                    index: None,
                    value: 2.0,
                    error: Some(0.5),
                }],
                ..Default::default()
            }],
            keep_results: true,
            auto_recalc: true,
            low_r2_dialog: false,
        })
        .expect("calculation");
    let graph = project
        .add_graph(root, Some("Figure"), spec(x, y))
        .expect("graph");
    project
        .set_project_themes(vec![GraphTheme::from_colors("Mine", &THEMES[1])])
        .expect("themes");
    (project, [graph, book])
}

fn fit() -> Operation {
    Operation::Fit {
        spec: FitSpec {
            model: Model::Linear,
            params: vec![],
        },
        range: None,
        residuals: false,
    }
}

fn spec(x: NodeId, y: NodeId) -> PlotSpec {
    PlotSpec::empty("A title").with_panels(vec![PanelSpec {
        series: vec![SeriesSpec::new_xy(x, y)],
        ..PanelSpec::at(0, 0)
    }])
}

fn source_payload() -> Vec<u8> {
    let (project, ids) = source();
    build(&project, &ids).expect("payload")
}

fn column(project: &Project, path: &str) -> (NodeId, Vec<f64>) {
    let id = project.resolve_path(path).expect(path);
    let column = project.tree().get(id).expect("node").as_column();
    match column.expect("column").values() {
        ColumnValues::Float(values) => (id, values.to_vec()),
        other => panic!("expected numbers, got {other:?}"),
    }
}

fn plotted(project: &Project, graph: &str) -> (NodeId, NodeId) {
    let id = project.resolve_path(graph).expect("graph");
    match project.tree().get(id).expect("node").kind() {
        NodeKind::Graph { spec, .. } => {
            let (_, series) = spec.iter_series().next().expect("series");
            (series.x.expect("x"), series.y)
        }
        other => panic!("expected a graph, got {other:?}"),
    }
}

#[test]
fn the_book_travels_whole_with_its_formula_and_its_fit() {
    let (project, report) = decode(&source_payload()).expect("decode");
    assert!(report.is_clean(), "{report:?}");
    assert_eq!(
        column(&project, "[Data]Sheet1!Unplotted").1,
        [7.0, 8.0, 9.0]
    );
    let (sum, _) = column(&project, "[Data]Sheet1!Sum");
    assert_eq!(project.tree().formula_letters(sum).as_deref(), Some("A+B"));
    let (x, _) = column(&project, "[Data]Sheet1!Time");
    let (y, _) = column(&project, "[Data]Sheet1!Signal");
    // The graph reads the carried book, not a frozen copy.
    assert_eq!(plotted(&project, "[Figure]"), (x, y));
    let calculations: Vec<_> = project.tree().calculations().values().collect();
    assert_eq!(calculations.len(), 1);
    assert_eq!(calculations[0].operation, fit());
    assert_eq!(calculations[0].series[0].y, y);
    assert_eq!(calculations[0].results[0].values[0].value, 2.0);
    let output = calculations[0].outputs[0].column.expect("output");
    assert!(project.tree().node(output).is_some());
    assert!(project.resolve_path("[Other]").is_err());
}

#[test]
fn project_themes_are_not_carried() {
    let (project, _) = decode(&source_payload()).expect("decode");
    assert!(project.tree().project_themes().is_empty());
}

#[test]
fn a_graph_carried_without_its_book_reads_frozen_columns_of_its_own() {
    let (source, [graph, _]) = source();
    let (project, _) = decode(&build(&source, &[graph]).expect("payload")).expect("decode");
    let (x, y) = plotted(&project, "[Figure]");
    for (id, name) in [(x, "Time"), (y, "Signal")] {
        assert_eq!(project.tree().get(id).expect("embedded").name(), name);
    }
}

#[test]
fn two_chosen_nodes_with_one_name_both_travel() {
    let mut source = Project::new("Source").expect("project");
    let root = source.root();
    let one = source.add_folder(root, "One").expect("folder");
    let two = source.add_folder(root, "Two").expect("folder");
    let first = source.add_folder(one, "Same").expect("folder");
    let second = source.add_folder(two, "same").expect("folder");
    let (project, _) = decode(&build(&source, &[first, second]).expect("payload")).expect("decode");
    let names: Vec<_> = project
        .tree()
        .children(project.root())
        .expect("children")
        .iter()
        .map(|id| project.tree().get(*id).expect("node").name().to_string())
        .collect();
    assert_eq!(names, ["Same", "same 2"]);
}

#[test]
fn svg_and_png_give_the_payload_back_and_a_plain_file_gives_none() {
    let payload = source_payload();
    let svg = embed_svg(SVG, &payload).expect("svg");
    let png = embed_png(PNG, &payload).expect("png");
    assert_eq!(extract(&svg).expect("svg"), Some(payload.clone()));
    assert_eq!(extract(&png).expect("png"), Some(payload.clone()));
    for plain in [SVG, PNG, b"not an image".as_slice()] {
        assert_eq!(extract(plain).expect("plain"), None);
    }
    // First child of the root, past a `>` inside a comment and an attribute.
    let text = String::from_utf8(svg).expect("utf-8");
    assert!(text.contains("height=\"2\"><metadata id=\"stokesforge-graph-payload\">"));
    // Embedding again replaces the PNG payload.
    let again = embed_png(&png, b"newer").expect("again");
    assert_eq!(extract(&again).expect("png"), Some(b"newer".to_vec()));
    assert!(embed_svg(PNG, &payload).is_err());
    assert!(embed_svg(b"<svg/>", &payload).is_err());
    assert!(embed_png(SVG, &payload).is_err());
}

/// The chunks of a PNG, each with its CRC checked bit by bit.
fn chunks(png: &[u8]) -> Vec<&[u8]> {
    let mut rest = &png[8..];
    let mut chunks = Vec::new();
    while !rest.is_empty() {
        let length = u32::from_be_bytes(rest[..4].try_into().expect("length")) as usize;
        let (chunk, after) = rest.split_at(length + 12);
        let mut crc = !0u32;
        for byte in &chunk[4..length + 8] {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xEDB8_8320 * (crc & 1));
            }
        }
        assert_eq!((!crc).to_be_bytes(), chunk[length + 8..]);
        chunks.push(chunk);
        rest = after;
    }
    chunks
}

/// Same pixels: every chunk of the image is untouched and in order, and the one
/// added chunk is an ancillary `iTXt` with a valid CRC, before `IEND`.
#[test]
fn the_png_keeps_its_image_chunks_and_gains_one_text_chunk() {
    let png = embed_png(PNG, &source_payload()).expect("png");
    let before = chunks(PNG);
    let mut after = chunks(&png);
    let added = after.remove(after.len() - 2);
    assert_eq!(&added[4..8], b"iTXt");
    assert_eq!(after, before);
}

#[test]
fn a_broken_png_chunk_crc_is_refused() {
    let mut png = embed_png(PNG, &source_payload()).expect("png");
    // The last byte of the payload chunk, before the 12 bytes of IEND.
    let at = png.len() - 13;
    png[at] ^= 1;
    assert!(matches!(
        extract(&png),
        Err(GraphPayloadError::Malformed("wrong PNG chunk CRC"))
    ));
}

#[test]
fn a_newer_envelope_version_is_refused() {
    let mut payload = source_payload();
    payload[4..8].copy_from_slice(&(PAYLOAD_VERSION + 1).to_le_bytes());
    assert!(matches!(
        decode(&payload),
        Err(GraphPayloadError::NewerVersion {
            found: 2,
            supported: 1
        })
    ));
    // A newer `.stf` inside a known envelope is typed too.
    let mut payload = source_payload();
    payload[12..16].copy_from_slice(&99u32.to_le_bytes());
    assert!(matches!(
        decode(&payload),
        Err(GraphPayloadError::Content(
            PersistenceError::UnsupportedVersion { found: 99, .. }
        ))
    ));
}

#[test]
fn over_the_cap_is_a_typed_error() {
    let (project, ids) = source();
    let size = build(&project, &ids).expect("payload").len();
    // The cap counts the base64 text.
    let text = size.div_ceil(3) * 4;
    assert!(build_with_limit(&project, &ids, text).is_ok());
    assert!(matches!(
        build_with_limit(&project, &ids, text - 8),
        Err(GraphPayloadError::TooLarge { limit }) if limit == text - 8
    ));
    let huge = vec![0; MAX_OBJECT_CLIPBOARD_BYTES / 4 * 3 + 1];
    assert!(matches!(
        decode(&huge),
        Err(GraphPayloadError::TooLarge { .. })
    ));
}

#[test]
fn damaged_payloads_are_errors_not_panics() {
    let payload = source_payload();
    // Truncated anywhere: envelope, header or body.
    for length in 0..payload.len() {
        assert!(decode(&payload[..length]).is_err(), "{length}");
    }
    // A MessagePack array that declares four billion entries.
    let mut hostile = payload[..16].to_vec();
    hostile.extend_from_slice(&[0x81, 0xa5, b'n', b'o', b'd', b'e', b's', 0xdd]);
    hostile.extend_from_slice(&u32::MAX.to_be_bytes());
    assert!(decode(&hostile).is_err());

    // Truncated files: an error once the payload has started, never a panic.
    let png = embed_png(PNG, &payload).expect("png");
    for length in 8..png.len() - 12 {
        assert!(extract(&png[..length]).is_err(), "{length}");
    }
    let svg = embed_svg(SVG, &payload).expect("svg");
    for length in 0..svg.len() {
        let _ = extract(&svg[..length]);
    }
    let end = svg
        .windows(11)
        .position(|w| w == b"</metadata>")
        .expect("end");
    assert!(extract(&svg[..end]).is_err());
    // Bad base64.
    let mut bad = svg.clone();
    bad[end - 8] = b'*';
    assert!(matches!(
        extract(&bad),
        Err(GraphPayloadError::Malformed("invalid base64"))
    ));
    // A chunk that declares more than the file holds.
    let mut huge = PNG.to_vec();
    huge[8..12].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(extract(&huge).is_err());
    assert!(embed_png(&huge, &payload).is_err());
}

fn witness(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/witnesses/graph-payload-v1")
        .join(name)
}

#[test]
fn the_committed_svg_and_png_witnesses_read_back() {
    let (expected, _) = decode(&source_payload()).expect("expected");
    for name in ["figure.svg", "figure.png"] {
        let file = std::fs::read(witness(name)).expect("witness present");
        let payload = extract(&file).expect(name).expect("carries a payload");
        assert_eq!(payload[..8], *b"SFGP\x01\0\0\0", "{name}");
        let (read_back, report) = decode(&payload).expect(name);
        assert!(report.is_clean(), "{report:?}");
        assert!(*read_back.tree() == *expected.tree(), "{name} differs");
        assert_eq!(read_back.next_id_hint(), expected.next_id_hint());
    }
}

#[test]
#[ignore = "explicit gesture: regenerates the witness of the current envelope"]
fn regenerate() {
    assert!(
        std::env::var_os("STOKESFORGE_REGENERATE_WITNESSES").is_some(),
        "set STOKESFORGE_REGENERATE_WITNESSES=1"
    );
    let payload = source_payload();
    std::fs::create_dir_all(witness("")).expect("creation");
    let svg = embed_svg(SVG, &payload).expect("svg");
    std::fs::write(witness("figure.svg"), svg).expect("write");
    let png = embed_png(PNG, &payload).expect("png");
    std::fs::write(witness("figure.png"), png).expect("write");
}
