//! #746: a click picks an axis on its line, its tick marks and its numbers,
//! plus a few pixels, never in the empty part of the band reserved for it.
//! The numbers are read from the exported SVG, not from the hit geometry.

use stokesforge_core::column::{Column, ColumnMeta, ColumnType, ValueBlock};
use stokesforge_core::resolve::resolve_spec;
use stokesforge_core::{NodeId, Project};
use stokesforge_plot::{OverlaySpec, PanelSpec, Panels, PlotSpec, SeriesSpec};
use stokesforge_render::hit::{component_at, AxisSide, PlotComponent};
use stokesforge_render::{DrawnPlot, TextMeasurer};
use stokesforge_render_svg::render_to_string_with_geometry;

/// One layer, X 0 to 8, Y 0 to 8, a 500 x 300 plot area.
fn draw(rule: impl FnOnce(&mut Vec<PanelSpec>)) -> (String, DrawnPlot) {
    let mut project = Project::new("Axes").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("worksheet");
    let mut add = |name: &str| -> NodeId {
        let column = Column::from_block(
            ColumnType::Numeric,
            ValueBlock::Float(vec![0.0, 4.0, 8.0]),
            ColumnMeta::default(),
        )
        .expect("column");
        project
            .add_column(sheet, None, Some(name), column)
            .expect("column")
    };
    let (x, y) = (add("X"), add("Y"));
    let mut panel = PanelSpec::at(0, 0);
    panel.series.push(SeriesSpec::new_xy(x, y));
    let mut panels = vec![panel];
    rule(&mut panels);
    let mut spec = PlotSpec::empty("").with_panels(Panels::new(panels));
    spec.frame_widths = vec![500.0];
    spec.frame_heights = vec![300.0];
    let measurer = TextMeasurer::default();
    let size = stokesforge_render_svg::figure_size(&spec, &measurer, &Default::default());
    let plot = resolve_spec(project.tree(), &spec);
    render_to_string_with_geometry(&plot, size, &measurer).expect("export")
}

/// `(x, y)` of the numbers whose text is `content`, as written in the SVG:
/// the edge that faces the axis (`text-anchor` and `dy` put the text beyond).
fn numbers(svg: &str, content: &str) -> Vec<(f64, f64)> {
    let lines: Vec<&str> = svg.lines().collect();
    let found: Vec<(f64, f64)> = lines
        .windows(2)
        .filter(|pair| {
            pair[0].starts_with("<text")
                && !pair[0].contains("stokesforge-typst")
                && pair[1].trim() == content
        })
        .map(|pair| {
            let number = |name: &str| -> f64 {
                let value = pair[0].split(&format!(" {name}=\"")).nth(1).expect(name);
                value.split('"').next().expect(name).parse().expect(name)
            };
            (number("x"), number("y"))
        })
        .collect();
    assert!(!found.is_empty(), "no number {content} in {svg}");
    found
}

/// Clicks outward from the number at `near` (its edge facing the axis), along
/// `outward`: on the number, then 20 px past a generous box of one digit.
fn check_side(drawn: &DrawnPlot, near: (f64, f64), outward: (f64, f64), axis: PlotComponent) {
    let at = |depth: f64| {
        component_at(
            drawn,
            near.0 + outward.0 * depth,
            near.1 + outward.1 * depth,
        )
    };
    let PlotComponent::Axis { panel, side } = axis else {
        panic!("an axis: {axis:?}");
    };
    assert_eq!(
        at(3.0),
        Some(PlotComponent::TickLabels { panel, side }),
        "on the number"
    );
    assert_eq!(at(-7.0), Some(axis), "on the tick marks");
    let digit = if outward.0 == 0.0 { 15.0 } else { 8.0 };
    assert_eq!(at(digit + 20.0), None, "in the blank past the numbers");
}

/// The four sides of an ordinary layer, with and without titles. Witness: the
/// whole band of an axis picks it.
#[test]
fn an_axis_is_picked_on_its_numbers_and_not_in_the_blank_beyond() {
    for titled in [false, true] {
        let (svg, drawn) = draw(|panels| {
            let panel = &mut panels[0];
            if titled {
                panel.bottom.label = "Time".into();
                panel.left.label = "Signal".into();
            }
            for mirror in [&mut panel.top, &mut panel.right] {
                mirror.mirror = true;
                mirror.tick_labels = true;
            }
        });
        let (left, top) = drawn.panels[0].pixel_origin;
        let (width, height) = drawn.panels[0].pixel_size;
        let (right, bottom) = (left + width as i32, top + height as i32);
        let axis = |side| PlotComponent::Axis { panel: 0, side };
        // The "1" of each axis: off the middle, where the titles are.
        let ones = numbers(&svg, "1");
        let one = |on: &dyn Fn(&(f64, f64)) -> bool| *ones.iter().find(|at| on(at)).expect("a 1");
        for (near, outward, side) in [
            (
                one(&|at| at.1 > bottom as f64),
                (0.0, 1.0),
                AxisSide::Bottom,
            ),
            (one(&|at| at.1 < top as f64), (0.0, -1.0), AxisSide::Top),
            (one(&|at| at.0 < left as f64), (-1.0, 0.0), AxisSide::Left),
            (one(&|at| at.0 > right as f64), (1.0, 0.0), AxisSide::Right),
        ] {
            check_side(&drawn, near, outward, axis(side));
        }
        // Inward: the line and 2 px, then the plot area.
        let x = left as f64 + 100.0;
        assert_eq!(
            component_at(&drawn, x, bottom as f64 - 1.5),
            Some(axis(AxisSide::Bottom))
        );
        assert_eq!(
            component_at(&drawn, x, bottom as f64 - 3.0),
            Some(PlotComponent::PlotArea { panel: 0 })
        );
    }
}

/// The axes of an overlaid layer are drawn through their own Plotters area.
/// Witness: the depth of the numbers taken from the ordinary layer.
#[test]
fn the_axes_of_an_overlaid_layer_stop_past_their_numbers_too() {
    let (svg, drawn) = draw(|panels| {
        let mut over = PanelSpec::overlay_on(&panels[0], OverlaySpec::SECOND_AXES);
        over.series = panels[0].series.clone();
        panels.push(over);
    });
    let (left, top) = drawn.panels[0].pixel_origin;
    let right = left + drawn.panels[0].pixel_size.0 as i32;
    let ones = numbers(&svg, "1");
    let above = ones.iter().find(|at| at.1 <= top as f64).expect("top 1");
    let beside = ones
        .iter()
        .find(|at| at.0 >= right as f64)
        .expect("right 1");
    let axis = |side| Some(PlotComponent::Axis { panel: 1, side });
    let up = |depth| component_at(&drawn, above.0, above.1 - depth);
    let number = |side| Some(PlotComponent::TickLabels { panel: 1, side });
    assert_eq!(up(3.0), number(AxisSide::Bottom));
    assert_eq!(up(-7.0), axis(AxisSide::Bottom));
    assert_eq!(up(15.0 + 6.0), None);
    let out = |depth| component_at(&drawn, beside.0 + depth, beside.1);
    assert_eq!(out(3.0), number(AxisSide::Left));
    assert_eq!(out(-7.0), axis(AxisSide::Left));
    assert_eq!(out(8.0 + 6.0), None);
}

/// Wide numbers are picked over their whole width; long tick marks without
/// numbers over their whole length. Witness: a fixed depth.
#[test]
fn the_target_follows_wide_numbers_and_long_tick_marks() {
    let (svg, drawn) = draw(|panels| {
        panels[0].left.range_min = Some(10_000.0);
        panels[0].left.range_max = Some(10_008.0);
        panels[0].left.auto_range = false;
        panels[0].bottom.tick_labels = false;
        panels[0].bottom.tick_length = Some(25.0);
    });
    let near = numbers(&svg, "10001")[0];
    let axis = |side| Some(PlotComponent::Axis { panel: 0, side });
    assert_eq!(
        component_at(&drawn, near.0 - 28.0, near.1),
        Some(PlotComponent::TickLabels {
            panel: 0,
            side: AxisSide::Left
        })
    );
    let (left, top) = drawn.panels[0].pixel_origin;
    let bottom = (top + drawn.panels[0].pixel_size.1 as i32) as f64;
    let below = |depth| component_at(&drawn, left as f64 + 100.0, bottom + depth);
    assert_eq!(below(24.0), axis(AxisSide::Bottom));
    assert_eq!(below(33.0), None);
}

/// #756: the end numbers, half outside the plot area, are picked there and
/// boxed in full. Witness: the numbers limited to the span of the plot area.
#[test]
fn the_end_numbers_are_picked_and_boxed_past_the_plot_area() {
    let (svg, drawn) = draw(|panels| {
        let panel = &mut panels[0];
        panel.bottom.tick_label_size = Some(20.0);
        panel.left.tick_label_size = Some(20.0);
        for axis in [&mut panel.bottom, &mut panel.left] {
            axis.range_min = Some(0.0);
            axis.range_max = Some(8.0);
            axis.auto_range = false;
        }
    });
    let panel = &drawn.panels[0];
    let (left, top) = (panel.pixel_origin.0 as f64, panel.pixel_origin.1 as f64);
    let right = left + panel.pixel_size.0 as f64;
    let bottom = top + panel.pixel_size.1 as f64;
    let number = |side| Some(PlotComponent::TickLabels { panel: 0, side });
    let boxed = |side| {
        stokesforge_render::hit::tick_label_boxes(panel)
            .into_iter()
            .find_map(|(drawn, rect)| (drawn == side).then_some(rect))
            .expect("a box")
    };
    // The last X number, "8", is centred on the right edge.
    let x = numbers(&svg, "8")
        .into_iter()
        .find(|at| at.1 > bottom)
        .expect("the 8 of X");
    assert_eq!(
        component_at(&drawn, right + 3.0, x.1 + 8.0),
        number(AxisSide::Bottom)
    );
    let bottom_box = boxed(AxisSide::Bottom);
    assert!(bottom_box[2] >= right + 3.0, "{bottom_box:?}, {right}");
    assert!(bottom_box[0] <= left - 3.0, "{bottom_box:?}, {left}");
    // The first and last Y numbers are centred on the bottom and top edges.
    let y = numbers(&svg, "8")
        .into_iter()
        .find(|at| at.0 < left)
        .expect("the 8 of Y");
    assert_eq!(
        component_at(&drawn, y.0 - 4.0, top - 7.0),
        number(AxisSide::Left)
    );
    let left_box = boxed(AxisSide::Left);
    assert!(left_box[1] <= top - 8.0, "{left_box:?}, {top}");
    assert!(left_box[3] >= bottom + 8.0, "{left_box:?}, {bottom}");
}
