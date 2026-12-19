//! The invisible hit rectangle behind a graph without a background colour
//! (#646): Word and PowerPoint select a picture by a click anywhere inside it.
//! SVG and EMF carry it when the caller asks; PNG and PDF never do.

use stokesforge_core::resolve::resolve_spec;
use stokesforge_core::Project;
use stokesforge_plot::{PanelSpec, Panels, PlotSpec};
use stokesforge_render::{FigureTexts, FontChoice, TextMeasurer};
use stokesforge_render_svg::{
    add_hit_area, export_bytes_many_with_options, export_bytes_with_options, ExportFormat,
    ExportOptions, SvgTextMode, HIT_AREA_ID,
};

/// A background with alpha 0: the graph has no background colour.
const CLEAR: &str = "#ffffff00";
const SIZE: (u32, u32) = (400, 300);
const ON: ExportOptions = ExportOptions { hit_area: true };
const SVG: ExportFormat = ExportFormat::Svg {
    text: SvgTextMode::Text,
};

fn graph(background: &str) -> PlotSpec {
    PlotSpec {
        background: background.to_owned(),
        ..PlotSpec::empty("Title")
    }
    .with_panels(Panels::new(vec![PanelSpec::at(0, 0)]))
}

fn export_many(background: &str, formats: &[ExportFormat], options: ExportOptions) -> Vec<Vec<u8>> {
    let project = Project::new("Hit").expect("project");
    let spec = graph(background);
    let plot = resolve_spec(project.tree(), &spec);
    export_bytes_many_with_options(
        &plot,
        SIZE,
        &TextMeasurer::default(),
        &FontChoice::default(),
        formats,
        &FigureTexts::default(),
        options,
    )
    .expect("drawing")
    .into_iter()
    .map(|bytes| bytes.expect("format"))
    .collect()
}

fn svg_of(background: &str, options: ExportOptions) -> String {
    let project = Project::new("Hit").expect("project");
    let spec = graph(background);
    let plot = resolve_spec(project.tree(), &spec);
    let bytes = export_bytes_with_options(
        &plot,
        SIZE,
        &TextMeasurer::default(),
        &FontChoice::default(),
        SVG,
        &FigureTexts::default(),
        options,
    )
    .expect("svg");
    String::from_utf8(bytes).expect("utf-8")
}

fn marked(document: &str) -> usize {
    document.matches(HIT_AREA_ID).count()
}

/// Exactly one marked rectangle, right after the root tag, covering the figure.
#[test]
fn a_transparent_graph_gets_one_full_size_hit_rectangle_first() {
    let document = svg_of(CLEAR, ON);
    assert_eq!(marked(&document), 1);
    let root_end = document.find('>').expect("root tag") + 1;
    let after = &document[root_end..];
    assert!(
        after.starts_with(&format!(
            r#"<rect id="{HIT_AREA_ID}" x="0" y="0" width="400" height="300""#
        )),
        "not the first child: {}",
        &after[..after.len().min(200)]
    );
    // 1/255, not 0: Office does not select by a fully transparent fill.
    assert!(after.contains(r##"fill="#000000" fill-opacity="0.003921569""##));
}

/// Any alpha from 1 up, or an opaque or unreadable colour, is a background.
#[test]
fn a_background_colour_gets_no_hit_rectangle() {
    for background in ["#ffffff", "#ffffff80", "#00000001", "not a colour", ""] {
        assert_eq!(marked(&svg_of(background, ON)), 0, "{background}");
    }
}

/// A caller that does not ask (Export Graph to a file, `pyst`) gets today's file.
#[test]
fn without_the_option_nothing_is_added() {
    assert_eq!(marked(&svg_of(CLEAR, ExportOptions::default())), 0);
}

/// The PNG of the call that has the rectangle in its SVG stays fully
/// transparent, and the SVG of the same call carries it once.
#[test]
fn a_png_of_the_same_call_stays_transparent() {
    let results = export_many(
        CLEAR,
        &[SVG, ExportFormat::Png { scale: 1.0 }, ExportFormat::Pdf],
        ON,
    );
    assert_eq!(marked(&String::from_utf8(results[0].clone()).unwrap()), 1);
    let png = resvg::tiny_skia::Pixmap::decode_png(&results[1]).expect("png");
    for (x, y) in [(1, 1), (png.width() - 2, png.height() - 2)] {
        assert_eq!(png.pixel(x, y).expect("pixel").alpha(), 0, "({x}, {y})");
    }
    // Even alone and with the rectangle on, a PNG is untouched.
    let alone = export_many(CLEAR, &[ExportFormat::Png { scale: 1.0 }], ON);
    assert_eq!(alone[0], results[1]);
}

/// The `add_hit_area` of the kit, with a given opacity.
#[test]
fn the_opacity_of_the_kit_variant_is_written() {
    let document = add_hit_area(
        r#"<svg width="4" height="3"><g/></svg>"#,
        (4, 3),
        1.0 / 255.0,
    );
    assert!(
        document.contains("fill-opacity=\"0.003921569\""),
        "{document}"
    );
    assert_eq!(add_hit_area("no root", (4, 3), 0.0), "no root");
}
