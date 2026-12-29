//! #529: `freeze_auto_ranges` writes the ranges a graph is drawn with into the
//! axes still on Auto. It draws (the overlay alignment needs the tick count).

use stokesforge_core::column::{Column, ColumnMeta, ColumnType, ValueBlock};
use stokesforge_core::resolve::resolve_spec;
use stokesforge_core::{NodeId, Project, Tree};
use stokesforge_plot::{OverlaySpec, PanelSpec, Panels, PlotSpec, SeriesSpec};
use stokesforge_render::{AutoMargins, FigureTexts, FontChoice, TextMeasurer};
use stokesforge_render_svg::{freeze_auto_ranges, render_to_string_with_geometry_and_texts};

fn project_with(columns: &[(&str, Vec<f64>)]) -> (Project, Vec<NodeId>) {
    let mut project = Project::new("Freeze").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("worksheet");
    let ids = columns
        .iter()
        .map(|(name, values)| {
            let column = Column::from_block(
                ColumnType::Numeric,
                ValueBlock::Float(values.clone()),
                ColumnMeta::default(),
            )
            .expect("column");
            project
                .add_column(sheet, None, Some(name), column)
                .expect("column")
        })
        .collect();
    (project, ids)
}

fn freeze(tree: &Tree, spec: &mut PlotSpec, margins: AutoMargins) -> bool {
    freeze_auto_ranges(
        tree,
        spec,
        margins,
        &TextMeasurer::default(),
        &FontChoice::default(),
    )
    .expect("freeze")
}

/// The ranges `spec` is drawn with: `(x, y)` of each layer.
fn drawn(tree: &Tree, spec: &PlotSpec, margins: AutoMargins) -> Vec<((f64, f64), (f64, f64))> {
    let measurer = TextMeasurer::default();
    let size = stokesforge_render_svg::figure_size(spec, &measurer, &FontChoice::default());
    let plot = resolve_spec(tree, spec);
    let texts = FigureTexts::default().with_margins(margins);
    let (_, geometry) =
        render_to_string_with_geometry_and_texts(&plot, size, &measurer, &texts).expect("draw");
    geometry
        .panels
        .iter()
        .map(|p| (p.x_range, p.y_range))
        .collect()
}

fn bounds(axis: &stokesforge_plot::AxisSpec) -> (f64, f64) {
    (axis.range_min.expect("From"), axis.range_max.expect("To"))
}

const TOP_10: AutoMargins = AutoMargins {
    left: 0.0,
    right: 0.0,
    bottom: 1.0,
    top: 10.0,
};

/// A layer with its own top X freezes its own tight range (#529, form 529-5:
/// no alignment on the covered layer's ticks). The frozen bounds are the
/// drawn ones. Redrawn from the written ranges, the figure is the same.
#[test]
fn an_overlay_with_its_own_top_x_freezes_its_own_tight_range() {
    let (project, ids) = project_with(&[
        ("X", vec![0.0, 1.0, 2.0]),
        ("Y", vec![10.0, 20.0, 30.0]),
        ("X2", vec![401.0, 600.0, 803.0]),
        ("Y2", vec![0.0, 0.5, 1.0]),
    ]);
    let mut base = PanelSpec::at(0, 0);
    base.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
    let mut top = PanelSpec::overlay_on(&base, OverlaySpec::SECOND_AXES);
    top.series.push(SeriesSpec::new_xy(ids[2], ids[3]));
    let mut spec = PlotSpec::empty("").with_panels(Panels::new(vec![base, top]));

    let before = drawn(project.tree(), &spec, TOP_10);
    assert!(freeze(project.tree(), &mut spec, TOP_10));
    let layer = &spec.panels[1];
    assert!(!layer.bottom.auto_range && !layer.left.auto_range);
    assert_eq!(bounds(&layer.bottom), before[1].0, "x of the overlay");
    assert_eq!(bounds(&layer.left), before[1].1, "y of the overlay");
    assert_eq!(bounds(&spec.panels[0].bottom), before[0].0);
    // The written spec draws the same figure.
    assert_eq!(drawn(project.tree(), &spec, TOP_10), before);
    // The range is the layer's own extent (no horizontal margin here), not
    // widened to the covered layer's tick grid (0..2).
    assert_eq!(bounds(&layer.bottom), (401.0, 803.0));
}

/// A layer without data keeps Auto (no `0..1` written), and the axes of the
/// layer that has some are frozen; a second call has nothing to do.
#[test]
fn an_axis_without_data_stays_auto() {
    let (project, ids) = project_with(&[("X", vec![1.0, 2.0, 3.0]), ("Y", vec![4.0, 5.0, 6.0])]);
    let mut base = PanelSpec::at(0, 0);
    base.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
    let empty = PanelSpec::at(0, 1);
    let mut spec = PlotSpec::empty("").with_panels(Panels::new(vec![base, empty]));
    assert!(freeze(project.tree(), &mut spec, TOP_10));
    assert!(spec.panels[1].bottom.auto_range && spec.panels[1].left.auto_range);
    assert!(!spec.panels[0].bottom.auto_range);
    assert!(!freeze(project.tree(), &mut spec, TOP_10), "nothing left");
}

/// The direction is kept: an inverted axis is written in display order, so
/// the drawing does not flip twice.
#[test]
fn an_inverted_axis_keeps_its_direction() {
    let (project, ids) = project_with(&[("X", vec![1.0, 2.0, 3.0]), ("Y", vec![4.0, 5.0, 6.0])]);
    let mut panel = PanelSpec::at(0, 0);
    panel.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
    panel.bottom.inverted = true;
    let mut spec = PlotSpec::empty("").with_panels(Panels::new(vec![panel]));
    let before = drawn(project.tree(), &spec, TOP_10);
    assert!(freeze(project.tree(), &mut spec, TOP_10));
    let bottom = &spec.panels[0].bottom;
    assert!(bottom.inverted && !bottom.auto_range);
    let (from, to) = bounds(bottom);
    assert!(from > to, "display order: {from} {to}");
    assert_eq!(drawn(project.tree(), &spec, TOP_10), before);
}

/// Base curve X 0..2 (Y 10..30), a curve X 0..8 (Y 40..90) on a layer over it.
fn base_and_layer(overlay: OverlaySpec, with_base_curve: bool) -> (Project, PlotSpec) {
    let (project, ids) = project_with(&[
        ("X", vec![0.0, 1.0, 2.0]),
        ("Y", vec![10.0, 20.0, 30.0]),
        ("X2", vec![0.0, 4.0, 8.0]),
        ("Y2", vec![40.0, 50.0, 90.0]),
    ]);
    let mut base = PanelSpec::at(0, 0);
    if with_base_curve {
        base.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
    }
    let mut layer = PanelSpec::overlay_on(&base, overlay);
    layer.series.push(SeriesSpec::new_xy(ids[2], ids[3]));
    let spec = PlotSpec::empty("").with_panels(Panels::new(vec![base, layer]));
    (project, spec)
}

const NONE: AutoMargins = AutoMargins {
    left: 0.0,
    right: 0.0,
    bottom: 0.0,
    top: 0.0,
};

/// #769: an axis shared by a layer and the layers over it frames the curves of
/// all of them, drawn and frozen; an axis of the layer's own does not count.
#[test]
fn a_shared_axis_frames_the_curves_of_every_layer_on_it() {
    let right = OverlaySpec::new(false, true);
    for with_base_curve in [true, false] {
        let (project, mut spec) = base_and_layer(right, with_base_curve);
        let shown = drawn(project.tree(), &spec, NONE);
        assert_eq!(shown[0].0, (0.0, 8.0), "base curve: {with_base_curve}");
        assert_eq!(shown[1].0, (0.0, 8.0));
        assert!(freeze(project.tree(), &mut spec, NONE));
        assert_eq!(bounds(&spec.panels[0].bottom), (0.0, 8.0));
        // The right axis keeps its own data.
        assert_eq!(bounds(&spec.panels[1].left), (40.0, 90.0));
    }
    // A Top X layer following Y: Y covers both, X does not.
    let (project, mut spec) = base_and_layer(OverlaySpec::new(true, false), true);
    assert!(freeze(project.tree(), &mut spec, NONE));
    assert_eq!(bounds(&spec.panels[0].left), (10.0, 90.0));
    assert_eq!(bounds(&spec.panels[0].bottom), (0.0, 2.0));
    // Both axes of its own: the covered layer is framed on its curve alone.
    let (project, spec) = base_and_layer(OverlaySpec::SECOND_AXES, true);
    assert_eq!(
        drawn(project.tree(), &spec, NONE)[0],
        ((0.0, 2.0), (10.0, 30.0))
    );
}

/// #769: a hidden curve of the layer over does not count, and a written range
/// is untouched.
#[test]
fn a_hidden_curve_or_a_written_range_leaves_the_shared_axis_alone() {
    let (project, mut spec) = base_and_layer(OverlaySpec::new(false, true), true);
    let hide = |spec: &mut PlotSpec, hidden: bool| {
        spec.panels.get_mut(1).expect("layer").series[0].visible = !hidden;
    };
    hide(&mut spec, true);
    assert_eq!(drawn(project.tree(), &spec, NONE)[0].0, (0.0, 2.0));
    hide(&mut spec, false);
    let bottom = &mut spec.panels.get_mut(0).expect("base").bottom;
    (bottom.auto_range, bottom.range_min, bottom.range_max) = (false, Some(1.0), Some(3.0));
    assert!(freeze(project.tree(), &mut spec, NONE));
    assert_eq!(bounds(&spec.panels[0].bottom), (1.0, 3.0));
}

/// #754, #769: the hidden axis of a right axis layer, on Auto, is frozen on
/// its own data like a shown one. Witness: hidden axes skipped by
/// `freeze_auto_ranges`.
#[test]
fn a_hidden_right_layer_axis_is_frozen_on_its_own_data() {
    let (project, ids) = project_with(&[
        ("X", vec![0.0, 1.0, 2.0]),
        ("Y", vec![0.0, 5.0, 10.0]),
        ("Y2", vec![0.0, 2500.0, 5000.0]),
    ]);
    let mut base = PanelSpec::at(0, 0);
    base.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
    let mut layer = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
    layer.series.push(SeriesSpec::new_xy(ids[0], ids[2]));
    layer.left.visible = false;
    let mut spec = PlotSpec::empty("").with_panels(Panels::new(vec![base, layer]));
    assert!(freeze(project.tree(), &mut spec, TOP_10));
    let right = &spec.panels[1].left;
    assert!(!right.auto_range);
    let (from, to) = bounds(right);
    assert!(from <= 0.0 && to >= 5000.0, "{from} {to}");
}
