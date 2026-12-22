//! #689: a tick number of more than 6 digits switches its axis to scientific
//! form (2 significant digits by default), and the fixed label band holds what is left
//! (no layout change). The text of an axis comes from `TickFormat` alone, so
//! the screen agrees: `stokesforge-render-egui/tests/agreement.rs`.

use plotters::style::{IntoFont, BLACK};
use stokesforge_core::resolve::resolve_spec;
use stokesforge_plot::TextRole;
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

#[test]
fn an_axis_over_six_digits_is_written_in_scientific_form_inside_the_figure() {
    let svg = export_left(0.0, 2e6);
    let texts = texts(&svg);
    assert!(texts.iter().any(|(_, t)| t == "1×10⁶"), "{texts:?}");
    assert!(texts.iter().any(|(_, t)| t == "2×10⁶"), "{texts:?}");
    assert!(
        !svg.contains("1000000") && !svg.contains("200000<"),
        "{texts:?}"
    );
    // One form per axis: no tick of the axis is written in full.
    assert!(
        !texts
            .iter()
            .any(|(_, t)| t.len() == 6 && t.parse::<f64>().is_ok()),
        "{texts:?}"
    );
    for (x, text) in &texts {
        assert!(*x >= 0.0, "{text} at {x}");
    }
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

/// #689 (lot 3): the digits of the axis write its labels. Witness: the
/// pipeline passing the constant (both runs would read alike).
#[test]
fn the_digits_of_the_axis_write_the_labels() {
    let run = |digits: u8| {
        left_labels(&export_sized(130.0, |panel| {
            let axis = &mut panel.left;
            axis.auto_range = false;
            axis.scale = stokesforge_plot::AxisScale::Probability;
            axis.tick_label_factor = 1e7;
            axis.range_min = Some(0.5);
            axis.range_max = Some(0.999);
            axis.tick_label_digits = digits;
        }))
    };
    let (two, five) = (run(2), run(5));
    assert!(two.contains(&"1×10⁷".to_owned()), "{two:?}");
    assert!(five.contains(&"9.99×10⁶".to_owned()), "{five:?}");
}
