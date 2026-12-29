//! `figure_layout` (#394): the single place where the frames (plot areas), the
//! axis bands, the title band and the page meet, and the cells and frames the
//! pipeline draws from it.

use plotters::drawing::IntoDrawingArea;
use plotters_backend::{
    BackendColor, BackendCoord, BackendStyle, BackendTextStyle, DrawingBackend, DrawingErrorKind,
};
use stokesforge_core::column::Column;
use stokesforge_core::resolve::resolve_spec;
use stokesforge_core::{NodeId, Project};
use stokesforge_plot::{OverlaySpec, PanelSpec, Panels, PlotSpec, SeriesAxis, SeriesSpec};
use stokesforge_render::pipeline::{self, FigureLayout};
use stokesforge_render::text::{estimate, TextMeasurer};
use stokesforge_render::DrawnPlot;

/// A backend that discards everything but keeps the project's measurement.
struct Mute {
    size: (u32, u32),
    measurer: TextMeasurer,
}

#[derive(Debug)]
enum Never {}

impl std::fmt::Display for Never {
    fn fmt(&self, _: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {}
    }
}

impl std::error::Error for Never {}

impl DrawingBackend for Mute {
    type ErrorType = Never;
    fn get_size(&self) -> (u32, u32) {
        self.size
    }
    fn ensure_prepared(&mut self) -> Result<(), DrawingErrorKind<Never>> {
        Ok(())
    }
    fn present(&mut self) -> Result<(), DrawingErrorKind<Never>> {
        Ok(())
    }
    fn draw_path<S: BackendStyle, I: IntoIterator<Item = BackendCoord>>(
        &mut self,
        _path: I,
        _style: &S,
    ) -> Result<(), DrawingErrorKind<Never>> {
        Ok(())
    }
    fn draw_pixel(
        &mut self,
        _point: BackendCoord,
        _color: BackendColor,
    ) -> Result<(), DrawingErrorKind<Never>> {
        Ok(())
    }
    fn draw_text<S: BackendTextStyle>(
        &mut self,
        _text: &str,
        _style: &S,
        _pos: BackendCoord,
    ) -> Result<(), DrawingErrorKind<Never>> {
        Ok(())
    }
    fn estimate_text_size<S: BackendTextStyle>(
        &self,
        text: &str,
        style: &S,
    ) -> Result<(u32, u32), DrawingErrorKind<Never>> {
        Ok(estimate(&self.measurer, text, style))
    }
}

fn mute(size: (u32, u32)) -> Mute {
    Mute {
        size,
        measurer: TextMeasurer::default(),
    }
}

/// A grid of empty layers, `rows` by `columns`, with the given title.
fn grid(title: &str, rows: usize, columns: usize) -> PlotSpec {
    let panels: Vec<PanelSpec> = (0..rows)
        .flat_map(|r| (0..columns).map(move |c| PanelSpec::at(r, c)))
        .collect();
    PlotSpec::empty(title).with_panels(Panels::new(panels))
}

fn layout_of(spec: &PlotSpec) -> FigureLayout {
    let probe = mute((1, 1)).into_drawing_area();
    pipeline::figure_layout(spec, &probe).expect("layout")
}

/// The band the colour bar of the first layer asks, measured on a probe.
fn bar_band(spec: &PlotSpec) -> (u32, u32) {
    let probe = mute((1, 1)).into_drawing_area();
    stokesforge_render::color_bar::band(
        spec.panels[0].color_bar.as_ref(),
        &spec.panels[0].legend.font,
        spec.graph_text(),
        &probe,
    )
    .expect("band")
}

/// A project with one live column, to feed a series.
fn project_with_column() -> (Project, NodeId) {
    let mut project = Project::new("Layout").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("sheet");
    let column = project
        .add_column(sheet, None, Some("Y"), Column::from_f64(&[1.0, 2.0, 3.0]))
        .expect("column");
    (project, column)
}

fn draw_in(project: &Project, spec: &PlotSpec, size: (u32, u32)) -> DrawnPlot {
    let plot = resolve_spec(project.tree(), spec);
    pipeline::draw(mute(size), &plot).expect("drawing")
}

fn draw_at(spec: &PlotSpec, size: (u32, u32)) -> DrawnPlot {
    draw_in(&Project::new("Layout").expect("project"), spec, size)
}

/// Draws the spec at the size its own layout gives.
fn drawn(spec: &PlotSpec) -> (FigureLayout, DrawnPlot) {
    let layout = layout_of(spec);
    let plot = draw_at(spec, layout.size);
    (layout, plot)
}

/// The cells actually drawn, `(origin, size)`, by layer index.
fn cells(drawn: &DrawnPlot) -> Vec<((i32, i32), (u32, u32))> {
    drawn
        .panels
        .iter()
        .map(|p| (p.cell_origin, p.cell_size))
        .collect()
}

/// The frames actually drawn, `(origin, size)`, by layer index.
fn frames(drawn: &DrawnPlot) -> Vec<((i32, i32), (u32, u32))> {
    drawn
        .panels
        .iter()
        .map(|p| (p.pixel_origin, p.pixel_size))
        .collect()
}

fn framed(mut spec: PlotSpec, widths: &[f64], heights: &[f64]) -> PlotSpec {
    spec.frame_widths = widths.to_vec();
    spec.frame_heights = heights.to_vec();
    spec
}

#[test]
fn a_legacy_graph_is_480_by_360_shared_equally_title_band_inside() {
    let spec = grid("Title", 1, 2);
    let layout = layout_of(&spec);
    assert_eq!(layout.size, (480, 360));
    assert!(!layout.is_explicit());
    assert!(layout.title_band > 0, "the title takes a band");
    assert_eq!(layout.column_breaks, vec![0, 240, 480]);
    assert_eq!(layout.row_breaks, vec![0, 360 - layout.title_band]);
    let drawn = draw_at(&spec, layout.size);
    let band = layout.title_band as i32;
    assert_eq!(
        cells(&drawn),
        vec![
            ((0, band), (240, 360 - band as u32)),
            ((240, band), (240, 360 - band as u32))
        ]
    );
}

/// The frame is what is stored: axes are added around it, the image grows.
#[test]
fn the_frame_is_the_stored_size_and_the_bands_come_on_top() {
    let spec = framed(grid("", 1, 1), &[300.0], &[200.0]);
    let (layout, plot) = drawn(&spec);
    assert!(layout.is_explicit());
    assert_eq!(frames(&plot), vec![((12 + 64, 12), (300, 200))]);
    // Margins (2 x 12) and the left axis (64) beside; margins and the bottom
    // axis (52) below.
    assert_eq!(layout.size, (300 + 24 + 64, 200 + 24 + 52));
    assert_eq!(layout.frame_rect(0, 0), Some((76, 12, 300, 200)));
}

#[test]
fn adding_a_right_axis_widens_the_image_and_never_moves_or_resizes_the_frame() {
    let (project, column) = project_with_column();
    let bare = framed(grid("", 1, 1), &[300.0], &[200.0]);
    let (bare_layout, bare_plot) = drawn(&bare);
    let mut spec = bare.clone();
    let mut series = SeriesSpec::new(column);
    series.axis = SeriesAxis::Right;
    {
        let panel = spec.panels.get_mut(0).expect("panel");
        panel.right.visible = true;
        panel.series.push(series);
    }
    let layout = layout_of(&spec);
    let plot = draw_in(&project, &spec, layout.size);
    assert_eq!(frames(&plot), frames(&bare_plot), "same frame, same place");
    assert_eq!(layout.size.0, bare_layout.size.0 + 64);
    assert_eq!(layout.size.1, bare_layout.size.1);
}

#[test]
fn adding_the_graph_title_grows_the_image_by_its_band_and_lowers_the_frame() {
    let bare = framed(grid("", 1, 1), &[300.0], &[200.0]);
    let (bare_layout, bare_plot) = drawn(&bare);
    let mut spec = bare.clone();
    spec.title = "A title".into();
    let (layout, plot) = drawn(&spec);
    assert!(layout.title_band > 0);
    assert_eq!(layout.size.0, bare_layout.size.0);
    assert_eq!(layout.size.1, bare_layout.size.1 + layout.title_band);
    let (bare_frame, frame) = (frames(&bare_plot)[0], frames(&plot)[0]);
    assert_eq!(frame.1, bare_frame.1, "same size");
    assert_eq!(frame.0 .0, bare_frame.0 .0);
    assert_eq!(frame.0 .1, bare_frame.0 .1 + layout.title_band as i32);
}

#[test]
fn a_top_overlay_axis_adds_one_band_per_level_above_the_unchanged_frame() {
    let bare = framed(grid("", 1, 1), &[300.0], &[200.0]);
    let (bare_layout, bare_plot) = drawn(&bare);
    let mut spec = bare.clone();
    let base = spec.panels.first().expect("panel").clone();
    let mut panels = vec![base.clone()];
    panels.push(PanelSpec::overlay_on(
        &base,
        OverlaySpec {
            x_top: true,
            y_right: false,
            layer: 2,
        },
    ));
    spec = spec.with_panels(Panels::new(panels));
    let (layout, plot) = drawn(&spec);
    assert_eq!(layout.size.1, bare_layout.size.1 + 52);
    assert_eq!(
        frames(&plot)[0].1,
        frames(&bare_plot)[0].1,
        "the frame keeps its size"
    );
}

/// Two rows, a right axis only in the first: the frames of the column line up.
#[test]
fn the_frames_of_a_column_share_their_edges_whatever_each_cell_asks_for() {
    let (project, column) = project_with_column();
    let mut spec = framed(grid("", 2, 1), &[300.0], &[150.0, 150.0]);
    let mut series = SeriesSpec::new(column);
    series.axis = SeriesAxis::Right;
    {
        let panel = spec.panels.get_mut(0).expect("panel");
        panel.right.visible = true;
        panel.series.push(series);
    }
    let layout = layout_of(&spec);
    let plot = draw_in(&project, &spec, layout.size);
    let f = frames(&plot);
    assert_eq!(f.len(), 2);
    assert_eq!(f[0].0 .0, f[1].0 .0, "same left edge");
    assert_eq!(f[0].1 .0, f[1].1 .0, "same width");
    assert_eq!((f[0].1 .0, f[1].1 .0), (300, 300));
    assert_eq!(layout.size.0, 300 + 24 + 64 + 64);
}

/// A title above one cell of a row lowers the frames of the whole row.
#[test]
fn the_frames_of_a_row_share_their_edges_whatever_each_title_asks_for() {
    let mut spec = framed(grid("", 1, 2), &[200.0, 200.0], &[150.0]);
    spec.panels.get_mut(0).expect("panel").title = "Left".into();
    let (layout, plot) = drawn(&spec);
    let f = frames(&plot);
    assert_eq!(f[0].0 .1, f[1].0 .1, "same top edge");
    assert_eq!(f[0].1 .1, f[1].1 .1, "same height");
    assert_eq!(f[0].1 .1, 150);
    assert!(layout.row_gutters[0].0 > 12, "the title band is in the row");
}

#[test]
fn a_cell_added_beside_another_has_the_same_frame() {
    let spec = framed(grid("", 1, 2), &[300.0, 300.0], &[200.0]);
    let (_, plot) = drawn(&spec);
    let f = frames(&plot);
    assert_eq!(f[0].1, f[1].1);
    assert_eq!(f[0].1, (300, 200));
}

#[test]
fn breakpoints_are_rounded_prefix_sums_never_rounded_widths() {
    let spec = framed(grid("", 1, 3), &[100.4, 100.4, 100.4], &[100.0]);
    let layout = layout_of(&spec);
    // Each column is 100.4 + 12 + 12 + 64 (left axis) = 188.4 wide; with the
    // bottom axis band (52) each row 100 + 24 + 52.
    assert_eq!(layout.size.0, 565);
    assert_eq!(layout.column_breaks, vec![0, 188, 377, 565]);
    let plot = draw_at(&spec, layout.size);
    let widths: Vec<u32> = cells(&plot).iter().map(|(_, s)| s.0).collect();
    assert_eq!(widths.iter().sum::<u32>(), 565);
}

#[test]
fn a_grid_beyond_the_cell_cap_reads_the_legacy_split() {
    let spec = framed(
        PlotSpec::empty("").with_panels(Panels::new(vec![
            PanelSpec::at(0, 0),
            PanelSpec::at(usize::MAX, 0),
        ])),
        &[1000.0],
        &[1000.0],
    );
    assert_eq!(layout_of(&spec).size, (480, 360));
}

#[test]
fn hostile_frames_draw_without_panicking() {
    let mut spec = framed(grid("T", 2, 2), &[], &[f64::INFINITY]);
    spec.frame_widths = vec![f64::NAN, 1e300, -3.0, 5.0, 7.0, 9.0];
    let (layout, plot) = drawn(&spec);
    assert!(layout.size.0 <= 40_000 && layout.size.1 <= 40_000);
    assert_eq!(plot.omitted_panels, 0, "a stored frame is never omitted");
}

#[test]
fn the_cell_is_the_outer_boundary_of_the_frame_and_its_bands() {
    let spec = framed(grid("T", 1, 2), &[300.0, 200.0], &[150.0]);
    let (layout, plot) = drawn(&spec);
    let band = layout.title_band as i32;
    let c = cells(&plot);
    assert_eq!(c[0], ((0, band), (300 + 24 + 64, 150 + 24 + 52)));
    assert_eq!(c[1].0, (300 + 24 + 64, band));
    assert_eq!(layout.cell_rect(0, 1).map(|r| (r.2, r.3)), Some(c[1].1));
}

/// What `legacy_frames` promises: the plot areas a legacy graph is drawn with.
fn legacy_frames_of(spec: &PlotSpec) -> Option<(Vec<f64>, Vec<f64>)> {
    let probe = mute((1, 1)).into_drawing_area();
    pipeline::legacy_frames(spec, &probe).expect("legacy frames")
}

#[test]
fn legacy_frames_are_the_plot_areas_the_legacy_layout_draws() {
    let mut titled = grid("Title", 1, 2);
    titled.panels.get_mut(1).expect("panel").title = "Panel".into();
    // A right axis in one cell only: the frames of its column differ.
    let (project, column) = project_with_column();
    let mut uneven = grid("", 2, 1);
    {
        let mut series = SeriesSpec::new(column);
        series.axis = SeriesAxis::Right;
        let panel = uneven.panels.get_mut(0).expect("panel");
        panel.right.visible = true;
        panel.series.push(series);
    }
    for spec in [
        grid("", 1, 1),
        grid("Title", 1, 1),
        grid("Title", 2, 2),
        titled,
        uneven,
    ] {
        let (widths, heights) = legacy_frames_of(&spec).expect("legacy");
        let plot = draw_in(&project, &spec, (480, 360));
        for (column, width) in widths.iter().enumerate() {
            let drawn = plot
                .panels
                .iter()
                .filter(|p| p.column == column)
                .map(|p| p.pixel_size.0)
                .max()
                .unwrap();
            assert_eq!(*width as u32, drawn, "column {column}");
        }
        for (row, height) in heights.iter().enumerate() {
            let drawn = plot
                .panels
                .iter()
                .filter(|p| p.row == row)
                .map(|p| p.pixel_size.1)
                .max()
                .unwrap();
            assert_eq!(*height as u32, drawn, "row {row}");
        }
    }
}

/// Fixing a legacy graph in place does not move anything: same plot area,
/// same cell boundaries.
#[test]
fn drawing_with_the_legacy_frames_gives_the_legacy_picture() {
    for spec in [grid("", 1, 1), grid("Title", 1, 1), grid("Title", 1, 2)] {
        let legacy_layout = layout_of(&spec);
        let legacy = draw_at(&spec, legacy_layout.size);
        let (widths, heights) = legacy_frames_of(&spec).expect("legacy");
        let mut fixed = spec.clone();
        fixed.frame_widths = widths;
        fixed.frame_heights = heights;
        let layout = layout_of(&fixed);
        let plot = draw_at(&fixed, layout.size);
        assert_eq!(frames(&plot), frames(&legacy));
        assert_eq!(layout.size, legacy_layout.size, "same figure");
    }
}

#[test]
fn a_graph_that_stores_its_frames_has_no_legacy_frames() {
    assert!(legacy_frames_of(&framed(grid("", 1, 1), &[300.0], &[200.0])).is_none());
}

/// A small frame is not squeezed by its bands: the cap of a third of the
/// cell, which protects a legacy cell, does not apply when the frame is fixed.
#[test]
fn a_small_frame_keeps_its_size_whatever_its_bands() {
    let (project, column) = project_with_column();
    let mut spec = framed(grid("", 1, 1), &[40.0], &[36.0]);
    let mut series = SeriesSpec::new(column);
    series.axis = SeriesAxis::Right;
    {
        let panel = spec.panels.get_mut(0).expect("panel");
        panel.right.visible = true;
        panel.series.push(series);
    }
    let layout = layout_of(&spec);
    let plot = draw_in(&project, &spec, layout.size);
    assert_eq!(frames(&plot)[0].1, (40, 36));
    assert_eq!(plot.omitted_panels, 0);
}

/// `size_with_frames` is the size a draft would give: the current frames give
/// the current size, a wider frame adds exactly its difference.
#[test]
fn size_with_frames_adds_the_difference_to_the_bands_of_the_figure() {
    let spec = framed(grid("T", 1, 2), &[200.0, 200.0], &[150.0]);
    let layout = layout_of(&spec);
    let (w, h) = layout.size_with_frames(&layout.frame_widths, &layout.frame_heights);
    assert_eq!((w.round() as u32, h.round() as u32), layout.size);
    let (wider, _) = layout.size_with_frames(&[300.0, 200.0], &layout.frame_heights);
    assert!((wider - w - 100.0).abs() < 1e-9);
}

// ---- "Figure size = Fixed", Left and Top (#405) ----

fn fixed(mut spec: PlotSpec) -> PlotSpec {
    spec.fixed_figure = true;
    spec
}

/// A layer superimposed on the first one, with a right axis and a top axis.
fn with_overlay(spec: PlotSpec, layer: u8) -> PlotSpec {
    let mut panels: Vec<PanelSpec> = spec.panels.iter().cloned().collect();
    let base = panels.first().expect("panel").clone();
    panels.push(PanelSpec::overlay_on(
        &base,
        OverlaySpec {
            x_top: true,
            y_right: true,
            layer,
        },
    ));
    spec.with_panels(Panels::new(panels))
}

/// The four bands of one axis per side are reserved: the image is the frame
/// plus 2 x 76 and 2 x 64.
#[test]
fn a_fixed_figure_reserves_one_axis_on_each_side() {
    let spec = fixed(framed(grid("", 1, 1), &[300.0], &[200.0]));
    let layout = layout_of(&spec);
    assert_eq!(layout.size, (300 + 152, 200 + 128));
    assert_eq!(layout.frame_rect(0, 0), Some((76, 64, 300, 200)));
    assert!(!layout.fixed_overflow);
}

/// Adding a right axis, a top mirror and an overlay changes neither the size
/// nor the frame: they fill the reserve.
#[test]
fn a_fixed_figure_keeps_its_size_and_frame_when_axes_come_in_the_reserve() {
    let bare = fixed(framed(grid("", 1, 1), &[300.0], &[200.0]));
    let bare_layout = layout_of(&bare);
    let mut spec = with_overlay(bare.clone(), 2);
    {
        let panel = spec.panels.get_mut(0).expect("panel");
        panel.right.visible = true;
        panel.top.visible = true;
    }
    let layout = layout_of(&spec);
    assert_eq!(layout.size, bare_layout.size);
    assert_eq!(layout.frame_rect(0, 0), bare_layout.frame_rect(0, 0));
    assert!(!layout.fixed_overflow);
    let plot = draw_at(&spec, layout.size);
    let (bare_plot, _) = (draw_at(&bare, bare_layout.size), 0);
    assert_eq!(frames(&plot)[0], frames(&bare_plot)[0]);
}

/// Without the option the same additions widen the image (the default of #394
/// is untouched).
#[test]
fn without_the_option_the_same_additions_still_grow_the_image() {
    let bare = framed(grid("", 1, 1), &[300.0], &[200.0]);
    let bare_layout = layout_of(&bare);
    let layout = layout_of(&with_overlay(bare, 2));
    assert!(layout.size.0 > bare_layout.size.0);
    assert!(layout.size.1 > bare_layout.size.1);
    assert!(!layout.fixed_overflow);
}

/// A legacy graph (nothing stored) ignores the option: still 480 x 360.
#[test]
fn a_legacy_graph_ignores_the_fixed_figure_and_the_position() {
    let mut spec = fixed(grid("Title", 1, 2));
    spec.figure_left = Some(150.0);
    spec.figure_top = Some(150.0);
    let layout = layout_of(&spec);
    assert_eq!(layout.size, (480, 360));
    assert!(!layout.is_explicit() && !layout.fixed_overflow);
    assert_eq!(layout_of(&grid("Title", 1, 2)), layout);
}

/// Two layers on the right ask for 128 > the 64 reserved: the image grows
/// anyway, the frame does not move, and the figure says so.
#[test]
fn a_fixed_figure_grows_past_the_reserve_without_moving_the_frame() {
    let bare = fixed(framed(grid("", 1, 1), &[300.0], &[200.0]));
    let bare_layout = layout_of(&bare);
    let one = with_overlay(bare.clone(), 2);
    let two = with_overlay(one.clone(), 3);
    assert!(!layout_of(&one).fixed_overflow);
    let layout = layout_of(&two);
    assert!(layout.fixed_overflow);
    // One more band on the right (64) and on top (52): the frame keeps its
    // size and its left edge, and sits one band lower in the taller image.
    assert_eq!(
        layout.size,
        (bare_layout.size.0 + 64, bare_layout.size.1 + 52)
    );
    let (bx, by, bw, bh) = bare_layout.frame_rect(0, 0).expect("frame");
    assert_eq!(layout.frame_rect(0, 0), Some((bx, by + 52, bw, bh)));
}

/// A title is not part of the reserve (F2): showing it grows the image, the
/// frame keeps its size, and the figure says so.
#[test]
fn a_title_grows_a_fixed_figure_and_is_reported() {
    let bare = fixed(framed(grid("", 1, 1), &[300.0], &[200.0]));
    let bare_layout = layout_of(&bare);
    let mut spec = bare.clone();
    spec.title = "A title".into();
    let layout = layout_of(&spec);
    assert!(layout.title_band > 0 && layout.fixed_overflow);
    assert_eq!(layout.size.1, bare_layout.size.1 + layout.title_band);
    assert_eq!(layout.size.0, bare_layout.size.0);
    let (x, y, w, h) = layout.frame_rect(0, 0).expect("frame");
    assert_eq!((x, w, h), (76, 300, 200));
    assert_eq!(y, 64 + layout.title_band);
}

/// A column of two cells: the frames still line up in Fixed mode.
#[test]
fn the_frames_of_a_fixed_column_still_line_up() {
    let spec = fixed(framed(grid("", 2, 1), &[300.0], &[150.0, 150.0]));
    let (layout, plot) = drawn(&spec);
    let f = frames(&plot);
    assert_eq!(f[0].0 .0, f[1].0 .0);
    assert_eq!(f[0].1, f[1].1.clone());
    assert_eq!(layout.frame_rect(0, 0).map(|r| r.0), Some(76));
}

/// Left and Top place the first frame, in Fixed mode and in Auto.
#[test]
fn left_and_top_place_the_first_frame_and_grow_the_image() {
    for fixed_mode in [false, true] {
        let mut auto = framed(grid("", 1, 1), &[300.0], &[200.0]);
        auto.fixed_figure = fixed_mode;
        let auto_layout = layout_of(&auto);
        let mut spec = auto.clone();
        spec.figure_left = Some(150.0);
        spec.figure_top = Some(110.0);
        let (layout, plot) = drawn(&spec);
        let (x, y, w, h) = layout.frame_rect(0, 0).expect("frame");
        assert_eq!((x, y, w, h), (150, 110, 300, 200), "fixed = {fixed_mode}");
        let auto_frame = auto_layout.frame_rect(0, 0).expect("frame");
        assert_eq!(
            layout.size.0 as i32 - auto_layout.size.0 as i32,
            150 - auto_frame.0 as i32
        );
        assert_eq!(
            layout.size.1 as i32 - auto_layout.size.1 as i32,
            110 - auto_frame.1 as i32
        );
        assert_eq!(frames(&plot)[0], ((150, 110), (300, 200)));
    }
}

/// Top is measured from the top of the image, graph title included.
#[test]
fn top_includes_the_graph_title_band() {
    let mut spec = fixed(framed(grid("A title", 1, 1), &[300.0], &[200.0]));
    spec.figure_top = Some(130.0);
    let (layout, plot) = drawn(&spec);
    assert!(layout.title_band > 0 && layout.title_band < 66);
    assert_eq!(layout.frame_rect(0, 0).map(|r| r.1), Some(130));
    assert_eq!(frames(&plot)[0].0 .1, 130, "the drawing agrees");
    assert!(!layout.fixed_overflow, "the title fits above the frame");
}

/// A value smaller than the axes need is raised to the minimum, which the
/// layout reports.
#[test]
fn a_small_left_or_top_is_raised_to_what_the_axes_and_title_need() {
    let mut spec = framed(grid("A title", 1, 1), &[300.0], &[200.0]);
    spec.figure_left = Some(5.0);
    spec.figure_top = Some(5.0);
    let layout = layout_of(&spec);
    assert_eq!(layout.min_left, 76);
    assert_eq!(layout.min_top, layout.title_band + 12);
    let (x, y, _, _) = layout.frame_rect(0, 0).expect("frame");
    assert_eq!((x, y), (76, layout.title_band + 12));
    spec.fixed_figure = true;
    let layout = layout_of(&spec);
    assert_eq!(layout.frame_rect(0, 0).map(|r| r.0), Some(76));
    assert!(
        layout.fixed_overflow,
        "Top = 5 is below what the title needs"
    );
    // Left alone: the left axis needs 76, so 5 grows the image.
    let mut left_only = fixed(framed(grid("", 1, 1), &[300.0], &[200.0]));
    left_only.figure_left = Some(5.0);
    assert!(layout_of(&left_only).fixed_overflow);
    left_only.figure_left = Some(80.0);
    assert!(!layout_of(&left_only).fixed_overflow);
}

/// Hostile values read as Auto or are clamped, and never panic.
#[test]
fn hostile_left_and_top_draw_without_panicking() {
    for value in [f64::NAN, f64::INFINITY, -4.0, 1e12] {
        let mut spec = fixed(framed(grid("T", 2, 2), &[100.0, 100.0], &[80.0, 80.0]));
        spec.figure_left = Some(value);
        spec.figure_top = Some(value);
        let (layout, _) = drawn(&spec);
        assert!(layout.size.0 < 30_000 && layout.size.1 < 30_000);
    }
}

// ---------------------------------------------------------------------------
// Free placement (#398)
// ---------------------------------------------------------------------------

use stokesforge_core::compose;
use stokesforge_plot::{FreeFrame, LayerPlacement};

/// A free graph of empty cells: `(row, column, left, top, width, height)`.
/// An empty cell shows the default axes: 76 pt on the left, 64 pt below, 12 pt
/// above and on the right.
fn free(title: &str, cells: &[(usize, usize, f64, f64, f64, f64)]) -> PlotSpec {
    let panels: Vec<PanelSpec> = cells
        .iter()
        .map(|&(row, column, left, top, width, height)| PanelSpec {
            free_frame: Some(FreeFrame {
                left,
                top,
                width,
                height,
                stack: 0,
            }),
            ..PanelSpec::at(row, column)
        })
        .collect();
    PlotSpec {
        layer_placement: LayerPlacement::Free,
        ..PlotSpec::empty(title).with_panels(Panels::new(panels))
    }
}

fn two_cells() -> PlotSpec {
    free(
        "",
        &[
            (0, 0, 100.0, 50.0, 300.0, 200.0),
            (0, 1, 600.0, 80.0, 200.0, 150.0),
        ],
    )
}

/// The image is the bounding box of the outer rectangles (frame plus its own
/// bands): x 24..812, y 38..314 in the stored coordinates.
#[test]
fn a_free_figure_is_the_bounding_box_of_its_outer_rectangles() {
    let layout = layout_of(&two_cells());
    assert_eq!(layout.placement, LayerPlacement::Free);
    assert!(layout.is_explicit());
    assert_eq!(layout.size, (788, 276));
    assert_eq!(layout.title_band, 0);
    assert_eq!(layout.cell_rect(0, 0), Some((0, 0, 388, 276)));
    assert_eq!(layout.frame_rect(0, 0), Some((76, 12, 300, 200)));
    assert_eq!(layout.cell_rect(0, 1), Some((500, 30, 288, 226)));
    assert_eq!(layout.frame_rect(0, 1), Some((576, 42, 200, 150)));
    assert_eq!(layout.free_origin, (24.0, 38.0));
    assert!(layout.column_breaks.is_empty() && layout.row_breaks.is_empty());
    assert!(layout.column_gutters.is_empty() && layout.frame_widths.is_empty());
    assert_eq!(layout.frame_rect(1, 0), None, "no such cell");
}

/// What is drawn is what the layout says.
#[test]
fn a_free_figure_is_drawn_where_its_layout_says() {
    let (layout, plot) = drawn(&two_cells());
    assert_eq!(
        frames(&plot),
        vec![((76, 12), (300, 200)), ((576, 42), (200, 150))]
    );
    assert_eq!(
        cells(&plot),
        vec![((0, 0), (388, 276)), ((500, 30), (288, 226))]
    );
    assert_eq!(layout.size, (788, 276));
}

/// Moving a cell to the left of the others grows the image on that side; the
/// cell that did not move keeps its place relative to the others. Witness: the
/// origin taken from the frames instead of the outer rectangles.
#[test]
fn moving_a_cell_left_grows_the_image_to_the_left() {
    let before = free(
        "",
        &[
            (0, 0, 0.0, 50.0, 300.0, 200.0),
            (0, 1, 600.0, 50.0, 200.0, 200.0),
        ],
    );
    let after = free(
        "",
        &[
            (0, 0, -100.0, 50.0, 300.0, 200.0),
            (0, 1, 600.0, 50.0, 200.0, 200.0),
        ],
    );
    let (b, a) = (layout_of(&before), layout_of(&after));
    assert_eq!(a.size.0, b.size.0 + 100);
    assert_eq!(a.size.1, b.size.1);
    let (b0, a0) = (b.frame_rect(0, 0).unwrap(), a.frame_rect(0, 0).unwrap());
    let (b1, a1) = (b.frame_rect(0, 1).unwrap(), a.frame_rect(0, 1).unwrap());
    assert_eq!(
        a0, b0,
        "the moved cell is the leftmost: it stays at the edge"
    );
    assert_eq!(a1.0, b1.0 + 100, "the other one is 100 pt further right");
    assert_eq!(a1.0 - a0.0, (b1.0 - b0.0) + 100);
    assert_eq!((a1.1, a1.2, a1.3), (b1.1, b1.2, b1.3));
}

/// A graph title adds its band on top and changes no width. Witness: the band
/// not taken off the cells' tops.
#[test]
fn the_graph_title_adds_its_band_on_top_of_a_free_figure() {
    let bare = layout_of(&two_cells());
    let mut titled_spec = two_cells();
    titled_spec.title = "Title".to_string();
    let titled = layout_of(&titled_spec);
    assert!(titled.title_band > 0);
    assert_eq!(titled.size.0, bare.size.0);
    assert_eq!(titled.size.1, bare.size.1 + titled.title_band);
    let (b, t) = (
        bare.frame_rect(0, 1).unwrap(),
        titled.frame_rect(0, 1).unwrap(),
    );
    assert_eq!(t.1, b.1 + titled.title_band);
    let plot = draw_at(&titled_spec, titled.size);
    assert_eq!(frames(&plot)[1].0, (t.0 as i32, t.1 as i32));
}

/// Left and Top of the figure are kept stored and ignored in free placement.
/// Witness: applied.
#[test]
fn the_figure_left_and_top_do_nothing_in_free_placement() {
    let plain = layout_of(&two_cells());
    let mut spec = two_cells();
    spec.figure_left = Some(300.0);
    spec.figure_top = Some(200.0);
    assert_eq!(layout_of(&spec), plain);
}

fn with_right_axis(mut spec: PlotSpec, column: NodeId, cell: usize) -> PlotSpec {
    let mut series = SeriesSpec::new(column);
    series.axis = SeriesAxis::Right;
    let panel = spec.panels.get_mut(cell).expect("panel");
    panel.right.visible = true;
    panel.series.push(series);
    spec
}

/// Fixed (#405) in free placement: each cell reserves one axis on each side, so
/// adding a right axis changes neither the image nor any frame. Witness: the
/// reserve floors removed.
#[test]
fn a_fixed_free_figure_keeps_its_size_when_an_axis_comes_in() {
    let (_, column) = project_with_column();
    let mut bare = two_cells();
    bare.fixed_figure = true;
    let with_axis = with_right_axis(bare.clone(), column, 0);
    let (a, b) = (layout_of(&bare), layout_of(&with_axis));
    assert_eq!(b.size, a.size);
    assert_eq!(b.frame_rect(0, 0), a.frame_rect(0, 0));
    assert_eq!(b.frame_rect(0, 1), a.frame_rect(0, 1));
    assert!(!b.fixed_overflow);
    // The reserve is the same on the four sides of every cell: 76 pt left and
    // right, 64 pt above and below.
    assert_eq!(a.frame_rect(0, 0).map(|f| f.0), Some(76));
    // From the left reserve of the first cell to the right reserve of the last.
    assert_eq!(a.size.0, 76 + (800 - 100) + 76);
    let plot = draw_at(&with_axis, b.size);
    assert_eq!(frames(&plot)[0], ((76, 64), (300, 200)));
}

/// An axis beyond the reserve, or a title, still grows a fixed figure and is
/// reported.
#[test]
fn a_title_grows_a_fixed_free_figure_and_is_reported() {
    let mut spec = two_cells();
    spec.fixed_figure = true;
    assert!(!layout_of(&spec).fixed_overflow);
    spec.title = "Title".to_string();
    assert!(layout_of(&spec).fixed_overflow);
}

/// A grid on 2 x 2 with a title and a right axis goes to free placement
/// without anything moving: same size, same frame in every cell. The way back
/// gives the same rows, columns and frame vectors.
#[test]
fn grid_to_free_and_back_keeps_the_figure_and_the_grid() {
    let (_, column) = project_with_column();
    let mut grid = framed(
        with_right_axis(grid("Title", 2, 2), column, 1),
        &[300.0, 200.0],
        &[180.0, 120.0],
    );
    grid.panels.get_mut(2).expect("panel").title = "Panel".to_string();
    let grid_layout = layout_of(&grid);
    let probe = mute((1, 1)).into_drawing_area();
    let frames_out = pipeline::free_frames_from_grid(&grid, &probe)
        .expect("layout")
        .expect("a grid with stored frames");
    let mut spec = grid.clone();
    assert!(compose::set_free_placement(&mut spec, &frames_out));
    let free_layout = layout_of(&spec);
    assert_eq!(free_layout.size, grid_layout.size);
    for (row, column) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
        assert_eq!(
            free_layout.frame_rect(row, column),
            grid_layout.frame_rect(row, column),
            "cell ({row}, {column})"
        );
    }
    assert!(compose::set_grid_placement(&mut spec));
    assert_eq!(spec.rows(), grid.rows());
    assert_eq!(spec.columns(), grid.columns());
    assert_eq!(spec.frame_widths, grid.frame_widths);
    assert_eq!(spec.frame_heights, grid.frame_heights);
    assert_eq!(
        spec.panels
            .iter()
            .map(|p| (p.row, p.column))
            .collect::<Vec<_>>(),
        grid.panels
            .iter()
            .map(|p| (p.row, p.column))
            .collect::<Vec<_>>()
    );
    assert_eq!(layout_of(&spec), grid_layout);
}

#[test]
fn a_legacy_graph_has_no_free_frames_to_give() {
    let probe = mute((1, 1)).into_drawing_area();
    assert_eq!(
        pipeline::free_frames_from_grid(&grid("", 1, 2), &probe).expect("layout"),
        None
    );
    assert_eq!(
        pipeline::free_frames_from_grid(&two_cells(), &probe).expect("layout"),
        None,
        "already free"
    );
}

/// A free graph is never legacy: its frames are not to be fixed.
#[test]
fn a_free_graph_has_no_legacy_frames() {
    let probe = mute((1, 1)).into_drawing_area();
    assert_eq!(
        pipeline::legacy_frames(&two_cells(), &probe).expect("layout"),
        None
    );
}

/// Overlays share the frame of their base and do not make a cell of their own.
#[test]
fn an_overlay_layer_shares_the_cell_of_its_base() {
    let mut spec = two_cells();
    let overlay = PanelSpec::overlay_on(&spec.panels[0], OverlaySpec::new(true, true));
    let mut panels: Vec<PanelSpec> = spec.panels.iter().cloned().collect();
    panels.insert(1, overlay);
    spec.panels = Panels::new(panels);
    let layout = layout_of(&spec);
    assert_eq!(layout.free_cells.len(), 2);
    assert_eq!(
        layout.free_cells[1].base, 2,
        "keyed by the base layer index"
    );
    let plot = draw_at(&spec, layout.size);
    assert_eq!(plot.panels.len(), 3);
    assert_eq!(plot.panels[0].pixel_origin, plot.panels[1].pixel_origin);
}

/// Hostile identities (beyond the grid limits) do not confuse the cells.
#[test]
fn free_cells_are_keyed_by_identity_not_by_grid_position() {
    let spec = free(
        "",
        &[
            (0, 0, 0.0, 0.0, 200.0, 100.0),
            (usize::MAX - 1, 5, 400.0, 0.0, 200.0, 100.0),
        ],
    );
    let layout = layout_of(&spec);
    assert_eq!(layout.free_cells.len(), 2);
    assert_eq!(layout.frame_rect(usize::MAX - 1, 5).map(|f| f.2), Some(200));
    let plot = draw_at(&spec, layout.size);
    assert_eq!(plot.omitted_panels, 0);
}

#[test]
fn a_layer_goes_beside_a_free_cell_without_overlapping() {
    let spec = two_cells();
    let probe = mute((1, 1)).into_drawing_area();
    // Right of cell 0: its outer rectangle ends at x 412; the next cell's
    // outer rectangle starts at 524, which the new one (frame + 88 pt of
    // bands) would hit, so it goes past it: outer left 812, frame left 888.
    let right = pipeline::place_beside(&spec, &probe, 0, pipeline::BesideSide::Right)
        .expect("layout")
        .expect("a free graph");
    assert_eq!(
        (right.left, right.top, right.width, right.height),
        (888.0, 50.0, 300.0, 200.0)
    );
    // Below cell 0: same left, under its outer rectangle (bottom at 314).
    let below = pipeline::place_beside(&spec, &probe, 0, pipeline::BesideSide::Below)
        .expect("layout")
        .expect("a free graph");
    assert_eq!(
        (below.left, below.top, below.width, below.height),
        (100.0, 326.0, 300.0, 200.0)
    );
    assert_eq!(
        pipeline::place_beside(&grid("", 1, 1), &probe, 0, pipeline::BesideSide::Right)
            .expect("layout"),
        None
    );
}

/// #503: Left and Above mirror Right and Below: the new frame sits left of /
/// above the base cell, and steps past an obstacle on that side. Witness: the
/// step goes to the obstacle's far edge instead of `o.0 - width`.
#[test]
fn a_layer_goes_left_of_or_above_a_free_cell_stepping_past_obstacles() {
    let spec = two_cells();
    let probe = mute((1, 1)).into_drawing_area();
    let place = |panel, side| {
        pipeline::place_beside(&spec, &probe, panel, side)
            .expect("layout")
            .expect("a free graph")
    };
    // Left of cell 0 (frame left 100, outer left 12): the free place is just
    // left of its outer rectangle, same top and size.
    let left = place(0, pipeline::BesideSide::Left);
    assert_eq!(
        (left.top, left.width, left.height),
        (50.0, 300.0, 200.0),
        "same top and size"
    );
    assert!(
        left.left < 100.0 - 300.0,
        "entirely left of cell 0: {left:?}"
    );
    // Left of cell 1 (200 x 150): cell 0 (outer 12..412) is in the way, so the
    // new outer rectangle ends at 12: frame left 12 - 288 + 88.
    let skipped = place(1, pipeline::BesideSide::Left);
    assert_eq!(
        (skipped.left, skipped.top, skipped.width),
        (-188.0, 80.0, 200.0),
        "stepped past the obstacle"
    );
    // Above cell 0: same left, over its outer rectangle.
    let above = place(0, pipeline::BesideSide::Above);
    assert_eq!(
        (above.left, above.width, above.height),
        (100.0, 300.0, 200.0)
    );
    assert!(above.top + above.height < 50.0, "{above:?}");
}

/// A panel title takes a band inside its cell's outer rectangle, above the
/// frame: the frame does not move, the cell grows upward (and the image with
/// it when it is the topmost). Witness: the band left out of the top of the
/// outer rectangle.
#[test]
fn a_panel_title_grows_its_free_cell_upward_and_leaves_the_frame_alone() {
    let mut spec = free("", &[(0, 0, 100.0, 80.0, 300.0, 200.0)]);
    let bare = layout_of(&spec);
    spec.panels.get_mut(0).expect("panel").title = "Panel".to_string();
    let titled = layout_of(&spec);
    let band = titled.size.1 - bare.size.1;
    assert!(band > 0);
    assert_eq!(titled.size.0, bare.size.0);
    assert_eq!(
        titled.frame_rect(0, 0).map(|f| (f.2, f.3)),
        Some((300, 200))
    );
    assert_eq!(
        titled.frame_rect(0, 0).map(|f| f.1),
        bare.frame_rect(0, 0).map(|f| f.1 + band)
    );
    let plot = draw_at(&spec, titled.size);
    let f = titled.frame_rect(0, 0).unwrap();
    assert_eq!(frames(&plot)[0], ((f.0 as i32, f.1 as i32), (f.2, f.3)));
}

// ---------------------------------------------------------------------------
// Stacking of free cells (#398)
// ---------------------------------------------------------------------------

use stokesforge_render::hit::{component_at, PlotComponent};

/// Two cells whose frames and outer rectangles overlap; cell 1 is in front.
fn overlapping() -> PlotSpec {
    free(
        "",
        &[
            (0, 0, 100.0, 50.0, 300.0, 200.0),
            (0, 1, 250.0, 100.0, 300.0, 200.0),
        ],
    )
}

/// A pixel inside both plot areas.
fn shared_point(plot: &DrawnPlot) -> (f64, f64) {
    let (a, b) = (&plot.panels[0], &plot.panels[1]);
    let x = f64::from(b.pixel_origin.0) + 10.0;
    let y = f64::from(b.pixel_origin.1) + 10.0;
    for p in [a, b] {
        assert!(x < f64::from(p.pixel_origin.0 + p.pixel_size.0 as i32));
        assert!(x > f64::from(p.pixel_origin.0));
        assert!(y < f64::from(p.pixel_origin.1 + p.pixel_size.1 as i32));
        assert!(y > f64::from(p.pixel_origin.1));
    }
    (x, y)
}

/// `free_cells` runs back to front. Witness: spec order kept.
#[test]
fn free_cells_are_listed_back_to_front() {
    let mut spec = overlapping();
    assert_eq!(
        layout_of(&spec)
            .free_cells
            .iter()
            .map(|c| c.base)
            .collect::<Vec<_>>(),
        [0, 1]
    );
    assert!(compose::bring_to_front(&mut spec, 0));
    assert_eq!(
        layout_of(&spec)
            .free_cells
            .iter()
            .map(|c| c.base)
            .collect::<Vec<_>>(),
        [1, 0]
    );
}

/// On the shared area the front cell's plot area is returned. Witness: the
/// forward scan returns the cell with the lowest index.
#[test]
fn a_click_on_the_shared_area_picks_the_front_cell() {
    let mut spec = overlapping();
    let (_, plot) = drawn(&spec);
    let (x, y) = shared_point(&plot);
    assert_eq!(
        component_at(&plot, x, y),
        Some(PlotComponent::PlotArea { panel: 1 })
    );
    assert!(compose::bring_to_front(&mut spec, 0));
    let (_, plot) = drawn(&spec);
    assert_eq!(plot.panels[0].cell_rank, 1);
    assert_eq!(plot.panels[1].cell_rank, 0);
    let (x, y) = shared_point(&plot);
    assert_eq!(
        component_at(&plot, x, y),
        Some(PlotComponent::PlotArea { panel: 0 })
    );
}

/// An annotation of the back cell hidden under the front cell is not
/// returned. Witness: the occlusion filter removed.
#[test]
fn an_object_hidden_under_the_front_cell_is_not_picked() {
    let spec = overlapping();
    let (_, mut plot) = drawn(&spec);
    let (x, y) = shared_point(&plot);
    plot.panels[0]
        .annotations
        .push(stokesforge_render::pipeline::DrawnAnnotation {
            index: 0,
            center: (x, y),
            size: (40, 20),
            rotation: 0.0,
        });
    assert_eq!(
        component_at(&plot, x, y),
        Some(PlotComponent::PlotArea { panel: 1 })
    );
    // Away from the front cell it is picked again.
    let back = &plot.panels[0];
    let free_x = f64::from(back.pixel_origin.0) + 5.0;
    let free_y = f64::from(back.pixel_origin.1) + 5.0;
    plot.panels[0]
        .annotations
        .push(stokesforge_render::pipeline::DrawnAnnotation {
            index: 1,
            center: (free_x, free_y),
            size: (8, 8),
            rotation: 0.0,
        });
    assert_eq!(
        component_at(&plot, free_x, free_y),
        Some(PlotComponent::Annotation { panel: 0, index: 1 })
    );
}

/// The graph title anchor reads layer 0 whatever the drawing order. Witness:
/// the anchor read on the first layer drawn.
#[test]
fn the_title_anchor_does_not_move_with_the_stacking() {
    let mut spec = overlapping();
    spec.title = "T".to_string();
    spec.title_visible = true;
    spec.title_anchor = Some(stokesforge_plot::TextAnchor::new(0.5, 0.5));
    let before = drawn(&spec).1.title.expect("title").center;
    assert!(compose::send_to_back(&mut spec, 1));
    assert_eq!(drawn(&spec).1.title.expect("title").center, before);
    assert!(compose::bring_to_front(&mut spec, 1));
    assert_eq!(drawn(&spec).1.title.expect("title").center, before);
}

// ---- Total image size (#407) ----

use stokesforge_render::pipeline::{fit_figure_size, FittedFigure, SizeAxis};

fn fit(spec: &PlotSpec, axis: SizeAxis, target: f64) -> Option<FittedFigure> {
    let probe = mute((1, 1)).into_drawing_area();
    fit_figure_size(spec, &probe, axis, target).expect("fit")
}

/// The spec with the fit applied, and what the fit said.
fn fitted(spec: &PlotSpec, axis: SizeAxis, target: f64) -> (PlotSpec, FittedFigure) {
    let result = fit(spec, axis, target).expect("a fit");
    let mut out = spec.clone();
    result.apply_to(&mut out);
    (out, result)
}

/// Frames 300 and 100 wide under a bare grid: the image is the frames plus the
/// bands, the ratio of the frames is kept. Witness: the bands forgotten (the
/// image would be 500 minus nothing, 500 - 152 left to the frames is not used).
#[test]
fn fitting_the_width_of_a_grid_keeps_the_frame_ratio_and_the_bands() {
    let spec = framed(grid("", 1, 2), &[300.0, 100.0], &[150.0]);
    let before = layout_of(&spec);
    let (out, result) = fitted(&spec, SizeAxis::Width, 500.0);
    let layout = layout_of(&out);
    assert_eq!(layout.size.0, 500);
    assert!(!result.raised);
    let (w0, w1) = (out.frame_widths[0], out.frame_widths[1]);
    assert!((w0 / w1 - 3.0).abs() < 1e-9, "ratio 3:1, got {w0} / {w1}");
    assert_eq!(out.frame_heights, spec.frame_heights);
    assert_eq!(layout.column_gutters, before.column_gutters, "bands stay");
}

/// Fixed and an explicit Left: the plan's gutters would miss the reserve and
/// the override. Witness: the gutters taken from the plans, not the layout.
#[test]
fn fitting_a_fixed_figure_with_left_set_lands_on_the_target() {
    let mut spec = fixed(framed(grid("", 1, 1), &[300.0], &[200.0]));
    spec.figure_left = Some(150.0);
    let layout = layout_of(&spec);
    let (out, _) = fitted(&spec, SizeAxis::Width, 600.0);
    let after = layout_of(&out);
    assert_eq!(after.size.0, 600);
    assert_eq!(after.column_gutters, layout.column_gutters);
}

/// Below the range the frames stop at the smallest bound and the minimum is
/// given. Witness: no clamp (frames would go negative or below 36).
#[test]
fn a_target_below_the_range_is_raised_to_the_minimum() {
    let spec = framed(grid("", 1, 2), &[300.0, 100.0], &[150.0]);
    let bands = layout_of(&spec).size.0 as f64 - 400.0;
    let result = fit(&spec, SizeAxis::Width, 10.0).expect("a fit");
    assert!(result.raised);
    let FittedFrames::Grid { widths, .. } = &result.frames else {
        panic!("a grid")
    };
    assert!((widths[1] - 36.0).abs() < 1e-9, "the smallest frame at 36");
    assert!((widths[0] - 108.0).abs() < 1e-9, "the ratio is kept");
    assert!((result.range.0 - (bands + 144.0)).abs() < 1e-9);
    let high = fit(&spec, SizeAxis::Width, 1e9).expect("a fit");
    assert!(high.raised);
    let FittedFrames::Grid { widths, .. } = &high.frames else {
        panic!("a grid")
    };
    assert!((widths[0] - 2000.0).abs() < 1e-9, "the largest at 2000");
}

use stokesforge_render::pipeline::FittedFrames;

/// Free, three layers: the top-left layer keeps its left and top, the gaps
/// scale, and the image is the target to the point. Witness: scaling about
/// the page origin, or the widths alone.
#[test]
fn fitting_a_free_graph_scales_about_the_top_left_layer() {
    let spec = free(
        "",
        &[
            (0, 0, 100.0, 50.0, 200.0, 100.0),
            (0, 1, 400.0, 50.0, 200.0, 100.0),
            (1, 0, 100.0, 300.0, 300.0, 100.0),
        ],
    );
    let before = layout_of(&spec);
    let target = f64::from(before.size.0) * 1.5;
    let (out, result) = fitted(&spec, SizeAxis::Width, target);
    assert!(!result.raised);
    let size = layout_of(&out).size.0;
    assert!(
        (f64::from(size) - target).abs() <= 0.5,
        "got {size}, wanted {target}"
    );
    let frame = |i: usize| out.panels[i].sanitized_free_frame();
    assert_eq!((frame(0).left, frame(0).top), (100.0, 50.0), "anchor");
    let scale = frame(0).width / 200.0;
    assert!(scale > 1.0);
    assert!(
        (frame(1).left - (100.0 + 300.0 * scale)).abs() < 1e-9,
        "gap"
    );
    assert!((frame(2).width - 300.0 * scale).abs() < 1e-9);
    assert_eq!(frame(1).height, 100.0, "the height axis is untouched");
    assert_eq!(frame(2).top, 300.0);
}

/// The height of a free graph counts the graph title band.
#[test]
fn fitting_the_height_of_a_free_graph_counts_the_title_band() {
    let mut spec = two_cells();
    spec.title = "T".to_string();
    let (out, _) = fitted(&spec, SizeAxis::Height, 500.0);
    assert!((i64::from(layout_of(&out).size.1) - 500).abs() <= 1);
}

/// A legacy graph has nothing to scale: the caller fixes its frames first.
#[test]
fn a_legacy_graph_has_no_figure_to_fit() {
    assert!(fit(&grid("", 1, 1), SizeAxis::Width, 500.0).is_none());
}

// ---- Page of a Free graph (#426) ----

fn with_page(mut spec: PlotSpec, page: (f64, f64, f64, f64)) -> PlotSpec {
    spec.free_page = Some(stokesforge_plot::FreePage {
        left: page.0,
        top: page.1,
        width: page.2,
        height: page.3,
    });
    spec
}

/// A page larger than the boxes is the figure; boxes inside it change
/// nothing. Witness: the page ignored (the figure stays the bounding box).
#[test]
fn a_page_is_the_minimum_figure() {
    let spec = with_page(two_cells(), (0.0, 0.0, 1000.0, 500.0));
    let layout = layout_of(&spec);
    assert_eq!(layout.size, (1000, 500));
    let page = layout.free_page_rect().expect("free");
    assert_eq!(
        (page.left, page.top, page.width, page.height),
        (0.0, 0.0, 1000.0, 500.0)
    );
    // Without a page: today's bounding box.
    assert_eq!(layout_of(&two_cells()).size, (788, 276));
    assert_eq!(
        layout_of(&two_cells()).free_page_rect().map(|p| p.width),
        Some(788.0)
    );
    assert_eq!(layout_of(&grid("", 1, 1)).free_page_rect(), None);
}

/// Content leaving the page grows the figure past it.
#[test]
fn content_outside_the_page_grows_the_figure() {
    // Boxes span x 24..812, y 38..314; the page covers only the left part.
    let spec = with_page(two_cells(), (24.0, 38.0, 400.0, 100.0));
    assert_eq!(layout_of(&spec).size, (788, 276));
}

/// The title band comes on top of the page height.
#[test]
fn the_page_excludes_the_title_band() {
    let mut spec = with_page(two_cells(), (0.0, 0.0, 1000.0, 500.0));
    spec.title = "T".to_string();
    let layout = layout_of(&spec);
    assert!(layout.title_band > 0);
    assert_eq!(layout.size.1, 500 + layout.title_band);
    let page = layout.free_page_rect().expect("free");
    assert_eq!((page.width, page.height), (1000.0, 500.0));
}

/// Fitting a Free graph with a page: the page takes the target, the boxes
/// scale with it, the figure lands on the target.
#[test]
fn fitting_a_page_scales_the_boxes_with_the_page() {
    let spec = with_page(two_cells(), (0.0, 0.0, 1000.0, 500.0));
    let (out, result) = fitted(&spec, SizeAxis::Width, 500.0);
    assert!(!result.raised);
    let page = out.free_page.expect("page written");
    assert_eq!((page.width, page.height, page.left), (500.0, 500.0, 0.0));
    assert_eq!(result.page, Some(page));
    assert_eq!(layout_of(&out).size, (500, 500));
    // The right box (outer 500..788 + 24 = stored 524..812) halves with the page.
    let frame = out.panels[1].sanitized_free_frame();
    assert!(frame.left < 600.0 && frame.width < 200.0);
    // Height with a title: target includes the band.
    let mut titled = spec.clone();
    titled.title = "T".to_string();
    let band = f64::from(layout_of(&titled).title_band);
    let (out, _) = fitted(&titled, SizeAxis::Height, 400.0);
    assert_eq!(out.free_page.expect("page").height, 400.0 - band);
    assert_eq!(f64::from(layout_of(&out).size.1), 400.0);
    // A graph without a page: no page written.
    assert_eq!(fitted(&two_cells(), SizeAxis::Width, 900.0).1.page, None);
}

// ---- Adding axes on a Free graph (#426) ----

/// A right axis added to a Free graph with no page makes the image bigger and
/// leaves every plot area where it is and as large as it was. Witness: the
/// image held (`fixed_figure`) fails the growth assertion.
#[test]
fn a_right_axis_grows_a_free_image_and_keeps_the_plot_areas() {
    let (_, column) = project_with_column();
    let bare = two_cells();
    let with_axis = with_right_axis(bare.clone(), column, 1);
    let (a, b) = (layout_of(&bare), layout_of(&with_axis));
    assert!(
        b.size.0 > a.size.0,
        "{:?} not wider than {:?}",
        b.size,
        a.size
    );
    assert_eq!(b.size.1, a.size.1);
    assert_eq!(b.frame_rect(0, 0), a.frame_rect(0, 0));
    assert_eq!(b.frame_rect(0, 1), a.frame_rect(0, 1));
}

/// With a page and slack, the image stays while the bands fit inside the page;
/// once they leave it the image grows past the page. Witness: the union of the
/// page with the content removed.
#[test]
fn with_a_page_a_right_axis_grows_the_image_only_when_the_bands_leave_it() {
    let (_, column) = project_with_column();
    // The boxes end at 812; the right axis needs 64 more.
    let roomy = with_page(two_cells(), (0.0, 0.0, 1000.0, 500.0));
    let with_axis = with_right_axis(roomy.clone(), column, 1);
    let (a, b) = (layout_of(&roomy), layout_of(&with_axis));
    assert_eq!(a.size, (1000, 500));
    assert_eq!(b.size, a.size, "the slack of the page takes the axis");
    assert_eq!(b.frame_rect(0, 1), a.frame_rect(0, 1));
    let tight = with_page(two_cells(), (0.0, 0.0, 830.0, 500.0));
    let with_axis = with_right_axis(tight.clone(), column, 1);
    let (a, b) = (layout_of(&tight), layout_of(&with_axis));
    assert_eq!(a.size.0, 830);
    assert!(b.size.0 > 830, "the axis leaves the page: {:?}", b.size);
    assert_eq!(b.frame_rect(0, 1), a.frame_rect(0, 1));
}

// ---------------------------------------------------------------------------
// Colour bar outside the frame (#499, step C)
// ---------------------------------------------------------------------------

use stokesforge_core::column::{ColumnMeta, ColumnType, ValueBlock};
use stokesforge_plot::{ColorBarPosition, ColorBarSegment, ColorBarSpec, TextTarget};

/// A bar of group 1, with a title and a break label so that every row of its
/// band is present.
fn bar(position: ColorBarPosition) -> ColorBarSpec {
    ColorBarSpec {
        segments: vec![
            ColorBarSegment {
                label: "switch".into(),
                ..ColorBarSegment::new(1)
            },
            ColorBarSegment::new(2),
        ],
        position,
        title: "t (min)".into(),
        ..ColorBarSpec::default()
    }
}

/// A project whose two groups of curves carry an x' (the value of the bar).
fn bar_project() -> (Project, Vec<NodeId>) {
    let mut project = Project::new("Bar").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("sheet");
    let mut ids = Vec::new();
    for (name, x_prime) in [
        ("X", None),
        ("A", Some(0.0)),
        ("B", Some(57.0)),
        ("C", Some(1.0)),
    ] {
        let column = Column::from_block(
            ColumnType::Numeric,
            ValueBlock::Float(vec![1.0, 2.0, 3.0]),
            ColumnMeta {
                x_prime,
                ..ColumnMeta::default()
            },
        )
        .expect("column");
        ids.push(
            project
                .add_column(sheet, None, Some(name), column)
                .expect("column"),
        );
    }
    (project, ids)
}

fn with_bar(mut spec: PlotSpec, ids: &[NodeId], bar: Option<ColorBarSpec>) -> PlotSpec {
    let panel = spec.panels.get_mut(0).expect("panel");
    for (y, group) in [(1, 1), (2, 1), (3, 2)] {
        let mut series = SeriesSpec::new_xy(ids[0], ids[y]);
        series.group = Some(group);
        panel.series.push(series);
    }
    panel.color_bar = bar;
    // The x axis writes a title: its zone is used, the bar goes past it.
    panel.bottom.label = "t".into();
    panel.bottom.title_visible = true;
    spec
}

/// Same, with the x axis left without a title.
fn with_untitled_bar(mut spec: PlotSpec, ids: &[NodeId], bar: Option<ColorBarSpec>) -> PlotSpec {
    spec = with_bar(spec, ids, bar);
    spec.panels.get_mut(0).expect("panel").bottom.label = String::new();
    spec
}

/// The bar band of a graph in a grid with stored frames: the image grows by
/// the band under the frame, the frame keeps its size and its place, and the
/// bar is drawn inside the band, under the axis area.
/// Witness: `band` returning `(0, 0)` fails the three assertions.
#[test]
fn a_colour_bar_below_the_frame_grows_the_image_and_never_moves_the_frame() {
    let (project, ids) = bar_project();
    let bare = with_bar(framed(grid("", 1, 1), &[300.0], &[200.0]), &ids, None);
    let spec = with_bar(
        framed(grid("", 1, 1), &[300.0], &[200.0]),
        &ids,
        Some(bar(ColorBarPosition::Below)),
    );
    let (bare_layout, layout) = (layout_of(&bare), layout_of(&spec));
    let band = bar_band(&spec);
    assert!(band.0 > 0 && band.1 == 0, "{band:?}");
    assert_eq!(layout.size.0, bare_layout.size.0);
    assert_eq!(layout.size.1, bare_layout.size.1 + band.0);
    assert_eq!(layout.frame_rect(0, 0), bare_layout.frame_rect(0, 0));

    let plot = draw_in(&project, &spec, layout.size);
    let bare_plot = draw_in(&project, &bare, bare_layout.size);
    assert_eq!(frames(&plot), frames(&bare_plot));
    let panel = &plot.panels[0];
    let text = panel
        .texts
        .iter()
        .find(|text| text.target == (TextTarget::ColorBar { panel: 0 }))
        .expect("the bar is drawn and listed for picking");
    let (frame_bottom, figure_height) = (
        (panel.pixel_origin.1 + panel.pixel_size.1 as i32) as f64,
        layout.size.1 as f64,
    );
    let (top, bottom) = (
        text.center.1 - text.size.1 as f64 / 2.0,
        text.center.1 + text.size.1 as f64 / 2.0,
    );
    // Below the frame and its 52-pixel axis area, inside the image.
    assert!(top >= frame_bottom + 52.0, "{top} vs {frame_bottom}");
    assert!(bottom <= figure_height, "{bottom} vs {figure_height}");
}

/// #614: the bar's own size grows its band Below the frame, the legend's font
/// stays as it is, and a legend size reaches the bar only while the bar's is
/// empty (the bar's wins). Witness: a band that reads the legend font only
/// leaves the first comparison equal.
#[test]
fn the_bar_font_size_grows_its_own_band() {
    let (_, ids) = bar_project();
    let band_with = |bar_size: Option<f64>, legend_size: Option<f64>| {
        let mut own = bar(ColorBarPosition::Below);
        own.title = "Time".into();
        own.font.size = bar_size;
        let mut spec = with_bar(framed(grid("", 1, 1), &[300.0], &[200.0]), &ids, Some(own));
        spec.panels.get_mut(0).expect("panel").legend.font.size = legend_size;
        bar_band(&spec).0
    };
    let auto = band_with(None, None);
    assert!(band_with(Some(30.0), None) > auto);
    assert_eq!(
        band_with(Some(30.0), Some(8.0)),
        band_with(Some(30.0), None)
    );
    assert!(
        band_with(None, Some(30.0)) > auto,
        "Auto follows the legend"
    );
}

/// A bar on the right widens the image instead.
#[test]
fn a_colour_bar_on_the_right_widens_the_image_and_never_moves_the_frame() {
    let (_, ids) = bar_project();
    let bare = with_bar(framed(grid("", 1, 1), &[300.0], &[200.0]), &ids, None);
    let spec = with_bar(
        framed(grid("", 1, 1), &[300.0], &[200.0]),
        &ids,
        Some(bar(ColorBarPosition::Right)),
    );
    let (bare_layout, layout) = (layout_of(&bare), layout_of(&spec));
    let band = bar_band(&spec);
    assert!(band.1 > 0 && band.0 == 0, "{band:?}");
    assert_eq!(layout.size.0, bare_layout.size.0 + band.1);
    assert_eq!(layout.size.1, bare_layout.size.1);
    assert_eq!(layout.frame_rect(0, 0), bare_layout.frame_rect(0, 0));
}

/// The label column of a vertical bar is as wide as its widest label: a long
/// break label widens the band, a short one leaves no gap of the old fixed
/// 84 pixels.
/// Witness: a fixed label column makes the three widths equal.
#[test]
fn a_vertical_colour_bar_is_as_wide_as_its_widest_label() {
    let (_, ids) = bar_project();
    let right_with = |label: &str| {
        let mut bar = bar(ColorBarPosition::Right);
        bar.segments[0].label = label.into();
        let spec = with_bar(framed(grid("", 1, 1), &[300.0], &[200.0]), &ids, Some(bar));
        bar_band(&spec).1
    };
    let (short, long) = (right_with("a"), right_with("a very long break label"));
    let none = right_with("");
    assert!(long > short + 60, "{long} vs {short}");
    assert!(short > none, "a short label still takes its room");
    // Strip, markers, gaps, ticks, title row: far less than the old fixed
    // 6 + 10 + 12 + 8 + 40 + 84 + 22 = 182 pixels.
    assert!(short < 182 - 40, "{short}");
}

/// Same band in free placement; a fixed figure reports that it grew.
#[test]
fn a_colour_bar_band_also_grows_a_free_figure_and_a_fixed_one_reports_it() {
    let (_, ids) = bar_project();
    let cell = &[(0, 0, 100.0, 50.0, 300.0, 200.0)];
    let bare = with_bar(free("", cell), &ids, None);
    let spec = with_bar(free("", cell), &ids, Some(bar(ColorBarPosition::Below)));
    let (bare_layout, layout) = (layout_of(&bare), layout_of(&spec));
    let band = bar_band(&spec).0;
    assert!(band > 0);
    assert_eq!(layout.size.1, bare_layout.size.1 + band);
    assert_eq!(layout.frame_rect(0, 0), bare_layout.frame_rect(0, 0));

    let (mut bare, mut spec) = (bare, spec);
    bare.fixed_figure = true;
    spec.fixed_figure = true;
    let (bare_layout, layout) = (layout_of(&bare), layout_of(&spec));
    assert!(!bare_layout.fixed_overflow);
    assert!(layout.fixed_overflow, "the bar is not in the axis reserve");
    assert_eq!(layout.frame_rect(0, 0), bare_layout.frame_rect(0, 0));
}

/// A bar in a corner, a dragged one or a hidden one changes nothing around the
/// frame; a bar whose group has no segment is still the same size.
#[test]
fn a_colour_bar_inside_the_frame_or_hidden_asks_for_no_band() {
    use stokesforge_plot::TextAnchor;
    let (_, ids) = bar_project();
    let base = framed(grid("", 1, 1), &[300.0], &[200.0]);
    let bare = layout_of(&with_bar(base.clone(), &ids, None));
    let variants = [
        ColorBarSpec {
            position: ColorBarPosition::TopRight,
            ..bar(ColorBarPosition::Below)
        },
        ColorBarSpec {
            anchor: Some(TextAnchor::new(1.0, 1.0)),
            ..bar(ColorBarPosition::Below)
        },
        ColorBarSpec {
            visible: false,
            ..bar(ColorBarPosition::Below)
        },
    ];
    for variant in variants {
        let layout = layout_of(&with_bar(base.clone(), &ids, Some(variant)));
        assert_eq!(layout.size, bare.size);
    }
}

/// Without an x axis title the bar climbs into the title zone: right after the
/// tick labels instead of floating a title's height below the axis.
/// Witness: a `tuck_bottom` of 0 makes the three assertions fail.
#[test]
fn a_colour_bar_under_an_untitled_axis_starts_right_after_the_tick_labels() {
    let (project, ids) = bar_project();
    let base = framed(grid("", 1, 1), &[300.0], &[200.0]);
    let titled = with_bar(base.clone(), &ids, Some(bar(ColorBarPosition::Below)));
    let bare = with_untitled_bar(base.clone(), &ids, None);
    let spec = with_untitled_bar(base, &ids, Some(bar(ColorBarPosition::Below)));
    let (titled_layout, bare_layout, layout) =
        (layout_of(&titled), layout_of(&bare), layout_of(&spec));
    let tuck = titled_layout.size.1 - layout.size.1;
    assert!(tuck > 0, "the untitled figure is shorter by the title zone");
    assert_eq!(layout.frame_rect(0, 0), bare_layout.frame_rect(0, 0));

    let plot = draw_in(&project, &spec, layout.size);
    let panel = &plot.panels[0];
    let text = panel
        .texts
        .iter()
        .find(|text| text.target == (TextTarget::ColorBar { panel: 0 }))
        .expect("the bar is drawn");
    let frame_bottom = (panel.pixel_origin.1 + panel.pixel_size.1 as i32) as f64;
    let top = text.center.1 - text.size.1 as f64 / 2.0;
    let bottom = text.center.1 + text.size.1 as f64 / 2.0;
    // Past the tick labels (about 30 px, plus the clear margin), well before
    // the 52 px axis area.
    assert!(top < frame_bottom + 46.0, "{top} vs {frame_bottom}");
    assert!(bottom <= layout.size.1 as f64);
}

/// Two layers of one cell with a bar each stack their bands instead of
/// overlapping. Witness: `max` instead of the sum in `CellPlan::add` fails the
/// height and the overlap assertions.
#[test]
fn two_colour_bars_in_one_cell_stack_their_bands() {
    let (project, ids) = bar_project();
    let mut spec = with_bar(
        framed(grid("", 1, 1), &[300.0], &[200.0]),
        &ids,
        Some(bar(ColorBarPosition::Below)),
    );
    let single = layout_of(&spec);
    let mut second = spec.panels[0].clone();
    second.overlay = Some(OverlaySpec {
        x_top: false,
        y_right: false,
        layer: 0,
    });
    spec.panels.push(second);
    let layout = layout_of(&spec);
    let band = bar_band(&spec).0;
    assert_eq!(layout.size.1, single.size.1 + band);
    let plot = draw_in(&project, &spec, layout.size);
    let mut boxes: Vec<(f64, f64)> = plot
        .panels
        .iter()
        .flat_map(|panel| panel.texts.iter())
        .filter(|text| matches!(text.target, TextTarget::ColorBar { .. }))
        .map(|text| {
            (
                text.center.1 - text.size.1 as f64 / 2.0,
                text.center.1 + text.size.1 as f64 / 2.0,
            )
        })
        .collect();
    assert_eq!(boxes.len(), 2);
    boxes.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(boxes[0].1 <= boxes[1].0, "{boxes:?}");
}

/// A legacy graph (no stored frames) reserves the band too: the figure keeps
/// its size and the bar sits inside it, under the frame.
/// Witness: dropping the margin for the legacy path puts the bar over the axis.
#[test]
fn a_colour_bar_below_a_legacy_graph_reserves_its_band_inside_the_figure() {
    let (project, ids) = bar_project();
    let spec = with_bar(grid("", 1, 1), &ids, Some(bar(ColorBarPosition::Below)));
    let layout = layout_of(&spec);
    assert!(!layout.is_explicit());
    let plot = draw_in(&project, &spec, layout.size);
    let panel = &plot.panels[0];
    let text = panel
        .texts
        .iter()
        .find(|text| text.target == (TextTarget::ColorBar { panel: 0 }))
        .expect("the bar is drawn");
    let frame_bottom = (panel.pixel_origin.1 + panel.pixel_size.1 as i32) as f64;
    let top = text.center.1 - text.size.1 as f64 / 2.0;
    assert!(top >= frame_bottom + 52.0, "{top} vs {frame_bottom}");
    assert!(text.center.1 + text.size.1 as f64 / 2.0 <= layout.size.1 as f64);
}

/// #743: a legacy graph with a colour bar is given, at its first edit, the
/// plot area it is drawn with, so fixing its frames moves nothing and the
/// figure keeps its size. Below and on the right, with the x axis titled (the
/// bar goes past the title) and untitled (the bar climbs into its zone).
/// Witness: frames measured without the bar band are larger than the drawn
/// plot area, and the explicit grid then adds the band around them (the
/// figure grew from 480 x 360 to 480 x 388 pt).
#[test]
fn fixing_a_legacy_graph_with_a_colour_bar_keeps_its_figure() {
    let (project, ids) = bar_project();
    for position in [ColorBarPosition::Below, ColorBarPosition::Right] {
        for spec in [
            with_bar(grid("", 1, 1), &ids, Some(bar(position.clone()))),
            with_untitled_bar(grid("Title", 1, 1), &ids, Some(bar(position.clone()))),
        ] {
            let legacy_layout = layout_of(&spec);
            let legacy = draw_in(&project, &spec, legacy_layout.size);
            let (widths, heights) = legacy_frames_of(&spec).expect("legacy");
            assert_eq!(
                (widths[0] as u32, heights[0] as u32),
                legacy.panels[0].pixel_size,
                "{position:?}: the frames are the drawn plot area"
            );
            let mut fixed = spec.clone();
            fixed.frame_widths = widths;
            fixed.frame_heights = heights;
            let layout = layout_of(&fixed);
            assert_eq!(layout.size, legacy_layout.size, "{position:?}: same figure");
            let plot = draw_in(&project, &fixed, layout.size);
            assert_eq!(frames(&plot), frames(&legacy), "{position:?}: same frame");
        }
    }
}

/// #505: the slack is empty space outside the outer cells. A row shrunk by 50
/// with 50 of slack below has the size of the figure before, the same frame
/// position, and the grid outline stops 50 above the image bottom. Witness:
/// `ExplicitGrid::build` ignoring the slack (the image shrinks by 50).
#[test]
fn a_grid_slack_keeps_the_image_size_and_leaves_the_space_outside_the_grid() {
    let whole = framed(grid("", 1, 1), &[300.0], &[200.0]);
    let mut shrunk = framed(grid("", 1, 1), &[300.0], &[150.0]);
    shrunk.grid_slack = Some(stokesforge_plot::GridSlack {
        bottom: 50.0,
        ..Default::default()
    });
    let (a, b) = (layout_of(&whole), layout_of(&shrunk));
    assert_eq!(a.size, b.size, "the page keeps its size");
    assert_eq!(b.grid_slack, [0, 0, 0, 50]);
    assert_eq!(a.grid_slack, [0; 4]);
    let outline = b.grid_outline().expect("outline");
    assert_eq!(outline.3, b.size.1 - 50, "50 above the image bottom");
    assert_eq!(outline.0, 0);
    assert_eq!(outline.2, b.size.0);
    assert_eq!(b.frame_rect(0, 0), Some((76, 12, 300, 150)));
    assert_eq!(a.frame_rect(0, 0).map(|r| (r.0, r.1)), Some((76, 12)));
    // Drawn: the frame sits where the layout says, whichever the slack.
    let (layout, plot) = drawn(&shrunk);
    assert_eq!(frames(&plot), vec![((76, 12), (300, 150))]);
    assert_eq!(layout.size, a.size);
}

/// #505: a slack on the left and top moves the frames by that much and grows
/// the image; a hostile one is bounded (invariant 10).
#[test]
fn a_slack_on_the_left_and_top_moves_the_frames_and_a_hostile_one_is_bounded() {
    let mut spec = framed(grid("", 1, 1), &[300.0], &[200.0]);
    let plain = layout_of(&spec);
    spec.grid_slack = Some(stokesforge_plot::GridSlack {
        left: 20.0,
        top: 10.0,
        ..Default::default()
    });
    let slacked = layout_of(&spec);
    assert_eq!(slacked.size, (plain.size.0 + 20, plain.size.1 + 10));
    assert_eq!(slacked.frame_rect(0, 0), Some((96, 22, 300, 200)));
    assert_eq!(
        slacked.grid_outline(),
        Some((20, 10, slacked.size.0, slacked.size.1))
    );
    for hostile in [f64::NAN, -5.0, 1e12, f64::INFINITY] {
        spec.grid_slack = Some(stokesforge_plot::GridSlack {
            left: hostile,
            top: hostile,
            right: hostile,
            bottom: hostile,
        });
        let layout = layout_of(&spec);
        let bound = (stokesforge_plot::MAX_FRAME_SIZE + 500.0) as u32;
        assert!(
            layout.size.0 <= bound && layout.size.1 <= bound,
            "{hostile}: {:?}",
            layout.size
        );
    }
}

// ── #545: the graph text scale grows the bands, never the frame ──────────

/// A one-layer graph with stored frames, so that the bands are the whole
/// difference between two figures.
fn scaled_frame(scale: Option<f64>) -> PlotSpec {
    let mut spec = grid("", 1, 1);
    spec.frame_widths = vec![400.0];
    spec.frame_heights = vec![300.0];
    spec.text_scale = scale;
    spec
}

/// Witnesses: scale 100 % moved a band (the constant kept at its role size
/// would still pass this one), and a scale that leaves the bands alone (the
/// bands keep the fixed constants: the 200 % case fails).
#[test]
fn a_text_scale_grows_the_axis_bands_and_keeps_the_frame() {
    let plain = layout_of(&scaled_frame(None));
    let same = layout_of(&scaled_frame(Some(1.0)));
    assert_eq!(plain, same, "100 % is today's figure");
    let big = layout_of(&scaled_frame(Some(2.0)));
    assert_eq!(big.frame_widths, plain.frame_widths, "the frame stays");
    assert_eq!(big.frame_heights, plain.frame_heights, "the frame stays");
    // Ticks (30 / 46) and axis title (22 / 18) zones double their share.
    assert_eq!(big.row_gutters[0].1 - plain.row_gutters[0].1, 30 + 22);
    assert_eq!(big.column_gutters[0].0 - plain.column_gutters[0].0, 46 + 18);
    assert!(big.size.0 > plain.size.0 && big.size.1 > plain.size.1);
}

/// A scale under 100 % shrinks the default bands with the text, so the axis
/// title stays close to the ticks (#545); 100 % is today's figure. Witness:
/// keeping the fixed constants fails the first assert; shrinking from a
/// hand-set size (rather than the scale) fails the last.
#[test]
fn a_smaller_text_scale_shrinks_the_default_bands() {
    let plain = layout_of(&scaled_frame(None));
    let small = layout_of(&scaled_frame(Some(0.25)));
    // 52 and 64 at 25 %: 13 and 16.
    assert_eq!(plain.row_gutters[0].1 - small.row_gutters[0].1, 52 - 13);
    assert_eq!(
        plain.column_gutters[0].0 - small.column_gutters[0].0,
        64 - 16
    );
    assert_eq!(small.frame_widths, plain.frame_widths, "the frame stays");
    // The title zone shrinks in proportion: the band is not shrunk by more
    // than the scale.
    let half = layout_of(&scaled_frame(Some(0.5)));
    assert_eq!(plain.row_gutters[0].1 - half.row_gutters[0].1, 26);
    // A hand-set small title at 100 % leaves the bands alone.
    let mut spec = scaled_frame(None);
    let mut panel = spec.panels[0].clone();
    panel.bottom.title_font.size = Some(9.0);
    spec = spec.with_panels(Panels::new(vec![panel]));
    assert_eq!(layout_of(&spec), plain);
    // A title larger than the scaled default still grows its zone.
    let mut spec = scaled_frame(Some(0.5));
    let mut panel = spec.panels[0].clone();
    panel.bottom.title_font.size = Some(16.0);
    spec = spec.with_panels(Panels::new(vec![panel]));
    assert!(layout_of(&spec).row_gutters[0].1 > half.row_gutters[0].1);
}

/// A hand-set axis title size widens the band like the scale does, and only
/// its own axis.
#[test]
fn a_hand_set_axis_title_size_grows_its_own_band() {
    let plain = layout_of(&scaled_frame(None));
    let mut spec = scaled_frame(None);
    let mut panel = spec.panels[0].clone();
    panel.bottom.title_font.size = Some(32.0);
    spec = spec.with_panels(Panels::new(vec![panel]));
    let grown = layout_of(&spec);
    assert_eq!(grown.row_gutters[0].1 - plain.row_gutters[0].1, 22);
    assert_eq!(grown.column_gutters, plain.column_gutters);
}

/// The first and last tick numbers must fit: at 200 % the edge numbers are
/// measured at the scaled size, so the column gutter that holds them grows.
/// Witness: the edge reserve measured at the built-in tick size.
#[test]
fn the_edge_reserve_is_measured_at_the_resolved_tick_size() {
    let edge = |scale: Option<f64>| {
        let mut spec = scaled_frame(scale);
        let mut panel = spec.panels[0].clone();
        panel.bottom.auto_range = false;
        panel.bottom.range_min = Some(0.0);
        panel.bottom.range_max = Some(1.0);
        // Much larger left band than the edge needs: only the right gutter
        // can show the reserve.
        spec = spec.with_panels(Panels::new(vec![panel]));
        layout_of(&spec).column_gutters[0].1
    };
    let (plain, scaled) = (edge(None), edge(Some(4.0)));
    assert!(scaled > plain, "{scaled} vs {plain}");
}

/// A tick label size is per axis (#545): doubling the left numbers widens the
/// left band only (the tick depth zone, 46 pixels at 14), doubling the bottom
/// ones heightens the bottom band only (30). Witness: the size read from the
/// other axis, or ignored by the band.
#[test]
fn a_tick_label_size_grows_the_band_of_its_own_axis() {
    let plain = layout_of(&scaled_frame(None));
    let with = |edit: &dyn Fn(&mut stokesforge_plot::PanelSpec)| {
        let spec = scaled_frame(None);
        let mut panel = spec.panels[0].clone();
        edit(&mut panel);
        layout_of(&spec.with_panels(Panels::new(vec![panel])))
    };
    let left = with(&|panel| panel.left.tick_label_size = Some(28.0));
    assert_eq!(left.column_gutters[0].0 - plain.column_gutters[0].0, 46);
    assert_eq!(left.row_gutters, plain.row_gutters);
    let bottom = with(&|panel| panel.bottom.tick_label_size = Some(28.0));
    assert_eq!(bottom.row_gutters[0].1 - plain.row_gutters[0].1, 30);
    assert_eq!(bottom.column_gutters[0].0, plain.column_gutters[0].0);
    // A smaller hand-set size never shrinks today's band.
    let small = with(&|panel| panel.left.tick_label_size = Some(6.0));
    assert_eq!(small, plain);
}

/// A closed frame's mirrors reserve the 12 pt tick band only when they draw
/// marks outside the frame (#649): none or inward marks leave the plot area
/// of an open frame untouched.
#[test]
fn a_mirror_reserves_its_band_only_for_tick_marks_outside_the_frame() {
    use stokesforge_plot::TickDirection;
    let size_with = |closed: bool, ticks: Option<TickDirection>| {
        let mut spec = framed(grid("", 1, 1), &[300.0], &[200.0]);
        let panel = spec.panels.get_mut(0).expect("panel");
        panel.set_frame_closed(closed);
        if closed {
            for mirror in [&mut panel.top, &mut panel.right] {
                mirror.ticks = ticks.is_some();
                mirror.minor_ticks = false;
                if let Some(direction) = ticks {
                    mirror.tick_direction = direction;
                }
            }
        }
        let layout = layout_of(&spec);
        (layout.size, layout.frame_rect(0, 0))
    };
    let open = size_with(false, None);
    assert_eq!(size_with(true, None), open, "no marks: no band");
    assert_eq!(
        size_with(true, Some(TickDirection::In)),
        open,
        "inward marks: no band"
    );
    let outward = size_with(true, Some(TickDirection::Out));
    assert_eq!(outward.0, (open.0 .0 + 12, open.0 .1 + 12), "outward marks");
    assert_eq!(outward.1, open.1.map(|r| (r.0, r.1 + 12, r.2, r.3)));
    let both = size_with(true, Some(TickDirection::Both));
    assert_eq!(both.0, outward.0, "in and out marks reach outside too");
}

// #696: Scientific tick labels get their own room in the label band, so they do
// not touch the rotated axis title. The room follows the digits setting, never
// the data; the frame keeps its size and the image grows.
use stokesforge_plot::TickNotation;

/// The left axis of `cell` writes its numbers with `notation` and `digits`.
fn notated(mut spec: PlotSpec, cell: usize, notation: TickNotation, digits: u8) -> PlotSpec {
    let axis = &mut spec.panels.get_mut(cell).expect("panel").left;
    axis.tick_label_notation = notation;
    axis.tick_label_digits = digits;
    spec
}

/// The left axis of `cell` writes a title (the room keeps the labels clear of it).
fn titled(mut spec: PlotSpec, cell: usize) -> PlotSpec {
    let axis = &mut spec.panels.get_mut(cell).expect("panel").left;
    axis.label = "Y".into();
    axis.title_visible = true;
    spec
}

/// Scientific on a **titled** left axis.
fn scientific(spec: PlotSpec, cell: usize, digits: u8) -> PlotSpec {
    notated(titled(spec, cell), cell, TickNotation::Scientific, digits)
}

fn one_frame() -> PlotSpec {
    framed(grid("", 1, 1), &[300.0], &[200.0])
}

/// The room Scientific adds to the width of `spec` (2 digits unless said).
fn room_of(edit: impl Fn(PlotSpec) -> PlotSpec, digits: u8) -> u32 {
    let bare = layout_of(&titled(edit(one_frame()), 0));
    let sci = layout_of(&scientific(edit(one_frame()), 0, digits));
    assert_eq!(sci.size.1, bare.size.1, "the height never changes");
    sci.size.0 - bare.size.0
}

/// A Scientific left axis widens the image by the room and shifts the frame
/// right by it; the frame and the height keep their size. Witness: `left_area`
/// ignoring the room.
#[test]
fn a_scientific_left_axis_grows_the_image_by_its_room_and_keeps_the_frame() {
    let bare = layout_of(&titled(one_frame(), 0));
    let layout = layout_of(&scientific(one_frame(), 0, 2));
    let room = layout.size.0 - bare.size.0;
    assert!(room > 0, "Scientific asks for room");
    assert_eq!(layout.size.1, bare.size.1);
    assert_eq!(layout.frame_rect(0, 0), Some((76 + room, 12, 300, 200)));
    assert_eq!(layout.frame_widths, bare.frame_widths);
    assert_eq!(layout.frame_heights, bare.frame_heights);
    // What is drawn is what the layout says.
    let plot = draw_at(&scientific(one_frame(), 0, 2), layout.size);
    assert_eq!(frames(&plot), vec![((76 + room as i32, 12), (300, 200))]);
}

/// Every other notation is today's figure to the pixel. Witness: the room
/// applied whatever the notation.
#[test]
fn the_other_notations_keep_todays_figure() {
    let bare = layout_of(&titled(one_frame(), 0));
    for notation in [
        TickNotation::Automatic,
        TickNotation::Decimal,
        TickNotation::Engineering,
    ] {
        let layout = layout_of(&notated(titled(one_frame(), 0), 0, notation, 4));
        assert_eq!(layout, bare, "{notation:?}");
    }
}

/// The room follows the digits setting: a longer template is wider. Witness:
/// a template that ignores the digits.
#[test]
fn the_room_grows_with_the_digits() {
    let one = room_of(|s| s, 1);
    let two = room_of(|s| s, 2);
    let three = room_of(|s| s, 3);
    println!("room: 1 digit {one} px, 2 digits {two} px, 3 digits {three} px");
    assert!(one <= two && two < three, "{one} {two} {three}");
}

/// Without numbers there is nothing to protect. Witness: the gate on
/// `tick_labels` removed.
#[test]
fn an_axis_without_tick_labels_gets_no_room() {
    let mut spec = scientific(one_frame(), 0, 3);
    spec.panels.get_mut(0).expect("panel").left.tick_labels = false;
    assert_eq!(layout_of(&spec), layout_of(&one_frame()));
}

fn with_data_on_right(mut spec: PlotSpec, column: NodeId) -> PlotSpec {
    let mut series = SeriesSpec::new(column);
    series.axis = SeriesAxis::Right;
    let panel = spec.panels.get_mut(0).expect("panel");
    panel.right.visible = true;
    panel.series.push(series);
    spec
}

/// The right axis writes a title.
fn titled_right(mut spec: PlotSpec) -> PlotSpec {
    let axis = &mut spec.panels.get_mut(0).expect("panel").right;
    axis.label = "R".into();
    axis.title_visible = true;
    spec
}

fn right_scientific(mut spec: PlotSpec, digits: u8) -> PlotSpec {
    let axis = &mut spec.panels.get_mut(0).expect("panel").right;
    axis.tick_label_notation = TickNotation::Scientific;
    axis.tick_label_digits = digits;
    spec
}

/// A right data axis writing Scientific widens its own gutter, and the left
/// one is not touched. Witness: the room read from the left axis.
#[test]
fn a_scientific_right_data_axis_widens_the_right_gutter() {
    let (_, column) = project_with_column();
    let data = titled_right(with_data_on_right(one_frame(), column));
    let bare = layout_of(&data);
    let sci = layout_of(&right_scientific(data, 2));
    let room = room_of(|s| s, 2);
    assert_eq!(sci.column_gutters[0].1, bare.column_gutters[0].1 + room);
    assert_eq!(sci.column_gutters[0].0, bare.column_gutters[0].0);
    assert_eq!(sci.frame_rect(0, 0), bare.frame_rect(0, 0));
}

/// A right mirror with labels writes the numbers of the left axis: its band
/// follows the left notation. Witness: the mirror read from `spec.right`.
#[test]
fn a_right_mirror_with_labels_follows_the_left_notation() {
    let mirror = |mut spec: PlotSpec| {
        let panel = spec.panels.get_mut(0).expect("panel");
        panel.right.mirror = true;
        panel.right.tick_labels = true;
        spec
    };
    // Six digits, so that the labels outgrow the band even without a title
    // (a mirror has none to keep clear of).
    let bare = layout_of(&titled(mirror(one_frame()), 0));
    let sci = layout_of(&scientific(mirror(one_frame()), 0, 6));
    let room = room_of(|s| s, 6);
    assert!(sci.column_gutters[0].1 > bare.column_gutters[0].1);
    assert!(sci.column_gutters[0].1 < bare.column_gutters[0].1 + room);
    assert_eq!(sci.column_gutters[0].0, bare.column_gutters[0].0 + room);
}

/// A right data axis in Automatic beside a Scientific left axis: the right
/// band is unchanged (no mirror). Witness: the room taken through `Grow`'s
/// right max, which copies the left axis.
#[test]
fn a_scientific_left_axis_leaves_an_automatic_right_axis_alone() {
    let (_, column) = project_with_column();
    let bare = layout_of(&with_data_on_right(one_frame(), column));
    let sci = layout_of(&scientific(with_data_on_right(one_frame(), column), 0, 2));
    assert_eq!(sci.column_gutters[0].1, bare.column_gutters[0].1);
    assert!(sci.column_gutters[0].0 > bare.column_gutters[0].0);
}

/// The right axis of an overlaid layer is its left axis: each stacked slot
/// widens by the room. Witness: the room left out of `right_unit`.
#[test]
fn an_overlay_right_axis_in_scientific_widens_every_stacked_slot() {
    let bare_one = layout_of(&with_overlay(one_frame(), 2));
    // The overlaid layer has its own axes: its (left) axis is the one at the right.
    let sci_one = layout_of(&scientific(with_overlay(one_frame(), 2), 1, 2));
    let room = room_of(|s| s, 2);
    assert_eq!(
        sci_one.column_gutters[0].1,
        bare_one.column_gutters[0].1 + room
    );
    let bare_two = layout_of(&with_overlay(with_overlay(one_frame(), 2), 3));
    let sci_two = layout_of(&scientific(
        scientific(with_overlay(with_overlay(one_frame(), 2), 3), 1, 2),
        2,
        2,
    ));
    assert_eq!(
        sci_two.column_gutters[0].1,
        bare_two.column_gutters[0].1 + 2 * room
    );
}

/// In a column, the frames share their left edge: the column takes its widest
/// band. In a row, only the Scientific column grows. Witness: the room taken
/// per cell instead of per column.
#[test]
fn the_room_follows_the_columns_of_a_grid() {
    let room = room_of(|s| s, 2);
    let one_column = scientific(framed(grid("", 2, 1), &[300.0], &[150.0, 150.0]), 0, 2);
    let layout = layout_of(&one_column);
    let (top, bottom) = (
        layout.frame_rect(0, 0).expect("frame"),
        layout.frame_rect(1, 0).expect("frame"),
    );
    assert_eq!(top.0, 76 + room);
    assert_eq!(bottom.0, top.0, "one column, one frame x");

    let bare = layout_of(&framed(grid("", 1, 2), &[200.0, 200.0], &[200.0]));
    let two = layout_of(&scientific(
        framed(grid("", 1, 2), &[200.0, 200.0], &[200.0]),
        0,
        2,
    ));
    assert_eq!(two.column_gutters[0].0, bare.column_gutters[0].0 + room);
    assert_eq!(two.column_gutters[1], bare.column_gutters[1]);
}

/// Free placement: the gutter grows, the stored Left is kept. Witness: the
/// room left out of the free cell's gutter.
#[test]
fn a_free_cell_keeps_its_stored_left_and_grows_its_gutter() {
    let room = room_of(|s| s, 2);
    let bare = layout_of(&two_cells());
    let spec = scientific(two_cells(), 0, 2);
    let layout = layout_of(&spec);
    assert_eq!(layout.size.0, bare.size.0 + room);
    assert_eq!(layout.free_origin, (24.0 - f64::from(room), 38.0));
    assert_eq!(layout.frame_rect(0, 0), Some((76 + room, 12, 300, 200)));
    assert_eq!(
        layout.frame_rect(0, 1),
        bare.frame_rect(0, 1).map(|f| (f.0 + room, f.1, f.2, f.3))
    );
    assert_eq!(spec.panels[0].free_frame.expect("free").left, 100.0);
}

/// A Fixed figure reserves the default band: the room overflows it, is
/// reported, and the frame keeps its size. Witness: `reserve_of` counting the
/// room, which hides the overflow.
#[test]
fn a_scientific_axis_overflows_a_fixed_figure_and_is_reported() {
    let bare = layout_of(&fixed(one_frame()));
    assert!(!bare.fixed_overflow);
    let layout = layout_of(&fixed(scientific(one_frame(), 0, 2)));
    let room = room_of(|s| s, 2);
    assert!(layout.fixed_overflow);
    assert_eq!(layout.size.0, bare.size.0 + room);
    assert_eq!(layout.frame_widths, bare.frame_widths);
    assert_eq!(layout.frame_heights, bare.frame_heights);
}

/// A graph scale of 50 % shrinks the template and the label size: a smaller
/// room. Witness: the template measured at the built-in label size.
#[test]
fn a_smaller_graph_scale_asks_for_less_room() {
    let at = |scale: Option<f64>| {
        let mut bare = scaled_frame(scale);
        let plain = layout_of(&bare);
        bare = scientific(bare, 0, 3);
        layout_of(&bare).size.0 - plain.size.0
    };
    let (full, half) = (at(None), at(Some(0.5)));
    println!("room at 3 digits: {full} px, at 50 %: {half} px");
    assert!(half < full, "{half} < {full}");
}

/// A colour bar right of a Scientific right axis starts after the labels, not
/// on them. Witness: `tuck_right` without the room (the figure does not grow).
#[test]
fn a_colour_bar_after_scientific_labels_stays_clear_of_them() {
    // Six digits: the labels outgrow the band although the axis has no title.
    let (_, ids) = bar_project();
    let build = |sci: bool| {
        let mut spec = with_untitled_bar(
            framed(grid("", 1, 1), &[300.0], &[200.0]),
            &ids,
            Some(bar(ColorBarPosition::Right)),
        );
        let panel = spec.panels.get_mut(0).expect("panel");
        let mut series = SeriesSpec::new_xy(ids[0], ids[1]);
        series.axis = SeriesAxis::Right;
        panel.series.push(series);
        panel.right.visible = true;
        if sci {
            spec = right_scientific(spec, 6);
        }
        spec
    };
    let (bare, sci) = (layout_of(&build(false)), layout_of(&build(true)));
    // The room the same axis asks without any bar.
    let no_bar = |sci: bool| {
        let mut spec = framed(grid("", 1, 1), &[300.0], &[200.0]);
        let mut series = SeriesSpec::new_xy(ids[0], ids[1]);
        series.axis = SeriesAxis::Right;
        let panel = spec.panels.get_mut(0).expect("panel");
        panel.series.push(series);
        panel.right.visible = true;
        if sci {
            spec = right_scientific(spec, 6);
        }
        layout_of(&spec).size.0
    };
    let room = no_bar(true) - no_bar(false);
    assert!(room > 0);
    assert_eq!(sci.size.0, bare.size.0 + room);
}

/// An axis without a visible title has nothing to keep clear of: Scientific
/// at 2 digits fits the band as it is. Witness: the title height always
/// subtracted (the image grows).
#[test]
fn a_scientific_axis_without_a_title_asks_for_no_room() {
    let today = layout_of(&one_frame());
    let mut hidden = one_frame();
    {
        let axis = &mut hidden.panels.get_mut(0).expect("panel").left;
        axis.label = "Y".into();
        axis.title_visible = false;
    }
    assert_eq!(
        layout_of(&notated(hidden, 0, TickNotation::Scientific, 2)),
        today
    );
    let empty = notated(one_frame(), 0, TickNotation::Scientific, 2);
    assert_eq!(layout_of(&empty), today, "an empty label is no title");
    assert!(room_of(|s| s, 2) > 0, "with a title the room is there");
}

/// The room is what exceeds the band actually drawn: a left axis with large
/// numbers makes the right band (the max of both) wide enough for Scientific
/// labels. Witness: the room measured against the axis's own band.
#[test]
fn the_room_is_measured_against_the_band_that_is_drawn() {
    let (_, column) = project_with_column();
    let wide_left = |sci: bool| {
        let mut spec = titled_right(with_data_on_right(one_frame(), column));
        spec.panels.get_mut(0).expect("panel").left.tick_label_size = Some(28.0);
        if sci {
            spec = right_scientific(spec, 2);
        }
        layout_of(&spec)
    };
    assert_eq!(wide_left(true), wide_left(false));
}

/// #754: a hidden right axis takes no band, stored frame untouched, even
/// with a series on it. Witness: `spec.right.visible` removed from
/// `CellPlan::add`'s `data`.
#[test]
fn hiding_the_right_axis_narrows_the_image_by_its_band_and_keeps_the_frame() {
    let (project, column) = project_with_column();
    let shown = with_right_axis(framed(grid("", 1, 1), &[300.0], &[200.0]), column, 0);
    let mut hidden = shown.clone();
    hidden.panels.get_mut(0).expect("panel").right.visible = false;
    let (a, b) = (layout_of(&shown), layout_of(&hidden));
    assert_eq!(a.size.0, b.size.0 + 64);
    assert_eq!(a.size.1, b.size.1);
    let shown_plot = draw_in(&project, &shown, a.size);
    let hidden_plot = draw_in(&project, &hidden, b.size);
    assert_eq!(frames(&hidden_plot), frames(&shown_plot));
    assert_eq!(hidden_plot.panels[0].axis_areas.right.size, 0);
}
