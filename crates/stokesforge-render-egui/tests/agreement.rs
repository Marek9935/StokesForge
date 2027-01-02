//! **The agreement test** — task R4.5, widened by R5.6, and the completion
//! criterion of the whole rendering plan.
//!
//! > A column drawn by `stokesforge-render-egui`, the same figure exported to
//! > SVG by `stokesforge-render-svg`, **axes at the same place** — checked by
//! > a test, not by eye.
//!
//! # What is compared, and why not less
//!
//! Not "the two backends do not crash", not "the two render a similar
//! number of shapes": **all the primitives**, to the whole pixel,
//! as sorted multisets. R4 compared the segments — axes,
//! ticks, grid, curve. R5 adds what it introduced:
//! the **circles** and the **polygons** (markers), the **rectangles**
//! (bars, histograms, legend frame) and the **text**. A weaker comparison
//! would let through precisely the defect that this test exists
//! to catch — an offset of a few pixels due to a diverging text
//! measurement, which never raises an error (`architecture-choisie.md` §4.4).
//!
//! The text is compared by its **content** and not by its position: on the
//! SVG side, `<text x y dy text-anchor>` carries the raw anchor point that
//! Plotters gave; on the egui side, `Shape::Text` carries the top-left
//! corner of the galley, already shifted by the anchor. Both are correct and
//! incomparable — this is what `tests/shapes.rs` checks separately. The
//! *position* of the ticks, however, is compared: these are their
//! tick strokes, which are segments.
//!
//! # The witnesses, without which the test would prove nothing
//!
//! An equality test between two paths can pass because both are
//! right, or because both are wrong in the same way. Two families
//! of witnesses rule that out:
//!
//! - the R4 one: the same figure drawn with the **bare** `SVGBackend` — the one
//!   that falls back to the UTF-8 byte heuristic — must be placed
//!   **elsewhere**. Without it, a wrapper that mistakenly delegated
//!   `estimate_text_size` would pass for correct;
//! - the R5 one: for **each** feature that the phase adds, a
//!   variant of the realistic graph that changes it must produce a
//!   **different** figure. Without them, a comparison that did not look at
//!   the circles, or a stroke style that was not applied, would pass
//!   for correct too — and the agreement would be that of two equally
//!   amputated figures.
//!
//! This is the method of spike R0 0.1, which already carried a positive witness (a
//! deliberately different font family) to prove that the measured equality
//! was not an artifact of the harness.
//!
//! # Where the test lives, and why not in `stokesforge-render-svg`
//!
//! It needs both backends. Putting it on the SVG side would make `egui` a
//! development dependency of that crate, and `cargo tree -p
//! stokesforge-render-svg` would stop demonstrating what it demonstrates
//! (`stokesforge-render-svg/tests/no_ui_dependency.rs`). It therefore lives on
//! the egui side, which already has egui.

use egui::{Pos2, Rect, Shape};
use stokesforge_core::column::{Column, ColumnMeta, ColumnType, ValueBlock};
use stokesforge_core::resolve::resolve_spec;
use stokesforge_core::{NodeId, Project, Tree};
use stokesforge_plot::{
    AxisScale, LegendPosition, LineStyle, PanelSpec, PlotSpec, PlotType, SeriesSpec, SymbolShape,
};
use stokesforge_render::pipeline::{self, DrawnPlot};
use stokesforge_render::sample::{self, Sample};
use stokesforge_render::FigureTexts;
use stokesforge_render::TextMeasurer;
use stokesforge_render_egui::collect_shapes_with_texts;

/// Dimensions of the compared figure, in backend units.
const SIZE: (u32, u32) = (800, 600);
/// The realistic graph has five panels: it needs room.
const LARGE: (u32, u32) = (1280, 860);

// -- fixtures --

/// The minimal graph of R4 and the realistic graph of R5 both come from
/// `stokesforge_render::sample`, and not from here: the example that one looks at
/// (`cargo run -p stokesforge-render-svg --example figure`) must be exactly
/// the figure that this test compares. The full reason is in the header of
/// that module.
fn minimal() -> Sample {
    sample::minimal().expect("minimal graph")
}

fn realistic() -> Sample {
    sample::realistic().expect("realistic graph")
}

fn numeric(values: &[f64]) -> Column {
    Column::from_block(
        ColumnType::Numeric,
        ValueBlock::Float(values.to_vec()),
        ColumnMeta::default(),
    )
    .expect("valid numeric column")
}

// -- extraction --

/// A point in whole backend coordinates.
type Point = (i32, i32);

/// What a figure has laid down, reduced to what the two backends describe
/// the same way.
///
/// The coordinates are rounded to the integer: the egui backend works in
/// `f32` and the SVG in decimal text; comparing otherwise would amount to
/// comparing two representations, not two geometries. Plotters itself
/// produces only integers (`BackendCoord = (i32, i32)`), so the rounding
/// loses nothing.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Primitive {
    /// A line segment.
    Segment(Point, Point),
    /// A filled polygon (a triangular or diamond marker).
    Polygon(Vec<Point>),
    /// A rectangle — bar, legend frame, background.
    Rect(Point, Point),
    /// A disc, filled or not.
    Circle(Point, i32),
    /// A text, by its content only (see the header doc).
    Text(String),
}

/// The primitives of a figure rendered by the egui backend.
fn primitives_egui(shapes: &[Shape]) -> Vec<Primitive> {
    let mut out = Vec::new();
    let point = |p: Pos2| (p.x.round() as i32, p.y.round() as i32);
    for shape in shapes {
        match shape {
            Shape::LineSegment { points, .. } => {
                out.push(Primitive::Segment(point(points[0]), point(points[1])));
            }
            Shape::Path(path) if path.closed => {
                out.push(Primitive::Polygon(
                    path.points.iter().map(|p| point(*p)).collect(),
                ));
            }
            Shape::Path(path) => {
                for pair in path.points.windows(2) {
                    out.push(Primitive::Segment(point(pair[0]), point(pair[1])));
                }
            }
            Shape::Rect(rect) => {
                out.push(Primitive::Rect(point(rect.rect.min), point(rect.rect.max)));
            }
            Shape::Circle(circle) => {
                out.push(Primitive::Circle(
                    point(circle.center),
                    circle.radius.round() as i32,
                ));
            }
            Shape::Text(text) => {
                out.push(Primitive::Text(text.galley.job.text.clone()));
            }
            _ => {}
        }
    }
    out.sort();
    out
}

/// The primitives of an SVG document produced by `plotters-svg`.
///
/// Parsed by hand rather than with an XML parser: the output of
/// `plotters-svg` is a tiny and stable subset of the format (no
/// `defs`, no `id`, no `clipPath` — which is incidentally what makes the
/// Typst merge of R8 easy, `architecture-choisie.md` §5.2), and one more
/// dependency in a boundary test would be misplaced.
fn primitives_svg(document: &str) -> Vec<Primitive> {
    let mut out = Vec::new();

    for tag in document.split('<').skip(1) {
        if let Some(rest) = tag.strip_prefix("polyline") {
            for pair in points_of(rest).windows(2) {
                out.push(Primitive::Segment(pair[0], pair[1]));
            }
        } else if let Some(rest) = tag.strip_prefix("polygon") {
            out.push(Primitive::Polygon(points_of(rest)));
        } else if let Some(rest) = tag.strip_prefix("line") {
            let get = |name| attribute(rest, name).and_then(|value| round(&value));
            if let (Some(x1), Some(y1), Some(x2), Some(y2)) =
                (get("x1"), get("y1"), get("x2"), get("y2"))
            {
                out.push(Primitive::Segment((x1, y1), (x2, y2)));
            }
        } else if let Some(rest) = tag.strip_prefix("rect") {
            let get = |name| attribute(rest, name).and_then(|value| round(&value));
            if let (Some(x), Some(y), Some(w), Some(h)) =
                (get("x"), get("y"), get("width"), get("height"))
            {
                out.push(Primitive::Rect((x, y), (x + w, y + h)));
            }
        } else if let Some(rest) = tag.strip_prefix("circle") {
            let get = |name| attribute(rest, name).and_then(|value| round(&value));
            if let (Some(cx), Some(cy), Some(r)) = (get("cx"), get("cy"), get("r")) {
                out.push(Primitive::Circle((cx, cy), r));
            }
        } else if let Some(rest) = tag.strip_prefix("text") {
            if let Some(content) = rest.split_once('>').map(|(_, after)| after) {
                out.push(Primitive::Text(unescape(content.trim())));
            }
        }
    }
    out.sort();
    out
}

fn points_of(tag: &str) -> Vec<Point> {
    let Some(points) = attribute(tag, "points") else {
        return Vec::new();
    };
    points
        .split_whitespace()
        .filter_map(|pair| {
            let (x, y) = pair.split_once(',')?;
            Some((round(x)?, round(y)?))
        })
        .collect()
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = start + tag[start..].find('"')?;
    Some(tag[start..end].to_string())
}

fn round(value: &str) -> Option<i32> {
    value.trim().parse::<f64>().ok().map(|v| v.round() as i32)
}

/// The inverse of the escaping of `plotters-svg` (`svg.rs::escape_and_push`).
fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

// -- renderings --

fn render_egui(tree: &Tree, spec: &PlotSpec, size: (u32, u32)) -> (Vec<Primitive>, DrawnPlot) {
    render_egui_with_texts(tree, spec, size, &FigureTexts::default())
}

fn render_egui_with_texts(
    tree: &Tree,
    spec: &PlotSpec,
    size: (u32, u32),
    texts: &FigureTexts,
) -> (Vec<Primitive>, DrawnPlot) {
    let plot = resolve_spec(tree, spec);
    let measurer = TextMeasurer::default();
    let mut shapes = Vec::new();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(size.0 as f32, size.1 as f32));
    let drawn = collect_shapes_with_texts(&mut shapes, rect, &measurer, &plot, texts)
        .expect("egui drawing");
    (primitives_egui(&shapes), drawn)
}

fn render_svg(tree: &Tree, spec: &PlotSpec, size: (u32, u32)) -> (Vec<Primitive>, DrawnPlot) {
    render_svg_with_texts(tree, spec, size, &FigureTexts::default())
}

fn render_svg_with_texts(
    tree: &Tree,
    spec: &PlotSpec,
    size: (u32, u32),
    texts: &FigureTexts,
) -> (Vec<Primitive>, DrawnPlot) {
    let plot = resolve_spec(tree, spec);
    // Deliberately a **second** `TextMeasurer`, not the one of the egui rendering:
    // task R4.1 says that sharing the `FontDefinitions` is enough, and that is
    // precisely what this test must put to the proof.
    let measurer = TextMeasurer::default();
    let (document, drawn) = stokesforge_render_svg::render_to_string_with_geometry_and_texts(
        &plot, size, &measurer, texts,
    )
    .expect("SVG export");
    (primitives_svg(&document), drawn)
}

/// The same rendering, but with the **bare** `SVGBackend`: the R4 witness.
fn render_svg_without_override(tree: &Tree, spec: &PlotSpec, size: (u32, u32)) -> Vec<Primitive> {
    let plot = resolve_spec(tree, spec);
    let mut buffer = String::new();
    {
        let backend = stokesforge_render_svg::plain_backend(&mut buffer, size);
        pipeline::draw(backend, &plot).expect("bare SVG drawing");
    }
    primitives_svg(&buffer)
}

/// The frame of the figure: the extremes of the **segments**, which gives a
/// readable failure message where comparing two lists of 500 primitives would
/// give none.
///
/// The segments and only them: the figure background is a rectangle that
/// covers the whole area by construction, so including it would make this frame
/// equal to the requested dimensions whatever happens — and the §4.4 witness,
/// which relies on the shift of the plot area, would never bite
/// again.
fn frame_of(primitives: &[Primitive]) -> (i32, i32, i32, i32) {
    let mut bounds = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for primitive in primitives {
        let Primitive::Segment(a, b) = primitive else {
            continue;
        };
        for (x, y) in [a, b] {
            bounds.0 = bounds.0.min(*x);
            bounds.1 = bounds.1.min(*y);
            bounds.2 = bounds.2.max(*x);
            bounds.3 = bounds.3.max(*y);
        }
    }
    bounds
}

/// Compares the two backends on a given graph, and returns the geometry.
fn agree(
    tree: &Tree,
    spec: &PlotSpec,
    size: (u32, u32),
    what: &str,
) -> (Vec<Primitive>, DrawnPlot) {
    agree_with_texts(tree, spec, size, what, &FigureTexts::default())
}

/// [`agree`] with the same [`FigureTexts`] given to both backends.
fn agree_with_texts(
    tree: &Tree,
    spec: &PlotSpec,
    size: (u32, u32),
    what: &str,
    texts: &FigureTexts,
) -> (Vec<Primitive>, DrawnPlot) {
    let (egui_primitives, egui_drawn) = render_egui_with_texts(tree, spec, size, texts);
    let (svg_primitives, svg_drawn) = render_svg_with_texts(tree, spec, size, texts);

    assert!(
        !egui_primitives.is_empty(),
        "{what}: the egui backend produced no primitive, the test compares \
         nothing"
    );
    // The frame first, so that the failure is readable.
    assert_eq!(
        frame_of(&egui_primitives),
        frame_of(&svg_primitives),
        "{what}: the plot area is not at the same place — this is \
         exactly the silent defect of §4.4: a diverging text measurement \
         shifts the figure without raising an error"
    );
    // Then the full equality, primitive by primitive.
    assert_eq!(
        egui_primitives,
        svg_primitives,
        "{what}: {} primitives on the egui side, {} on the SVG side — the two backends \
         do not draw the same figure",
        egui_primitives.len(),
        svg_primitives.len()
    );
    // And the logical geometry, which cannot be deduced from the pixels.
    assert_eq!(egui_drawn, svg_drawn, "{what}: distinct logical geometries");
    (egui_primitives, egui_drawn)
}

// -- R4: the minimal graph --

#[test]
fn the_two_backends_place_the_axes_at_the_same_place() {
    let fixture = minimal();
    let (_, drawn) = agree(fixture.project.tree(), &fixture.spec, SIZE, "minimal graph");
    assert_eq!(drawn.drawn_series, 1);
    assert_eq!(drawn.broken_series, 0);
    assert_eq!(drawn.panels.len(), 1);
}

/// #397: the number of ticks follows the length of the axis, on screen and
/// in the export alike. Witness: the wide cell writes more numbers.
#[test]
fn the_two_backends_agree_on_the_ticks_of_a_narrow_cell() {
    let fixture = minimal();
    let numbers = |frame: f64| {
        let mut spec = fixture.spec.clone();
        spec.frame_widths = vec![frame];
        spec.frame_heights = vec![240.0];
        // Two margins and the left axis beside the frame, the bands below.
        let size = (frame as u32 + 88, 240 + 76);
        let (primitives, _) = agree(
            fixture.project.tree(),
            &spec,
            size,
            &format!("{frame} px cell"),
        );
        primitives
            .iter()
            .filter(|p| matches!(p, Primitive::Text(t) if t.parse::<f64>().is_ok()))
            .count()
    };
    let (narrow, wide) = (numbers(120.0), numbers(392.0));
    assert!(
        narrow < wide,
        "{narrow} numbers on the narrow cell, {wide} on the wide one"
    );
}

/// #676: the tick labels times a factor are the same text on screen and in
/// the export (invariant 5), and differ from the unscaled ones.
#[test]
fn the_two_backends_agree_on_scaled_tick_labels() {
    let fixture = minimal();
    let texts = |factor: f64| {
        let mut spec = fixture.spec.clone();
        let panel = spec.panels.get_mut(0).expect("panel");
        panel.bottom.tick_label_factor = factor;
        panel.left.tick_label_factor = factor;
        let (primitives, _) = agree(fixture.project.tree(), &spec, SIZE, "scaled labels");
        primitives
            .into_iter()
            .filter_map(|p| match p {
                Primitive::Text(t) if t.parse::<f64>().is_ok() => Some(t),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_ne!(texts(1.0), texts(1000.0));
}

/// The texts of a figure whose left axis is written `low..high`, checked to
/// agree between the screen and the export; `rule` sets the rest of the axis.
fn left_axis_texts(
    low: f64,
    high: f64,
    rule: impl FnOnce(&mut stokesforge_plot::AxisSpec),
) -> Vec<String> {
    let fixture = minimal();
    let mut spec = fixture.spec.clone();
    let axis = &mut spec.panels.get_mut(0).expect("panel").left;
    axis.auto_range = false;
    axis.range_min = Some(low);
    axis.range_max = Some(high);
    rule(axis);
    let (primitives, _) = agree(fixture.project.tree(), &spec, SIZE, "tick notation");
    primitives
        .into_iter()
        .filter_map(|p| match p {
            Primitive::Text(t) => Some(t),
            _ => None,
        })
        .collect()
}

/// #689: an Engineering axis is the same text on screen and in the export
/// (invariant 5), and differs from the Automatic one. Witnesses: the notation
/// decided outside `TickFormat` (no "1.2M" on one side), and the Automatic
/// figure below (it must differ).
#[test]
fn the_two_backends_agree_on_an_axis_in_engineering_notation() {
    let texts = left_axis_texts(0.0, 2e6, |axis| {
        axis.tick_label_notation = stokesforge_plot::TickNotation::Engineering;
    });
    assert!(texts.iter().any(|t| t == "1.2M"), "{texts:?}");
    assert!(
        !texts.iter().any(|t| t == "1200000" || t == "1.2e6"),
        "{texts:?}"
    );
    let automatic = left_axis_texts(0.0, 2e6, |_| {});
    assert_ne!(texts, automatic);
    assert!(!automatic.iter().any(|t| t.ends_with('M')), "{automatic:?}");
}

/// #689: the digits of an axis are the same text on screen and in the export,
/// and differ from the default's. Witness: one backend formatting with the
/// default digits (the texts would stop agreeing, or not differ).
#[test]
fn the_two_backends_agree_on_the_digits_of_an_axis() {
    let wide = |digits: u8| {
        left_axis_texts(0.0, 2e6, move |axis| {
            axis.tick_label_notation = stokesforge_plot::TickNotation::Scientific;
            axis.tick_label_digits = digits;
        })
    };
    let (two, four) = (wide(2), wide(4));
    assert!(two.iter().any(|t| t == "1.2×10⁶"), "{two:?}");
    assert!(four.iter().any(|t| t == "1.200×10⁶"), "{four:?}");
    assert_ne!(two, four);
}

/// #676: the factor is the same text on screen and in the export, and a mirror
/// with numbers shows its source's. Witness: the factor not given to the
/// formats of the pipeline (no wide numbers).
#[test]
fn the_two_backends_agree_on_the_factor_and_a_mirror_follows_its_source() {
    let fixture = minimal();
    let mut spec = fixture.spec.clone();
    let panel = spec.panels.get_mut(0).expect("panel");
    panel.bottom.tick_label_factor = 100.0;
    panel.top.mirror = true;
    panel.top.tick_labels = true;
    let (primitives, _) = agree(fixture.project.tree(), &spec, SIZE, "factor and mirror");
    let numbers: Vec<String> = primitives
        .into_iter()
        .filter_map(|p| match p {
            Primitive::Text(t) if t.parse::<f64>().is_ok() => Some(t),
            _ => None,
        })
        .collect();
    // The bottom axis (the wide numbers here) and its top mirror write the
    // same ones.
    let wide: Vec<&String> = numbers.iter().filter(|t| t.len() >= 5).collect();
    assert!(wide.len() >= 6, "{numbers:?}");
    for text in &wide {
        assert!(
            numbers.iter().filter(|t| t == text).count() >= 2,
            "{text} in {numbers:?}"
        );
    }
}

/// #657: a derived top axis is the same text and the same strokes on screen
/// and in the export, and differs from the plain mirror. Witness: skip the
/// derived ticks in one path (the strokes or the numbers then differ).
#[test]
fn the_two_backends_agree_on_a_derived_top_axis() {
    let fixture = minimal();
    let texts = |derived: Option<stokesforge_plot::AxisDerivation>| {
        let mut spec = fixture.spec.clone();
        let panel = spec.panels.get_mut(0).expect("panel");
        panel.bottom.auto_range = false;
        panel.bottom.range_min = Some(400.0);
        panel.bottom.range_max = Some(800.0);
        panel.top.mirror = true;
        panel.top.tick_labels = true;
        panel.top.derived = derived;
        panel.top.label = "Wavenumber".into();
        let (primitives, _) = agree(fixture.project.tree(), &spec, SIZE, "derived top");
        primitives
            .into_iter()
            .filter_map(|p| match p {
                Primitive::Text(t) => Some(t),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let derived = texts(Some(stokesforge_plot::AxisDerivation::NmToWavenumber));
    assert!(derived.iter().any(|t| t == "20000"), "{derived:?}");
    assert!(derived.iter().any(|t| t == "Wavenumber"), "{derived:?}");
    assert_ne!(derived, texts(None));
}

#[test]
fn the_agreement_holds_at_several_figure_sizes() {
    // A single size could come out right by chance — two margins that cancel
    // each other, a rounding that hides an offset.
    let fixture = minimal();
    for size in [(400_u32, 300_u32), (800, 600), (1280, 720), (640, 900)] {
        agree(
            fixture.project.tree(),
            &fixture.spec,
            size,
            &format!("minimal graph at {size:?}"),
        );
    }
}

#[test]
fn witness_without_the_estimate_text_size_override_the_axes_move() {
    let fixture = minimal();
    let (with, _) = render_svg(fixture.project.tree(), &fixture.spec, SIZE);
    let without = render_svg_without_override(fixture.project.tree(), &fixture.spec, SIZE);

    assert_ne!(
        frame_of(&with),
        frame_of(&without),
        "the bare SVGBackend places the figure exactly like ours: either \
         the wrapper mistakenly delegates estimate_text_size, or the witness \
         no longer bites — in both cases the agreement test no longer proves \
         anything (architecture §4.4)"
    );
}

#[test]
fn a_broken_reference_breaks_neither_the_rendering_nor_the_agreement() {
    // `architecture-choisie.md` §11.1: a broken reference is a
    // first-class state, never a crash nor a silently empty series.
    // The two backends must cope with it *the same way*.
    let mut fixture = minimal();
    let ghost = NodeId::from_raw(u64::MAX);
    if let Some(panel) = fixture.spec.panels.get_mut(0) {
        panel.series.push(SeriesSpec::new(ghost));
    }

    let (primitives, drawn) = agree(
        fixture.project.tree(),
        &fixture.spec,
        SIZE,
        "broken reference",
    );
    assert_eq!(drawn.broken_series, 1, "the broken reference is counted");
    assert_eq!(drawn.drawn_series, 1, "the other series is drawn anyway");
    // R5 goes further than R4, which was content to count: the broken
    // series **is visible**, in the legend, annotated.
    assert!(
        primitives.iter().any(|p| matches!(
            p,
            Primitive::Text(text) if text.contains(&FigureTexts::default().broken_reference)
        )),
        "the broken reference appears nowhere in the figure: it is \
         silenced, which §11.1 forbids"
    );
    assert_eq!(drawn.panels[0].legend_entries, 2);
}

/// #369: the texts the renderer draws by itself come from the caller. Both
/// backends given the same non-English texts agree, and draw them: a
/// legend of 26 entries (« … and N more ») with one broken reference.
#[test]
fn the_two_backends_agree_on_the_texts_they_are_given() {
    let texts = FigureTexts::new(
        "xx",
        "(xx-placeholder)",
        |name| format!("{name} xx-named"),
        |count| format!("xx-more {count}"),
        |number| format!("xx-row {number}"),
    );
    let mut fixture = minimal();
    let ghost = NodeId::from_raw(u64::MAX);
    let column = fixture.spec.panels[0].series[0].y;
    if let Some(panel) = fixture.spec.panels.get_mut(0) {
        panel.series.push(SeriesSpec::new(ghost));
        for _ in 0..25 {
            panel.series.push(SeriesSpec::new(column));
        }
    }

    let (primitives, drawn) = agree_with_texts(
        fixture.project.tree(),
        &fixture.spec,
        SIZE,
        "custom texts",
        &texts,
    );
    let has = |needle: &str| {
        primitives
            .iter()
            .any(|p| matches!(p, Primitive::Text(text) if text.contains(needle)))
    };
    assert_eq!(drawn.broken_series, 1);
    // The height of the plot area cuts the list (#663): the count is whatever
    // is left out, the line is the given language's.
    assert!(has("xx-more "), "the omitted-entries line is not drawn");
    assert!(!has("… and "), "the English default leaked");
}

// -- R5: the realistic graph --

#[test]
fn the_realistic_graph_really_exercises_what_it_claims_to() {
    // An agreement test on a graph that exercised nothing would pass by
    // itself. This one first checks that the reference figure really
    // contains each of the features of the phase.
    let fixture = realistic();
    let (_, drawn) = render_egui(fixture.project.tree(), &fixture.spec, LARGE);

    assert_eq!(
        drawn.panels.len(),
        6,
        "five panels in a 2 × 3 grid and one right axis layer"
    );
    assert_eq!(drawn.omitted_panels, 0, "no panel must be omitted");
    assert_eq!(drawn.broken_series, 1, "one broken reference, on purpose");
    assert_eq!(
        drawn.drawn_series, 7,
        "seven series drawn: two spectra, two in kinetics, \
         the calibration, the histogram and the bars"
    );

    let calibration = drawn
        .panels
        .iter()
        .find(|panel| panel.y_scale == AxisScale::Log)
        .expect("a panel with a logarithmic ordinate");
    assert!(calibration.y_range.0 > 0.0, "{:?}", calibration.y_range);

    let right = drawn
        .panels
        .iter()
        .find(|panel| panel.overlay.is_some())
        .expect("a right axis layer");
    let kinetics = drawn
        .panels
        .iter()
        .find(|panel| panel.overlay.is_none() && (panel.row, panel.column) == (0, 1))
        .expect("the layer it covers");
    assert_ne!(
        right.y_range.0, kinetics.y_range.0,
        "the right axis has the same framing as the left one: it is not \
         really secondary"
    );

    assert!(
        drawn
            .panels
            .iter()
            .filter(|panel| panel.overlay.is_none())
            .all(|panel| panel.legend_entries > 0),
        "each panel must carry a legend"
    );
}

#[test]
fn the_agreement_holds_on_the_realistic_graph() {
    let fixture = realistic();
    for size in [LARGE, (900, 600), (1600, 1000)] {
        agree(
            fixture.project.tree(),
            &fixture.spec,
            size,
            &format!("realistic graph at {size:?}"),
        );
    }
}

#[test]
fn witness_the_bare_svgbackend_also_moves_the_realistic_graph() {
    let fixture = realistic();
    let (with, _) = render_svg(fixture.project.tree(), &fixture.spec, LARGE);
    let without = render_svg_without_override(fixture.project.tree(), &fixture.spec, LARGE);
    assert_ne!(frame_of(&with), frame_of(&without));
}

/// #656 (invariant 5): the Ln and Log2 axes, with their own ticks (powers of
/// e and of 2), are the same on screen and in the SVG; the panel keeps the
/// positions of Log10 and only the labels change.
#[test]
fn the_agreement_holds_on_ln_and_log2_axes() {
    let fixture = realistic();
    let (_, log10) = render_egui(fixture.project.tree(), &fixture.spec, LARGE);
    let log10_panel = log10
        .panels
        .iter()
        .find(|panel| panel.y_scale == AxisScale::Log)
        .expect("the logarithmic panel")
        .y_range;
    for (scale, power) in [(AxisScale::Ln, "e"), (AxisScale::Log2, "2")] {
        let mut spec = fixture.spec.clone();
        let index = (0..spec.panels.len())
            .find(|&i| {
                spec.panels
                    .get(i)
                    .is_some_and(|p| p.left.scale == AxisScale::Log)
            })
            .expect("the logarithmic panel");
        spec.panels.get_mut(index).unwrap().left.scale = scale;
        let (primitives, drawn) = agree(
            fixture.project.tree(),
            &spec,
            LARGE,
            &format!("realistic graph with {scale:?}"),
        );
        let panel = drawn
            .panels
            .iter()
            .find(|panel| panel.y_scale == scale)
            .expect("the panel keeps its scale");
        assert!(panel.y_range.0 > 0.0, "{:?}", panel.y_range);
        assert_ne!(
            panel.y_range, log10_panel,
            "{scale:?} snaps to its own unit"
        );
        // The ticks are the powers of the base, in both backends (`agree`
        // compared the texts): `e⁰`, `e¹`… or 1, 2, 4, 8…
        let has_power = primitives.iter().any(|p| match p {
            Primitive::Text(text) if power == "e" => text.starts_with('e') && text.len() > 1,
            Primitive::Text(text) => matches!(text.as_str(), "2" | "4" | "8" | "16"),
            _ => false,
        });
        assert!(
            has_power,
            "{scale:?}: tick labels are the powers of {power}"
        );
    }
}

/// #656 (invariant 5): the scales whose ticks are not evenly spaced
/// (reciprocal, probability, probit, logit) are drawn by one key-point
/// function, so the screen and the SVG agree on the labels, the tick marks and
/// the grid, and the labels are the nice data values of the scale.
#[test]
fn the_agreement_holds_on_the_uneven_scales() {
    let fixture = realistic();
    let cases: [(AxisScale, (f64, f64), &[&str]); 5] = [
        (AxisScale::Reciprocal, (0.5, 10.0), &["1", "2", "5", "10"]),
        (
            AxisScale::OffsetReciprocal,
            (-50.0, 100.0),
            &["0", "50", "100"],
        ),
        (
            AxisScale::Probability,
            (0.001, 0.999),
            &["0.01", "0.5", "0.99"],
        ),
        // Labelled in probits (5 + the normal quantile) on even ticks.
        (AxisScale::Probit, (0.001, 0.999), &["3", "5", "7"]),
        (AxisScale::Logit, (0.001, 0.999), &["0.01", "0.5", "0.99"]),
    ];
    for (scale, (from, to), wanted) in cases {
        let mut spec = fixture.spec.clone();
        let panel = spec.panels.get_mut(0).expect("a panel");
        panel.left.scale = scale;
        panel.left.auto_range = false;
        panel.left.range_min = Some(from);
        panel.left.range_max = Some(to);
        panel.left.grid = true;
        let (primitives, drawn) = agree(
            fixture.project.tree(),
            &spec,
            LARGE,
            &format!("realistic graph with {scale:?}"),
        );
        let shown = &drawn.panels[0];
        assert_eq!(shown.y_scale, scale);
        for label in wanted {
            assert!(
                primitives
                    .iter()
                    .any(|p| matches!(p, Primitive::Text(text) if text == label)),
                "{scale:?}: no tick labelled {label}"
            );
        }
    }
}

/// #665 (invariant 5): a reference line on the left axis and one on the bottom
/// axis are the same on screen and in the SVG, and they change the figure
/// (witness: a line drawn by one backend only, or not drawn, breaks it).
#[test]
fn the_agreement_holds_with_reference_lines() {
    let fixture = realistic();
    let mut spec = fixture.spec.clone();
    let panel = spec.panels.get_mut(0).expect("a panel");
    panel.left.auto_range = false;
    panel.left.range_min = Some(-1.0);
    panel.left.range_max = Some(1.0);
    panel.bottom.auto_range = false;
    panel.bottom.range_min = Some(-1.0);
    panel.bottom.range_max = Some(1.0);
    let (without, _) = agree(fixture.project.tree(), &spec, LARGE, "no reference line");
    let panel = spec.panels.get_mut(0).expect("a panel");
    panel.left.reference_lines = vec![stokesforge_plot::ReferenceLine::new(0.0)];
    panel.bottom.reference_lines = vec![stokesforge_plot::ReferenceLine::new(0.5)];
    let (with, _) = agree(fixture.project.tree(), &spec, LARGE, "reference lines");
    assert_ne!(with, without, "the lines change the figure");
    assert_eq!(with.len(), without.len() + 2, "one stroke per line");
    // #686: picked colours and dashes agree too.
    let panel = spec.panels.get_mut(0).expect("a panel");
    panel.left.reference_lines[0].color = "#cc0000".to_string();
    panel.left.reference_lines[0].style = LineStyle::Dash;
    panel.bottom.reference_lines[0].color = "#0000cc".to_string();
    panel.bottom.reference_lines[0].style = LineStyle::Dot;
    let (styled, _) = agree(
        fixture.project.tree(),
        &spec,
        LARGE,
        "styled reference lines",
    );
    assert!(styled.len() > with.len(), "the dashes are several strokes");
}

/// #680 (invariant 5): a logarithmic axis over fewer than three powers writes
/// round data values, the same on screen and in the SVG, never a raw float.
#[test]
fn the_agreement_holds_on_sub_decade_logarithmic_axes() {
    let fixture = realistic();
    for scale in [AxisScale::Log, AxisScale::Ln, AxisScale::Log2] {
        let mut spec = fixture.spec.clone();
        let panel = spec.panels.get_mut(0).expect("a panel");
        panel.left.scale = scale;
        panel.left.auto_range = false;
        panel.left.range_min = Some(2.0);
        panel.left.range_max = Some(7.0);
        let (primitives, _) = agree(
            fixture.project.tree(),
            &spec,
            LARGE,
            &format!("realistic graph with {scale:?} over 2 to 7"),
        );
        let texts: Vec<&str> = primitives
            .iter()
            .filter_map(|p| match p {
                Primitive::Text(text) => Some(text.as_str()),
                _ => None,
            })
            .collect();
        for wanted in ["2", "5"] {
            assert!(texts.contains(&wanted), "{scale:?}: no {wanted}: {texts:?}");
        }
        for text in texts
            .iter()
            .filter(|t| t.starts_with(|c: char| c.is_ascii_digit()))
        {
            assert!(text.chars().count() <= 12, "{scale:?}: {text}");
            let decimals = text.split_once('.').map_or(0, |(_, rest)| rest.len());
            assert!(decimals <= 3, "{scale:?}: {text}");
        }
    }
}

/// A feature of R5, and what is needed to unplug it: the name serves the
/// failure message, the function modifies the realistic graph.
type Variant = (&'static str, fn(&mut PlotSpec));

/// **The R5 witness.** For each feature added by the phase, a
/// variant of the realistic graph that changes it must produce a different
/// figure — and the two backends must stay in agreement *on the
/// variant too*.
///
/// Without this test, a feature that was not really applied
/// (an ignored stroke style, a log scale without effect) would leave the
/// agreement test green: two identically amputated figures agree
/// perfectly.
#[test]
fn witness_each_r5_feature_changes_the_figure() {
    let fixture = realistic();
    let (reference, _) = agree(
        fixture.project.tree(),
        &fixture.spec,
        LARGE,
        "realistic graph (reference)",
    );

    let variants: Vec<Variant> = vec![
        ("stroke style", |spec| {
            if let Some(panel) = spec.panels.get_mut(0) {
                panel.series[1].line.style = LineStyle::Solid;
            }
        }),
        ("marker shape", |spec| {
            if let Some(panel) = spec.panels.get_mut(5) {
                panel.series[0].symbol.shape = SymbolShape::Cross;
            }
        }),
        ("logarithmic scale", |spec| {
            if let Some(panel) = spec.panels.get_mut(2) {
                panel.left.scale = AxisScale::Linear;
            }
        }),
        ("secondary axis", |spec| {
            if let Some(panel) = spec.panels.get_mut(5) {
                panel.overlay = Some(stokesforge_plot::OverlaySpec::new(false, false));
            }
        }),
        ("legend", |spec| {
            for index in 0..5 {
                if let Some(panel) = spec.panels.get_mut(index) {
                    panel.legend.visible = false;
                }
            }
        }),
        ("legend position", |spec| {
            if let Some(panel) = spec.panels.get_mut(0) {
                panel.legend.position = LegendPosition::BottomLeft;
            }
        }),
        ("plot type", |spec| {
            if let Some(panel) = spec.panels.get_mut(4) {
                panel.series[0].plot_type = PlotType::Line;
            }
        }),
        ("histogram bin count", |spec| {
            if let Some(panel) = spec.panels.get_mut(3) {
                panel.series[0].histogram_bins =
                    stokesforge_plot::BinCount::new(7).expect("7 bins");
            }
        }),
        ("bar width", |spec| {
            // Batches are 1 apart: the deduced width is 0.8.
            if let Some(panel) = spec.panels.get_mut(4) {
                panel.series[0].bar_width = Some(0.2);
            }
        }),
        ("free text", |spec| {
            // At the top of spectrum A (λ = 520 nm, absorbance ≈ 0.9), within the
            // framing of the spectra panel.
            if let Some(panel) = spec.panels.get_mut(0) {
                panel
                    .annotations
                    .push(stokesforge_plot::AnnotationSpec::new("Peak", 520.0, 0.5));
            }
        }),
        ("panel grid", |spec| {
            if let Some(panel) = spec.panels.get_mut(4) {
                panel.column = 2;
            }
        }),
    ];

    for (what, modify) in variants {
        let mut variant = realistic();
        modify(&mut variant.spec);
        let (primitives, _) = agree(
            variant.project.tree(),
            &variant.spec,
            LARGE,
            &format!("variant « {what} »"),
        );
        assert_ne!(
            primitives, reference,
            "changing « {what} » changed nothing in the figure: the \
             feature is not applied, or the test does not look at it"
        );
    }
}

// -- #684: points an axis scale hides --

/// #684 (invariant 5): the screen and the SVG count the same hidden points,
/// per panel and in total, and the count is not zero (witness: a counter that
/// stays at 0 would agree with itself).
#[test]
fn the_two_backends_count_the_same_hidden_points() {
    let mut project = Project::new("Hidden").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("worksheet");
    let x = project
        .add_column(sheet, None, Some("x"), numeric(&[-1.0, 0.0, 1.0, 10.0]))
        .expect("x");
    let y = project
        .add_column(sheet, None, Some("y"), numeric(&[1.0, 2.0, 3.0, 4.0]))
        .expect("y");
    let mut panel = PanelSpec::at(0, 0);
    panel.series.push(SeriesSpec::new_xy(x, y));
    panel.bottom.scale = AxisScale::Log;
    let spec = PlotSpec::empty("Hidden").with_panels(panel);

    let (_, drawn) = agree(project.tree(), &spec, SIZE, "two points off a log axis");
    assert_eq!(drawn.hidden_points, 2);
    assert_eq!(drawn.panels[0].hidden_points.bottom, 2);
}

// -- R5.5: decimation --

#[test]
fn decimation_applies_and_the_two_backends_decimate_alike() {
    // LTTB depends on the **width in pixels** of the plot area: this is
    // the only place of the pipeline where the geometry depends on the size of
    // the figure other than by a scaling. If the two backends
    // did not get the same width, they would not decimate the same
    // way — and nothing else would tell.
    let mut project = Project::new("Acquisition").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("classeur");
    let sheet = project.add_worksheet(book, None).expect("feuille");
    let n = 40_000usize;
    let xs: Vec<f64> = (0..n).map(|i| i as f64 * 1e-4).collect();
    let ys: Vec<f64> = xs
        .iter()
        .map(|x| (x * 37.0).sin() + 0.2 * (x * 311.0).sin())
        .collect();
    let x = project
        .add_column(sheet, None, Some("t"), numeric(&xs))
        .expect("t");
    let y = project
        .add_column(sheet, None, Some("signal"), numeric(&ys))
        .expect("signal");

    let mut panel = PanelSpec::at(0, 0);
    panel.series.push(SeriesSpec::new_xy(x, y));
    let spec = PlotSpec::empty("Acquisition").with_panels(panel);

    let (_, drawn) = agree(project.tree(), &spec, SIZE, "long series");
    assert!(
        drawn.decimated_points > 0,
        "40,000 points over 800 px should be decimated"
    );
    assert!(
        drawn.decimated_points > n / 2,
        "only {} points removed out of {n}: the threshold is not the one \
         we believe",
        drawn.decimated_points
    );

    // The framing, for its part, stays that of the whole data: it is computed
    // before the decimation, and LTTB only picks real points — so
    // the two would stay consistent even if the order changed one day.
    let min = ys.iter().copied().fold(f64::INFINITY, f64::min);
    let max = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    // #529: 1 % below and 5 % above on a vertical axis.
    let span = max - min;
    let (low, high) = drawn.y_range();
    assert!(
        (low - (min - span * 0.01)).abs() < 1e-9 && (high - (max + span * 0.05)).abs() < 1e-9,
        "the framing {:?} no longer matches the extent of the 40,000 points \
         ({min}..{max}): the decimation lost an extremum",
        drawn.y_range()
    );
}

#[test]
fn hidden_objects_and_series_agreement_and_visible_witness() {
    use stokesforge_plot::{AnnotationSpec, ShapeKind, ShapeSpec};
    let fixture = minimal();
    let tree = fixture.project.tree();
    let mut visible = fixture.spec.clone();
    let panel = visible.panels.get_mut(0).unwrap();
    let y = panel.series[0].y;
    panel.series.push(SeriesSpec::new(y));
    panel.series[1].name = "Witness".into();
    panel
        .annotations
        .push(AnnotationSpec::new("Witness text", 1.0, 1.0));
    panel
        .shapes
        .push(ShapeSpec::new(ShapeKind::Rectangle, 0.2, 0.3, 0.7, 0.8));
    // Fix the axes so that texts and shapes are well within the frame.
    panel.bottom.auto_range = false;
    panel.bottom.range_min = Some(0.0);
    panel.bottom.range_max = Some(2.0);
    panel.left.auto_range = false;
    panel.left.range_min = Some(0.0);
    panel.left.range_max = Some(2.0);
    let (before, drawn_before) = agree(tree, &visible, SIZE, "visible objects");
    assert_eq!(drawn_before.panels[0].annotations.len(), 1);
    assert_eq!(drawn_before.panels[0].shapes.len(), 1);
    let mut hidden = visible.clone();
    hidden.panels.get_mut(0).unwrap().series[1].visible = false;
    hidden.panels.get_mut(0).unwrap().annotations[0].visible = false;
    hidden.panels.get_mut(0).unwrap().shapes[0].visible = false;
    let (after, drawn_after) = agree(tree, &hidden, SIZE, "hidden objects");
    assert_ne!(before, after, "visibility must change the pixels");
    assert!(drawn_after.panels[0].annotations.is_empty());
    assert!(drawn_after.panels[0].shapes.is_empty());
    assert_eq!(
        drawn_after.panels[0].legend_entries + 1,
        drawn_before.panels[0].legend_entries
    );
    assert_eq!(drawn_after.panels[0].series_geometry.len(), 1);
    let mut removed = visible;
    removed.panels.get_mut(0).unwrap().series.pop();
    removed.panels.get_mut(0).unwrap().annotations.clear();
    removed.panels.get_mut(0).unwrap().shapes.clear();
    assert_eq!(
        after,
        agree(tree, &removed, SIZE, "removed objects").0,
        "hiding adds no primitive"
    );
}

/// Hidden titles have neither drawing nor selection area any more; the two
/// backends follow this rule with or without an anchor (#85).
#[test]
fn hidden_titles_agreement_and_witnesses_with_and_without_anchor() {
    use stokesforge_plot::{AxisSide, TextAnchor, TextTarget};
    let fixture = minimal();
    let tree = fixture.project.tree();
    let mut spec = fixture.spec.clone();
    spec.title = "Global title".into();
    spec.panels.get_mut(0).unwrap().title = "Layer title".into();
    spec.panels.get_mut(0).unwrap().bottom.label = "Time".into();
    spec.panels.get_mut(0).unwrap().left.label = "Signal".into();
    for anchored in [false, true] {
        let mut visible = spec.clone();
        if anchored {
            visible.title_anchor = Some(TextAnchor::new(0.5, 0.5));
            let panel = visible.panels.get_mut(0).unwrap();
            panel.title_anchor = Some(TextAnchor::new(0.5, 0.5));
            panel.bottom.title_anchor = Some(TextAnchor::new(0.5, 0.5));
            panel.left.title_anchor = Some(TextAnchor::new(0.5, 0.5));
        }
        let (baseline, _) = agree(tree, &visible, SIZE, "visible titles");
        for target in [
            TextTarget::Title,
            TextTarget::PanelTitle { panel: 0 },
            TextTarget::AxisTitle {
                panel: 0,
                side: AxisSide::Bottom,
            },
            TextTarget::AxisTitle {
                panel: 0,
                side: AxisSide::Left,
            },
        ] {
            let mut hidden = visible.clone();
            assert!(target.set_visible(&mut hidden, false));
            let (pixels, drawn) = agree(tree, &hidden, SIZE, "hidden title");
            assert_ne!(pixels, baseline, "{target:?}, anchored={anchored}");
            assert_ne!(drawn.title.as_ref().map(|t| t.target), Some(target));
            assert!(!drawn.panels[0]
                .texts
                .iter()
                .any(|text| text.target == target));
            assert_eq!(
                target.text(&hidden),
                target.text(&visible),
                "hiding keeps the text"
            );
        }
    }
}

/// Ticks inward, on both sides or cut (#344): drawn by the
/// pipeline, so the two backends agree, on the four sides and
/// with or without numbers. Witness: each setting changes the figure.
#[test]
fn the_custom_ticks_agree_and_change_the_figure() {
    use stokesforge_plot::TickDirection;
    let fixture = minimal();
    let tree = fixture.project.tree();
    let mut base = fixture.spec.clone();
    {
        let panel = base.panels.get_mut(0).unwrap();
        panel.top.mirror = true;
        panel.right.mirror = true;
    }
    let (baseline, _) = agree(tree, &base, SIZE, "frame closed by default");
    // (name, direction, mirror numbers, ticks)
    let rules: [(&str, TickDirection, bool, bool); 6] = [
        ("inward", TickDirection::In, true, true),
        ("both sides", TickDirection::Both, true, true),
        ("inward without numbers", TickDirection::In, false, true),
        (
            "both sides without numbers",
            TickDirection::Both,
            false,
            true,
        ),
        ("cut", TickDirection::Out, true, false),
        ("cut without numbers", TickDirection::Out, false, false),
    ];
    let mut views = vec![baseline];
    for (what, direction, mirror_numbers, ticks) in rules {
        let mut spec = base.clone();
        let panel = spec.panels.get_mut(0).unwrap();
        for axis in [
            &mut panel.bottom,
            &mut panel.left,
            &mut panel.top,
            &mut panel.right,
        ] {
            axis.tick_direction = direction;
            axis.ticks = ticks;
        }
        panel.top.tick_labels = mirror_numbers;
        panel.right.tick_labels = mirror_numbers;
        let (pixels, _) = agree(tree, &spec, SIZE, what);
        assert!(
            !views.contains(&pixels),
            "{what}: the figure does not change"
        );
        if !ticks {
            // Without ticks: the four lines remain, the tick strokes
            // (from bottom to top, the graduations) are gone.
            let strokes = |p: &[Primitive]| {
                p.iter()
                    .filter(|p| matches!(p, Primitive::Segment(..)))
                    .count()
            };
            assert!(
                strokes(&pixels) + 20 < strokes(&views[0]),
                "{what}: the ticks must disappear"
            );
        }
        views.push(pixels);
    }

    // #344: the minor ticks (on by default), on the four sides,
    // agree; off, another count, or a number every other tick, the
    // figure changes.
    let mut changes = Vec::new();
    for (what, rule) in [
        ("without minor ticks", 0),
        ("a single minor tick", 1),
        ("a number every other tick", 2),
    ] {
        let mut spec = base.clone();
        let panel = spec.panels.get_mut(0).unwrap();
        for axis in [
            &mut panel.bottom,
            &mut panel.left,
            &mut panel.top,
            &mut panel.right,
        ] {
            match rule {
                0 => axis.minor_ticks = false,
                1 => axis.minor_tick_count = Some(1),
                _ => axis.label_every = 2,
            }
        }
        let (pixels, _) = agree(tree, &spec, SIZE, what);
        assert!(
            !views.contains(&pixels) && !changes.contains(&pixels),
            "{what}: the figure does not change"
        );
        changes.push(pixels);
    }

    // #344 « Avancé »: length and thickness of the ticks, on the four
    // sides, agree (drawn by the pipeline) and change the figure;
    // the color, which this comparison does not see, is guarded by
    // `render-svg/tests/mirrors.rs`.
    for (what, rule) in [
        ("long ticks at 10", 0),
        ("short ticks at 8", 1),
        ("thick ticks", 2),
    ] {
        let mut spec = base.clone();
        let panel = spec.panels.get_mut(0).unwrap();
        for axis in [
            &mut panel.bottom,
            &mut panel.left,
            &mut panel.top,
            &mut panel.right,
        ] {
            match rule {
                0 => axis.tick_length = Some(10.0),
                1 => axis.minor_tick_length = Some(8.0),
                _ => axis.tick_width = Some(3.0),
            }
        }
        let (pixels, _) = agree(tree, &spec, SIZE, what);
        assert!(
            !views.contains(&pixels) && !changes.contains(&pixels),
            "{what}: the figure does not change"
        );
        changes.push(pixels);
    }
}

/// #763: the custom ticks of an overlaid layer's axes are drawn by the
/// pipeline too, so both backends agree. Witness: they change the figure.
#[test]
fn the_custom_ticks_of_an_overlaid_layer_agree_and_change_the_figure() {
    use stokesforge_plot::{OverlaySpec, Panels, TickDirection};
    let fixture = minimal();
    let tree = fixture.project.tree();
    let below = fixture.spec.panels.first().unwrap().clone();
    let mut layer = PanelSpec::overlay_on(&below, OverlaySpec::new(true, true));
    layer.series = below.series.clone();
    let spec = fixture
        .spec
        .clone()
        .with_panels(Panels::new(vec![below, layer]));
    let (plain, _) = agree(tree, &spec, SIZE, "overlaid layer");
    let mut tuned = spec.clone();
    let layer = tuned.panels.get_mut(1).unwrap();
    for axis in [&mut layer.bottom, &mut layer.left] {
        axis.tick_direction = TickDirection::Both;
        axis.tick_length = Some(10.0);
    }
    let (custom, _) = agree(tree, &tuned, SIZE, "overlaid layer, custom ticks");
    assert_ne!(plain, custom, "the figure does not change");
}

// -- #394: the size of the figure comes from its frames --

/// The screen and the export lay out the same figure at the same size, from
/// stored frame sizes and a title whose band is measured through Typst (every
/// title goes through it): both read `pipeline::figure_layout`.
#[test]
fn the_screen_and_the_export_size_the_figure_the_same_from_its_frames() {
    use plotters::drawing::IntoDrawingArea;
    let mut fixture = minimal();
    fixture.spec.title = "Sized figure".to_owned();
    fixture.spec.frame_widths = vec![700.3];
    fixture.spec.frame_heights = vec![310.4];

    let measurer = TextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    let svg_layout =
        stokesforge_render_svg::figure_layout(&fixture.spec, &measurer, &choice).expect("SVG");

    let ctx = egui::Context::default();
    ctx.set_fonts(stokesforge_render::font_definitions());
    let cache = stokesforge_render::formula::FormulaCache::new();
    let mut egui_layout = None;
    let mut output = ctx.run_ui(egui::RawInput::default(), |_ui| {
        let text = stokesforge_render_egui::ScreenText::new(&ctx, &measurer);
        let typst =
            stokesforge_render_egui::TypstScreen::new(&ctx, &cache, &choice).expect("fonts");
        let mut shapes = Vec::new();
        let probe = stokesforge_render_egui::EguiBackend::in_rect(
            &mut shapes,
            Rect::from_min_size(Pos2::ZERO, egui::vec2(1.0, 1.0)),
            &text,
        )
        .with_typst(typst)
        .into_drawing_area();
        egui_layout = Some(pipeline::figure_layout(&fixture.spec, &probe).expect("egui"));
    });
    output.textures_delta.clear();

    assert_eq!(
        egui_layout,
        Some(svg_layout.clone()),
        "one layout per backend"
    );
    assert!(svg_layout.title_band > 0);
    // 700.3 + 88 and 310.4 + 76 (margins and axis bands around the frame).
    assert_eq!(svg_layout.size, (788, 386 + svg_layout.title_band));
}

/// #696: Scientific tick labels widen the image by a room that the screen and
/// the export compute alike, and the figure differs from the Automatic one.
/// Witness: the room read on one backend only (the layouts differ).
#[test]
fn the_screen_and_the_export_give_scientific_labels_the_same_room() {
    use plotters::drawing::IntoDrawingArea;
    let mut fixture = minimal();
    fixture.spec.frame_widths = vec![700.0];
    fixture.spec.frame_heights = vec![310.0];
    let automatic = stokesforge_render_svg::figure_layout(
        &fixture.spec,
        &TextMeasurer::default(),
        &stokesforge_render_svg::FontChoice::default(),
    )
    .expect("automatic");
    let axis = &mut fixture.spec.panels.get_mut(0).expect("panel").left;
    axis.tick_label_notation = stokesforge_plot::TickNotation::Scientific;
    axis.tick_label_digits = 3;

    let measurer = TextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    let svg_layout =
        stokesforge_render_svg::figure_layout(&fixture.spec, &measurer, &choice).expect("SVG");
    let ctx = egui::Context::default();
    ctx.set_fonts(stokesforge_render::font_definitions());
    let cache = stokesforge_render::formula::FormulaCache::new();
    let mut egui_layout = None;
    let mut output = ctx.run_ui(egui::RawInput::default(), |_ui| {
        let text = stokesforge_render_egui::ScreenText::new(&ctx, &measurer);
        let typst =
            stokesforge_render_egui::TypstScreen::new(&ctx, &cache, &choice).expect("fonts");
        let mut shapes = Vec::new();
        let probe = stokesforge_render_egui::EguiBackend::in_rect(
            &mut shapes,
            Rect::from_min_size(Pos2::ZERO, egui::vec2(1.0, 1.0)),
            &text,
        )
        .with_typst(typst)
        .into_drawing_area();
        egui_layout = Some(pipeline::figure_layout(&fixture.spec, &probe).expect("egui"));
    });
    output.textures_delta.clear();

    assert_eq!(
        egui_layout,
        Some(svg_layout.clone()),
        "one layout per backend"
    );
    assert!(svg_layout.size.0 > automatic.size.0, "the room is there");
    assert_eq!(svg_layout.size.1, automatic.size.1);
    // The drawn figures agree primitive by primitive at that size.
    agree(
        fixture.project.tree(),
        &fixture.spec,
        svg_layout.size,
        "scientific room",
    );
}

/// Drawn at the size of its layout, a figure without a title has exactly the
/// stored frame as plot area, on both backends, primitive by primitive.
#[test]
fn a_stored_frame_is_drawn_at_its_size_by_both_backends() {
    let mut fixture = minimal();
    fixture.spec.title.clear();
    fixture.spec.frame_widths = vec![700.3];
    fixture.spec.frame_heights = vec![310.4];
    let (_, drawn) = agree(
        fixture.project.tree(),
        &fixture.spec,
        (788, 386),
        "stored frame",
    );
    assert_eq!(drawn.panels[0].cell_size, (788, 386));
    assert_eq!(drawn.panels[0].cell_origin, (0, 0));
    assert_eq!(drawn.panels[0].pixel_size, (700, 310));
}

/// #405: a Fixed figure with a graph title and a Top places the frame where
/// the layout says on both backends, primitive by primitive. The title band
/// (measured through Typst) sits inside Top.
#[test]
fn the_backends_agree_on_a_fixed_figure_with_a_title_and_top() {
    let mut fixture = minimal();
    fixture.spec.title = "Fixed figure".to_owned();
    fixture.spec.frame_widths = vec![500.0];
    fixture.spec.frame_heights = vec![250.0];
    fixture.spec.fixed_figure = true;
    fixture.spec.figure_left = Some(120.0);
    fixture.spec.figure_top = Some(110.0);
    let measurer = TextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    let layout =
        stokesforge_render_svg::figure_layout(&fixture.spec, &measurer, &choice).expect("layout");
    assert!(layout.title_band > 0 && layout.title_band < 110 - 12);
    assert_eq!(layout.frame_rect(0, 0), Some((120, 110, 500, 250)));
    let (_, drawn) = agree(
        fixture.project.tree(),
        &fixture.spec,
        layout.size,
        "fixed figure",
    );
    assert_eq!(drawn.panels[0].pixel_origin, (120, 110));
    assert_eq!(drawn.panels[0].pixel_size, (500, 250));
}

/// #398: a free figure (two overlapping-in-height cells, one left of the
/// origin, a graph title, fractional frames) is the same figure on screen and
/// in the export, primitive by primitive, at its own size and scaled.
#[test]
fn the_backends_agree_on_a_free_figure() {
    use stokesforge_plot::{FreeFrame, LayerPlacement};
    let mut fixture = minimal();
    fixture.spec.title = "Free figure".to_owned();
    let mut second = fixture.spec.panels[0].clone();
    second.column = 1;
    let mut panels: Vec<_> = fixture.spec.panels.iter().cloned().collect();
    panels.push(second);
    let frame = |left, top, width, height| {
        Some(FreeFrame {
            left,
            top,
            width,
            height,
            stack: 0,
        })
    };
    panels[0].free_frame = frame(-80.4, 20.3, 310.6, 200.5);
    panels[1].free_frame = frame(330.7, 70.2, 240.4, 150.9);
    fixture.spec.panels = stokesforge_plot::Panels::new(panels);
    fixture.spec.layer_placement = LayerPlacement::Free;
    let measurer = TextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    let layout =
        stokesforge_render_svg::figure_layout(&fixture.spec, &measurer, &choice).expect("layout");
    assert_eq!(layout.placement, LayerPlacement::Free);
    agree(
        fixture.project.tree(),
        &fixture.spec,
        layout.size,
        "free figure",
    );
    let drawn = drawn_with_typst(fixture.project.tree(), &fixture.spec, layout.size);
    for (cell, panel) in layout.free_cells.iter().zip(&drawn.panels) {
        assert_eq!(
            panel.pixel_origin,
            (cell.frame.0 as i32, cell.frame.1 as i32),
            "the frame is where the layout says"
        );
        assert_eq!(panel.pixel_size, (cell.frame.2, cell.frame.3));
    }
    agree(
        fixture.project.tree(),
        &fixture.spec,
        (layout.size.0 + 40, layout.size.1 + 25),
        "free figure, scaled",
    );
}

/// #398: two overlapping free cells, the front one over the other, are the
/// same figure on screen and in the export, background included; an explicit
/// background color on the back cell adds its fill on both sides. Witness: a backend that
/// skips the fill of the front cell makes the primitives differ.
#[test]
fn the_backends_agree_on_overlapping_free_cells_and_their_background() {
    use stokesforge_plot::{FreeFrame, LayerPlacement};
    let mut fixture = minimal();
    fixture.spec.title = "Stacked".to_owned();
    let mut second = fixture.spec.panels[0].clone();
    second.column = 1;
    let mut panels: Vec<_> = fixture.spec.panels.iter().cloned().collect();
    panels.push(second);
    let frame = |left, top, width, height, stack| {
        Some(FreeFrame {
            left,
            top,
            width,
            height,
            stack,
        })
    };
    panels[0].free_frame = frame(0.0, 20.0, 310.0, 200.0, 1);
    panels[1].free_frame = frame(200.0, 70.0, 240.0, 150.0, 0);
    fixture.spec.panels = stokesforge_plot::Panels::new(panels);
    fixture.spec.layer_placement = LayerPlacement::Free;
    let measurer = TextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    let size = stokesforge_render_svg::figure_layout(&fixture.spec, &measurer, &choice)
        .expect("layout")
        .size;
    let tree = fixture.project.tree();
    let (auto, drawn) = agree(tree, &fixture.spec, size, "stacked, Auto background");
    assert_eq!(drawn.panels[0].cell_rank, 1, "layer 0 is in front");
    assert_eq!(drawn.panels[1].cell_rank, 0);
    agree(
        tree,
        &fixture.spec,
        (size.0 + 30, size.1 + 20),
        "stacked, scaled",
    );
    let mut colored = fixture.spec.clone();
    assert!(stokesforge_core::compose::set_layer_background(
        &mut colored,
        1,
        "#ffaa00"
    ));
    let (explicit, _) = agree(tree, &colored, size, "stacked, explicit background");
    // Auto paints nothing under the back cell; an explicit color does, so the
    // fill shows as one more rectangle (primitives carry no color).
    assert_eq!(explicit.len(), auto.len() + 1, "the color is drawn");
}

/// The geometry of `spec` drawn on screen the way the application draws it:
/// titles through Typst, which is also how the layout probe measures them.
/// (`render_egui` draws without Typst, so its title band is the `epaint`
/// one; the layout is only comparable with this drawing.)
fn drawn_with_typst(tree: &Tree, spec: &PlotSpec, size: (u32, u32)) -> DrawnPlot {
    let measurer = TextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    let plot = resolve_spec(tree, spec);
    let ctx = egui::Context::default();
    ctx.set_fonts(stokesforge_render::font_definitions());
    let cache = stokesforge_render::formula::FormulaCache::new();
    let mut drawn = None;
    let mut output = ctx.run_ui(egui::RawInput::default(), |_ui| {
        let text = stokesforge_render_egui::ScreenText::new(&ctx, &measurer);
        let typst =
            stokesforge_render_egui::TypstScreen::new(&ctx, &cache, &choice).expect("fonts");
        let mut shapes = Vec::new();
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(size.0 as f32, size.1 as f32));
        drawn = Some(
            stokesforge_render_egui::collect_shapes_with_typst(
                &mut shapes,
                rect,
                &text,
                typst,
                &plot,
            )
            .expect("egui drawing"),
        );
    });
    output.textures_delta.clear();
    drawn.expect("drawn")
}

/// #409: a titled Grid graph, drawn on screen the way the application draws
/// it (titles through Typst), has the title band the layout probe reserved and
/// its frame at the layout's rectangle, with no tolerance.
#[test]
fn a_titled_grid_graph_has_the_same_title_band_in_the_layout_and_on_screen() {
    let mut fixture = minimal();
    fixture.spec.title = "Grid figure".to_owned();
    fixture.spec.frame_widths = vec![700.3];
    fixture.spec.frame_heights = vec![310.4];
    let measurer = TextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    let layout =
        stokesforge_render_svg::figure_layout(&fixture.spec, &measurer, &choice).expect("layout");

    let drawn = drawn_with_typst(fixture.project.tree(), &fixture.spec, layout.size);
    assert_eq!(layout.title_band, drawn.title_height);
    let (x, y, w, h) = layout.frame_rect(0, 0).expect("frame");
    let panel = &drawn.panels[0];
    assert_eq!(panel.pixel_origin, (x as i32, y as i32));
    assert_eq!(panel.pixel_size, (w, h));
}

/// #426: the page of a Free graph is the figure on screen (`GraphView`) and in
/// the export alike, title band included, and the SVG document is that size.
/// Witness: the page applied on the screen path only (the sizes differ).
#[test]
fn a_free_page_is_the_same_figure_on_screen_and_in_the_export() {
    use stokesforge_plot::{FreeFrame, FreePage, LayerPlacement};
    let mut fixture = minimal();
    fixture.spec.title = "Paged".to_owned();
    let mut panels: Vec<_> = fixture.spec.panels.iter().cloned().collect();
    panels[0].free_frame = Some(FreeFrame {
        left: 120.0,
        top: 60.0,
        width: 300.0,
        height: 200.0,
        stack: 0,
    });
    fixture.spec.panels = stokesforge_plot::Panels::new(panels);
    fixture.spec.layer_placement = LayerPlacement::Free;
    fixture.spec.free_page = Some(FreePage {
        left: 0.0,
        top: 0.0,
        width: 900.0,
        height: 500.0,
    });
    let mut project = fixture.project;
    let root = project.root();
    let graph = project
        .add_graph(root, None, fixture.spec.clone())
        .expect("graph");
    let session = stokesforge_session::Session::spawn(project, None).expect("session");
    let snapshot = session.handle().snapshot().expect("snapshot");

    let context = egui::Context::default();
    context.set_fonts(stokesforge_render_egui::font_definitions());
    let mut view = stokesforge_render_egui::GraphView::new();
    let screen = view
        .figure_layout(&context, &snapshot, graph)
        .expect("screen layout");

    let measurer = TextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    let export =
        stokesforge_render_svg::figure_layout(&fixture.spec, &measurer, &choice).expect("layout");
    assert_eq!(screen.size, export.size);
    assert_eq!(screen.size.0, 900);
    assert_eq!(screen.size.1, 500 + screen.title_band);

    let plot = resolve_spec(snapshot.tree.as_ref(), &fixture.spec);
    let (document, _) = stokesforge_render_svg::render_to_string_with_geometry_and_texts(
        &plot,
        export.size,
        &measurer,
        &FigureTexts::default(),
    )
    .expect("SVG export");
    assert!(
        document.contains(&format!("width=\"{}\"", export.size.0))
            && document.contains(&format!("height=\"{}\"", export.size.1)),
        "the document has the size of the page"
    );
}

// -- #499: the legend « Text from » setting --

/// The minimal graph with its first series unnamed and a comment on its Y
/// column, and the legend reading `text`.
fn legend_text_fixture(text: stokesforge_plot::LegendText) -> Sample {
    let mut fixture = minimal();
    let panel = fixture.spec.panels.get_mut(0).expect("panel");
    let y = panel.series[0].y;
    panel.series[0].name.clear();
    panel.legend.text = text;
    let mut meta = fixture
        .project
        .tree()
        .node(y)
        .and_then(|node| node.as_column())
        .map(|column| column.meta().clone())
        .expect("column");
    meta.comment = "scan comment 42".to_string();
    meta.long_name = "the long name".to_string();
    fixture.project.set_column_meta(y, meta).expect("meta");
    fixture
}

/// The screen and the export draw the same text, and it is the chosen one.
/// Witness: one path ignoring the setting makes the two disagree, or the
/// default text come back.
#[test]
fn the_screen_and_the_svg_export_draw_the_chosen_legend_text() {
    use stokesforge_plot::{LegendText, LegendTextFrom};
    let fixture = legend_text_fixture(LegendText {
        from: LegendTextFrom::Comments,
        ..LegendText::default()
    });
    let (primitives, _) = agree(fixture.project.tree(), &fixture.spec, SIZE, "comments");
    let has = |needle: &str| {
        primitives
            .iter()
            .any(|p| matches!(p, Primitive::Text(text) if text == needle))
    };
    assert!(has("scan comment 42"), "the comment is not in the legend");
    assert!(!has("the long name"), "the long name is still drawn");
}

/// A custom template is drawn the same on both backends, and the column text
/// it inserts is not read as Typst (`*` stays a star).
#[test]
fn a_custom_template_agrees_and_leaves_the_column_text_literal() {
    use stokesforge_plot::{LegendText, LegendTextFrom};
    let literal = legend_text_fixture(LegendText {
        from: LegendTextFrom::Custom,
        template: "#comments".to_string(),
        ..LegendText::default()
    });
    agree(
        literal.project.tree(),
        &literal.spec,
        SIZE,
        "custom template",
    );
    let mut starred = legend_text_fixture(LegendText {
        from: LegendTextFrom::Custom,
        template: "#comments".to_string(),
        ..LegendText::default()
    });
    let y = starred.spec.panels[0].series[0].y;
    let mut meta = starred
        .project
        .tree()
        .node(y)
        .and_then(|node| node.as_column())
        .map(|column| column.meta().clone())
        .expect("column");
    meta.comment = "*not bold* #panic()".to_string();
    starred.project.set_column_meta(y, meta).expect("meta");
    // Compiles without a Typst error and agrees: the markup in the column
    // text did not run.
    agree(
        starred.project.tree(),
        &starred.spec,
        SIZE,
        "markup in the column text",
    );
}

/// The texts of the primitives `agree` drew on both backends for a legend
/// that reads `text` (and a series named `name`, empty for none).
fn legend_texts(text: stokesforge_plot::LegendText, name: &str, tag: &str) -> Vec<String> {
    let mut fixture = legend_text_fixture(text);
    fixture.spec.panels.get_mut(0).expect("panel").series[0].name = name.to_string();
    let (primitives, _) = agree(fixture.project.tree(), &fixture.spec, SIZE, tag);
    primitives
        .iter()
        .filter_map(|p| match p {
            Primitive::Text(text) => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// #501: the legend template goes through the one binder, so `$ln(x)$` reaches
/// Typst as typed and is the logarithm, not the long name. The drawn text of a
/// formula is its source: the old always-on preamble put `#let ln = …` in front
/// of it (a math identifier then read the variable, the #499 defect), which
/// this exact comparison refuses. Witness: restore that preamble.
#[test]
fn a_legend_template_keeps_the_logarithm_in_math() {
    use stokesforge_plot::{LegendText, LegendTextFrom};
    let drawn = legend_texts(
        LegendText {
            from: LegendTextFrom::Custom,
            template: "$ln(x)$".to_string(),
            ..LegendText::default()
        },
        "",
        "template logarithm",
    );
    assert!(
        drawn.iter().any(|text| text == "$ln(x)$"),
        "the template did not reach Typst as typed: {drawn:?}"
    );
    assert!(!drawn.iter().any(|text| text.contains("the long name")));
}

/// #501: a template that fails shows what was typed, never the `#let` lines
/// of a preamble. Witness: the old preamble was part of the fallback text.
#[test]
fn a_failed_legend_template_shows_the_typed_text() {
    use stokesforge_plot::{LegendText, LegendTextFrom};
    let drawn = legend_texts(
        LegendText {
            from: LegendTextFrom::Custom,
            template: "#ln #nope".to_string(),
            ..LegendText::default()
        },
        "",
        "failed template",
    );
    assert!(
        drawn.iter().any(|text| text == "#ln #nope"),
        "the typed text is not the fallback: {drawn:?}"
    );
    assert!(!drawn.iter().any(|text| text.contains("#let")));
}

/// #501: a typed series name `#ln` shows the long name of its own column in
/// the legend, on screen (the legend cell has the width of the same name typed
/// out) and in the SVG export (the text is there, `#ln` is not). Witness: a
/// name that is not bound draws `#ln`, a much narrower entry with no long name
/// in the document.
#[test]
fn a_typed_series_name_reads_the_variables_of_its_column() {
    use stokesforge_plot::LegendText;
    let measurer = TextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    let figure = |name: &str| {
        let mut fixture = legend_text_fixture(LegendText::default());
        fixture.spec.panels.get_mut(0).expect("panel").series[0].name = name.to_string();
        fixture
    };
    let width_of = |name: &str| {
        let fixture = figure(name);
        let drawn = drawn_with_typst(fixture.project.tree(), &fixture.spec, SIZE);
        drawn.panels[0].legend_rows[0].width
    };
    assert_eq!(width_of("#ln"), width_of("the long name"));
    assert_ne!(width_of("#ln"), width_of("#nonexistent-entry"));
    let fixture = figure("#ln");
    let plot = resolve_spec(fixture.project.tree(), &fixture.spec);
    let document = stokesforge_render_svg::export_bytes(
        &plot,
        SIZE,
        &measurer,
        &choice,
        stokesforge_render_svg::ExportFormat::Svg {
            text: stokesforge_render_svg::SvgTextMode::Text,
        },
    )
    .expect("SVG");
    let document = String::from_utf8(document).expect("utf-8");
    assert!(document.contains("thelongname"), "{document}");
    assert!(!document.contains("#ln") && !document.contains("sf-vars"));
}

/// An empty chosen row gives an empty entry; the figure still agrees.
#[test]
fn an_empty_legend_entry_agrees_between_the_backends() {
    use stokesforge_plot::{LegendText, LegendTextFrom};
    let fixture = legend_text_fixture(LegendText {
        from: LegendTextFrom::Units,
        ..LegendText::default()
    });
    agree(fixture.project.tree(), &fixture.spec, SIZE, "empty entry");
}

/// #775: two plots, the first with a right axis layer, under one legend that
/// lists the whole figure: the screen and the export draw the same, one line
/// for the two equal curves. Witness: a path that draws each plot's own
/// legend, or does not merge.
#[test]
fn the_screen_and_the_export_agree_on_a_whole_figure_legend() {
    let mut fixture = minimal();
    let mut first = fixture.spec.panels[0].clone();
    first.series.truncate(1);
    first.series[0].name = "same curve".to_owned();
    let mut second = first.clone();
    second.column = 1;
    second.series.push(first.series[0].clone());
    second.series[1].name = "other curve".to_owned();
    let mut axis = PanelSpec::overlay_on(&first, stokesforge_plot::OverlaySpec::new(false, true));
    axis.series = first.series.clone();
    axis.series[0].name = "right curve".to_owned();
    fixture.spec = fixture
        .spec
        .clone()
        .with_panels(stokesforge_plot::Panels::new(vec![first, second, axis]));
    fixture.spec.set_legend_whole_figure(0, true);
    let (primitives, _) = agree(fixture.project.tree(), &fixture.spec, LARGE, "whole figure");
    let count = |needle: &str| {
        primitives
            .iter()
            .filter(|p| matches!(p, Primitive::Text(text) if text == needle))
            .count()
    };
    assert_eq!(
        (
            count("same curve"),
            count("right curve"),
            count("other curve")
        ),
        (1, 1, 1)
    );
}

// -- #499 step C: the colour bar --

/// The minimal graph with two groups on a chained colour bar under the frame
/// (typed ranges 0-57 and 0-16, drawn 0-57 and 57-73), stored frames.
fn colour_bar_fixture() -> (Sample, (u32, u32)) {
    use stokesforge_plot::{ColorBarSegment, ColorBarSpec};
    let mut fixture = minimal();
    fixture.spec.title.clear();
    fixture.spec.frame_widths = vec![600.0];
    fixture.spec.frame_heights = vec![300.0];
    let panel = fixture.spec.panels.get_mut(0).expect("panel");
    let mut second = panel.series[0].clone();
    panel.series[0].group = Some(1);
    second.group = Some(2);
    panel.series.push(second);
    panel.color_bar = Some(ColorBarSpec {
        segments: vec![
            ColorBarSegment {
                from: Some(0.0),
                to: Some(57.0),
                label: "switch".to_string(),
                ..ColorBarSegment::new(1)
            },
            ColorBarSegment {
                from: Some(0.0),
                to: Some(16.0),
                ..ColorBarSegment::new(2)
            },
        ],
        chain: true,
        title: "t (min)".to_string(),
        ..ColorBarSpec::default()
    });
    let measurer = TextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    let size = stokesforge_render_svg::figure_size(&fixture.spec, &measurer, &choice);
    (fixture, size)
}

/// The screen and the export draw the same bar: the same stripes, the same
/// dashed ticks, tick labels, break label and title, in a figure that grew by
/// the band. Witness: a stripe of another width in one backend (or a tick
/// written by one path only) makes `agree` fail; the bar drawn in the figure
/// of the same spec without it (`without`) shows the band is the bar's.
///
/// Every stripe of the body is at least 3 points wide: egui's tessellator
/// turns a rectangle of two points or less into a faint line, and a figure
/// shown at a fraction of its size then has light seams between the stripes
/// (#499). Witness: the 1-pixel stripes of before are refused here.
#[test]
fn the_screen_and_the_export_draw_the_same_colour_bar() {
    let (fixture, size) = colour_bar_fixture();
    let (primitives, drawn) = agree(fixture.project.tree(), &fixture.spec, size, "colour bar");
    let thickness =
        |p: &&Primitive| matches!(p, Primitive::Rect((_, y0), (_, y1)) if y1 - y0 == 12);
    let stripes: Vec<_> = primitives.iter().filter(thickness).collect();
    assert!(
        stripes.len() >= 100,
        "the bar is painted in stripes, found {}",
        stripes.len()
    );
    for stripe in &stripes {
        let Primitive::Rect((x0, _), (x1, _)) = stripe else {
            continue;
        };
        assert!(x1 - x0 >= 3, "a stripe {} points wide", x1 - x0);
    }
    let has = |needle: &str| {
        primitives
            .iter()
            .any(|p| matches!(p, Primitive::Text(text) if text == needle))
    };
    for text in ["0", "57", "73", "t (min)", "switch"] {
        assert!(has(text), "{text:?} is not drawn");
    }
    assert!(drawn
        .panel(0)
        .expect("panel")
        .texts
        .iter()
        .any(|text| text.target == stokesforge_plot::TextTarget::ColorBar { panel: 0 }));

    let mut without = fixture.spec.clone();
    without.panels.get_mut(0).expect("panel").color_bar = None;
    let (bare, _) = agree(fixture.project.tree(), &without, size, "without the bar");
    assert!(
        bare.iter().filter(thickness).count() < 50,
        "the stripes come from the bar"
    );
}

/// A bar in a corner with a custom length and thickness is drawn the same on
/// screen and in the export, and the strip really has the asked thickness.
/// Witness: a size read by one backend only, or a thickness left at 12,
/// fails `agree` or the count.
#[test]
fn the_screen_and_the_export_agree_on_a_custom_bar_size() {
    let (mut fixture, size) = colour_bar_fixture();
    let bar = fixture
        .spec
        .panels
        .get_mut(0)
        .expect("panel")
        .color_bar
        .as_mut()
        .expect("bar");
    bar.position = stokesforge_plot::ColorBarPosition::TopRight;
    bar.orientation = stokesforge_plot::ColorBarOrientation::Horizontal;
    bar.length = Some(240.0);
    bar.thickness = Some(22.0);
    let (primitives, _) = agree(fixture.project.tree(), &fixture.spec, size, "custom bar");
    let thick = |p: &&Primitive| matches!(p, Primitive::Rect((_, y0), (_, y1)) if y1 - y0 == 22);
    assert!(
        primitives.iter().filter(thick).count() >= 50,
        "the strip is 22 points thick"
    );
    let default = |p: &&Primitive| matches!(p, Primitive::Rect((_, y0), (_, y1)) if y1 - y0 == 12);
    assert!(primitives.iter().filter(default).count() < 20);
}

// -- #507: the legend box --

/// Every box setting non-default (hidden frame colour and thickness aside,
/// the frame shown thick and red, a translucent background, two columns,
/// other gaps and a long thumbnail): the screen and the export draw the same
/// figure, and it is not the default one. Witness: a setting read by one
/// backend only breaks `agree`; one read by neither leaves the figure equal to
/// the default one.
#[test]
fn the_screen_and_the_export_agree_on_a_non_default_legend_box() {
    let default = realistic();
    let (plain, _) = agree(
        default.project.tree(),
        &default.spec,
        LARGE,
        "default legend",
    );
    let mut boxed = realistic();
    for panel in boxed.spec.panels.iter_mut() {
        let legend = &mut panel.legend;
        legend.frame = true;
        legend.frame_color = "#cc0000".to_string();
        legend.frame_width = Some(3.0);
        legend.background = "#ffee0080".to_string();
        legend.columns = 2;
        legend.row_gap = Some(9.0);
        legend.column_gap = Some(25.0);
        legend.swatch_length = Some(44.0);
    }
    let (changed, _) = agree(boxed.project.tree(), &boxed.spec, LARGE, "boxed legend");
    assert_ne!(plain, changed, "the settings change nothing");
}

// -- #501: the variables of the graph texts --

/// The column ids of the sample's X and Y, and a rename of the Y long name.
fn name_the_columns(fixture: &mut Sample, long_name: &str) {
    let ids: Vec<NodeId> = fixture.spec.panels[0]
        .series
        .iter()
        .flat_map(|s| [s.x, Some(s.y)])
        .flatten()
        .collect();
    for id in ids {
        fixture
            .project
            .set_column_meta(
                id,
                ColumnMeta {
                    long_name: long_name.to_owned(),
                    unit: "mM".to_owned(),
                    ..ColumnMeta::default()
                },
            )
            .expect("meta");
    }
}

/// A graph title `#ln`: bound before the layout and the drawing, the size the
/// layout reserves is the one the screen draws and the SVG shows the long
/// name, never the variable. Witness: the layout of the **unbound** spec is
/// another one (the `#ln` source is measured), so a call site that forgets to
/// bind would fail the equality with the drawn title band.
#[test]
fn a_variable_title_is_laid_out_and_drawn_bound_on_screen_and_in_the_export() {
    let mut fixture = minimal();
    name_the_columns(&mut fixture, "Absorbance (very long name) \u{394}A");
    fixture.spec.title = "#ln".to_owned();
    fixture.spec.frame_widths = vec![700.3];
    fixture.spec.frame_heights = vec![310.4];
    let tree = fixture.project.tree();
    let texts = FigureTexts::default();
    let bound = stokesforge_render::bind_spec(tree, &fixture.spec, &texts);
    assert!(matches!(bound, std::borrow::Cow::Owned(_)));
    let measurer = TextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    let layout = stokesforge_render_svg::figure_layout(&bound, &measurer, &choice).expect("layout");
    let unbound = stokesforge_render_svg::figure_layout(&fixture.spec, &measurer, &choice)
        .expect("unbound layout");
    assert_ne!(
        layout.title_band, unbound.title_band,
        "witness: the raw `#ln` source measures like the long name, the test proves nothing"
    );

    let drawn = drawn_with_typst(tree, &bound, layout.size);
    assert_eq!(layout.title_band, drawn.title_height, "screen = layout");

    let plot = resolve_spec(tree, &bound);
    let document = stokesforge_render_svg::export_bytes(
        &plot,
        layout.size,
        &measurer,
        &choice,
        stokesforge_render_svg::ExportFormat::Svg {
            text: stokesforge_render_svg::SvgTextMode::Text,
        },
    )
    .expect("SVG");
    let document = String::from_utf8(document).expect("utf-8");
    assert!(document.contains("Absorbance(verylongname)"), "{document}");
    assert!(!document.contains("sf-vars") && !document.contains("#ln"));
}

// -- #501 lot 4: `#col.C` names a column of the sheet --

/// The minimal graph with two curves on the Y axis: column B (Absorbance, AU)
/// then C (Fluorescence, cps), both in the sheet of the X column.
fn two_series_fixture() -> Sample {
    let mut fixture = minimal();
    let first = fixture.spec.panels[0].series[0].clone();
    let x = first.x.expect("x column");
    let sheet = fixture
        .project
        .tree()
        .parent(x)
        .expect("tree")
        .expect("sheet");
    let mut curves = Vec::new();
    for (name, long, unit) in [("B", "Absorbance", "AU"), ("C", "Fluorescence", "cps")] {
        let meta = ColumnMeta {
            long_name: long.to_owned(),
            unit: unit.to_owned(),
            ..ColumnMeta::default()
        };
        let column = Column::from_block(
            ColumnType::Numeric,
            ValueBlock::Float((0..64).map(f64::from).collect()),
            meta,
        )
        .expect("column");
        let id = fixture
            .project
            .add_column(sheet, None, Some(name), column)
            .expect("add");
        let mut series = first.clone();
        series.name.clear();
        series.y = id;
        curves.push(series);
    }
    fixture.spec.panels.get_mut(0).expect("panel").series = curves;
    fixture
}

fn svg_text(fixture: &Sample) -> String {
    let tree = fixture.project.tree();
    let bound = stokesforge_render::bind_spec(tree, &fixture.spec, &FigureTexts::default());
    let plot = resolve_spec(tree, &bound);
    let bytes = stokesforge_render_svg::export_bytes(
        &plot,
        SIZE,
        &TextMeasurer::default(),
        &stokesforge_render_svg::FontChoice::default(),
        stokesforge_render_svg::ExportFormat::Svg {
            text: stokesforge_render_svg::SvgTextMode::Text,
        },
    )
    .expect("SVG");
    String::from_utf8(bytes).expect("utf-8")
}

/// A Y axis title that names its columns reads both of them, where `#ln` reads
/// only the first curve. Witness: a lookup in the wrong sheet, or the context
/// column returned for every name, gives « Absorbance (AU), Absorbance (AU) »
/// or the broken reference.
#[test]
fn an_axis_title_names_the_column_of_each_curve() {
    let mut fixture = two_series_fixture();
    let panel = fixture.spec.panels.get_mut(0).expect("panel");
    panel.left.label = "#col.B.ln (#col.B.u), #col.C.ln (#col.C.u)".to_owned();
    panel.left.unit.clear();
    let tree = fixture.project.tree();
    let bound = stokesforge_render::bind_spec(tree, &fixture.spec, &FigureTexts::default());
    let measurer = TextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    let layout = stokesforge_render_svg::figure_layout(&bound, &measurer, &choice).expect("layout");
    let drawn = drawn_with_typst(tree, &bound, layout.size);
    assert_eq!(layout.title_band, drawn.title_height, "screen = layout");
    let document = svg_text(&fixture);
    assert!(
        document.contains("Absorbance(AU),Fluorescence(cps)"),
        "{document}"
    );
    assert!(!document.contains("sf-vars") && !document.contains("#col"));
}

/// The legend binds a typed series name with the sheet of its own column.
/// Witness: a legend that does not pass the sheet shows the broken reference
/// and never « Fluorescence ».
#[test]
fn a_typed_series_name_names_another_column() {
    let mut fixture = two_series_fixture();
    let panel = fixture.spec.panels.get_mut(0).expect("panel");
    panel.series[0].name = "#col.C.ln".to_owned();
    // The second curve is named apart, so « Fluorescence » can only come from
    // the first entry reading column C.
    panel.series[1].name = "other".to_owned();
    let document = svg_text(&fixture);
    assert!(document.contains("Fluorescence"), "{document}");
    assert!(!document.contains("#col"));
}

/// #547: the symbol density thins the symbols the same way on screen and in
/// SVG (one helper in the shared rendering, no backend of its own).
#[test]
fn the_two_backends_thin_the_symbols_the_same_way() {
    let circles = |every: u32| {
        let mut fixture = minimal();
        let panel = fixture.spec.panels.get_mut(0).expect("a panel");
        panel.series[0].plot_type = PlotType::LineScatter;
        panel.series[0].symbol.every = stokesforge_plot::SymbolEvery::new(every).unwrap();
        let (primitives, _) = agree(
            fixture.project.tree(),
            &fixture.spec,
            SIZE,
            &format!("symbols every {every}"),
        );
        primitives
            .iter()
            .filter(|p| matches!(p, Primitive::Circle(..)))
            .count()
    };
    let (all, third) = (circles(1), circles(3));
    // 64 rows: rows 0, 3, ..., 63 carry a symbol, 22 of them; a symbol is
    // two circles (fill and outline).
    assert_eq!(
        all - third,
        2 * (64 - 22),
        "{all} circles at 1, {third} at 3"
    );
}

// -- #545: the graph font and text scale --

/// A scale other than 100 % and a graph font: screen and export draw the same
/// figure, and each setting really changes it (the witnesses, without which the
/// agreement would hold on two identical unscaled figures). Free text and
/// title included, so every role goes through the one resolution.
#[test]
fn the_backends_agree_with_a_text_scale_and_a_graph_font() {
    let fixture = realistic();
    let tree = fixture.project.tree();
    let mut base = fixture.spec.clone();
    base.title = "Graph".to_string();
    base.panels
        .get_mut(0)
        .unwrap()
        .annotations
        .push(stokesforge_plot::AnnotationSpec::new("note", 0.5, 0.5));
    let (plain, plain_drawn) = agree(tree, &base, SIZE, "no graph text setting");
    for (what, font, scale) in [
        ("scale 150 %", "", Some(1.5)),
        ("graph font", "Libertinus Sans", None),
        ("scale 150 % and graph font", "Libertinus Sans", Some(1.5)),
        ("scale 60 %", "", Some(0.6)),
        ("scale 25 %", "", Some(0.25)),
    ] {
        let mut spec = base.clone();
        spec.text_font = font.to_string();
        spec.text_scale = scale;
        let (primitives, drawn) = agree(tree, &spec, SIZE, what);
        // A font changes glyphs, not the primitives compared here: only the
        // scale must move the figure.
        if scale.is_some() {
            assert_ne!(primitives, plain, "{what}: changed nothing");
        }
        if scale.is_some_and(|scale| scale > 1.0) {
            // The page grows around the frame: the text got room.
            assert_ne!(drawn.panels[0].axis_areas, plain_drawn.panels[0].axis_areas);
        }
    }
    // 100 % and no font are the figure of a graph with no setting.
    let mut spec = base.clone();
    spec.text_scale = Some(1.0);
    let (same, _) = agree(tree, &spec, SIZE, "scale 100 %");
    assert_eq!(same, plain);
}

// -- #550: graph-level colours --

/// The (uppercase hex) colour of every plain text of the egui figure.
fn text_colors_egui(spec: &PlotSpec, tree: &Tree) -> Vec<String> {
    let plot = resolve_spec(tree, spec);
    let mut shapes = Vec::new();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(SIZE.0 as f32, SIZE.1 as f32));
    collect_shapes_with_texts(
        &mut shapes,
        rect,
        &TextMeasurer::default(),
        &plot,
        &FigureTexts::default(),
    )
    .expect("egui drawing");
    let mut out: Vec<String> = shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text(text) => text.galley.job.sections.first().map(|section| {
                let c = section.format.color;
                format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
            }),
            _ => None,
        })
        .collect();
    out.sort();
    out
}

/// The (uppercase hex) fill of every plain text of the SVG figure.
fn text_colors_svg(spec: &PlotSpec, tree: &Tree) -> Vec<String> {
    let plot = resolve_spec(tree, spec);
    let (document, _) = stokesforge_render_svg::render_to_string_with_geometry_and_texts(
        &plot,
        SIZE,
        &TextMeasurer::default(),
        &FigureTexts::default(),
    )
    .expect("SVG export");
    let mut out: Vec<String> = document
        .split('<')
        .filter_map(|tag| tag.strip_prefix("text"))
        .filter_map(|rest| attribute(rest, "fill"))
        .map(|fill| fill.to_uppercase())
        .collect();
    out.sort();
    out
}

/// The screen and the export resolve the graph-level text and axes colours the
/// same way: the tick labels are drawn in the axes colour on both.
#[test]
fn the_two_backends_draw_the_graph_level_colors_alike() {
    let mut fixture = minimal();
    fixture.spec.axes_color = "#654321".to_owned();
    fixture.spec.text_color = "#123456".to_owned();
    // A layer title takes the graph text colour too (#550, G1).
    let layer = fixture.spec.panels.get_mut(0).unwrap();
    layer.title = "Layer".to_owned();
    layer.title_visible = true;
    agree(fixture.project.tree(), &fixture.spec, SIZE, "graph colours");
    let screen = text_colors_egui(&fixture.spec, fixture.project.tree());
    let export = text_colors_svg(&fixture.spec, fixture.project.tree());
    assert!(
        screen.iter().any(|color| color == "#654321"),
        "the screen ignores the graph axes colour: {screen:?}"
    );
    assert!(
        screen.iter().any(|color| color == "#123456"),
        "the screen ignores the graph text colour: {screen:?}"
    );
    assert_eq!(screen, export, "text colours differ between the backends");
}

/// #663: a frozen graph (ranges and base written) keeps its automatic legend
/// at its corner on screen and in the SVG, to the pixel, also once a curve
/// name is longer. `agree` compares every primitive and the geometry; the
/// frame is also read back: its right edge is one margin inside the plot
/// area. Witness: the legend anchor written again by `freeze_auto_ranges`
/// (the longer name then grows both ways past the corner).
#[test]
fn the_agreement_holds_on_a_frozen_graph_with_a_longer_legend_name() {
    let fixture = realistic();
    let mut spec = fixture.spec.clone();
    stokesforge_render_svg::freeze_auto_ranges(
        fixture.project.tree(),
        &mut spec,
        stokesforge_render::AutoMargins::default(),
        &TextMeasurer::default(),
        &stokesforge_render::FontChoice::default(),
    )
    .expect("freeze");
    assert_eq!(
        spec.panels[0].legend.legacy_anchor, None,
        "no legend place written"
    );
    spec.panels.get_mut(0).unwrap().series[0].name =
        "A much longer curve name, Sample mu 1".to_string();
    let (_, drawn) = agree(fixture.project.tree(), &spec, LARGE, "frozen legend");
    let panel = &drawn.panels[0];
    let legend = panel
        .texts
        .iter()
        .find(|t| t.target == stokesforge_plot::TextTarget::Legend { panel: 0 })
        .expect("legend drawn");
    let right = (legend.center.0 + f64::from(legend.size.0) / 2.0).round() as i32;
    assert_eq!(right, panel.pixel_origin.0 + panel.pixel_size.0 as i32 - 8);
}

/// #663: a dragged legend (an offset from a corner of the frame) and a legend
/// cut by the height of a short plot area are drawn alike on screen and in the
/// SVG: `agree` compares every primitive, the frame is read back where the
/// offset puts it. Witness: dropping the offset (the frame lands at the
/// corner), or the height cut (the frame leaves the area).
#[test]
fn the_two_backends_draw_an_offset_legend_and_a_cut_legend_alike() {
    use stokesforge_plot::{LegendOffset, LegendPosition, TextTarget};
    let frame_of = |drawn: &stokesforge_render::DrawnPlot| {
        let panel = &drawn.panels[0];
        let text = panel
            .texts
            .iter()
            .find(|t| t.target == TextTarget::Legend { panel: 0 })
            .copied()
            .expect("legend drawn");
        let left = (text.center.0 - f64::from(text.size.0) / 2.0).round() as i32;
        let top = (text.center.1 - f64::from(text.size.1) / 2.0).round() as i32;
        (
            (
                left,
                top,
                left + text.size.0 as i32,
                top + text.size.1 as i32,
            ),
            (
                panel.pixel_origin.0,
                panel.pixel_origin.1,
                panel.pixel_origin.0 + panel.pixel_size.0 as i32,
                panel.pixel_origin.1 + panel.pixel_size.1 as i32,
            ),
            panel.legend_rows.len(),
        )
    };
    let fixture = realistic();
    let mut spec = fixture.spec.clone();
    spec.panels.get_mut(0).unwrap().legend.offset = Some(LegendOffset {
        corner: LegendPosition::BottomLeft,
        x: 15.0,
        y: 25.0,
    });
    let (_, drawn) = agree(fixture.project.tree(), &spec, LARGE, "offset legend");
    let (frame, area, _) = frame_of(&drawn);
    assert_eq!((frame.0 - area.0, area.3 - frame.3), (15, 25));

    // A box taller than the area keeps the rows that fit, on both backends.
    let mut cut = fixture.spec.clone();
    {
        let panel = cut.panels.get_mut(0).unwrap();
        let template = panel.series[0].clone();
        for _ in 0..40 {
            panel.series.push(template.clone());
        }
    }
    let (_, drawn) = agree(fixture.project.tree(), &cut, LARGE, "cut legend");
    let (frame, area, rows) = frame_of(&drawn);
    assert!((1..24).contains(&rows), "{rows} rows");
    assert!(
        frame.1 >= area.1 && frame.3 <= area.3,
        "{frame:?} in {area:?}"
    );
}

/// #754, #769: a right axis layer with a hidden axis, with Plotters' tick
/// marks and with custom ones: the backends agree, and hiding changes the
/// figure. Witness: one backend drawing the hidden axis.
#[test]
fn the_two_backends_agree_on_a_hidden_right_layer_axis() {
    use stokesforge_plot::{OverlaySpec, Panels, TickDirection};
    let fixture = minimal();
    let tree = fixture.project.tree();
    for direction in [TickDirection::Out, TickDirection::In] {
        let mut shown = fixture.spec.clone();
        let mut panels: Vec<PanelSpec> = shown.panels.iter().cloned().collect();
        let mut layer = PanelSpec::overlay_on(&panels[0], OverlaySpec::new(false, true));
        layer.series.push(panels[0].series[0].clone());
        layer.left.tick_direction = direction;
        panels[0].top.mirror = true;
        panels[0].top.tick_direction = direction;
        panels.push(layer);
        shown.panels = Panels::new(panels);
        let mut hidden = shown.clone();
        hidden.panels.get_mut(1).expect("layer").left.visible = false;
        let (a, _) = agree(tree, &shown, SIZE, "right axis shown");
        let (b, drawn) = agree(tree, &hidden, SIZE, "right axis hidden");
        assert_eq!(drawn.panels[1].axis_areas.right.size, 0, "{direction:?}");
        assert_ne!(a, b, "{direction:?}: hiding changes the figure");
    }
}

/// #772 (invariant 5): the grid of the axes of an overlaid layer is the same on
/// screen and in the SVG, and it changes the figure.
#[test]
fn the_two_backends_agree_on_the_grid_of_an_overlaid_layer() {
    use stokesforge_plot::{OverlaySpec, Panels};
    let fixture = minimal();
    let tree = fixture.project.tree();
    let mut plain = fixture.spec.clone();
    let mut panels: Vec<PanelSpec> = plain.panels.iter().cloned().collect();
    let mut layer = PanelSpec::overlay_on(&panels[0], OverlaySpec::new(true, true));
    layer.series.push(panels[0].series[0].clone());
    panels.push(layer);
    plain.panels = Panels::new(panels);
    let mut grid = plain.clone();
    let layer = grid.panels.get_mut(1).expect("layer");
    (layer.bottom.grid, layer.left.grid) = (true, true);
    let (a, _) = agree(tree, &plain, SIZE, "no grid");
    let (b, _) = agree(tree, &grid, SIZE, "grid of the overlaid layer");
    assert!(b.len() > a.len(), "the grid adds strokes");
}

/// #756: on screen (through Typst, as the application draws it) a bold legend
/// has a wider box than a regular one. Witness: the face measured or drawn
/// without its flag leaves the row as wide.
#[test]
fn a_bold_legend_is_wider_on_screen() {
    let width = |bold: bool| {
        let mut fixture = minimal();
        let panel = fixture.spec.panels.get_mut(0).expect("panel");
        panel.legend.font.bold = bold.then_some(true);
        let drawn = drawn_with_typst(fixture.project.tree(), &fixture.spec, (600, 400));
        drawn.panels[0].legend_rows[0].width
    };
    let (plain, bold) = (width(false), width(true));
    assert!(bold > plain, "bold {bold}, regular {plain}");
}

/// #756 (invariant 5): styled tick numbers (family, bold, italic, colour) are
/// laid out the same on screen and in the SVG, and on screen (through Typst)
/// a bold Fira Sans size-40 Y axis takes a wider band. Witness: a backend measuring them
/// unstyled, or the band not following.
#[test]
fn the_two_backends_agree_on_styled_tick_numbers() {
    let fixture = minimal();
    let tree = fixture.project.tree();
    let mut styled = fixture.spec.clone();
    let panel = styled.panels.get_mut(0).expect("panel");
    for axis in [&mut panel.bottom, &mut panel.left] {
        axis.tick_label_family = "Fira Sans".into();
        axis.tick_label_bold = true;
        axis.tick_label_italic = true;
        axis.tick_label_color = "#0000ff".into();
    }
    agree(tree, &styled, SIZE, "styled numbers");
    let band = |bold: bool| {
        let mut spec = fixture.spec.clone();
        let left = &mut spec.panels.get_mut(0).expect("panel").left;
        left.tick_label_size = Some(40.0);
        // Noto Sans digits keep their width in bold; Fira Sans ones grow.
        if bold {
            left.tick_label_family = "Fira Sans".into();
        }
        left.tick_label_bold = bold;
        drawn_with_typst(tree, &spec, (600, 400)).panels[0]
            .axis_areas
            .left
            .size
    };
    let (plain, bold) = (band(false), band(true));
    assert!(bold > plain, "bold {bold}, regular {plain}");
}

/// Texts and shapes fixed to the plot frame (#775) of a plot with a right axis
/// layer are placed alike on screen and in the export, outside the plot area
/// too.
#[test]
fn fixed_objects_agree_on_screen_and_in_the_export() {
    use stokesforge_plot::{AnnotationSpec, LegendPosition, OverlaySpec, ShapeKind, ShapeSpec};
    let fixture = minimal();
    let tree = fixture.project.tree();
    let mut spec = fixture.spec.clone();
    let panel = spec.panels.get_mut(0).unwrap();
    let mut shape = ShapeSpec::new(ShapeKind::Rectangle, -20.0, 15.0, 90.0, 55.0);
    shape.frame_corner = Some(LegendPosition::TopLeft);
    shape.fill_color = "#336699".into();
    panel.shapes.push(shape);
    let mut text = AnnotationSpec::new("fixed", 60.0, 25.0);
    text.frame_corner = Some(LegendPosition::BottomRight);
    panel.annotations.push(text);
    let mut layer = PanelSpec::overlay_on(panel, OverlaySpec::new(false, true));
    layer.series = panel.series.clone();
    spec.panels.push(layer);
    let (_, drawn) = agree(tree, &spec, SIZE, "fixed objects");
    assert_eq!(drawn.panels[0].shapes.len(), 1);
    assert_eq!(drawn.panels[0].annotations.len(), 1);
}
