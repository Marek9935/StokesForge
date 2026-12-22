//! #689: the tick notation of an axis (Automatic is the writing the scales
//! always had, Decimal, Scientific, Engineering) and its significant digits,
//! in the exported figure; the fixed label band holds the wide labels (no
//! layout change). The text of an axis comes from `TickFormat` alone, so the
//! screen agrees: `stokesforge-render-egui/tests/agreement.rs`.

use plotters::style::{IntoFont, BLACK};
use stokesforge_core::resolve::resolve_spec;
use stokesforge_plot::{TextRole, TickNotation};
use stokesforge_render::pipeline::{FONT_FAMILY, MARGIN, Y_LABEL_AREA};
use stokesforge_render::sample;
use stokesforge_render::text::estimate;
use stokesforge_render::TextMeasurer;
use stokesforge_render_svg::{export_bytes, figure_size, ExportFormat, FontChoice, SvgTextMode};

/// The minimal graph, 600 x 300, its left axis written `low..high`.
fn export_left(low: f64, high: f64) -> String {
    export_with(|panel| {
        let axis = &mut panel.left;
        axis.auto_range = false;
        axis.range_min = Some(low);
        axis.range_max = Some(high);
    })
}

/// The same graph after `rule` changed its first panel.
fn export_with(rule: impl FnOnce(&mut stokesforge_plot::PanelSpec)) -> String {
    export_sized(300.0, rule)
}

/// [`export_with`] with a plot area `height` points high.
fn export_sized(height: f64, rule: impl FnOnce(&mut stokesforge_plot::PanelSpec)) -> String {
    let mut sample = sample::minimal().expect("minimal graph");
    sample.spec.title.clear();
    sample.spec.frame_widths = vec![600.0];
    rule(sample.spec.panels.get_mut(0).expect("panel"));
    sample.spec.frame_heights = vec![height];
    let plot = resolve_spec(sample.project.tree(), &sample.spec);
    let (measurer, choice) = (TextMeasurer::default(), FontChoice::default());
    let size = figure_size(&sample.spec, &measurer, &choice);
    let svg = export_bytes(
        &plot,
        size,
        &measurer,
        &choice,
        ExportFormat::Svg {
            text: SvgTextMode::Text,
        },
    )
    .expect("SVG");
    String::from_utf8(svg).expect("utf-8")
}

/// Every `<text>`: `(x, content)`.
fn texts(svg: &str) -> Vec<(f64, String)> {
    let mut out = Vec::new();
    for (start, _) in svg.match_indices("<text ") {
        let open_end = start + svg[start..].find('>').expect("tag end");
        let close = open_end + svg[open_end..].find("</text>").expect("close");
        let tag = &svg[start..open_end];
        // A rotated text (the axis title) carries no plain `x`: skipped.
        let Some(at) = tag.find(" x=\"").map(|at| at + 4) else {
            continue;
        };
        let Ok(x) = tag[at..at + tag[at..].find('"').expect("end")].parse() else {
            continue;
        };
        out.push((x, svg[open_end + 1..close].trim().to_owned()));
    }
    out
}

/// [`export_left`] with the notation and digits of the left axis set.
fn export_notated(low: f64, high: f64, notation: TickNotation, digits: u8) -> String {
    export_with(|panel| {
        let axis = &mut panel.left;
        axis.auto_range = false;
        axis.range_min = Some(low);
        axis.range_max = Some(high);
        axis.tick_label_notation = notation;
        axis.tick_label_digits = digits;
    })
}

/// The labels of the left axis: the numbers written left of the plot area.
fn left_labels(svg: &str) -> Vec<String> {
    texts(svg)
        .into_iter()
        .map(|(_, t)| t)
        .filter(|t| {
            t.chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit() || c == '-')
        })
        .collect()
}

/// Automatic is main's writing, wide numbers included: no notation is chosen by
/// the numbers (#689). Witness: an automatic switch to "×10" form.
#[test]
fn the_default_notation_writes_wide_labels_as_before() {
    let labels = left_labels(&export_left(0.0, 2e6));
    assert!(
        labels.iter().any(|t| t == "1e6") && labels.iter().any(|t| t == "2e6"),
        "{labels:?}"
    );
    assert!(labels.iter().all(|t| !t.contains('×')), "{labels:?}");
    let wide = left_labels(&export_left(0.0, 1_234_567.89));
    assert!(wide.iter().all(|t| !t.contains('×')), "{wide:?}");
}

/// Scientific and Engineering write the left axis of the figure, inside it.
/// Witness: the notation not given to the pipeline (the labels stay "1e6").
#[test]
fn scientific_and_engineering_write_the_axis_inside_the_figure() {
    let sci = export_notated(0.0, 2e6, TickNotation::Scientific, 2);
    let texts = texts(&sci);
    assert!(texts.iter().any(|(_, t)| t == "1.0×10⁶"), "{texts:?}");
    assert!(texts.iter().any(|(_, t)| t == "2.0×10⁶"), "{texts:?}");
    for (x, text) in &texts {
        assert!(*x >= 0.0, "{text} at {x}");
    }
    let eng = left_labels(&export_notated(0.0, 2e6, TickNotation::Engineering, 2));
    assert!(
        eng.iter().any(|t| t == "1.0M") && eng.iter().any(|t| t == "200k"),
        "{eng:?}"
    );
    let dec = left_labels(&export_notated(0.0, 2e6, TickNotation::Decimal, 2));
    assert!(dec.iter().any(|t| t == "1000000"), "{dec:?}");
}

/// The room before the image edge: margin + label band - label gap (2 x 5).
#[test]
fn the_widest_positional_labels_fit_the_fixed_band() {
    let measurer = TextMeasurer::default();
    let style = (FONT_FAMILY, TextRole::Label.built_in())
        .into_font()
        .color(&BLACK);
    let room = f64::from(MARGIN + Y_LABEL_AREA) - 10.0;
    for text in ["-1234567", "-0.000001", "-1.5×10⁻⁶", "-1.5×10⁶"] {
        let (width, _) = estimate(&measurer, text, &style);
        assert!(f64::from(width) <= room, "{text}: {width} px > {room}");
    }
}

/// The digits of the axis write the labels of Scientific and Engineering, and
/// Automatic ignores them (#689). Witness: the pipeline passing the constant.
#[test]
fn the_digits_of_the_axis_write_the_labels() {
    let run = |notation, digits| {
        left_labels(&export_sized(170.0, |panel| {
            let axis = &mut panel.left;
            axis.auto_range = false;
            axis.range_min = Some(0.0);
            axis.range_max = Some(1.25e6);
            axis.tick_label_notation = notation;
            axis.tick_label_digits = digits;
        }))
    };
    let (two, three) = (
        run(TickNotation::Scientific, 2),
        run(TickNotation::Scientific, 3),
    );
    assert!(two.contains(&"1.2×10⁶".to_owned()), "{two:?}");
    assert!(three.contains(&"1.20×10⁶".to_owned()), "{three:?}");
    assert_eq!(
        run(TickNotation::Automatic, 2),
        run(TickNotation::Automatic, 7)
    );
}
