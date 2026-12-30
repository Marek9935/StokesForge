//! Overlaid layers (#167) seen in the export: the second layer carries its
//! X axis at the top and its Y axis on the right, with their own ticks.

use stokesforge_core::column::{Column, ColumnMeta, ColumnType, ValueBlock};
use stokesforge_core::resolve::resolve_spec;
use stokesforge_core::{NodeId, Project};
use stokesforge_plot::{
    ColorBarPosition, ColorBarSegment, ColorBarSpec, FreeFrame, LayerPlacement, OverlaySpec,
    PanelSpec, Panels, PlotSpec, SeriesSpec, TextTarget,
};
use stokesforge_render::{DrawnPlot, DrawnText, TextMeasurer};
use stokesforge_render_svg::{
    figure_size, render_to_string, render_to_string_with_geometry, FontChoice,
};

fn export(overlay: Option<OverlaySpec>) -> String {
    export_with(overlay, |_| {})
}

/// Like [`export`], with a hook on the overlaid layer before it is drawn.
fn export_with(overlay: Option<OverlaySpec>, tune: impl Fn(&mut PanelSpec)) -> String {
    let mut project = Project::new("Layers").expect("project");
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
    let x = add_column("X", vec![0.0, 1.0, 2.0]);
    let y = add_column("Y", vec![10.0, 20.0, 30.0]);
    let x2 = add_column("X2", vec![400.0, 600.0, 800.0]);
    let y2 = add_column("Y2", vec![0.0, 0.5, 1.0]);
    let mut base = PanelSpec::at(0, 0);
    base.series.push(SeriesSpec::new_xy(x, y));
    let mut panels = vec![base.clone()];
    if let Some(overlay) = overlay {
        let mut top = PanelSpec::overlay_on(&base, overlay);
        top.series.push(SeriesSpec::new_xy(x2, y2));
        tune(&mut top);
        panels.push(top);
    } else {
        tune(&mut panels[0]);
    }
    let spec = PlotSpec::empty("").with_panels(Panels::new(panels));
    let plot = resolve_spec(project.tree(), &spec);
    let svg = render_to_string(&plot, (480, 360), &TextMeasurer::default()).expect("export");
    if let Some(dir) = std::env::var_os("STOKESFORGE_DUMP") {
        let name = if overlay.is_some() { "layers" } else { "base" };
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}.svg")), &svg).ok();
    }
    svg
}

/// The 400…800 ticks (written without decimals, #175) of the overlaid layer
/// exist only in the export that contains it: witness without a layer.
#[test]
fn the_overlaid_layer_plots_its_ticks_at_the_top() {
    let without = export(None);
    assert!(!without.contains("\n800\n"), "witness: no 800 tick");
    let with = export(Some(OverlaySpec::new(true, true)));
    assert!(with.contains("\n800\n"), "X2 tick missing: {with}");
}

/// #396: each axis of an overlaid layer keeps its own colors, the top axis
/// those of the layer's X axis (`bottom`) and the right axis those of its Y
/// axis (`left`); the right axis no longer borrows the top one's.
#[test]
fn each_axis_of_an_overlaid_layer_keeps_its_own_colors() {
    let tuned = |bottom: &str, left: &str| {
        export_with(Some(OverlaySpec::new(true, true)), |layer| {
            layer.bottom.tick_color = bottom.to_owned();
            layer.left.tick_color = left.to_owned();
        })
    };
    let svg = tuned("#ff0000", "#00aa00");
    // The green ink exists only because the right axis reads `left`; the
    // single-axis exports below tie each ink to its own field.
    let (red, green) = ("fill=\"#FF0000\"", "fill=\"#00AA00\"");
    assert!(svg.contains(red), "top axis ink missing: {svg}");
    assert!(svg.contains(green), "right axis ink missing: {svg}");
    let only_x = export_with(Some(OverlaySpec::new(true, false)), |layer| {
        layer.bottom.tick_color = "#ff0000".to_owned();
        layer.left.tick_color = "#00aa00".to_owned();
    });
    assert!(only_x.contains(red) && !only_x.contains(green));
    let only_y = export_with(Some(OverlaySpec::new(false, true)), |layer| {
        layer.bottom.tick_color = "#ff0000".to_owned();
        layer.left.tick_color = "#00aa00".to_owned();
    });
    assert!(only_y.contains(green) && !only_y.contains(red));
}

/// #166: a "row" series is plotted against the columns' x' — the
/// X axis ticks cover the instants (0…240), not the indices.
#[test]
fn a_row_series_is_plotted_against_the_x_primes() {
    let mut project = Project::new("Kinetics").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("worksheet");
    let mut anchor = None;
    for (time, value) in [(0.0, 1.0), (120.0, 2.0), (240.0, 3.0)] {
        let id = project
            .add_column(sheet, None, None, Column::from_f64(&[value, value * 2.0]))
            .expect("column");
        let mut meta = project
            .tree()
            .node(id)
            .unwrap()
            .as_column()
            .unwrap()
            .meta()
            .clone();
        meta.x_prime = Some(time);
        project.set_column_meta(id, meta).expect("x'");
        anchor.get_or_insert(id);
    }
    let mut series = SeriesSpec::new(anchor.unwrap());
    series.row = Some(1);
    let mut panel = PanelSpec::at(0, 0);
    panel.series.push(series);
    let spec = PlotSpec::empty("").with_panels(Panels::new(vec![panel]));
    let plot = resolve_spec(project.tree(), &spec);
    let svg = render_to_string(&plot, (480, 360), &TextMeasurer::default()).expect("export");
    assert!(svg.contains("\n200\n"), "x' tick missing: {svg}");
    assert!(
        svg.contains("<polyline") || svg.contains("<path"),
        "curve missing"
    );
}

/// The plotted axes meet at the corners: Plotters leaves them one pixel
/// apart, the pipeline fills that empty corner.
#[test]
fn the_axes_meet_at_the_corners() {
    let corners = |svg: &str| {
        svg.lines()
            .filter(|l| l.contains("<polyline"))
            .filter_map(|l| l.split("points=\"").nth(1))
            .filter(|p| {
                let n: Vec<f64> = p
                    .split([',', ' ', '"'])
                    .filter_map(|v| v.parse().ok())
                    .collect();
                n.len() == 6
                    && (n[0] - n[2]).abs() == 1.0
                    && n[1] == n[3]
                    && n[2] == n[4]
                    && (n[3] - n[5]).abs() == 1.0
            })
            .count()
    };
    assert_eq!(corners(&export(None)), 1, "bottom-left only");
    let with = export(Some(OverlaySpec::new(true, true)));
    assert_eq!(corners(&with), 4);
}

/// #168: three overlaid layers, axes stacked outward. Returns
/// the figure's export.
fn export_three() -> String {
    let mut project = Project::new("Layers").expect("project");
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
    let datasets = [
        ("X", vec![0.0, 1.0, 2.0]),
        ("Y", vec![10.0, 20.0, 30.0]),
        ("X2", vec![400.0, 600.0, 800.0]),
        ("Y2", vec![0.0, 0.5, 1.0]),
        ("X3", vec![4000.0, 6000.0, 8000.0]),
        ("Y3", vec![100.0, 200.0, 300.0]),
        ("X4", vec![40000.0, 60000.0, 80000.0]),
        ("Y4", vec![1000.0, 2000.0, 3000.0]),
    ];
    let ids: Vec<NodeId> = datasets
        .into_iter()
        .map(|(name, values)| add_column(name, values))
        .collect();
    let mut base = PanelSpec::at(0, 0);
    base.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
    let mut panels = vec![base.clone()];
    for rank in 1..4 {
        let mut layer = PanelSpec::overlay_on(&base, OverlaySpec::SECOND_AXES);
        layer
            .series
            .push(SeriesSpec::new_xy(ids[2 * rank], ids[2 * rank + 1]));
        panels.push(layer);
    }
    let spec = PlotSpec::empty("").with_panels(Panels::new(panels));
    let plot = resolve_spec(project.tree(), &spec);
    let svg = render_to_string(&plot, (480, 360), &TextMeasurer::default()).expect("export");
    if let Some(dir) = std::env::var_os("STOKESFORGE_DUMP") {
        std::fs::write(std::path::Path::new(&dir).join("three.svg"), &svg).ok();
    }
    svg
}

#[test]
fn the_ticks_of_overlaid_layers_stack_up() {
    let svg = export_three();
    for tick in ["\n800\n", "\n8000\n", "\n80000\n", "\n3000\n"] {
        assert!(svg.contains(tick), "{tick:?} missing: {svg}");
    }
    // The axes are 231 px long here: the density rule (#397) keeps a tick
    // every 100, 1000, 10000 rather than every 50. The X3 and X4 ticks are
    // above those of X2 (smaller y).
    let ordinate = |text: &str| -> f64 {
        let end = svg.find(&format!("\n{text}\n")).expect("tick");
        let tag = &svg[svg[..end].rfind("<text").expect("tag")..end];
        let y = tag.split("y=\"").nth(1).expect("y");
        y.split('"').next().unwrap().parse().expect("number")
    };
    assert!(ordinate("8000") < ordinate("800"));
    assert!(ordinate("80000") < ordinate("8000"));
}

/// #769: four right axis layers in one cell are all drawn, each in its own band
/// with its numbers, the first declared against the plot area.
#[test]
fn four_right_axis_layers_are_each_drawn_in_their_own_band() {
    let mut project = Project::new("Layers").expect("project");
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
    let x = add_column("X", vec![0.0, 1.0, 2.0]);
    let y = add_column("Y", vec![10.0, 20.0, 30.0]);
    // One decade each, so that the numbers of an axis are its own.
    let right: Vec<NodeId> = [("A", 100.0), ("B", 1000.0), ("C", 10000.0), ("D", 100000.0)]
        .into_iter()
        .map(|(name, unit)| add_column(name, vec![unit, 2.0 * unit, 3.0 * unit]))
        .collect();
    let mut base = PanelSpec::at(0, 0);
    base.series.push(SeriesSpec::new_xy(x, y));
    let mut panels = vec![base.clone()];
    for column in right {
        let mut layer = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
        layer.series.push(SeriesSpec::new_xy(x, column));
        panels.push(layer);
    }
    let spec = PlotSpec::empty("").with_panels(Panels::new(panels));
    let plot = resolve_spec(project.tree(), &spec);
    let svg = render_to_string(&plot, (640, 360), &TextMeasurer::default()).expect("export");
    let abscissa = |text: &str| -> f64 {
        let end = svg
            .find(&format!("\n{text}\n"))
            .unwrap_or_else(|| panic!("{text} missing: {svg}"));
        let tag = &svg[svg[..end].rfind("<text").expect("tag")..end];
        let x = tag.split("x=\"").nth(1).expect("x");
        x.split('"').next().unwrap().parse().expect("number")
    };
    let places = ["200", "2000", "20000", "200000"].map(abscissa);
    assert!(
        places.windows(2).all(|pair| pair[0] + 10.0 < pair[1]),
        "{places:?}"
    );
}

/// #769: a graph saved with a right axis inside its layer reads as a right
/// axis layer. The numbers are those the older drawing gave this data (left Y
/// 10..30, right Y 0..1 on one scale of the layer): same plot area, same range
/// on the right, hence every curve at the same height.
#[test]
fn a_right_axis_layer_draws_as_the_right_axis_inside_the_layer_did() {
    let mut project = Project::new("Layers").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("worksheet");
    let mut add = |values: Vec<f64>| -> NodeId {
        let column = Column::from_block(
            ColumnType::Numeric,
            ValueBlock::Float(values),
            ColumnMeta::default(),
        )
        .expect("column");
        project
            .add_column(sheet, None, None, column)
            .expect("column")
    };
    let x = add(vec![0.0, 1.0, 2.0]);
    let y = add(vec![10.0, 20.0, 30.0]);
    let y2 = add(vec![0.0, 0.25, 1.0]);
    let mut base = PanelSpec::at(0, 0);
    base.series.push(SeriesSpec::new_xy(x, y));
    let mut layer = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
    layer.series.push(SeriesSpec::new_xy(x, y2));
    let spec = PlotSpec::empty("").with_panels(Panels::new(vec![base, layer]));
    let plot = resolve_spec(project.tree(), &spec);
    let (_, drawn) =
        render_to_string_with_geometry(&plot, (480, 360), &TextMeasurer::default()).expect("drawn");

    let near =
        |(a, b): (f64, f64), (c, d): (f64, f64)| (a - c).abs() < 1e-9 && (b - d).abs() < 1e-9;
    for panel in &drawn.panels {
        assert_eq!(panel.pixel_origin, (76, 12));
        assert_eq!(panel.pixel_size, (328, 284));
        assert!(near(panel.x_range, (0.0, 2.0)), "{:?}", panel.x_range);
    }
    let y_ranges: Vec<_> = drawn.panels.iter().map(|p| p.y_range).collect();
    assert!(near(y_ranges[0], (9.8, 31.0)), "{y_ranges:?}");
    assert!(near(y_ranges[1], (-0.01, 1.05)), "{y_ranges:?}");
}

/// #754, #769: a hidden right axis leaves no room, so the right Y of the next
/// layer stacks against the frame. Witness: the band of a layer reserved
/// whatever `left.visible`.
#[test]
fn a_hidden_right_axis_leaves_no_room_beside_the_next_right_axis() {
    let mut project = Project::new("Layers").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("worksheet");
    let x = project
        .add_column(sheet, None, Some("X"), Column::from_f64(&[0.0, 1.0, 2.0]))
        .expect("column");
    let y = project
        .add_column(sheet, None, Some("Y"), Column::from_f64(&[1.0, 2.0, 3.0]))
        .expect("column");
    let mut base = PanelSpec::at(0, 0);
    base.series.push(SeriesSpec::new_xy(x, y));
    let mut first = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
    first.series.push(SeriesSpec::new_xy(x, y));
    first.left.visible = false;
    let mut second = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
    second.series.push(SeriesSpec::new_xy(x, y));
    let spec = PlotSpec::empty("").with_panels(Panels::new(vec![base, first, second]));
    let plot = resolve_spec(project.tree(), &spec);
    let (_, drawn) = stokesforge_render_svg::render_to_string_with_geometry_and_texts(
        &plot,
        (480, 360),
        &TextMeasurer::default(),
        &Default::default(),
    )
    .expect("export");
    assert_eq!(drawn.panels[1].axis_areas.right.size, 0);
    assert!(drawn.panels[2].axis_areas.right.size > 0);
    assert_eq!(drawn.panels[2].axis_areas.right.offset, 0);
}

/// A two-point stroke of the export, `(x0, y0, x1, y1)`.
type Segment = (i32, i32, i32, i32);

fn segments(svg: &str) -> Vec<Segment> {
    svg.lines()
        .filter(|line| line.starts_with("<polyline"))
        .filter_map(|line| {
            let points = line.split("points=\"").nth(1)?.split('"').next()?;
            let n: Vec<i32> = points
                .split([' ', ','])
                .filter_map(|v| v.parse().ok())
                .collect();
            (n.len() == 4).then(|| (n[0], n[1], n[2], n[3]))
        })
        .collect()
}

/// The written numbers of the export with their anchor point.
fn numbers(svg: &str) -> Vec<(i32, i32)> {
    let lines: Vec<&str> = svg.lines().collect();
    lines
        .windows(2)
        .filter(|w| w[0].starts_with("<text") && w[1].trim().parse::<f64>().is_ok())
        .map(|w| {
            let attribute = |name: &str| -> i32 {
                let value = w[0].split(name).nth(1).expect("attribute");
                value.split('"').next().unwrap().parse().expect("number")
            };
            (attribute(" x=\""), attribute(" y=\""))
        })
        .collect()
}

/// Lines of the right axes, left to right, and of the top axes, top to bottom
/// (first is the outermost).
fn right_lines(svg: &str) -> Vec<i32> {
    let mut xs: Vec<i32> = segments(svg)
        .into_iter()
        .filter(|(x0, y0, x1, y1)| x0 == x1 && (y1 - y0).abs() > 100 && *x0 > 240)
        .map(|s| s.0)
        .collect();
    xs.sort_unstable();
    xs.dedup();
    xs
}

fn top_lines(svg: &str) -> Vec<i32> {
    let mut ys: Vec<i32> = segments(svg)
        .into_iter()
        .filter(|(x0, y0, x1, y1)| y0 == y1 && (x1 - x0).abs() > 100 && *y0 < 180)
        .map(|s| s.1)
        .collect();
    ys.sort_unstable();
    ys.dedup();
    ys
}

/// Tick marks touching the line `x`: `(height, signed length)`, positive
/// outward (Plotters and the pipeline write the two ends in either order).
fn right_marks(svg: &str, x: i32) -> Vec<(i32, i32)> {
    segments(svg)
        .into_iter()
        .filter(|(x0, y0, x1, y1)| y0 == y1 && (*x0 == x || *x1 == x) && (x1 - x0).abs() <= 10)
        .map(|(x0, y0, x1, _)| (y0, x0 + x1 - 2 * x))
        .collect()
}

/// Same for the line `y` of a top axis: `(abscissa, signed length)`.
fn top_marks(svg: &str, y: i32) -> Vec<(i32, i32)> {
    segments(svg)
        .into_iter()
        .filter(|(x0, y0, x1, y1)| x0 == x1 && (*y0 == y || *y1 == y) && (y1 - y0).abs() <= 10)
        .map(|(x0, y0, _, y1)| (x0, 2 * y - y0 - y1))
        .collect()
}

fn majors(marks: &[(i32, i32)]) -> Vec<i32> {
    let mut at: Vec<i32> = marks
        .iter()
        .filter(|m| m.1.abs() == 5)
        .map(|m| m.0)
        .collect();
    at.sort_unstable();
    at
}

fn right_numbers(svg: &str, line: i32) -> Vec<(i32, i32)> {
    numbers(svg).into_iter().filter(|n| n.0 > line).collect()
}

fn top_numbers(svg: &str, line: i32) -> Vec<(i32, i32)> {
    numbers(svg).into_iter().filter(|n| n.1 < line).collect()
}

fn sorted(mut v: Vec<i32>) -> Vec<i32> {
    v.sort_unstable();
    v
}

/// #763: the right Y and the top X of an overlaid layer have their tick marks
/// on their own line, at the places of their numbers, which keep the gap of a
/// left axis.
#[test]
fn an_overlaid_layers_axes_have_their_marks_and_the_gap_of_a_left_axis() {
    let svg = export(Some(OverlaySpec::new(true, true)));
    let (right, top) = (right_lines(&svg)[0], top_lines(&svg)[0]);
    let left_line = segments(&svg)
        .into_iter()
        .filter(|(x0, y0, x1, y1)| x0 == x1 && (y1 - y0).abs() > 100 && *x0 < 240)
        .map(|s| s.0)
        .next()
        .expect("left line");
    // The left axis of the covered layer is the reference: text to line.
    let left_gap = numbers(&svg)
        .into_iter()
        .find(|n| n.0 < left_line)
        .map(|n| left_line - n.0)
        .expect("left number");

    let heights = majors(&right_marks(&svg, right));
    let values = right_numbers(&svg, right);
    assert!(!heights.is_empty(), "right marks missing: {svg}");
    assert_eq!(heights, sorted(values.iter().map(|n| n.1).collect()));
    assert!(values.iter().all(|n| n.0 - right >= left_gap), "{values:?}");
    assert!(right_marks(&svg, right).iter().all(|m| m.1 > 0), "outward");

    let abscissas = majors(&top_marks(&svg, top));
    let values = top_numbers(&svg, top);
    assert!(!abscissas.is_empty(), "top marks missing: {svg}");
    assert_eq!(abscissas, sorted(values.iter().map(|n| n.0).collect()));
    assert!(values.iter().all(|n| top - n.1 >= left_gap), "{values:?}");
}

/// #763: stacked layers have their marks on their own line.
#[test]
fn stacked_overlaid_axes_each_have_their_marks() {
    let svg = export_three();
    let (rights, tops) = (right_lines(&svg), top_lines(&svg));
    assert_eq!((rights.len(), tops.len()), (3, 3), "{rights:?} {tops:?}");
    // Major (5 px, Plotters') and minor (3 px, the pipeline's) marks alike.
    let both = |marks: Vec<(i32, i32)>| {
        [5, 3]
            .into_iter()
            .all(|len| marks.iter().any(|m| m.1.abs() == len))
    };
    for x in rights {
        assert!(both(right_marks(&svg, x)), "right at {x}");
    }
    for y in tops {
        assert!(both(top_marks(&svg, y)), "top at {y}");
    }
}

/// #763: every tick setting of the axis page works on an overlaid axis as on an
/// ordinary one (the right Y reads `left`, the top X reads `bottom`).
#[test]
fn the_tick_settings_act_on_an_overlaid_layers_axes() {
    use stokesforge_plot::{AxisSpec, TickDirection};
    let tuned = |rule: fn(&mut AxisSpec)| {
        export_with(Some(OverlaySpec::new(true, true)), |layer| {
            rule(&mut layer.bottom);
            rule(&mut layer.left);
        })
    };
    // Per side: marks and numbers.
    let sides = |svg: &str| {
        let (right, top) = (right_lines(svg)[0], top_lines(svg)[0]);
        [
            (right_marks(svg, right), right_numbers(svg, right)),
            (top_marks(svg, top), top_numbers(svg, top)),
        ]
    };
    let plain = sides(&tuned(|_| {}));
    let count = |marks: &[(i32, i32)], len: i32| marks.iter().filter(|m| m.1.abs() == len).count();
    for (marks, values) in &plain {
        assert!(count(marks, 5) > 0 && count(marks, 3) > 0 && !values.is_empty());
    }

    for (side, (marks, values)) in sides(&tuned(|a| a.ticks = false)).iter().enumerate() {
        assert_eq!(count(marks, 5), 0, "ticks off, side {side}");
        assert_eq!(count(marks, 3), count(&plain[side].0, 3));
        assert_eq!(values.len(), plain[side].1.len());
    }
    for (side, (marks, _)) in sides(&tuned(|a| a.minor_ticks = false)).iter().enumerate() {
        assert_eq!(count(marks, 3), 0, "minor ticks off, side {side}");
        assert_eq!(count(marks, 5), count(&plain[side].0, 5));
    }
    for (side, (marks, _)) in sides(&tuned(|a| a.tick_direction = TickDirection::In))
        .iter()
        .enumerate()
    {
        assert!(
            !marks.is_empty() && marks.iter().all(|m| m.1 < 0),
            "inward, side {side}: {marks:?}"
        );
    }
    for (side, (marks, values)) in sides(&tuned(|a| a.tick_labels = false)).iter().enumerate() {
        assert!(values.is_empty(), "no number, side {side}");
        assert_eq!(count(marks, 5), count(&plain[side].0, 5));
    }
    for (side, (marks, values)) in sides(&tuned(|a| a.label_every = 2)).iter().enumerate() {
        assert_eq!(values.len(), plain[side].1.len().div_ceil(2), "side {side}");
        assert_eq!(count(marks, 5), count(&plain[side].0, 5));
    }
}

/// A base layer (X 0…2, Y 10…30, in the colour bar's group) under one layer
/// of its own axes (X2 400…800, Y2 0…1), with a colour bar at `bar`.
fn covered(overlay: OverlaySpec, bar: Option<ColorBarPosition>) -> (Project, PlotSpec) {
    let mut project = Project::new("Layers").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("worksheet");
    let mut add_column = |values: Vec<f64>, x_prime: Option<f64>| -> NodeId {
        let meta = ColumnMeta {
            x_prime,
            ..ColumnMeta::default()
        };
        let column = Column::from_block(ColumnType::Numeric, ValueBlock::Float(values), meta)
            .expect("column");
        project
            .add_column(sheet, None, None, column)
            .expect("column")
    };
    let x = add_column(vec![0.0, 1.0, 2.0], None);
    let y = add_column(vec![10.0, 20.0, 30.0], Some(7000.0));
    let x2 = add_column(vec![400.0, 600.0, 800.0], None);
    let y2 = add_column(vec![0.0, 0.5, 1.0], None);
    let mut base = PanelSpec::at(0, 0);
    let mut series = SeriesSpec::new_xy(x, y);
    series.group = Some(1);
    base.series.push(series);
    base.color_bar = bar.map(|position| ColorBarSpec {
        segments: vec![ColorBarSegment::new(1)],
        position,
        ..ColorBarSpec::default()
    });
    let mut layer = PanelSpec::overlay_on(&base, overlay);
    layer.series.push(SeriesSpec::new_xy(x2, y2));
    let spec = PlotSpec::empty("").with_panels(Panels::new(vec![base, layer]));
    (project, spec)
}

/// The export of `spec` at its own size, or at 480×360 for a graph without
/// stored frames.
fn drawn(project: &Project, spec: &PlotSpec) -> (String, DrawnPlot) {
    let measurer = TextMeasurer::default();
    let size = if spec.frame_widths.is_empty() {
        (480, 360)
    } else {
        figure_size(spec, &measurer, &FontChoice::default())
    };
    let plot = resolve_spec(project.tree(), spec);
    render_to_string_with_geometry(&plot, size, &measurer).expect("export")
}

/// The written numbers of the export: value and anchor point.
fn written(svg: &str) -> Vec<(f64, f64, f64)> {
    let lines: Vec<&str> = svg.lines().collect();
    lines
        .windows(2)
        .filter(|w| w[0].starts_with("<text"))
        .filter_map(|w| {
            let value: f64 = w[1].trim().parse().ok()?;
            let attribute = |name: &str| -> f64 {
                let value = w[0].split(name).nth(1).expect("attribute");
                value.split('"').next().unwrap().parse().expect("number")
            };
            Some((value, attribute(" x=\""), attribute(" y=\"")))
        })
        .collect()
}

/// #769: the numbers and the line of a layer's right axis and top axis follow
/// the plot area as drawn, whatever band a colour bar takes, with and without
/// stored frames. Witness: the "axis only" strips built from the axis areas
/// alone, without the bands of the bar.
#[test]
fn a_colour_bar_leaves_the_axes_of_a_layer_on_the_plot_area() {
    for bar in [ColorBarPosition::Below, ColorBarPosition::Right] {
        for stored in [false, true] {
            for overlay in [
                OverlaySpec::new(false, true),
                OverlaySpec::new(true, false),
                OverlaySpec::SECOND_AXES,
            ] {
                let case = format!("{bar:?} stored {stored} {overlay:?}");
                let (project, mut spec) = covered(overlay, Some(bar.clone()));
                if stored {
                    spec.frame_widths = vec![300.0];
                    spec.frame_heights = vec![220.0];
                }
                let (svg, plot) = drawn(&project, &spec);
                let layer = &plot.panels[1];
                let (left, top) = layer.pixel_origin;
                let (right, bottom) = (
                    left + layer.pixel_size.0 as i32,
                    top + layer.pixel_size.1 as i32,
                );
                let at = |value: f64, (min, max): (f64, f64), from: i32, to: i32| {
                    f64::from(from) + (value - min) / (max - min) * f64::from(to - from)
                };
                let near = |a: i32, b: i32| (a - b).abs() <= 2;
                if overlay.y_right {
                    let written: Vec<(f64, f64)> = written(&svg)
                        .into_iter()
                        .filter(|&(_, x, _)| x > f64::from(right) && x < f64::from(right + 40))
                        .map(|(value, _, y)| (y, at(value, layer.y_range, bottom, top)))
                        .collect();
                    assert!(
                        written.len() >= 3 && written.iter().all(|(y, at)| (y - at).abs() <= 1.5),
                        "{case}: right numbers (written, expected) {written:?}"
                    );
                    let lines: Vec<(i32, i32)> = segments(&svg)
                        .into_iter()
                        .filter(|&(x0, y0, x1, y1)| {
                            x0 == x1 && near(x0, right) && (y1 - y0).abs() > 50
                        })
                        .map(|(_, y0, _, y1)| (y0.min(y1), y0.max(y1)))
                        .collect();
                    assert!(!lines.is_empty(), "{case}: no right line at {right}");
                    assert!(
                        lines.iter().all(|&(a, b)| near(a, top) && near(b, bottom)),
                        "{case}: {lines:?} against {top}..{bottom}"
                    );
                }
                if overlay.x_top {
                    let written: Vec<(f64, f64)> = written(&svg)
                        .into_iter()
                        .filter(|&(_, _, y)| y < f64::from(top) && y > f64::from(top - 30))
                        .map(|(value, x, _)| (x, at(value, layer.x_range, left, right)))
                        .collect();
                    assert!(
                        written.len() >= 3 && written.iter().all(|(x, at)| (x - at).abs() <= 1.5),
                        "{case}: top numbers (written, expected) {written:?}"
                    );
                    let lines: Vec<(i32, i32)> = segments(&svg)
                        .into_iter()
                        .filter(|&(x0, y0, x1, y1)| {
                            y0 == y1 && near(y0, top) && (x1 - x0).abs() > 50
                        })
                        .map(|(x0, _, x1, _)| (x0.min(x1), x0.max(x1)))
                        .collect();
                    assert!(!lines.is_empty(), "{case}: no top line at {top}");
                    assert!(
                        lines.iter().all(|&(a, b)| near(a, left) && near(b, right)),
                        "{case}: {lines:?} against {left}..{right}"
                    );
                }
            }
        }
    }
}

/// The text of `target` in the layer `panel`.
fn text_of(plot: &DrawnPlot, panel: usize, wanted: impl Fn(&TextTarget) -> bool) -> &DrawnText {
    plot.panels[panel]
        .texts
        .iter()
        .find(|text| wanted(&text.target))
        .expect("text")
}

/// #769: a bar right of the frame keeps off the title of the right axis of a
/// layer. Witness: the title read from the ordinary layer's right axis.
#[test]
fn a_right_colour_bar_stays_off_the_title_of_a_right_axis_layer() {
    let (project, mut spec) = covered(OverlaySpec::new(false, true), Some(ColorBarPosition::Right));
    spec.panels.get_mut(1).expect("layer").left.label = "Pressure".to_owned();
    let (_, plot) = drawn(&project, &spec);
    let title = text_of(&plot, 1, |t| matches!(t, TextTarget::AxisTitle { .. }));
    let bar = text_of(&plot, 0, |t| matches!(t, TextTarget::ColorBar { .. }));
    // The title is turned: its height is its extent along X.
    let title_right = title.center.0 + f64::from(title.size.1) / 2.0;
    let bar_left = bar.center.0 - f64::from(bar.size.0) / 2.0;
    assert!(
        bar_left >= title_right,
        "bar from {bar_left}, title to {title_right}"
    );
}

/// #769: the X title of a layer is at the top, so it does not push a bar under
/// the frame down. Witness: the bottom title read from every layer.
#[test]
fn a_top_axis_title_does_not_move_a_bar_under_the_frame() {
    let gap = |label: &str| {
        let (project, mut spec) =
            covered(OverlaySpec::new(true, false), Some(ColorBarPosition::Below));
        spec.panels.get_mut(1).expect("layer").bottom.label = label.to_owned();
        let (_, plot) = drawn(&project, &spec);
        let bar = text_of(&plot, 0, |t| matches!(t, TextTarget::ColorBar { .. }));
        let frame = &plot.panels[0];
        bar.center.1
            - f64::from(bar.size.1) / 2.0
            - f64::from(frame.pixel_origin.1 + frame.pixel_size.1 as i32)
    };
    assert_eq!(gap(""), gap("Wavelength"));
}

/// Where the line of colour `stroke` through the data (three points or more)
/// is written.
fn curve_at(svg: &str, stroke: &str) -> usize {
    let mut offset = 0;
    for line in svg.split_inclusive('\n') {
        let points = line
            .split("points=\"")
            .nth(1)
            .and_then(|p| p.split('"').next())
            .map_or(0, |p| p.split_whitespace().count());
        if line.contains(stroke) && points >= 3 {
            return offset;
        }
        offset += line.len();
    }
    panic!("no curve {stroke}: {svg}")
}

/// #769: the legend of an ordinary layer is painted after the curves of the
/// layers over it, and still under the cells drawn after its own in free
/// placement. Witness: the legend painted with its own layer.
#[test]
fn an_opaque_legend_is_painted_over_the_curves_of_the_layers() {
    let (project, mut spec) = covered(OverlaySpec::new(false, true), None);
    spec.panels.get_mut(0).expect("base").legend.background = "#fefefa".to_owned();
    spec.panels.get_mut(1).expect("layer").series[0].line.color = "#ff00ff".to_owned();
    let (svg, plot) = drawn(&project, &spec);
    let legend = svg.find("#FEFEFA").expect("legend background");
    assert!(legend > curve_at(&svg, "#FF00FF"), "curve over the legend");
    assert_eq!(plot.panels[0].legend_entries, 2);
    assert_eq!(plot.panels[0].legend_rows.len(), 2, "both curves (#771)");
    text_of(&plot, 0, |t| matches!(t, TextTarget::Legend { .. }));

    let frame = |left| FreeFrame {
        left,
        top: 40.0,
        width: 300.0,
        height: 200.0,
        stack: 0,
    };
    let mut next = spec.panels[0].clone();
    next.column = 1;
    next.series[0].line.color = "#00ffff".to_owned();
    next.legend.visible = false;
    spec.panels.get_mut(0).expect("base").free_frame = Some(frame(80.0));
    next.free_frame = Some(frame(480.0));
    let panels = vec![spec.panels[0].clone(), spec.panels[1].clone(), next];
    spec = spec.with_panels(Panels::new(panels));
    spec.layer_placement = LayerPlacement::Free;
    let measurer = TextMeasurer::default();
    let size = figure_size(&spec, &measurer, &FontChoice::default());
    let plot = resolve_spec(project.tree(), &spec);
    let svg = render_to_string(&plot, size, &measurer).expect("export");
    let legend = svg.find("#FEFEFA").expect("legend background");
    assert!(legend > curve_at(&svg, "#FF00FF"), "curve over the legend");
    assert!(
        legend < curve_at(&svg, "#00FFFF"),
        "legend over the next cell"
    );
}

/// The faded strokes (grid) of the export in `ink`: `(opacity, segment)`.
fn grid_lines(svg: &str, ink: &str) -> Vec<(String, Segment)> {
    let stroke = format!("stroke=\"{ink}\"");
    svg.lines()
        .filter(|line| line.starts_with("<polyline") && line.contains(&stroke))
        .filter_map(|line| {
            let opacity = line.split(" opacity=\"").nth(1)?.split('"').next()?;
            (opacity != "1").then(|| (opacity.to_owned(), segments(line)[0]))
        })
        .collect()
}

/// #772: "Show gridlines" on the right Y or the top X of an overlaid layer
/// draws the grid of that axis only, across the plot area, in its colour, with
/// a major line at each of its major tick marks, the axis shown or hidden.
/// Witness: no box ticked, no line.
#[test]
fn an_overlaid_layers_axes_draw_their_grid() {
    const RED: &str = "#FF0000";
    const GREEN: &str = "#00AA00";
    let tuned = |x: bool, y: bool, visible: bool| {
        export_with(Some(OverlaySpec::new(true, true)), |layer| {
            layer.bottom.tick_color = RED.to_owned();
            layer.left.tick_color = GREEN.to_owned();
            (layer.bottom.grid, layer.left.grid) = (x, y);
            (layer.bottom.visible, layer.left.visible) = (visible, visible);
        })
    };
    let none = tuned(false, false, true);
    assert!(grid_lines(&none, RED).is_empty() && grid_lines(&none, GREEN).is_empty());

    let major = |lines: &[(String, Segment)], at: fn(&Segment) -> i32| {
        sorted(
            lines
                .iter()
                .filter(|(opacity, _)| opacity == "0.2")
                .map(|(_, s)| at(s))
                .collect(),
        )
    };
    let right = tuned(false, true, true);
    let lines = grid_lines(&right, GREEN);
    assert!(grid_lines(&right, RED).is_empty(), "the top axis has none");
    assert!(lines
        .iter()
        .all(|(_, s)| s.1 == s.3 && (s.2 - s.0).abs() > 100));
    let marks = majors(&right_marks(&right, right_lines(&right)[0]));
    assert!(!marks.is_empty());
    assert_eq!(major(&lines, |s| s.1), marks);

    let top = tuned(true, false, true);
    let lines = grid_lines(&top, RED);
    assert!(
        grid_lines(&top, GREEN).is_empty(),
        "the right axis has none"
    );
    assert!(lines
        .iter()
        .all(|(_, s)| s.0 == s.2 && (s.3 - s.1).abs() > 100));
    let marks = majors(&top_marks(&top, top_lines(&top)[0]));
    assert!(!marks.is_empty());
    assert_eq!(major(&lines, |s| s.0), marks);

    let hidden = tuned(true, true, false);
    assert!(!grid_lines(&hidden, RED).is_empty() && !grid_lines(&hidden, GREEN).is_empty());
}

/// #772: an axis the overlaid layer shares with the layer it covers has no
/// grid of its own: only the covered layer draws it.
#[test]
fn a_shared_axis_draws_no_second_grid() {
    let svg = export_with(Some(OverlaySpec::new(false, true)), |layer| {
        layer.bottom.tick_color = "#FF0000".to_owned();
        layer.bottom.grid = true;
    });
    assert!(grid_lines(&svg, "#FF0000").is_empty());
}

/// #774: the gridlines of an ordinary axis do not depend on its numbers or on
/// its tick marks: without numbers, tick marks of its own (inward, none, a
/// length) keep the grid of the default ones, the axis shown or hidden.
/// Witness: no box ticked, no line.
#[test]
fn gridlines_stay_without_tick_labels_whatever_the_tick_marks() {
    use stokesforge_plot::{AxisSpec, TickDirection};

    const RED: &str = "#FF0000";
    let grid = |bottom: bool, tune: &dyn Fn(&mut AxisSpec)| -> Vec<String> {
        let svg = export_with(None, |panel| {
            let axis = if bottom {
                &mut panel.bottom
            } else {
                &mut panel.left
            };
            axis.tick_color = RED.to_owned();
            axis.tick_labels = false;
            tune(axis);
        });
        svg.lines()
            .filter(|line| line.contains(RED) && !line.contains(" opacity=\"1\""))
            .filter(|line| line.starts_with("<line") || line.starts_with("<polyline"))
            .map(str::to_owned)
            .collect()
    };
    let custom: [fn(&mut AxisSpec); 3] = [
        |axis| axis.tick_direction = TickDirection::In,
        |axis| axis.ticks = false,
        |axis| axis.tick_length = Some(8.0),
    ];
    for bottom in [true, false] {
        assert!(grid(bottom, &|_| {}).is_empty(), "no box, no line");
        for visible in [true, false] {
            let shown = |axis: &mut AxisSpec| (axis.grid, axis.visible) = (true, visible);
            let default = grid(bottom, &shown);
            assert!(!default.is_empty());
            for (rank, rule) in custom.iter().enumerate() {
                let lines = grid(bottom, &|axis| {
                    shown(axis);
                    rule(axis);
                });
                assert_eq!(
                    lines, default,
                    "bottom {bottom}, rule {rank}, shown {visible}"
                );
            }
        }
    }
}
