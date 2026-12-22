//! #690: symbols outside a hand-set range are left out of the export, not
//! piled up on the edge of the plot area.

use stokesforge_core::column::{Column, ColumnMeta, ColumnType, ValueBlock};
use stokesforge_core::resolve::resolve_spec;
use stokesforge_core::{NodeId, Project};
use stokesforge_plot::{AxisScale, PanelSpec, PlotSpec, PlotType, SeriesSpec};
use stokesforge_render::TextMeasurer;
use stokesforge_render_svg::render_to_string;

const FRACTIONS: [f64; 6] = [0.1, 0.3, 0.5, 0.7, 0.9, 0.95];

fn export(to: Option<f64>) -> String {
    let mut project = Project::new("Clip").expect("project");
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
    let x = add_column("X", (0..FRACTIONS.len()).map(|i| i as f64).collect());
    let y = add_column("Y", FRACTIONS.to_vec());
    let mut series = SeriesSpec::new_xy(x, y);
    series.plot_type = PlotType::Scatter;
    series.show_in_legend = false;
    let mut panel = PanelSpec::at(0, 0);
    panel.series.push(series);
    panel.left.scale = AxisScale::Probability;
    if let Some(to) = to {
        panel.left.auto_range = false;
        panel.left.range_min = Some(0.05);
        panel.left.range_max = Some(to);
    }
    let spec = PlotSpec::empty("").with_panels(panel);
    let plot = resolve_spec(project.tree(), &spec);
    render_to_string(&plot, (480, 360), &TextMeasurer::default()).expect("export")
}

/// Witness: painting the mapped points unfiltered in
/// `stokesforge_render::pipeline::paint_series`.
#[test]
fn the_export_draws_only_the_symbols_inside_a_probability_range() {
    let all = export(None).matches("<circle").count();
    assert!(all > 0 && all.is_multiple_of(FRACTIONS.len()), "{all}");
    let per_point = all / FRACTIONS.len();
    // 0.1, 0.3, 0.5 and 0.7 are at most 0.8.
    assert_eq!(export(Some(0.8)).matches("<circle").count(), 4 * per_point);
}
