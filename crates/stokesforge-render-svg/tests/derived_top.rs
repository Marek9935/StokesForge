//! The top axis in a unit derived from the bottom one (#657) seen in the
//! export: 500 nm sits under 20000 cm⁻¹, the numbers are the top axis's own,
//! a zoom recomputes them, the title is picked, and the figure grows for an
//! edge number.

use stokesforge_core::column::{Column, ColumnMeta, ColumnType, ValueBlock};
use stokesforge_core::resolve::resolve_spec;
use stokesforge_core::{NodeId, Project};
use stokesforge_plot::{
    AxisDerivation, AxisSide, PanelSpec, Panels, PlotSpec, SeriesSpec, TextTarget,
};
use stokesforge_render::hit::{component_at, AxisSide as HitSide, PlotComponent};
use stokesforge_render::TextMeasurer;
use stokesforge_render_svg::{render_to_string, render_to_string_with_geometry};

fn spec_of(project: &mut Project, rule: impl FnOnce(&mut PanelSpec)) -> PlotSpec {
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("worksheet");
    let mut add_column = |name: &str, values: Vec<f64>| -> NodeId {
        let column = Column::from_block(
            ColumnType::Numeric,
            ValueBlock::Float(values),
            ColumnMeta::default(),
        )
        .expect("column");
        project
            .add_column(sheet, None, Some(name), column)
            .expect("column")
    };
    let x = add_column("X", vec![400.0, 600.0, 800.0]);
    let y = add_column("Y", vec![10.0, 20.0, 30.0]);
    let mut panel = PanelSpec::at(0, 0);
    panel.series.push(SeriesSpec::new_xy(x, y));
    panel.bottom.auto_range = false;
    panel.bottom.range_min = Some(400.0);
    panel.bottom.range_max = Some(800.0);
    panel.top.mirror = true;
    panel.top.derived = Some(AxisDerivation::NmToWavenumber);
    rule(&mut panel);
    let mut spec = PlotSpec::empty("").with_panels(Panels::new(vec![panel]));
    spec.frame_widths = vec![600.0];
    spec.frame_heights = vec![260.0];
    spec
}

/// `(x, y, content)` of every `<text>` of the SVG.
fn texts(svg: &str) -> Vec<(f64, f64, String)> {
    let mut out = Vec::new();
    let mut lines = svg.lines();
    while let Some(line) = lines.next() {
        if !line.starts_with("<text") {
            continue;
        }
        let number = |name: &str| -> Option<f64> {
            line.split(&format!(" {name}=\""))
                .nth(1)?
                .split('"')
                .next()?
                .parse()
                .ok()
        };
        let (Some(x), Some(y)) = (number("x"), number("y")) else {
            continue;
        };
        out.push((x, y, lines.next().unwrap_or_default().trim().to_owned()));
    }
    out
}

fn export(rule: impl FnOnce(&mut PanelSpec)) -> String {
    let mut project = Project::new("Derived").expect("project");
    let spec = spec_of(&mut project, rule);
    let measurer = TextMeasurer::default();
    let size = stokesforge_render_svg::figure_size(&spec, &measurer, &Default::default());
    let plot = resolve_spec(project.tree(), &spec);
    render_to_string(&plot, size, &measurer).expect("export")
}

/// 500 nm sits under 20000 cm⁻¹, written by the top axis, without the bottom's
/// "Multiply labels by". Witness: the bottom formatter used for the top labels
/// (the factor shows on the top), or the bottom's key points reused (no 20000).
#[test]
fn the_top_number_sits_over_the_bottom_value_it_comes_from() {
    let svg = export(|panel| panel.bottom.tick_label_factor = 2.0);
    let all = texts(&svg);
    let top = all
        .iter()
        .find(|t| t.2 == "20000")
        .expect("20000 at the top");
    // The bottom reads 1000 (= 500 x 2) under the same tick.
    let bottom = all.iter().find(|t| t.2 == "1000").expect("bottom 1000");
    assert!((top.0 - bottom.0).abs() < 1.6, "{top:?} {bottom:?}");
    assert!(top.1 < bottom.1, "the top number is above the plot");
    for (_, y, text) in &all {
        if *y < top.1 + 1.0 {
            assert!(
                text.parse::<f64>().map_or(true, |v| v >= 12500.0),
                "top number {text} is not a wavenumber"
            );
        }
    }
}

/// A zoom recomputes the top numbers from the range drawn. Witness: the
/// numbers read from the bottom range.
#[test]
fn a_zoom_recomputes_the_top_numbers() {
    let wide = export(|_| {});
    let zoom = export(|panel| {
        panel.bottom.range_min = Some(480.0);
        panel.bottom.range_max = Some(520.0);
    });
    let top = |svg: &str| -> Vec<f64> {
        texts(svg)
            .iter()
            .filter_map(|t| t.2.parse::<f64>().ok().filter(|v| *v > 12000.0))
            .collect()
    };
    let (wide, zoom) = (top(&wide), top(&zoom));
    assert!(!wide.is_empty() && !zoom.is_empty());
    assert!(
        zoom.iter().all(|v| (19200.0..=20900.0).contains(v)),
        "{zoom:?}"
    );
    assert_ne!(wide, zoom);
}

/// The title of the derived axis is written above the top numbers and is
/// picked (and draggable) like any axis title. Witness: Top left out of the
/// titles the pipeline lists.
#[test]
fn the_top_title_is_written_and_picked() {
    let mut project = Project::new("Derived").expect("project");
    let spec = spec_of(&mut project, |panel| {
        panel.top.label = "Wavenumber (cm-1)".into();
    });
    let measurer = TextMeasurer::default();
    let size = stokesforge_render_svg::figure_size(&spec, &measurer, &Default::default());
    let plot = resolve_spec(project.tree(), &spec);
    let (svg, drawn) = render_to_string_with_geometry(&plot, size, &measurer).expect("export");
    assert!(svg.contains("Wavenumber"));
    let text = drawn.panels[0]
        .texts
        .iter()
        .find(|t| {
            t.target
                == TextTarget::AxisTitle {
                    panel: 0,
                    side: AxisSide::Top,
                }
        })
        .expect("the top title is listed");
    let picked = component_at(&drawn, text.center.0, text.center.1);
    assert!(
        matches!(
            picked,
            Some(PlotComponent::AxisTitle {
                side: HitSide::Top,
                ..
            }) | Some(PlotComponent::Text(TextTarget::AxisTitle {
                side: AxisSide::Top,
                ..
            }))
        ),
        "{picked:?}"
    );
    // No title when the field is empty (nothing is written by default).
    let bare = export(|_| {});
    assert!(!bare.contains("Wavenumber"));
}

/// A wide top number at the frame edge widens the reserve like a bottom one.
/// Witness: `edge_reserves` reading the bottom axis only.
#[test]
fn a_top_number_at_the_edge_widens_the_reserve() {
    let size_of = |derived: bool, bottom_labels: bool| {
        let mut project = Project::new("Derived").expect("project");
        let spec = spec_of(&mut project, |panel| {
            panel.bottom.range_min = Some(400.0);
            panel.bottom.range_max = Some(1000.0);
            panel.bottom.tick_labels = bottom_labels;
            if !derived {
                panel.top.derived = None;
            }
        });
        stokesforge_render_svg::figure_size(&spec, &TextMeasurer::default(), &Default::default())
    };
    let (plain, derived) = (size_of(false, true), size_of(true, true));
    assert!(derived.0 > plain.0, "{derived:?} vs {plain:?}");
    // The bottom numbers off: the top ones still get their room.
    let (plain, derived) = (size_of(false, false), size_of(true, false));
    assert!(
        derived.0 > plain.0,
        "{derived:?} vs {plain:?} (bottom labels off)"
    );
}

/// The top title stays centred over the plot area in any view range, like the
/// bottom title. Witness: anchor the title on the stored range.
#[test]
fn the_top_title_stays_centred_in_a_zoomed_view() {
    let mut project = Project::new("Derived").expect("project");
    let mut spec = spec_of(&mut project, |panel| {
        panel.top.label = "Wavenumber (cm-1)".into();
    });
    let mut view = stokesforge_render::view::ViewState::new();
    view.set_framing(
        0,
        stokesforge_render::view::Framing::xy((480.0, 620.0), (12.0, 25.0)),
    );
    let measurer = TextMeasurer::default();
    let size = stokesforge_render_svg::figure_size(&spec, &measurer, &Default::default());
    view.apply(&mut spec);
    let plot = resolve_spec(project.tree(), &spec);
    let (_, drawn) = render_to_string_with_geometry(&plot, size, &measurer).expect("export");
    let panel = &drawn.panels[0];
    let title = |side| {
        panel
            .texts
            .iter()
            .find(|t| t.target == TextTarget::AxisTitle { panel: 0, side })
            .map(|t| t.center)
    };
    let top = title(AxisSide::Top).expect("top title");
    let ((plot_x, _), (plot_w, _)) = (panel.pixel_origin, panel.pixel_size);
    let centre = f64::from(plot_x) + f64::from(plot_w) / 2.0;
    assert!(
        (top.0 - centre).abs() < 1.0,
        "title at {} not over {centre}",
        top.0
    );
}

/// Short vertical strokes that touch the top line: the tick marks of the top
/// axis, majors and minors.
fn top_marks(svg: &str) -> usize {
    let strokes: Vec<(i32, i32, i32, i32)> = svg
        .lines()
        .filter(|line| line.starts_with("<polyline"))
        .filter_map(|line| {
            let points = line.split("points=\"").nth(1)?.split('"').next()?;
            let n: Vec<i32> = points
                .split([' ', ','])
                .filter_map(|t| t.parse::<f64>().ok().map(|v| v as i32))
                .collect();
            (n.len() == 4).then(|| (n[0], n[1], n[2], n[3]))
        })
        .collect();
    let top = strokes
        .iter()
        .filter(|s| s.1 == s.3 && (s.2 - s.0).abs() > 100)
        .map(|s| s.1)
        .min()
        .expect("top line");
    strokes
        .iter()
        .filter(|s| s.0 == s.2 && (s.3 - s.1).abs() <= 12)
        .filter(|s| s.1.min(s.3) <= top && s.1.max(s.3) >= top)
        .count()
}

/// Numbers written above the top line of the plot area (the top numbers).
fn top_numbers(svg: &str) -> usize {
    let top = svg
        .lines()
        .filter(|line| line.starts_with("<polyline"))
        .filter_map(|line| {
            let points = line.split("points=\"").nth(1)?.split('"').next()?;
            let n: Vec<f64> = points
                .split([' ', ','])
                .filter_map(|t| t.parse::<f64>().ok())
                .collect();
            (n.len() == 4 && n[1] == n[3] && (n[2] - n[0]).abs() > 100.0).then(|| n[1])
        })
        .fold(f64::INFINITY, f64::min);
    texts(svg)
        .iter()
        .filter(|t| t.2.parse::<f64>().is_ok() && t.1 < top)
        .count()
}

/// #657 card R5b: under a closed frame a top axis with a derived unit keeps its
/// numbers, major and minor tick marks (the top line still closes the frame),
/// like the same axis on an open frame, while a closed frame without a unit
/// keeps the plain line. Witness: drop `give_top_axis_its_numbers` from
/// `set_frame_closed` (no numbers), or call it without the unit test (numbers
/// on a plain closed top).
#[test]
fn a_closed_frame_keeps_the_numbers_and_ticks_of_a_derived_top() {
    let closed = |derived: bool| {
        export(move |panel| {
            panel.bottom.minor_ticks = true;
            if !derived {
                panel.top.derived = None;
            }
            panel.set_frame_closed(true);
        })
    };
    let open = export(|panel| {
        panel.bottom.minor_ticks = true;
        panel.top.minor_ticks = true;
        panel.top.tick_labels = true;
    });
    let with_unit = closed(true);
    let without_unit = closed(false);
    assert!(top_numbers(&with_unit) >= 3, "{:?}", texts(&with_unit));
    assert_eq!(top_numbers(&with_unit), top_numbers(&open));
    assert!(with_unit.contains(">20000<") || texts(&with_unit).iter().any(|t| t.2 == "20000"));
    assert_eq!(
        top_numbers(&without_unit),
        0,
        "plain closed top: no numbers"
    );
    assert_eq!(
        top_marks(&with_unit),
        top_marks(&open),
        "same marks as open"
    );
    assert!(
        top_marks(&with_unit) > top_numbers(&with_unit),
        "minor marks too: {} marks for {} numbers",
        top_marks(&with_unit),
        top_numbers(&with_unit)
    );
}

/// The numbers above the plot area: texts higher than the bottom axis
/// numbers, which sit at the largest ordinate.
fn top_texts(svg: &str) -> Vec<String> {
    let all = texts(svg);
    let highest = all.iter().map(|t| t.1).fold(f64::MAX, f64::min);
    all.into_iter()
        .filter(|t| (t.1 - highest).abs() < 1.0)
        .map(|t| t.2)
        .collect()
}

fn bottom_texts(svg: &str) -> Vec<String> {
    let all = texts(svg);
    let lowest = all.iter().map(|t| t.1).fold(f64::MIN, f64::max);
    all.into_iter()
        .filter(|t| (t.1 - lowest).abs() < 1.0)
        .map(|t| t.2)
        .collect()
}

/// #689: the derived top axis writes its labels in the notation of the TOP
/// axis; the bottom stays Automatic. Witness: `DerivedTicks` given the bottom's
/// notation (the top would stay positional).
#[test]
fn the_derived_top_uses_its_own_notation_and_the_bottom_stays_automatic() {
    use stokesforge_plot::TickNotation;
    let svg = export(|panel| panel.top.tick_label_notation = TickNotation::Scientific);
    let top = top_texts(&svg);
    assert!(
        top.iter().any(|t| t.contains("×10")),
        "the top is in ×10ⁿ: {top:?}"
    );
    let bottom = bottom_texts(&svg);
    assert!(
        bottom.iter().all(|t| !t.contains('×')),
        "the bottom is untouched: {bottom:?}"
    );
}

/// #689: the reverse: bottom Scientific (and a factor), top Automatic: the top
/// numbers are exactly what they are without those settings. Witness: the
/// derived axis reading the bottom's notation or factor.
#[test]
fn the_derived_top_ignores_the_bottom_notation_and_factor() {
    use stokesforge_plot::TickNotation;
    let plain = export(|_| {});
    let set = export(|panel| {
        panel.bottom.tick_label_notation = TickNotation::Scientific;
        panel.bottom.tick_label_digits = 4;
        panel.bottom.tick_label_factor = 1000.0;
    });
    let top = top_texts(&set);
    assert!(top.iter().all(|t| !t.contains('×')), "{top:?}");
    assert_eq!(top, top_texts(&plain));
}
