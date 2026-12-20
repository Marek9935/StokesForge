//! The enhanced metafile of a figure (#579, lot L2): what its header says, what
//! its records say, and that every object it creates is deleted. Played back
//! into a bitmap and compared with the PNG under Wine by
//! `stokesforge-ole/examples/emf_play.rs` (see `docs/tests.md`).

use stokesforge_core::resolve::resolve_spec;
use stokesforge_render::{sample, FontChoice, TextMeasurer};
use stokesforge_render_svg::{
    document_to_emf, document_to_emf_sized, export_bytes, export_bytes_many, EmfError, ExportFormat,
};

const EMR_HEADER: u32 = 1;
const EMR_POLYBEZIERTO: u32 = 5;
const EMR_POLYLINETO: u32 = 6;
const EMR_EOF: u32 = 14;
const EMR_SETPOLYFILLMODE: u32 = 19;
const EMR_MOVETOEX: u32 = 27;
const EMR_SAVEDC: u32 = 33;
const EMR_RESTOREDC: u32 = 34;
const EMR_SELECTOBJECT: u32 = 37;
const EMR_CREATEBRUSHINDIRECT: u32 = 39;
const EMR_DELETEOBJECT: u32 = 40;
const EMR_SETMITERLIMIT: u32 = 58;
const EMR_FILLPATH: u32 = 62;
const EMR_STROKEPATH: u32 = 64;
const EMR_SELECTCLIPPATH: u32 = 67;
const EMR_STRETCHDIBITS: u32 = 81;
const EMR_EXTCREATEPEN: u32 = 95;

/// One record: its type and its words after the 8-byte prefix.
#[derive(Debug, Clone)]
struct Rec {
    kind: u32,
    body: Vec<u8>,
}

impl Rec {
    fn word(&self, i: usize) -> u32 {
        u32::from_le_bytes(self.body[i * 4..i * 4 + 4].try_into().unwrap())
    }
    fn int(&self, i: usize) -> i32 {
        self.word(i) as i32
    }
}

struct Emf {
    bytes: Vec<u8>,
    records: Vec<Rec>,
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// Walks every record of `bytes`, checking the structure on the way.
fn walk(bytes: Vec<u8>) -> Emf {
    let mut records = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        assert!(at + 8 <= bytes.len(), "a record starts past the end");
        let kind = u32_at(&bytes, at);
        let size = u32_at(&bytes, at + 4) as usize;
        assert!(
            size >= 8 && size.is_multiple_of(4),
            "record {kind} has size {size}"
        );
        assert!(at + size <= bytes.len(), "record {kind} runs past the end");
        records.push(Rec {
            kind,
            body: bytes[at + 8..at + size].to_vec(),
        });
        at += size;
    }
    assert_eq!(at, bytes.len());
    let last = records.last().expect("records");
    assert_eq!(last.kind, EMR_EOF, "the last record is the EOF");
    assert_eq!(records[0].kind, EMR_HEADER);
    Emf { bytes, records }
}

impl Emf {
    fn header(&self, word: usize) -> u32 {
        u32_at(&self.bytes, word * 4)
    }
    /// `rclFrame`, in 0.01 mm.
    fn frame(&self) -> (i32, i32, i32, i32) {
        (
            self.header(6) as i32,
            self.header(7) as i32,
            self.header(8) as i32,
            self.header(9) as i32,
        )
    }
    fn of(&self, kind: u32) -> Vec<&Rec> {
        self.records.iter().filter(|r| r.kind == kind).collect()
    }
    /// Every point written by the path records, in order.
    fn points(&self) -> Vec<(i32, i32)> {
        let mut out = Vec::new();
        for r in &self.records {
            match r.kind {
                EMR_MOVETOEX => out.push((r.int(0), r.int(1))),
                EMR_POLYLINETO | EMR_POLYBEZIERTO => {
                    let n = r.word(4) as usize;
                    for i in 0..n {
                        out.push((r.int(5 + 2 * i), r.int(6 + 2 * i)));
                    }
                }
                _ => {}
            }
        }
        out
    }
}

fn svg(width: f64, height: f64, body: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">{body}</svg>"#
    )
}

fn emf_of(document: &str) -> Emf {
    walk(document_to_emf(document).expect("emf"))
}

/// The structure every file must have, whatever it draws: header counts and
/// sizes, the objects created are deleted (or never selected twice over), every
/// selection and deletion names a live handle, saved states are balanced.
fn check_structure(emf: &Emf) {
    assert_eq!(emf.header(0), EMR_HEADER);
    assert_eq!(emf.header(1), 108, "header size");
    assert_eq!(emf.header(10), 0x464D_4520, "signature");
    assert_eq!(emf.header(12) as usize, emf.bytes.len(), "nBytes");
    assert_eq!(emf.header(13) as usize, emf.records.len(), "nRecords");
    let handles = emf.header(14) & 0xFFFF;
    let mut live = std::collections::BTreeSet::new();
    let mut depth = 0i32;
    let mut created = 0;
    for r in &emf.records {
        match r.kind {
            EMR_CREATEBRUSHINDIRECT | EMR_EXTCREATEPEN => {
                let h = r.word(0);
                assert!(
                    h > 0 && h < handles,
                    "handle {h} outside the table {handles}"
                );
                assert!(live.insert(h), "handle {h} created twice");
                created += 1;
            }
            EMR_SELECTOBJECT => {
                let h = r.word(0);
                if h & 0x8000_0000 == 0 {
                    assert!(
                        live.contains(&h),
                        "selecting handle {h} that does not exist"
                    );
                }
            }
            EMR_DELETEOBJECT => {
                let h = r.word(0);
                assert!(live.remove(&h), "deleting handle {h} that does not exist");
            }
            EMR_SAVEDC => depth += 1,
            EMR_RESTOREDC => {
                assert_eq!(r.int(0), -1);
                depth -= 1;
                assert!(depth >= 0, "RestoreDC without SaveDC");
            }
            _ => {}
        }
    }
    assert!(live.is_empty(), "objects never deleted: {live:?}");
    assert_eq!(depth, 0, "saved states left open");
    assert!(created > 0 || emf.of(EMR_FILLPATH).is_empty());
    // The EOF is the 20-byte record of the specification.
    let eof = emf.records.last().unwrap();
    assert_eq!(eof.body.len(), 12);
}

fn rect(x: f64, y: f64, w: f64, h: f64, style: &str) -> String {
    format!(r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" {style}/>"#)
}

#[test]
fn the_frame_is_exactly_the_figure_in_hundredths_of_a_millimetre() {
    // 240 x 150 pt is 8466.67 x 5291.67: one rounding, not the 231 x 145 pt of a frame
    // rounded to screen pixels.
    let emf = emf_of(&svg(
        240.0,
        150.0,
        &rect(10.0, 10.0, 50.0, 30.0, "fill=\"red\""),
    ));
    assert_eq!(emf.frame(), (0, 0, 8467, 5292));
    check_structure(&emf);
    // The size is the one given when the SVG's own units are not points.
    let bytes = document_to_emf_sized(&svg(480.0, 300.0, ""), (240.0, 150.0)).unwrap();
    assert_eq!(walk(bytes).frame(), (0, 0, 8467, 5292));
}

#[test]
fn the_reference_device_is_the_unit_of_the_coordinates() {
    let emf = emf_of(&svg(
        240.0,
        150.0,
        &rect(0.0, 0.0, 240.0, 150.0, "fill=\"red\""),
    ));
    // szlDevice / szlMillimeters is the number of pixels per millimetre; a
    // frame of F hundredths of a millimetre is F * px/mm / 100 pixels: the
    // bounds, in pixels, are exactly that.
    let (dev_w, mm_w) = (emf.header(18) as f64, emf.header(20) as f64);
    let frame_w = f64::from(emf.frame().2);
    let pixels = frame_w * (dev_w / mm_w) / 100.0;
    assert_eq!(pixels, f64::from(emf.header(4) as i32 + 1), "bounds width");
    let (dev_h, mm_h) = (emf.header(19) as f64, emf.header(21) as f64);
    assert_eq!(dev_h / mm_h, dev_w / mm_w, "square pixels");
    // Micrometres agree with millimetres.
    assert_eq!(emf.header(25), emf.header(20) * 1000);
    assert_eq!(emf.header(26), emf.header(21) * 1000);
}

#[test]
fn coordinates_are_fine_enough_for_small_text() {
    // A mark at 100 pt is at 3528 hundredths of a millimetre: 35 units per point.
    let emf = emf_of(&svg(
        240.0,
        150.0,
        &rect(100.0, 50.0, 10.0, 10.0, "fill=\"red\""),
    ));
    let points = emf.points();
    assert!(points.contains(&(3528, 1764)), "{points:?}");
    assert!(points.contains(&(3881, 2117)), "{points:?}");
}

#[test]
fn y_points_down_as_in_the_svg() {
    // A mark near the top of the figure has a small y, one near the bottom a large one.
    let top = emf_of(&svg(
        100.0,
        100.0,
        &rect(10.0, 5.0, 10.0, 10.0, "fill=\"red\""),
    ));
    let bottom = emf_of(&svg(
        100.0,
        100.0,
        &rect(10.0, 85.0, 10.0, 10.0, "fill=\"red\""),
    ));
    let y = |e: &Emf| e.points().iter().map(|p| p.1).min().unwrap();
    assert!(y(&top) < 1000, "{}", y(&top));
    assert!(y(&bottom) > 2800, "{}", y(&bottom));
}

#[test]
fn a_large_figure_keeps_every_coordinate_within_sixteen_bits() {
    let emf = emf_of(&svg(
        2000.0,
        1000.0,
        &rect(0.0, 0.0, 2000.0, 1000.0, "fill=\"red\""),
    ));
    check_structure(&emf);
    // The frame is the real size, the coordinates are coarser units.
    assert_eq!(emf.frame().2, (2000.0f64 * 2540.0 / 72.0).round() as i32);
    for (x, y) in emf.points() {
        assert!(
            (0..=32767).contains(&x) && (0..=32767).contains(&y),
            "{x},{y}"
        );
    }
    // 2000 pt cannot keep 20 units per point inside 16 bits: it is the only
    // case that gives some up.
    assert!(emf.points().iter().map(|p| p.0).max().unwrap() > 20_000);
}

#[test]
fn a_fill_is_a_filled_path_with_its_rule_and_colour() {
    let body = r##"<path d="M10 10 L90 10 L90 90 L10 90 Z M30 30 L70 30 L70 70 L30 70 Z" fill="#336699" fill-rule="evenodd"/>"##;
    let emf = emf_of(&svg(100.0, 100.0, body));
    check_structure(&emf);
    assert_eq!(emf.of(EMR_FILLPATH).len(), 1);
    assert!(emf.of(EMR_STROKEPATH).is_empty());
    // Even-odd is ALTERNATE (1), before the path is filled.
    assert_eq!(emf.of(EMR_SETPOLYFILLMODE)[0].word(0), 1);
    // COLORREF is 0x00BBGGRR.
    let brush = emf.of(EMR_CREATEBRUSHINDIRECT)[0];
    assert_eq!((brush.word(1), brush.word(2)), (0, 0x0099_6633));

    let winding = emf_of(&svg(
        100.0,
        100.0,
        r##"<path d="M10 10 L90 10 L90 90 Z" fill="#336699"/>"##,
    ));
    assert_eq!(winding.of(EMR_SETPOLYFILLMODE)[0].word(0), 2);
}

#[test]
fn a_stroke_is_a_geometric_pen_with_its_width_caps_joins_and_dashes() {
    let body = r##"<path d="M10 50 L90 50" fill="none" stroke="#ff0000" stroke-width="2"
        stroke-linecap="square" stroke-linejoin="bevel" stroke-dasharray="4 2"/>"##;
    let emf = emf_of(&svg(100.0, 100.0, body));
    check_structure(&emf);
    let pen = emf.of(EMR_EXTCREATEPEN)[0];
    // [handle, offBmi, cbBmi, offBits, cbBits, style, width, brush, colour, hatch, n, entries...]
    let style = pen.word(5);
    assert_eq!(style & 0xF, 7, "user style");
    assert_eq!(style & 0xF0000, 0x10000, "geometric");
    assert_eq!(style & 0xF00, 0x100, "square cap");
    assert_eq!(style & 0xF000, 0x1000, "bevel join");
    // 2 pt is 70.56 units.
    assert_eq!(pen.word(6), 71);
    assert_eq!(pen.word(8), 0x0000_00FF);
    assert_eq!((pen.word(10), pen.word(11), pen.word(12)), (2, 141, 71));
    assert_eq!(emf.of(EMR_STROKEPATH).len(), 1);
    assert!(emf.of(EMR_FILLPATH).is_empty(), "fill=none draws no fill");
}

#[test]
fn a_plain_pen_has_round_caps_and_miter_joins_by_default_of_the_svg() {
    let body = r##"<path d="M10 10 L90 10 L90 90" fill="none" stroke="#000" stroke-width="1"/>"##;
    let emf = emf_of(&svg(100.0, 100.0, body));
    let pen = emf.of(EMR_EXTCREATEPEN)[0];
    // SVG defaults: butt caps (flat), miter joins; solid.
    assert_eq!(pen.word(5), 0x10000 | 0x200 | 0x2000);
    assert_eq!(pen.word(10), 0);
}

#[test]
fn the_miter_limit_is_an_unsigned_integer_not_a_float() {
    let body = r##"<path d="M10 10 L90 10 L90 90" fill="none" stroke="#000"
        stroke-width="1" stroke-miterlimit="4"/>"##;
    let emf = emf_of(&svg(100.0, 100.0, body));
    check_structure(&emf);
    assert_eq!(emf.of(EMR_SETMITERLIMIT)[0].word(0), 4);
}

#[test]
fn nested_transforms_are_flattened_and_the_stroke_width_follows() {
    let body = r##"<g transform="translate(10 20)"><g transform="scale(2)">
        <path d="M0 0 L10 0" stroke="#000" stroke-width="1"/></g></g>"##;
    let emf = emf_of(&svg(100.0, 100.0, body));
    let pts = emf.points();
    // (0,0) -> (10,20) pt, (10,0) -> (30,20) pt.
    assert_eq!(pts[0], (353, 706));
    assert_eq!(pts[1], (1058, 706));
    // 1 unit scaled by 2 is 2 pt.
    assert_eq!(emf.of(EMR_EXTCREATEPEN)[0].word(6), 71);
}

#[test]
fn quadratics_are_raised_to_cubics() {
    let body = r##"<path d="M0 0 Q50 100 100 0" fill="none" stroke="#000"/>"##;
    let emf = emf_of(&svg(100.0, 100.0, body));
    assert_eq!(emf.of(EMR_POLYBEZIERTO).len(), 1);
    let p = emf.of(EMR_POLYBEZIERTO)[0];
    assert_eq!(p.word(4), 3);
    // Control points two thirds of the way from each end: (33.3, 66.7) and (66.7, 66.7) pt.
    let at = |i: usize| (p.int(5 + 2 * i), p.int(6 + 2 * i));
    assert_eq!(at(0), (1176, 2352));
    assert_eq!(at(1), (2352, 2352));
    assert_eq!(at(2), (3528, 0));
}

#[test]
fn a_clip_path_is_selected_inside_a_saved_state() {
    let body = r##"<defs><clipPath id="c"><rect x="20" y="20" width="60" height="60"/></clipPath></defs>
        <g clip-path="url(#c)"><path d="M0 0 L100 100" stroke="#000" stroke-width="3"/>
        <rect x="0" y="0" width="100" height="100" fill="#abcdef"/></g>
        <rect x="0" y="0" width="10" height="10" fill="#123456"/>"##;
    let emf = emf_of(&svg(100.0, 100.0, body));
    check_structure(&emf);
    assert_eq!(emf.of(EMR_SAVEDC).len(), 1);
    assert_eq!(emf.of(EMR_RESTOREDC).len(), 1);
    let clips = emf.of(EMR_SELECTCLIPPATH);
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].word(0), 1, "RGN_AND");
    // The clip is made before the drawing it limits and left after it.
    let index = |kind| emf.records.iter().position(|r| r.kind == kind).unwrap();
    let last = |kind| emf.records.iter().rposition(|r| r.kind == kind).unwrap();
    assert!(index(EMR_SAVEDC) < index(EMR_SELECTCLIPPATH));
    assert!(index(EMR_SELECTCLIPPATH) < index(EMR_STROKEPATH));
    assert!(last(EMR_STROKEPATH) < index(EMR_RESTOREDC));
    // What is drawn after the group is not clipped, and its brush is selected again.
    assert!(index(EMR_RESTOREDC) < last(EMR_FILLPATH));
    // 20 pt is 706 units.
    assert!(emf.points().contains(&(706, 706)));
}

#[test]
fn an_object_deleted_inside_a_clip_waits_for_the_top_level() {
    // RestoreDC selects what was selected when the state was saved: that
    // brush must still exist then.
    let body = r##"<defs><clipPath id="c"><rect x="0" y="0" width="50" height="50"/></clipPath></defs>
        <rect width="10" height="10" fill="#111111"/>
        <g clip-path="url(#c)"><rect width="10" height="10" fill="#222222"/>
        <rect width="10" height="10" fill="#333333"/></g>
        <rect width="10" height="10" fill="#444444"/>"##;
    let emf = emf_of(&svg(100.0, 100.0, body));
    check_structure(&emf);
    let restore = emf
        .records
        .iter()
        .position(|r| r.kind == EMR_RESTOREDC)
        .unwrap();
    let saved = emf
        .records
        .iter()
        .position(|r| r.kind == EMR_SAVEDC)
        .unwrap();
    // The brush live at SaveDC (#111111) is created before and not deleted until after RestoreDC.
    let first_brush = emf.records[..saved]
        .iter()
        .rev()
        .find(|r| r.kind == EMR_CREATEBRUSHINDIRECT)
        .unwrap()
        .word(0);
    let deleted_at = emf
        .records
        .iter()
        .position(|r| r.kind == EMR_DELETEOBJECT && r.word(0) == first_brush)
        .unwrap();
    assert!(deleted_at > restore, "deleted inside the saved state");
}

#[test]
fn every_object_created_is_deleted_or_reused_over_many_colours() {
    let mut body = String::new();
    for i in 0..300 {
        body += &rect(
            f64::from(i % 20) * 5.0,
            f64::from(i / 20) * 5.0,
            5.0,
            5.0,
            &format!(
                r##"fill="#{:02x}{:02x}80" stroke="#{:02x}0000""##,
                i % 256,
                255 - i % 256,
                i % 200
            ),
        );
    }
    let emf = emf_of(&svg(100.0, 100.0, &body));
    check_structure(&emf);
    // Hundreds of colours, a handle table that stays small.
    assert!(emf.header(14) & 0xFFFF <= 8, "{}", emf.header(14) & 0xFFFF);
    assert!(emf.of(EMR_CREATEBRUSHINDIRECT).len() >= 250);
    // The same colour twice in a row is one brush.
    let same = emf_of(&svg(
        100.0,
        100.0,
        &(rect(0.0, 0.0, 5.0, 5.0, "fill=\"red\"") + &rect(5.0, 0.0, 5.0, 5.0, "fill=\"red\"")),
    ));
    assert_eq!(same.of(EMR_CREATEBRUSHINDIRECT).len(), 1);
    assert_eq!(same.of(EMR_FILLPATH).len(), 2);
}

#[test]
fn adjacent_cells_share_their_edge_exactly() {
    // A colour bar or a heat map: neighbours must not leave a hairline gap, so
    // the shared edge is the same integer in both paths.
    let mut body = String::new();
    for i in 0..40 {
        body += &rect(
            f64::from(i) * 2.3,
            0.0,
            2.3,
            10.0,
            &format!(r##"fill="#{:02x}0000""##, i * 6),
        );
    }
    let emf = emf_of(&svg(100.0, 20.0, &body));
    let moves: Vec<(i32, i32)> = emf
        .of(EMR_MOVETOEX)
        .iter()
        .map(|r| (r.int(0), r.int(1)))
        .collect();
    let right_edges: Vec<i32> = emf
        .of(EMR_POLYLINETO)
        .iter()
        .map(|r| r.int(5)) // first point after the start: the top right corner
        .collect();
    for (cell, right) in moves.iter().zip(&right_edges).take(39) {
        let next = moves.iter().find(|m| m.0 >= *right).unwrap();
        assert_eq!(next.0, *right, "gap after the cell starting at {}", cell.0);
    }
}

#[test]
fn colours_are_blended_with_white_and_a_transparent_fill_draws_nothing() {
    let body = r##"<rect width="10" height="10" fill="#000000" fill-opacity="0.5"/>
        <rect width="10" height="10" fill="#ff0000" opacity="0.5"/>
        <g opacity="0.5"><rect width="10" height="10" fill="#0000ff" fill-opacity="0.5"/></g>
        <rect width="10" height="10" fill="#00ff00" fill-opacity="0"/>
        <rect width="10" height="10" fill="none" stroke="#000000" stroke-opacity="0"/>"##;
    let emf = emf_of(&svg(100.0, 100.0, body));
    check_structure(&emf);
    let colors: Vec<u32> = emf
        .of(EMR_CREATEBRUSHINDIRECT)
        .iter()
        .map(|r| r.word(2))
        .collect();
    // 50 % black over white is 128 (127.5 rounded); 50 % red is ff 80 80;
    // group 50 % times fill 50 % of blue is 25 %: 191 on the other channels.
    assert_eq!(colors, vec![0x0080_8080, 0x0080_80FF, 0x00FF_BFBF]);
    assert_eq!(
        emf.of(EMR_FILLPATH).len(),
        3,
        "the transparent fill draws nothing"
    );
    assert!(
        emf.of(EMR_STROKEPATH).is_empty(),
        "nor the transparent stroke"
    );
}

#[test]
fn a_gradient_and_a_pattern_become_a_colour_and_never_panic() {
    let body = r##"<defs>
        <linearGradient id="g"><stop offset="0" stop-color="#000000"/><stop offset="1" stop-color="#ffffff"/></linearGradient>
        <radialGradient id="r"><stop offset="0" stop-color="#ff0000"/><stop offset="1" stop-color="#0000ff"/></radialGradient>
        <pattern id="p" width="4" height="4" patternUnits="userSpaceOnUse"><rect width="2" height="2" fill="#000"/></pattern>
        <mask id="m"><rect width="50" height="50" fill="#fff"/></mask>
        </defs>
        <rect width="30" height="30" fill="url(#g)"/>
        <rect y="30" width="30" height="30" fill="url(#r)"/>
        <rect y="60" width="30" height="30" fill="url(#p)"/>
        <rect x="50" width="30" height="30" fill="#00f" mask="url(#m)"/>
        <rect x="50" y="50" width="30" height="30" fill="#00f" filter="url(#none)"/>"##;
    let emf = emf_of(&svg(100.0, 100.0, body));
    check_structure(&emf);
    let colors: Vec<u32> = emf
        .of(EMR_CREATEBRUSHINDIRECT)
        .iter()
        .map(|r| r.word(2))
        .collect();
    assert_eq!(colors[0], 0x007F_7F7F, "mean of black and white");
    assert_eq!(colors[1], 0x007F_007F, "mean of red and blue");
    assert_eq!(colors[2], 0x0080_8080, "a pattern is a mid grey");
}

#[test]
fn a_raster_image_is_a_device_independent_bitmap() {
    // A 2 x 2 PNG: red, green / blue, transparent.
    let png = {
        let mut pixmap = resvg::tiny_skia::Pixmap::new(2, 2).unwrap();
        let colors = [
            (255, 0, 0, 255),
            (0, 255, 0, 255),
            (0, 0, 255, 255),
            (0, 0, 0, 0),
        ];
        for (px, c) in pixmap.pixels_mut().iter_mut().zip(colors) {
            *px = resvg::tiny_skia::PremultipliedColorU8::from_rgba(c.0, c.1, c.2, c.3).unwrap();
        }
        pixmap.encode_png().unwrap()
    };
    let base64 = {
        const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut s = String::new();
        for chunk in png.chunks(3) {
            let n = (u32::from(chunk[0]) << 16)
                | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
                | u32::from(*chunk.get(2).unwrap_or(&0));
            for i in 0..4 {
                if i <= chunk.len() {
                    s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
                } else {
                    s.push('=');
                }
            }
        }
        s
    };
    let body = format!(
        r#"<image x="10" y="20" width="40" height="40" image-rendering="optimizeSpeed" href="data:image/png;base64,{base64}"/>"#
    );
    let emf = emf_of(&svg(100.0, 100.0, &body));
    check_structure(&emf);
    let images = emf.of(EMR_STRETCHDIBITS);
    assert_eq!(images.len(), 1);
    let r = images[0];
    // Bounds (4 words), then xDest yDest, source 0 0 w h, offsets, usage, rop, cxDest cyDest.
    assert_eq!((r.int(4), r.int(5)), (353, 706), "destination, in units");
    assert_eq!(r.word(10), 80, "offBmiSrc");
    assert_eq!(r.word(11), 40);
    assert_eq!(r.word(12), 120, "offBitsSrc");
    assert_eq!(r.word(15), 0x00CC_0020);
    assert_eq!((r.int(16), r.int(17)), (1411, 1411));
    // A bottom-up 24-bit DIB.
    let (w, h) = (r.word(8) as i32, r.word(9) as i32);
    assert!(w >= 2 && h >= 2);
    let dib = &r.body[(80 - 8)..];
    assert_eq!(u32_at(dib, 0), 40, "BITMAPINFOHEADER");
    assert_eq!(u32_at(dib, 4) as i32, w);
    assert_eq!(u32_at(dib, 8) as i32, h);
    assert_eq!(u32_at(dib, 14) & 0xFFFF, 24);
    let row = (w as usize * 3).div_ceil(4) * 4;
    assert_eq!(dib.len(), 40 + row * h as usize);
    // Bottom-up: the first row stored is the bottom one (blue, then
    // transparent over white), the last the top one (red, green).
    let pixel = |x: usize, y_from_bottom: usize| {
        let at = 40 + y_from_bottom * row + x * 3;
        (dib[at + 2], dib[at + 1], dib[at])
    };
    let (half_x, last) = (w as usize / 4, h as usize - 1);
    assert_eq!(pixel(half_x, last), (255, 0, 0), "top left is red");
    assert_eq!(
        pixel(w as usize - 1 - half_x, last),
        (0, 255, 0),
        "top right is green"
    );
    assert_eq!(pixel(half_x, 0), (0, 0, 255), "bottom left is blue");
    assert_eq!(
        pixel(w as usize - 1 - half_x, 0),
        (255, 255, 255),
        "transparent over white"
    );
}

#[test]
fn a_text_node_is_drawn_as_outlines_if_one_is_left() {
    let body = r##"<text x="10" y="50" font-size="20" fill="#000">Ab</text>"##;
    let emf = emf_of(&svg(100.0, 100.0, body));
    check_structure(&emf);
}

#[test]
fn nothing_visible_is_still_a_valid_file() {
    let emf = emf_of(&svg(100.0, 100.0, ""));
    check_structure(&emf);
    assert!(emf.of(EMR_FILLPATH).is_empty());
}

#[test]
fn a_bad_size_or_document_is_an_error() {
    assert!(matches!(
        document_to_emf_sized(&svg(10.0, 10.0, ""), (0.0, 10.0)),
        Err(EmfError::InvalidSize)
    ));
    assert!(matches!(
        document_to_emf_sized(&svg(10.0, 10.0, ""), (f64::NAN, 10.0)),
        Err(EmfError::InvalidSize)
    ));
    assert!(matches!(
        document_to_emf("not an svg"),
        Err(EmfError::Parse(_))
    ));
    // A frame that cannot be expressed.
    assert!(matches!(
        document_to_emf_sized(&svg(10.0, 10.0, ""), (1e12, 10.0)),
        Err(EmfError::InvalidSize)
    ));
}

#[test]
fn the_figures_of_the_repository_give_a_file_a_reader_walks_to_the_end() {
    for (name, sample, size) in [
        ("minimal", sample::minimal().unwrap(), (480, 320)),
        ("realistic", sample::realistic().unwrap(), (1280, 860)),
    ] {
        let plot = resolve_spec(sample.project.tree(), &sample.spec);
        let bytes = export_bytes(
            &plot,
            size,
            &TextMeasurer::default(),
            &FontChoice::default(),
            ExportFormat::Emf,
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"));
        let emf = walk(bytes);
        check_structure(&emf);
        let expected = |v: u32| (f64::from(v) * 2540.0 / 72.0).round() as i32;
        assert_eq!(
            emf.frame(),
            (0, 0, expected(size.0), expected(size.1)),
            "{name}"
        );
        assert!(
            emf.of(EMR_FILLPATH).len() + emf.of(EMR_STROKEPATH).len() > 10,
            "{name}"
        );
        assert!(emf.bytes.len() < 4_000_000, "{name}: {}", emf.bytes.len());
        // The text is outlines: no font is needed to play it.
        assert!(
            emf.of(84).is_empty() && emf.of(83).is_empty(),
            "text records in {name}"
        );
    }
}

#[test]
fn the_emf_comes_with_the_other_formats_of_the_same_figure() {
    let sample = sample::minimal().unwrap();
    let plot = resolve_spec(sample.project.tree(), &sample.spec);
    let results = export_bytes_many(
        &plot,
        (480, 320),
        &TextMeasurer::default(),
        &FontChoice::default(),
        &[
            ExportFormat::Png { scale: 1.0 },
            ExportFormat::Emf,
            ExportFormat::Pdf,
        ],
    )
    .unwrap();
    assert_eq!(results.len(), 3);
    let emf = results.into_iter().nth(1).unwrap().unwrap();
    check_structure(&walk(emf));
}

const STOCK_NULL_BRUSH: u32 = 0x8000_0005;
const STOCK_NULL_PEN: u32 = 0x8000_0008;

/// The hit rectangle of #646 (marked by its id) is the frame filled with the
/// stock null brush: a hit target, nothing drawn, never a white blend.
#[test]
fn the_hit_rectangle_is_filled_with_the_stock_null_brush() {
    let body = format!(
        r##"<rect id="{}" x="0" y="0" width="100" height="100" fill="#000000" fill-opacity="0" stroke="none"/>
        {}"##,
        stokesforge_render_svg::HIT_AREA_ID,
        rect(10.0, 10.0, 20.0, 20.0, r##"fill="#ff0000""##),
    );
    let emf = emf_of(&svg(100.0, 100.0, &body));
    check_structure(&emf);
    let nulls = |stock: u32| {
        emf.of(EMR_SELECTOBJECT)
            .iter()
            .filter(|r| r.word(0) == stock)
            .count()
    };
    assert_eq!(nulls(STOCK_NULL_BRUSH), 1);
    assert_eq!(nulls(STOCK_NULL_PEN), 1);
    assert_eq!(
        emf.of(EMR_FILLPATH).len(),
        2,
        "the frame, then the red square"
    );
    // The frame is the first path: from corner to corner.
    let expected = (100.0 * 2540.0 / 72.0f64).round() as i32;
    let points = emf.points();
    assert!(points.contains(&(0, 0)) && points.contains(&(expected, expected)));
    // The only brush made is the red one: no white blend of the hit area.
    let brushes: Vec<u32> = emf
        .of(EMR_CREATEBRUSHINDIRECT)
        .iter()
        .map(|r| r.word(2))
        .collect();
    assert_eq!(brushes, vec![0x0000_00FF]);
    // The red fill selects its brush after the null one.
    let selected: Vec<u32> = emf.of(EMR_SELECTOBJECT).iter().map(|r| r.word(0)).collect();
    let null_at = selected
        .iter()
        .position(|h| *h == STOCK_NULL_BRUSH)
        .unwrap();
    let red_at = selected
        .iter()
        .position(|h| *h & 0x8000_0000 == 0)
        .expect("the red brush is selected");
    assert!(red_at > null_at, "{selected:x?}");
}

/// A brush selected before the hit area is selected again by the next fill of
/// the same colour: the null brush replaced it in the device context.
#[test]
fn a_fill_after_the_hit_rectangle_selects_its_brush_again() {
    let red = rect(10.0, 10.0, 20.0, 20.0, r##"fill="#ff0000""##);
    let body = format!(
        r##"{red}<rect id="{}" x="0" y="0" width="100" height="100" fill="#000000" fill-opacity="0"/>{red}"##,
        stokesforge_render_svg::HIT_AREA_ID,
    );
    let emf = emf_of(&svg(100.0, 100.0, &body));
    check_structure(&emf);
    assert_eq!(emf.of(EMR_CREATEBRUSHINDIRECT).len(), 1, "one red brush");
    let selected: Vec<u32> = emf.of(EMR_SELECTOBJECT).iter().map(|r| r.word(0)).collect();
    let red = selected[0];
    assert_eq!(
        selected[..4].to_vec(),
        vec![red, STOCK_NULL_BRUSH, STOCK_NULL_PEN, red],
        "{selected:x?}"
    );
}

/// An unmarked transparent fill still draws nothing, and an opaque figure has
/// the same fills as before.
#[test]
fn only_the_marked_rectangle_gets_the_null_brush() {
    let body = format!(
        "{}{}",
        rect(
            0.0,
            0.0,
            100.0,
            100.0,
            r##"fill="#000000" fill-opacity="0""##
        ),
        rect(10.0, 10.0, 20.0, 20.0, r##"fill="#ff0000""##)
    );
    let emf = emf_of(&svg(100.0, 100.0, &body));
    assert_eq!(emf.of(EMR_FILLPATH).len(), 1);
    assert!(emf
        .of(EMR_SELECTOBJECT)
        .iter()
        .all(|r| r.word(0) != STOCK_NULL_BRUSH && r.word(0) != STOCK_NULL_PEN));
}

/// Through the export: a transparent graph with the option has one null-brush
/// frame more than without it; an opaque graph has the same fills either way.
#[test]
fn the_export_option_adds_one_frame_fill_to_a_transparent_graph_only() {
    use stokesforge_render_svg::{export_bytes_with_options, ExportOptions};
    let sample = sample::minimal().unwrap();
    let fills = |background: &str, hit_area: bool| {
        let mut spec = sample.spec.clone();
        spec.background = background.to_owned();
        let plot = resolve_spec(sample.project.tree(), &spec);
        let bytes = export_bytes_with_options(
            &plot,
            (480, 320),
            &TextMeasurer::default(),
            &FontChoice::default(),
            ExportFormat::Emf,
            &stokesforge_render::FigureTexts::default(),
            ExportOptions { hit_area },
        )
        .unwrap();
        let emf = walk(bytes);
        check_structure(&emf);
        let null = emf
            .of(EMR_SELECTOBJECT)
            .iter()
            .filter(|r| r.word(0) == STOCK_NULL_BRUSH)
            .count();
        (emf.of(EMR_FILLPATH).len(), null)
    };
    let (plain, none) = fills("#ffffff00", false);
    assert_eq!(none, 0);
    assert_eq!(fills("#ffffff00", true), (plain + 1, 1));
    let (opaque, _) = fills("#ffffff", false);
    assert_eq!(fills("#ffffff", true), (opaque, 0));
}
