//! The invisible hit rectangle behind a graph without a background colour
//! (#646): Word and PowerPoint select a picture by a click anywhere inside it.
//! Only the EMF carries it, when the caller asks; SVG, PNG and PDF never do.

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

/// The splice: exactly one marked rectangle, right after the root tag,
/// covering the figure, fully transparent (the EMF draws it with the null
/// brush, by its id).
#[test]
fn the_hit_rectangle_is_the_first_child_and_covers_the_figure() {
    let document = add_hit_area(&svg_of(CLEAR, ExportOptions::default()), SIZE, 0.0);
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
    assert!(after.contains(r##"fill="#000000" fill-opacity="0""##));
}

/// An SVG never carries the rectangle, even asked for: Office selects an SVG
/// picture only by a fill of at least 1/255 opacity, a slight change the user
/// declined (docs/rendering.md, Transparency).
#[test]
fn an_svg_never_carries_the_hit_rectangle() {
    assert_eq!(marked(&svg_of(CLEAR, ON)), 0);
    assert_eq!(marked(&svg_of(CLEAR, ExportOptions::default())), 0);
}

/// In a call that asks for the rectangle, the SVG, the PNG and the PDF are
/// untouched: the PNG stays fully transparent, alone or beside the EMF.
#[test]
fn only_the_emf_of_a_call_takes_the_rectangle() {
    let results = export_many(
        CLEAR,
        &[
            SVG,
            ExportFormat::Png { scale: 1.0 },
            ExportFormat::Pdf,
            ExportFormat::Emf,
        ],
        ON,
    );
    assert_eq!(marked(&String::from_utf8(results[0].clone()).unwrap()), 0);
    let png = resvg::tiny_skia::Pixmap::decode_png(&results[1]).expect("png");
    for (x, y) in [(1, 1), (png.width() - 2, png.height() - 2)] {
        assert_eq!(png.pixel(x, y).expect("pixel").alpha(), 0, "({x}, {y})");
    }
    let alone = export_many(CLEAR, &[ExportFormat::Png { scale: 1.0 }], ON);
    assert_eq!(alone[0], results[1]);
    let without = export_many(CLEAR, &[ExportFormat::Emf], ExportOptions::default());
    assert_ne!(
        without[0], results[3],
        "the EMF of the call has the rectangle"
    );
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
