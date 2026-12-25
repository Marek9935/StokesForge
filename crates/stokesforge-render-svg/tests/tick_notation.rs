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

/// The right edge of the rotated Y axis title as the document places it: the
/// Typst group `rotate(270, ox, oy)` maps its local `(x, y)` to `(ox + y, oy -
/// x)`, so the text spans `x` from `ox` to `ox + height`, the nested `<svg>`'s
/// height.
fn rotated_title_right_edge(svg: &str) -> f64 {
    let start = svg.find("rotate(270, ").expect("the rotated axis title") + "rotate(270, ".len();
    let ox: f64 = svg[start..start + svg[start..].find(',').expect("comma")]
        .parse()
        .expect("ox");
    let after = &svg[start..];
    let height_at = after.find("height=\"").expect("height") + "height=\"".len();
    let height: f64 = after[height_at..height_at + after[height_at..].find('"').expect("quote")]
        .parse()
        .expect("height");
    ox + height
}

/// #696: the label band holds Scientific labels clear of the rotated axis
/// title: the left edge of the widest label stays right of the title's inner
/// edge, read from the document, by the 5 px gap, at 2 and at 4 digits. Witness: the room
/// forced to 0 (at 4 digits the labels cross the title).
#[test]
fn scientific_labels_keep_clear_of_the_axis_title() {
    let measurer = TextMeasurer::default();
    let style = (FONT_FAMILY, TextRole::Label.built_in())
        .into_font()
        .color(&BLACK);
    for digits in [2, 4] {
        let svg = export_with(|panel| {
            let axis = &mut panel.left;
            axis.auto_range = false;
            axis.range_min = Some(-2e-6);
            axis.range_max = Some(2e-6);
            axis.tick_label_notation = TickNotation::Scientific;
            axis.tick_label_digits = digits;
            axis.label = "Y".into();
            axis.title_visible = true;
        });
        let title_inner = rotated_title_right_edge(&svg);
        let labels: Vec<(f64, String)> = texts(&svg)
            .into_iter()
            .filter(|(_, t)| t.contains('×'))
            .collect();
        assert!(!labels.is_empty(), "{digits} digits: no label");
        for (x, text) in labels {
            let (width, _) = estimate(&measurer, &text, &style);
            let left = x - f64::from(width);
            assert!(
                left >= title_inner + 5.0 - 1.0,
                "{digits} digits: {text} starts at {left}, title ends at {title_inner}"
            );
        }
    }
}

/// #696: only Scientific asks for room; the figure of every other notation is
/// today's, and Scientific is wider. Witness: the room for every notation.
#[test]
fn only_scientific_changes_the_figure_size() {
    let size_of = |notation: Option<TickNotation>| {
        let mut sample = sample::minimal().expect("minimal graph");
        sample.spec.frame_widths = vec![600.0];
        sample.spec.frame_heights = vec![300.0];
        if let Some(notation) = notation {
            let axis = &mut sample.spec.panels.get_mut(0).expect("panel").left;
            axis.tick_label_notation = notation;
            axis.tick_label_digits = 3;
        }
        figure_size(
            &sample.spec,
            &TextMeasurer::default(),
            &FontChoice::default(),
        )
    };
    let today = size_of(None);
    for notation in [
        TickNotation::Automatic,
        TickNotation::Decimal,
        TickNotation::Engineering,
    ] {
        assert_eq!(size_of(Some(notation)), today, "{notation:?}");
    }
    let scientific = size_of(Some(TickNotation::Scientific));
    assert!(scientific.0 > today.0 && scientific.1 == today.1);
}

/// #696: the room does not depend on the text of the axis title: a plain word
/// and a formula with a superscript give the same figure size and the same
/// frame x at the same digits (the height is measured on a fixed sample, as
/// Typst measures it). Witness: the height measured on the label itself.
#[test]
fn the_room_does_not_depend_on_the_text_of_the_title() {
    let layout_with = |title: &str| {
        let mut sample = sample::minimal().expect("minimal graph");
        sample.spec.frame_widths = vec![600.0];
        sample.spec.frame_heights = vec![300.0];
        let axis = &mut sample.spec.panels.get_mut(0).expect("panel").left;
        axis.tick_label_notation = TickNotation::Scientific;
        axis.tick_label_digits = 2;
        axis.label = title.into();
        axis.title_visible = true;
        stokesforge_render_svg::figure_layout(
            &sample.spec,
            &TextMeasurer::default(),
            &FontChoice::default(),
        )
        .expect("layout")
    };
    let (plain, formula) = (
        layout_with("Time"),
        layout_with("$integral_0^oo (a/b)^2 d x$ (a.u.)"),
    );
    assert_eq!(plain.size, formula.size);
    assert_eq!(plain.frame_rect(0, 0), formula.frame_rect(0, 0));
}
