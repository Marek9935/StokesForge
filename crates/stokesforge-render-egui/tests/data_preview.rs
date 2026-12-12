//! The data an extension previews is drawn in the graph and nowhere else
//! (#617): `GraphView::set_data_preview` replaces the snapshot's tree for the
//! layout and the paint, and its generation, never the feathering, rebuilds
//! the figure.

use egui::{Pos2, Rect};
use stokesforge_core::column::{Column, ColumnMeta, ColumnType, ValueBlock};
use stokesforge_core::preview::{PreviewEntry, PreviewSet};
use stokesforge_core::{NodeId, Project};
use stokesforge_plot::{LineSpec, PanelSpec, PlotSpec, SeriesSpec};
use stokesforge_render_egui::{font_definitions, GraphView};
use stokesforge_session::{Session, Snapshot};

fn numeric(values: &[f64]) -> Column {
    Column::from_block(
        ColumnType::Numeric,
        ValueBlock::Float(values.to_vec()),
        ColumnMeta::default(),
    )
    .expect("column")
}

fn fixture() -> (Session, NodeId, NodeId) {
    let mut project = Project::new("Preview").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("sheet");
    let xs: Vec<f64> = (0..32).map(f64::from).collect();
    let ys: Vec<f64> = xs.iter().map(|x| x * 1.5).collect();
    let x = project
        .add_column(sheet, None, Some("X"), numeric(&xs))
        .expect("X");
    let y = project
        .add_column(sheet, None, Some("Y"), numeric(&ys))
        .expect("Y");
    let mut panel = PanelSpec::at(0, 0);
    let mut series = SeriesSpec::new_xy(x, y);
    series.line = LineSpec::from_palette(0);
    panel.series.push(series);
    let graph = project
        .add_graph(root, None, PlotSpec::empty("Preview").with_panels(panel))
        .expect("graph");
    (Session::spawn(project, None).expect("session"), graph, y)
}

fn paint(
    context: &egui::Context,
    view: &mut GraphView,
    snapshot: &Snapshot,
    graph: NodeId,
) -> bool {
    let rect = Rect::from_min_size(Pos2::new(10.0, 20.0), egui::vec2(600.0, 400.0));
    let mut from_cache = false;
    let mut output = context.run_ui(egui::RawInput::default(), |ui| {
        from_cache = view.paint(ui, rect, snapshot, graph).expect("painting");
    });
    output.textures_delta.clear();
    from_cache
}

fn previewed(
    snapshot: &Snapshot,
    column: NodeId,
    values: Vec<f64>,
) -> std::sync::Arc<stokesforge_core::Tree> {
    let version = snapshot
        .tree
        .node(column)
        .and_then(|node| node.as_column())
        .map(Column::version)
        .expect("column");
    let mut set = PreviewSet::new();
    set.insert(
        column,
        PreviewEntry {
            epoch: snapshot.epoch,
            base_version: version,
            values: std::sync::Arc::new(values),
            stamp: 1,
        },
    );
    std::sync::Arc::new(
        snapshot
            .tree
            .previewed(&set, snapshot.epoch)
            .expect("a preview"),
    )
}

#[test]
fn a_previewed_tree_is_drawn_and_a_new_generation_rebuilds_it() {
    let (session, graph, y) = fixture();
    let snapshot = session.handle().snapshot().expect("snapshot");
    let context = egui::Context::default();
    context.set_fonts(font_definitions());
    let mut view = GraphView::new();
    paint(&context, &mut view, &snapshot, graph);
    let plain = view.last_drawn().expect("drawn").panels[0].y_range;

    // Another curve, 100 times higher: the axis follows it.
    let high = previewed(
        &snapshot,
        y,
        (0..32).map(|i| f64::from(i) * 150.0).collect(),
    );
    view.set_data_preview(1, Some(high.clone()));
    assert!(!paint(&context, &mut view, &snapshot, graph), "rebuilt");
    let drawn = view.last_drawn().expect("drawn").panels[0].y_range;
    assert!(
        drawn.1 > plain.1 * 10.0,
        "the preview is drawn: {drawn:?} vs {plain:?}"
    );

    // The same generation rebuilds nothing; a new one does.
    view.set_data_preview(1, Some(high.clone()));
    assert!(
        paint(&context, &mut view, &snapshot, graph),
        "same generation"
    );
    view.set_data_preview(2, Some(high));
    assert!(
        !paint(&context, &mut view, &snapshot, graph),
        "new generation"
    );

    // Removed: the snapshot's own tree is drawn again.
    view.set_data_preview(3, None);
    assert!(!paint(&context, &mut view, &snapshot, graph));
    assert_eq!(view.last_drawn().expect("drawn").panels[0].y_range, plain);
}
