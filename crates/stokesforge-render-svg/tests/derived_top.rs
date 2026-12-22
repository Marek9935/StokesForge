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
