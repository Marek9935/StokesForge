//! The Page Layout Mode (#426), end to end: the session, an `egui::Context` and
//! the pointer events of a drag.
//!
//! No graphics server: `egui::Context::run_ui` produces shapes without painting
//! anything.

use egui::Color32;
use egui::{Pos2, Rect};
use stokesforge_core::column::{Column, ColumnMeta, ColumnType, ValueBlock};
use stokesforge_core::compose::{CellSide, MoveTarget};
use stokesforge_core::{NodeId, Project};
use stokesforge_plot::{
    FreeFrame, LayerPlacement, LineSpec, PanelSpec, Panels, PlotSpec, SeriesSpec,
};
use stokesforge_render_egui::{font_definitions, GraphEvent, GraphView};
use stokesforge_session::{Session, Snapshot};

struct Fixture {
    session: Session,
    graph: NodeId,
}

impl Fixture {
    /// A graph with stored frames of 300 x 200 pt (explicit) or, with `legacy`,
    /// none (an old file).
    fn new(legacy: bool) -> Self {
        Self::placed(legacy, None, None)
    }

    /// Same, with the position of the first frame stored (#405).
    fn placed(legacy: bool, left: Option<f64>, top: Option<f64>) -> Self {
        let mut project = Project::new("Handles").expect("project");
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
        let mut spec = PlotSpec::empty("").with_panels(panel);
        if !legacy {
            spec.frame_widths = vec![300.0];
            spec.frame_heights = vec![200.0];
            spec.figure_left = left;
            spec.figure_top = top;
        }
        let graph = project.add_graph(root, None, spec).expect("graph");
        Self {
            session: Session::spawn(project, None).expect("session"),
            graph,
        }
    }

    /// A graph in free placement (#398) with two layers: layer 0 at the right
    /// (grid cell `(0, 0)`), layer 1 at the left (grid cell `(0, 1)`).
    fn free_two_layers() -> Self {
        Self::free_two_layers_at((400.0, 40.0), (0, 0))
    }

    /// [`Self::free_two_layers`] with the `left` of each layer and their
    /// stacking keys given (overlapping when the lefts are closer than 300).
    fn free_two_layers_at(lefts: (f64, f64), stacks: (i32, i32)) -> Self {
        let fixture = Self::new(false);
        let snapshot = fixture.snapshot();
        let node = snapshot.tree.node(fixture.graph).expect("graph");
        let stokesforge_core::node::NodeKind::Graph { spec, .. } = node.kind() else {
            panic!("a graph");
        };
        let mut first = spec.panels[0].clone();
        first.free_frame = Some(FreeFrame {
            left: lefts.0,
            top: 20.0,
            width: 300.0,
            height: 200.0,
            stack: stacks.0,
        });
        let mut second = first.clone();
        second.row = 0;
        second.column = 1;
        second.free_frame = Some(FreeFrame {
            left: lefts.1,
            top: 20.0,
            width: 300.0,
            height: 200.0,
            stack: stacks.1,
        });
        let mut free = spec.clone().with_panels(Panels::new([first, second]));
        free.layer_placement = LayerPlacement::Free;
        fixture
            .session
            .handle()
            .execute(stokesforge_commands::Command::SetPlotSpec {
                graph: fixture.graph,
                spec: free,
            })
            .expect("free spec");
        fixture
    }

    /// [`Self::free_two_layers`] moved so that the outer rectangles of the two
    /// layers touch exactly: layer 1 then layer 0 side by side, or, `stacked`,
    /// layer 1 above layer 0. The gutters are read from a first paint.
    fn touching(stacked: bool) -> Self {
        let fixture = Self::free_two_layers();
        let (_context, view) = in_mode(&fixture);
        let (g0, g1) = (box_of(&view, 0).gutters, box_of(&view, 1).gutters);
        let mut spec = spec_of(&fixture);
        let mut panels = vec![spec.panels[0].clone(), spec.panels[1].clone()];
        let place = |panel: &mut PanelSpec, left: f64, top: f64| {
            let mut frame = panel.sanitized_free_frame();
            frame.left = left;
            frame.top = top;
            panel.free_frame = Some(frame);
        };
        if stacked {
            place(&mut panels[1], 100.0, 40.0);
            place(&mut panels[0], 100.0, 40.0 + 200.0 + g1.3 + g0.1);
        } else {
            let left = 60.0 + g1.0;
            place(&mut panels[1], left, 40.0);
            place(&mut panels[0], left + 300.0 + g1.2 + g0.0, 40.0);
        }
        spec.panels = Panels::new(panels);
        fixture
            .session
            .handle()
            .execute(stokesforge_commands::Command::SetPlotSpec {
                graph: fixture.graph,
                spec,
            })
            .expect("touching spec");
        fixture
    }

    fn snapshot(&self) -> Snapshot {
        self.session.handle().snapshot().expect("snapshot")
    }
}

fn numeric(values: &[f64]) -> Column {
    Column::from_block(
        ColumnType::Numeric,
        ValueBlock::Float(values.to_vec()),
        ColumnMeta::default(),
    )
    .expect("column")
}

/// What one frame produced.
struct Out {
    events: Vec<GraphEvent>,
    cursor: egui::CursorIcon,
    shapes: Vec<egui::epaint::ClippedShape>,
    cached: bool,
    /// The viewport commands the frame asked for, in order.
    commands: Vec<egui::ViewportCommand>,
}

/// One frame with the figure shown at `scale` times its own size.
fn frame_with(
    context: &egui::Context,
    view: &mut GraphView,
    fixture: &Fixture,
    events: Vec<egui::Event>,
    time: f64,
    modifiers: egui::Modifiers,
    scale: f32,
) -> Out {
    frame_in(context, view, fixture, events, time, modifiers, scale, None)
}

/// [`frame_with`] with the drawing area the host contains the figure in
/// (#512; none: nothing stops a page corner).
#[allow(clippy::too_many_arguments)]
fn frame_in(
    context: &egui::Context,
    view: &mut GraphView,
    fixture: &Fixture,
    events: Vec<egui::Event>,
    time: f64,
    modifiers: egui::Modifiers,
    scale: f32,
    window: Option<Rect>,
) -> Out {
    let mut events = events;
    events.insert(0, egui::Event::ModifiersChanged(modifiers));
    let input = egui::RawInput {
        events,
        time: Some(time),
        ..Default::default()
    };
    let mut cached = false;
    let mut output = context.run_ui(input, |ui| {
        // What the application does (#512): it feeds the drawing area, advances
        // a handle drag with this frame's pointer, sizes the figure, and
        // draws it in the rectangle of the drag while there is one.
        if let Some(window) = window {
            view.set_layout_contain(window);
        }
        view.advance_handle_drag(ui.ctx());
        let layout = view
            .figure_layout(ui.ctx(), &fixture.snapshot(), fixture.graph)
            .expect("layout");
        let size = egui::vec2(layout.size.0 as f32, layout.size.1 as f32);
        let rect = Rect::from_min_size(Pos2::ZERO, size * scale);
        let rect = view.handle_drag_rect((size.x, size.y)).unwrap_or(rect);
        cached = view
            .paint_scaled(ui, rect, &fixture.snapshot(), fixture.graph)
            .expect("painting");
    });
    output.textures_delta.clear();
    let commands = output
        .viewport_output
        .values()
        .flat_map(|viewport| viewport.commands.iter().cloned())
        .collect();
    Out {
        commands,
        events: view.take_events(),
        cursor: output.platform_output.cursor_icon,
        shapes: output.shapes,
        cached,
    }
}

fn frame(
    context: &egui::Context,
    view: &mut GraphView,
    fixture: &Fixture,
    events: Vec<egui::Event>,
    time: f64,
    modifiers: egui::Modifiers,
) -> Vec<GraphEvent> {
    frame_with(context, view, fixture, events, time, modifiers, 1.0).events
}

fn button(pos: Pos2, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers,
    }
}

/// Drags in five steps; no signal may precede the release.
fn drag(
    context: &egui::Context,
    view: &mut GraphView,
    fixture: &Fixture,
    from: Pos2,
    to: Pos2,
    modifiers: egui::Modifiers,
) -> Vec<GraphEvent> {
    let mut time = 0.1;
    let mut signals = frame(
        context,
        view,
        fixture,
        vec![
            egui::Event::PointerMoved(from),
            button(from, true, modifiers),
        ],
        time,
        modifiers,
    );
    for step in 1..=5 {
        time += 0.05;
        let pos = from + (to - from) * (step as f32 / 5.0);
        signals.extend(frame(
            context,
            view,
            fixture,
            vec![egui::Event::PointerMoved(pos)],
            time,
            modifiers,
        ));
        assert!(signals.is_empty(), "a signal before the release");
    }
    signals.extend(frame(
        context,
        view,
        fixture,
        vec![button(to, false, modifiers)],
        time + 0.05,
        modifiers,
    ));
    signals
}

fn click(
    context: &egui::Context,
    view: &mut GraphView,
    fixture: &Fixture,
    at: Pos2,
    modifiers: egui::Modifiers,
    time: f64,
) {
    frame(
        context,
        view,
        fixture,
        vec![egui::Event::PointerMoved(at), button(at, true, modifiers)],
        time,
        modifiers,
    );
    frame(
        context,
        view,
        fixture,
        vec![button(at, false, modifiers)],
        time + 0.05,
        modifiers,
    );
}

fn spec_of(fixture: &Fixture) -> PlotSpec {
    let snapshot = fixture.snapshot();
    let node = snapshot.tree.node(fixture.graph).expect("graph");
    let stokesforge_core::node::NodeKind::Graph { spec, .. } = node.kind() else {
        panic!("a graph");
    };
    spec.clone()
}

/// A view in the Page Layout Mode, painted once so that it knows its boxes.
fn in_mode(fixture: &Fixture) -> (egui::Context, GraphView) {
    let context = egui::Context::default();
    context.set_fonts(font_definitions());
    let mut view = GraphView::new();
    assert!(frame(
        &context,
        &mut view,
        fixture,
        vec![],
        0.0,
        egui::Modifiers::NONE
    )
    .is_empty());
    view.set_layout_mode(true);
    frame(
        &context,
        &mut view,
        fixture,
        vec![],
        0.02,
        egui::Modifiers::NONE,
    );
    assert!(view.layout_mode());
    (context, view)
}

fn box_of(view: &GraphView, base: usize) -> stokesforge_render_egui::GraphBox {
    view.layout_boxes()
        .into_iter()
        .find(|graph| graph.base == base)
        .expect("box")
}

fn screen(view: &GraphView, x: f64, y: f64) -> Pos2 {
    view.stored_to_screen(x, y).expect("on screen")
}

/// The centre of the plot area of box `base`, on screen.
fn middle(view: &GraphView, base: usize) -> Pos2 {
    let frame = box_of(view, base).frame;
    screen(
        view,
        frame.left + frame.width / 2.0,
        frame.top + frame.height / 2.0,
    )
}

fn edited(
    signals: &[GraphEvent],
) -> (
    &[(usize, FreeFrame)],
    Option<stokesforge_render_egui::FreePage>,
) {
    match signals {
        [GraphEvent::LayoutEdited { frames, page }] => (frames, *page),
        other => panic!("one LayoutEdited expected, got {other:?}"),
    }
}

const SHIFT: egui::Modifiers = egui::Modifiers {
    shift: true,
    ..egui::Modifiers::NONE
};

/// The pointer moves to `at`; the second frame has seen the hover. The result
/// is the second frame's, with the events of both and `cached` true only if
/// both frames reused the cache.
fn hover(
    context: &egui::Context,
    view: &mut GraphView,
    fixture: &Fixture,
    at: Pos2,
    time: f64,
    scale: f32,
) -> Out {
    let first = frame_with(
        context,
        view,
        fixture,
        vec![egui::Event::PointerMoved(at)],
        time,
        egui::Modifiers::NONE,
        scale,
    );
    let mut second = frame_with(
        context,
        view,
        fixture,
        vec![egui::Event::PointerMoved(at)],
        time + 0.02,
        egui::Modifiers::NONE,
        scale,
    );
    second.cached &= first.cached;
    second.events.splice(0..0, first.events);
    second
}

/// A point `d` stored points across the line between layer 1 and layer 0
/// (towards layer 0), on the middle of the shared edge.
fn across(view: &GraphView, stacked: bool, d: f64) -> Pos2 {
    let low = box_of(view, 1);
    if stacked {
        screen(
            view,
            low.outer.left + low.outer.width / 2.0,
            low.outer.top + low.outer.height + d,
        )
    } else {
        screen(
            view,
            low.outer.left + low.outer.width + d,
            low.outer.top + low.outer.height / 2.0,
        )
    }
}

impl Fixture {
    /// A regular grid of `columns` x `rows` graphs with stored frames of
    /// 200 x 150 pt; `legacy` stores none (an old file); `titled` gives the
    /// graph a title and `fixed` a Fixed figure size.
    fn grid(columns: usize, rows: usize, legacy: bool, titled: bool, fixed: bool) -> Self {
        let fixture = Self::new(true);
        let mut spec = spec_of(&fixture);
        let template = spec.panels[0].clone();
        let mut panels = Vec::new();
        for row in 0..rows {
            for column in 0..columns {
                let mut panel = template.clone();
                panel.row = row;
                panel.column = column;
                if titled {
                    panel.title = format!("Panel {row}{column}");
                    panel.title_visible = true;
                }
                panels.push(panel);
            }
        }
        spec.panels = Panels::new(panels);
        if !legacy {
            spec.frame_widths = vec![200.0; columns];
            spec.frame_heights = vec![150.0; rows];
        }
        if titled {
            spec.title = "A figure title".into();
            spec.title_visible = true;
        }
        spec.fixed_figure = fixed;
        fixture.replace(spec);
        fixture
    }

    /// A 2 x 2 grid whose bottom right cell is a hole: `[A B; C _]`, bases
    /// 0 1 on the top row and 2 under 0.
    fn grid_with_hole() -> Self {
        let fixture = Self::grid(2, 2, false, false, false);
        let mut spec = spec_of(&fixture);
        let mut panels: Vec<_> = spec.panels.iter().cloned().collect();
        panels.pop();
        spec.panels = Panels::new(panels);
        fixture.replace(spec);
        fixture
    }

    /// Two panels far apart on a 17 x 17 grid: more cells than a layout stores
    /// frames for, so the figure falls back to a compact grid.
    fn compact() -> Self {
        let fixture = Self::new(true);
        let mut spec = spec_of(&fixture);
        let mut far = spec.panels[0].clone();
        far.row = 16;
        far.column = 16;
        let first = spec.panels[0].clone();
        spec.panels = Panels::new([first, far]);
        fixture.replace(spec);
        fixture
    }

    /// A free 2 x 2 whose four outer rectangles touch: bases 0 1 on the top
    /// row, 2 3 below. The gutters are read from a first paint.
    fn free_two_by_two() -> Self {
        let fixture = Self::new(false);
        let mut spec = spec_of(&fixture);
        let template = spec.panels[0].clone();
        let mut panels = Vec::new();
        for (row, column) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let mut panel = template.clone();
            panel.row = row;
            panel.column = column;
            panel.free_frame = Some(FreeFrame {
                left: 60.0 + 400.0 * column as f64,
                top: 40.0 + 300.0 * row as f64,
                width: 300.0,
                height: 200.0,
                stack: 0,
            });
            panels.push(panel);
        }
        spec.panels = Panels::new(panels);
        spec.layer_placement = LayerPlacement::Free;
        fixture.replace(spec.clone());
        let (_context, view) = in_mode(&fixture);
        let g = box_of(&view, 0).gutters;
        let (ow, oh) = (300.0 + g.0 + g.2, 200.0 + g.1 + g.3);
        for (index, panel) in spec.panels.iter_mut().enumerate() {
            let (row, column) = ((index / 2) as f64, (index % 2) as f64);
            panel.free_frame = Some(FreeFrame {
                left: 60.0 + g.0 + column * ow,
                top: 40.0 + g.1 + row * oh,
                width: 300.0,
                height: 200.0,
                stack: 0,
            });
        }
        fixture.replace(spec);
        fixture
    }

    fn replace(&self, spec: PlotSpec) {
        self.session
            .handle()
            .execute(stokesforge_commands::Command::SetPlotSpec {
                graph: self.graph,
                spec,
            })
            .expect("spec");
    }
}

/// The layout as drawn, for the positions of the grid lines.
fn layout_of(
    context: &egui::Context,
    view: &mut GraphView,
    fixture: &Fixture,
) -> stokesforge_render::pipeline::FigureLayout {
    view.figure_layout(context, &fixture.snapshot(), fixture.graph)
        .expect("layout")
}

/// The screen position (scale 1) of the meeting of vertical line `i` and
/// horizontal line `j` of a regular grid.
fn meeting(layout: &stokesforge_render::pipeline::FigureLayout, i: usize, j: usize) -> Pos2 {
    Pos2::new(
        layout.column_breaks[i] as f32,
        (layout.row_breaks[j] + layout.title_band) as f32,
    )
}

fn grid_edited(signals: &[GraphEvent]) -> (&[f64], &[f64]) {
    match signals {
        [GraphEvent::GridFramesEdited {
            widths,
            heights,
            figure: false,
            slack: None,
        }] => (widths, heights),
        other => panic!("one GridFramesEdited expected, got {other:?}"),
    }
}

fn hover_at(
    context: &egui::Context,
    view: &mut GraphView,
    fixture: &Fixture,
    at: Pos2,
    time: f64,
) -> Out {
    hover(context, view, fixture, at, time, 1.0)
}

// ---------------------------------------------------------------------------
// Both placements: the mode is a view
// ---------------------------------------------------------------------------

/// Entering the mode and hovering over every handle sends no event and changes
/// neither the model nor the cache, on a Regular and on a Free graph, and a
/// Regular graph is not converted. Witness: a preview or a SetLayerPlacement
/// on hover.
#[test]
fn entering_and_hovering_change_nothing_in_either_placement() {
    for (fixture, placement) in [
        (
            Fixture::grid(2, 2, false, true, false),
            LayerPlacement::Grid,
        ),
        (Fixture::free_two_by_two(), LayerPlacement::Free),
    ] {
        let stored = spec_of(&fixture);
        let context = egui::Context::default();
        context.set_fonts(font_definitions());
        let mut view = GraphView::new();
        frame(
            &context,
            &mut view,
            &fixture,
            vec![],
            0.0,
            egui::Modifiers::NONE,
        );
        view.set_layout_mode(true);
        let entry = frame_with(
            &context,
            &mut view,
            &fixture,
            vec![],
            0.1,
            egui::Modifiers::NONE,
            1.0,
        );
        assert!(entry.events.is_empty() && entry.cached, "entry");
        let layout = layout_of(&context, &mut view, &fixture);
        let mut spots = Vec::new();
        if placement == LayerPlacement::Grid {
            for (i, j) in [(1, 1), (1, 0), (0, 1), (2, 1), (1, 2)] {
                spots.push(meeting(&layout, i, j));
            }
        } else {
            for base in 0..4 {
                spots.push(middle(&view, base));
            }
            let line = box_of(&view, 0);
            spots.push(screen(
                &view,
                line.outer.left + line.outer.width,
                line.outer.top + line.outer.height / 2.0,
            ));
        }
        let mut time = 0.2;
        for at in spots {
            time += 0.1;
            let out = hover_at(&context, &mut view, &fixture, at, time);
            assert!(out.events.is_empty() && out.cached, "hover at {at:?}");
        }
        assert_eq!(spec_of(&fixture), stored, "model untouched");
        assert_eq!(view.layout_placement(), Some(placement));
        assert_eq!(spec_of(&fixture).layer_placement, placement);
        view.set_layout_mode(false);
        assert!(view.take_events().is_empty(), "leaving sends nothing");
    }
}

// ---------------------------------------------------------------------------
// Regular Grid
// ---------------------------------------------------------------------------

/// Dragging an internal boundary trades the two columns and sends one event;
/// the figure keeps its size, with a graph title, panel titles and Fixed.
/// Witness: only the left column changed.
#[test]
fn a_boundary_drag_trades_the_two_columns_and_keeps_the_figure_size() {
    let fixture = Fixture::grid(2, 1, false, true, true);
    let (context, mut view) = in_mode(&fixture);
    let before = layout_of(&context, &mut view, &fixture);
    let from = meeting(&before, 1, 0) + egui::vec2(0.0, 60.0);
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        from,
        from + egui::vec2(30.0, 0.0),
        egui::Modifiers::NONE,
    );
    let (widths, heights) = grid_edited(&signals);
    assert_eq!(widths, [230.0, 170.0]);
    assert_eq!(heights, [150.0]);
    // The preview is held until the model changes: the figure is the same size.
    let after = layout_of(&context, &mut view, &fixture);
    assert_eq!(after.frame_widths, vec![230.0, 170.0]);
    assert_eq!(after.size, before.size, "the figure keeps its size");
    assert_eq!(spec_of(&fixture).frame_widths, vec![200.0, 200.0], "model");
}

/// The outer edge of a row, pulled inward, changes that row alone (#505): one
/// event, only the first height down by 40, the slack on top 40, the image the
/// same size, the preview held. Pulling it back outward eats the slack and stops at the page. Witness: the drag
/// routed to the whole figure (every row would scale).
#[test]
fn an_outer_edge_drag_changes_one_row_and_makes_slack_not_a_smaller_figure() {
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let before = layout_of(&context, &mut view, &fixture);
    let band = before.title_band as f32;
    let from = Pos2::new(before.column_breaks[1] as f32 / 2.0, band + 1.0);
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        from,
        from + egui::vec2(0.0, 40.0),
        egui::Modifiers::NONE,
    );
    let [GraphEvent::GridFramesEdited {
        widths,
        heights,
        figure: false,
        slack: Some(slack),
    }] = signals.as_slice()
    else {
        panic!("one edge event expected, got {signals:?}");
    };
    assert_eq!(widths, &vec![200.0, 200.0]);
    assert_eq!(heights, &vec![110.0, 150.0]);
    assert_eq!(
        (slack.top, slack.left, slack.right, slack.bottom),
        (40.0, 0.0, 0.0, 0.0)
    );
    let after = layout_of(&context, &mut view, &fixture);
    assert_eq!(after.size, before.size, "the image keeps its size");
    assert_eq!(after.grid_slack, [0, 40, 0, 0]);
    assert_eq!(spec_of(&fixture).frame_heights, vec![150.0, 150.0], "model");

    // The edge now sits at the outline, 40 lower; pulling it up eats the slack.
    let committed = {
        let mut spec = spec_of(&fixture);
        spec.frame_heights = vec![110.0, 150.0];
        spec.grid_slack = Some(*slack);
        spec
    };
    fixture.replace(committed);
    let (context, mut view) = in_mode(&fixture);
    let layout = layout_of(&context, &mut view, &fixture);
    let outline_top = layout.grid_outline().expect("outline").1 as f32;
    let from = Pos2::new(layout.column_breaks[1] as f32 / 2.0, outline_top + 1.0);
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        from,
        from - egui::vec2(0.0, 60.0),
        egui::Modifiers::NONE,
    );
    let [GraphEvent::GridFramesEdited {
        heights,
        slack: Some(slack),
        ..
    }] = signals.as_slice()
    else {
        panic!("one edge event expected, got {signals:?}");
    };
    assert_eq!(
        heights,
        &vec![170.0, 150.0],
        "the frame grows by the pull: the slack first, the page by the rest (#512)"
    );
    assert_eq!(slack.top, 0.0, "the slack is eaten");
    let grown = layout_of(&context, &mut view, &fixture);
    assert_eq!(
        grown.size.1,
        layout.size.1 + 20,
        "the page grows by the rest"
    );
}

/// #505 G9 (P2): Alt held at the press on an internal row line changes only the
/// row above: one event, the first height down by 30, the second untouched, the
/// slack at the bottom 30, the figure the same size. Without Alt the two
/// rows trade, and Shift (snap off) does not make it alone. Witness: the flag
/// read from Shift instead of Alt (the Shift trade below would fail).
#[test]
fn alt_on_an_internal_line_changes_one_row_and_makes_bottom_slack() {
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let before = layout_of(&context, &mut view, &fixture);
    let from = Pos2::new(
        before.column_breaks[1] as f32 / 2.0,
        (before.row_breaks[1] + before.title_band) as f32,
    );
    let alt = egui::Modifiers::ALT;
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        from,
        from - egui::vec2(0.0, 30.0),
        alt,
    );
    let [GraphEvent::GridFramesEdited {
        heights,
        figure: false,
        slack: Some(slack),
        ..
    }] = signals.as_slice()
    else {
        panic!("one event with slack expected, got {signals:?}");
    };
    assert_eq!(heights, &vec![120.0, 150.0]);
    assert_eq!(slack.bottom, 30.0);
    let after = layout_of(&context, &mut view, &fixture);
    assert_eq!(after.size, before.size, "the page keeps its size");

    // Without Alt, and with Shift (no snap), the same drag trades the rows.
    for modifiers in [egui::Modifiers::NONE, egui::Modifiers::SHIFT] {
        let (context, mut view) = in_mode(&fixture);
        let signals = drag(
            &context,
            &mut view,
            &fixture,
            from,
            from - egui::vec2(0.0, 30.0),
            modifiers,
        );
        let (_, heights) = grid_edited(&signals);
        assert_eq!(heights, [120.0, 180.0], "{modifiers:?}");
    }
}

/// With four graphs the middle corner moves the column and the row in one
/// event; a corner on one boundary and the figure edge moves that one; the
/// figure's own corners and outer edges have no handle. A legacy graph starts
/// from the frames it is drawn with. Witness: figure corners included.
#[test]
fn corners_move_every_boundary_they_lie_on() {
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let layout = layout_of(&context, &mut view, &fixture);
    assert_eq!(view.layout_grid_corners().len(), 5, "the five meetings");
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        meeting(&layout, 1, 1),
        meeting(&layout, 1, 1) + egui::vec2(20.0, -10.0),
        egui::Modifiers::NONE,
    );
    let (widths, heights) = grid_edited(&signals);
    assert_eq!(
        (widths, heights),
        (&[220.0, 180.0][..], &[140.0, 160.0][..])
    );

    let (context, mut view) = in_mode(&fixture);
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        meeting(&layout, 2, 1),
        meeting(&layout, 2, 1) + egui::vec2(-15.0, 10.0),
        egui::Modifiers::NONE,
    );
    let (widths, heights) = grid_edited(&signals);
    assert_eq!(
        (widths, heights),
        (&[200.0, 200.0][..], &[160.0, 140.0][..]),
        "the corner on the figure edge moves the row only"
    );
    let (context, mut view) = in_mode(&fixture);
    let cursor = hover_at(&context, &mut view, &fixture, meeting(&layout, 2, 1), 5.0).cursor;
    assert_eq!(cursor, egui::CursorIcon::ResizeVertical);
    let cursor = hover_at(&context, &mut view, &fixture, meeting(&layout, 1, 1), 5.2).cursor;
    assert_eq!(cursor, egui::CursorIcon::ResizeNwSe);

    // The figure's own corners and outer edges grab an outer edge (#505),
    // never an internal boundary and never the whole figure.
    let edge_middle = meeting(&layout, 0, 0) + egui::vec2(0.0, 75.0);
    let spots = [
        meeting(&layout, 0, 0),
        meeting(&layout, 2, 0),
        meeting(&layout, 0, 2),
        meeting(&layout, 2, 2),
        edge_middle,
    ];
    let centre = meeting(&layout, 1, 1);
    for (n, at) in spots.into_iter().enumerate() {
        let (context, mut view) = in_mode(&fixture);
        let signals = drag(
            &context,
            &mut view,
            &fixture,
            at,
            // Inward: an outward pull would stop at the page (no slack yet).
            at + egui::vec2(
                10.0 * (centre.x - at.x).signum(),
                10.0 * (centre.y - at.y).signum(),
            ),
            egui::Modifiers::NONE,
        );
        assert!(
            matches!(
                signals.as_slice(),
                [GraphEvent::GridFramesEdited {
                    figure: false,
                    slack: Some(_),
                    ..
                }]
            ),
            "({n}): {signals:?}"
        );
    }

    // A legacy graph: the first gesture starts from the frames it is drawn with.
    let legacy = Fixture::grid(2, 2, true, false, false);
    let (context, mut view) = in_mode(&legacy);
    let drawn = layout_of(&context, &mut view, &legacy);
    assert_eq!(drawn.frame_widths.len(), 2, "drawn frames are known");
    let at = meeting(&drawn, 1, 1);
    let signals = drag(
        &context,
        &mut view,
        &legacy,
        at,
        at + egui::vec2(12.0, 0.0),
        egui::Modifiers::NONE,
    );
    let (widths, heights) = grid_edited(&signals);
    assert_eq!(widths[0], drawn.frame_widths[0] + 12.0);
    assert_eq!(heights, drawn.frame_heights.as_slice());
}

/// A compact fallback grid has no frame to edit: no handle, no corner.
/// Witness: the `editable` check dropped.
#[test]
fn a_compact_fallback_grid_has_no_handle() {
    let fixture = Fixture::compact();
    let (context, mut view) = in_mode(&fixture);
    let layout = layout_of(&context, &mut view, &fixture);
    assert!(layout.frame_widths.is_empty(), "compact fallback expected");
    assert!(view.layout_grid_corners().is_empty());
    let line = layout.column_breaks.get(1).copied().unwrap_or(1) as f32;
    let at = Pos2::new(line, (layout.title_band + layout.row_breaks[1]) as f32);
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        at,
        at + egui::vec2(20.0, 20.0),
        egui::Modifiers::NONE,
    );
    assert!(signals.is_empty(), "{signals:?}");
    assert_eq!(
        hover_at(&context, &mut view, &fixture, at, 3.0).cursor,
        egui::CursorIcon::Default
    );
}

/// The number of rectangles outlined with the 2.5 point accent stroke (the
/// target cell of a graph being moved).
fn target_outlines(shapes: &[egui::epaint::ClippedShape]) -> usize {
    fn walk(shape: &egui::Shape, count: &mut usize) {
        match shape {
            egui::Shape::Vec(list) => list.iter().for_each(|shape| walk(shape, count)),
            egui::Shape::Rect(rect) if (rect.stroke.width - 2.5).abs() < 0.01 => *count += 1,
            _ => {}
        }
    }
    let mut count = 0;
    for clipped in shapes {
        walk(&clipped.shape, &mut count);
    }
    count
}

fn moved(signals: &[GraphEvent]) -> (usize, MoveTarget) {
    match signals {
        [GraphEvent::GridCellMoved { panel, target }] => (*panel, *target),
        other => panic!("one GridCellMoved expected, got {other:?}"),
    }
}

/// On a Regular grid a drag that starts inside a graph moves it (#491): nothing
/// is sent or changed before the release, then one event names the cell under
/// the pointer. Witness: the `MoveCell` start removed from `begin_layout_drag`.
#[test]
fn dragging_inside_a_graph_of_a_regular_grid_sends_one_move_on_release() {
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let stored = spec_of(&fixture);
    let layout = layout_of(&context, &mut view, &fixture);
    let (from, to) = (middle(&view, 0), middle(&view, 3));
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        from,
        to,
        egui::Modifiers::NONE,
    );
    assert_eq!(moved(&signals), (0, MoveTarget::Cell { row: 1, column: 1 }));
    assert_eq!(spec_of(&fixture), stored, "the model is for the shell");
    let after = layout_of(&context, &mut view, &fixture);
    assert_eq!(after.frame_widths, layout.frame_widths, "nothing previewed");
}

/// A drag that starts on a boundary keeps its meaning and priority (#491).
/// Witness: the cell check moved before the handle check.
#[test]
fn a_drag_from_a_boundary_still_resizes_and_never_moves() {
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let layout = layout_of(&context, &mut view, &fixture);
    let from = meeting(&layout, 1, 0) + egui::vec2(0.0, 60.0);
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        from,
        from + egui::vec2(30.0, 0.0),
        egui::Modifiers::NONE,
    );
    let _ = grid_edited(&signals);
}

/// Released on its own cell, outside the figure, or without a drag: nothing
/// is sent, and a plain click only selects (#491). Witness: `move_target`
/// returns the source cell.
#[test]
fn releasing_on_the_same_cell_or_outside_sends_nothing() {
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let start = middle(&view, 0);
    let same = drag(
        &context,
        &mut view,
        &fixture,
        start,
        start + egui::vec2(12.0, 9.0),
        egui::Modifiers::NONE,
    );
    assert!(same.is_empty(), "{same:?}");
    let outside = drag(
        &context,
        &mut view,
        &fixture,
        start,
        Pos2::new(-60.0, -60.0),
        egui::Modifiers::NONE,
    );
    assert!(outside.is_empty(), "{outside:?}");
    let target = middle(&view, 3);
    click(
        &context,
        &mut view,
        &fixture,
        target,
        egui::Modifiers::NONE,
        5.0,
    );
    assert!(view.take_events().is_empty());
}

/// While the graph is dragged over another cell, that cell is outlined; over
/// its own cell, nothing is (#491). Witness: the outline never painted.
#[test]
fn the_target_cell_is_outlined_while_a_graph_is_dragged() {
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let start = middle(&view, 0);
    let none = egui::Modifiers::NONE;
    frame(
        &context,
        &mut view,
        &fixture,
        vec![egui::Event::PointerMoved(start), button(start, true, none)],
        0.1,
        none,
    );
    let mid_drag = |view: &mut GraphView, to: Pos2, time: f64| {
        let step = start + (to - start) * 0.5;
        frame_with(
            &context,
            view,
            &fixture,
            vec![egui::Event::PointerMoved(step)],
            time,
            none,
            1.0,
        );
        frame_with(
            &context,
            view,
            &fixture,
            vec![egui::Event::PointerMoved(to)],
            time + 0.05,
            none,
            1.0,
        )
    };
    let own = mid_drag(&mut view, start + egui::vec2(14.0, 10.0), 0.2);
    let over_three = middle(&view, 3);
    let other = mid_drag(&mut view, over_three, 0.4);
    assert!(other.events.is_empty() && own.events.is_empty());
    assert_eq!(
        target_outlines(&other.shapes),
        target_outlines(&own.shapes) + 1,
        "one more outline over another cell"
    );
}

/// A drop in the bottom edge band makes a new row beside the cell nearest the
/// pointer (#491): [A B] with B dragged under A. Witness: the edge band test
/// removed from `move_target`.
#[test]
fn dropping_in_the_bottom_edge_band_asks_for_a_new_row_beside_the_nearest_cell() {
    let fixture = Fixture::grid(2, 1, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let layout = layout_of(&context, &mut view, &fixture);
    let under_a = Pos2::new(60.0, layout.size.1 as f32 - 10.0);
    let (b, a) = (middle(&view, 1), middle(&view, 0));
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        b,
        under_a,
        egui::Modifiers::NONE,
    );
    assert_eq!(
        moved(&signals),
        (
            1,
            MoveTarget::NewLine {
                row: 0,
                column: 0,
                side: CellSide::Below
            }
        )
    );
    // The right band gives a new column beside the nearest cell.
    let beside_b = Pos2::new(layout.size.0 as f32 - 10.0, 60.0);
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        a,
        beside_b,
        egui::Modifiers::NONE,
    );
    assert_eq!(
        moved(&signals),
        (
            0,
            MoveTarget::NewLine {
                row: 0,
                column: 1,
                side: CellSide::Right
            }
        )
    );
}

/// A drop zone is a grid position (#503, retour 2): `[A B; C _]`, C dragged to
/// the left band at the height of its own row opens column 0 at row 1, beside
/// C's own position, not beside another row's cell. Witness: `drop_place`
/// substituting the nearest cell other than the moving one (it answers A, row
/// 0).
#[test]
fn a_band_zone_is_a_position_even_when_the_moving_graph_sits_there() {
    let fixture = Fixture::grid_with_hole();
    let (context, mut view) = in_mode(&fixture);
    let c = middle(&view, 2);
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        c,
        Pos2::new(10.0, c.y),
        egui::Modifiers::NONE,
    );
    assert_eq!(
        moved(&signals),
        (
            2,
            MoveTarget::NewLine {
                row: 1,
                column: 0,
                side: CellSide::Left
            }
        )
    );
}

/// The user's case (#503, retour 2): graph 1 of `[1 2; 3 4]` dropped on the left
/// band at the height of its own row asks for a new column at row 0, and once
/// applied the grid is `[1 _ 2; _ 3 4]`. Witness: the moving graph excluded
/// from the zone's position (the graph lands on the second row).
#[test]
fn dropping_the_top_left_graph_on_its_own_left_band_gives_one_empty_cell_below_it() {
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let first = middle(&view, 0);
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        first,
        Pos2::new(10.0, first.y),
        egui::Modifiers::NONE,
    );
    let (panel, target) = moved(&signals);
    assert_eq!(
        (panel, target),
        (
            0,
            MoveTarget::NewLine {
                row: 0,
                column: 0,
                side: CellSide::Left
            }
        )
    );
    let mut spec = spec_of(&fixture);
    assert!(stokesforge_core::compose::move_cell(
        &mut spec, panel, target
    ));
    let places: Vec<(usize, usize)> = spec.panels.iter().map(|p| (p.row, p.column)).collect();
    assert_eq!(places, [(0, 0), (0, 2), (1, 1), (1, 2)], "[1 _ 2; _ 3 4]");
}

/// The left and top bands give a new column on the left and a new row above,
/// beside the nearest cell (#503). Witness: the `Left` and `Above` entries
/// removed from `edge_drop_side`.
#[test]
fn dropping_in_the_left_and_top_edge_bands_asks_for_a_cell_on_that_side() {
    let fixture = Fixture::grid(2, 1, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let (b, a) = (middle(&view, 1), middle(&view, 0));
    let left_of_a = Pos2::new(10.0, 80.0);
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        b,
        left_of_a,
        egui::Modifiers::NONE,
    );
    assert_eq!(
        moved(&signals),
        (
            1,
            MoveTarget::NewLine {
                row: 0,
                column: 0,
                side: CellSide::Left
            }
        )
    );
    let above_b = Pos2::new(a.x + 150.0, 8.0);
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        a,
        above_b,
        egui::Modifiers::NONE,
    );
    assert_eq!(
        moved(&signals),
        (
            0,
            MoveTarget::NewLine {
                row: 0,
                column: 1,
                side: CellSide::Above
            }
        )
    );
}

/// `[A B; C _]` (a hole bottom right).
fn grid_with_a_hole() -> Fixture {
    let fixture = Fixture::grid(2, 2, false, false, false);
    let mut spec = spec_of(&fixture);
    let mut panels: Vec<_> = spec.panels.iter().cloned().collect();
    panels.pop();
    spec.panels = Panels::new(panels);
    fixture.replace(spec);
    fixture
}

/// Released on the line between two graphs, a graph asks for a new column (or
/// row) there (#504), as a grid position like a band's (#503): C dropped on the
/// A|B line opens a column right of column 0 at row 0; the moving graph's own
/// neighbour and holes need no special case. Witness: the line test removed
/// from `drop_place` (the release becomes a swap with the cell under the
/// pointer).
#[test]
fn dropping_on_the_line_between_two_graphs_asks_for_a_cell_between_them() {
    let fixture = grid_with_a_hole();
    let (context, mut view) = in_mode(&fixture);
    let layout = layout_of(&context, &mut view, &fixture);
    let c = middle(&view, 2);
    let top_row_mid = f32::midpoint(
        (layout.row_breaks[0] + layout.title_band) as f32,
        (layout.row_breaks[1] + layout.title_band) as f32,
    );
    let on_line = Pos2::new(layout.column_breaks[1] as f32 + 2.0, top_row_mid);
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        c,
        on_line,
        egui::Modifiers::NONE,
    );
    let between_a_and_b = MoveTarget::NewLine {
        row: 0,
        column: 0,
        side: CellSide::Right,
    };
    assert_eq!(moved(&signals), (2, between_a_and_b));
    // A, the moving graph, dropped on its own right line: the same position.
    let a = middle(&view, 0);
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        a,
        on_line,
        egui::Modifiers::NONE,
    );
    assert_eq!(moved(&signals), (0, between_a_and_b));
    // The horizontal line under B, in the right column: a new row between B
    // and the hole, below row 0 at column 1.
    let right_col_mid = f32::midpoint(
        layout.column_breaks[1] as f32,
        layout.column_breaks[2] as f32,
    );
    let on_row_line = Pos2::new(
        right_col_mid,
        (layout.row_breaks[1] + layout.title_band) as f32 - 2.0,
    );
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        c,
        on_row_line,
        egui::Modifiers::NONE,
    );
    assert_eq!(
        moved(&signals),
        (
            2,
            MoveTarget::NewLine {
                row: 0,
                column: 1,
                side: CellSide::Below
            }
        )
    );
    // The line at row 1 has C on one side and a hole on the other: it is still
    // a zone, the new column opens at row 1.
    let bottom_row_mid = f32::midpoint(
        (layout.row_breaks[1] + layout.title_band) as f32,
        (layout.row_breaks[2] + layout.title_band) as f32,
    );
    let hole_line = Pos2::new(layout.column_breaks[1] as f32 + 2.0, bottom_row_mid);
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        a,
        hole_line,
        egui::Modifiers::NONE,
    );
    assert_eq!(
        moved(&signals),
        (
            0,
            MoveTarget::NewLine {
                row: 1,
                column: 0,
                side: CellSide::Right
            }
        ),
        "witness: the hole fallback of the old zone found no neighbour to use"
    );
}

/// The highlight of a drop between two graphs is as thick as an edge band
/// (#504, retour 2), centred on the line. Witness: the old 4 pt bar.
#[test]
fn the_highlight_between_two_graphs_is_as_thick_as_a_band() {
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let layout = layout_of(&context, &mut view, &fixture);
    let row_mid = f32::midpoint(
        (layout.row_breaks[0] + layout.title_band) as f32,
        (layout.row_breaks[1] + layout.title_band) as f32,
    );
    let on_line = Pos2::new(layout.column_breaks[1] as f32 + 2.0, row_mid);
    let place = view.drop_place(on_line, None).expect("a line zone");
    assert_eq!(place.band, None);
    let output = context.run_ui(egui::RawInput::default(), |ui| {
        view.paint_drop_places(ui.painter(), Some(place));
    });
    fn walk(shape: &egui::Shape, found: &mut Vec<Rect>) {
        match shape {
            egui::Shape::Vec(list) => list.iter().for_each(|shape| walk(shape, found)),
            egui::Shape::Rect(rect)
                if rect.fill == stokesforge_render_egui::edge_band::edge_band_fill() =>
            {
                found.push(rect.rect)
            }
            _ => {}
        }
    }
    let mut bars = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, &mut bars);
    }
    assert_eq!(bars.len(), 1, "one bar");
    let bar = bars[0];
    assert!(
        (bar.width() - stokesforge_render_egui::edge_band::EDGE_BAND_WIDTH).abs() < 0.5,
        "{bar:?}"
    );
    let line_x = view.display_rect().expect("drawn").min.x + layout.column_breaks[1] as f32;
    assert!(
        (bar.center().x - line_x).abs() < 14.0,
        "centred on the line"
    );
}

/// An arrow key moves the selected graph one cell, a hole included; at the
/// edge of the grid it does nothing; Shift still counts one cell (#491).
/// Witness: the guard of `nudge` restored.
#[test]
fn an_arrow_key_moves_the_selected_graph_one_cell_on_a_regular_grid() {
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let mut time = 1.0;
    let mut press = |view: &mut GraphView, steps: (i32, i32)| {
        view.nudge(steps, time);
        time += 1.0;
        frame(
            &context,
            view,
            &fixture,
            vec![],
            time,
            egui::Modifiers::NONE,
        )
    };
    assert_eq!(
        moved(&press(&mut view, (1, 0))),
        (0, MoveTarget::Cell { row: 0, column: 1 })
    );
    assert_eq!(
        moved(&press(&mut view, (0, 1))),
        (0, MoveTarget::Cell { row: 1, column: 0 })
    );
    assert_eq!(
        moved(&press(&mut view, (0, 10))),
        (0, MoveTarget::Cell { row: 1, column: 0 }),
        "Shift counts one cell"
    );
    assert!(press(&mut view, (-1, 0)).is_empty(), "left edge");
    assert!(press(&mut view, (0, -1)).is_empty(), "top edge");
    // A pending event is never kept as a preview.
    assert!(!view.layout_dragging());
}

/// A grid with no frames to edit (compact fallback) cannot move a graph, by
/// drag or by key (#491). Witness: the `editable` test removed.
#[test]
fn a_compact_fallback_grid_cannot_move_a_graph() {
    let fixture = Fixture::compact();
    let (context, mut view) = in_mode(&fixture);
    let layout = layout_of(&context, &mut view, &fixture);
    let centre = |row: usize, column: usize| {
        let (x, y, w, h) = layout.cell_rect(row, column).expect("cell");
        Pos2::new(x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0)
    };
    let last = layout.column_breaks.len() - 2;
    let (inside, other) = (centre(0, 0), centre(0, last));
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        inside,
        other,
        egui::Modifiers::NONE,
    );
    assert!(signals.is_empty(), "{signals:?}");
    view.nudge((1, 0), 9.0);
    let after = frame(
        &context,
        &mut view,
        &fixture,
        vec![],
        10.0,
        egui::Modifiers::NONE,
    );
    assert!(after.is_empty(), "{after:?}");
}

/// The number of L page corner polylines (stroke width 2.5) painted: none
/// since #512.
fn l_corners(shapes: &[egui::epaint::ClippedShape]) -> usize {
    fn walk(shape: &egui::Shape, count: &mut usize) {
        match shape {
            egui::Shape::Vec(list) => list.iter().for_each(|shape| walk(shape, count)),
            egui::Shape::LineSegment { .. } => {}
            egui::Shape::Path(path) if (path.stroke.width - 2.5).abs() < 0.01 => *count += 1,
            _ => {}
        }
    }
    let mut count = 0;
    for clipped in shapes {
        walk(&clipped.shape, &mut count);
    }
    count
}

/// The pills sit on the four sides of an editable graph (internal boundaries
/// and, since #505, outer edges) and the squares on the corners that lie on an
/// internal one: a selected graph of a 2 x 2 shows 4 pills and 3 squares, a
/// one-cell figure 4 pills. Witness: the squares of figure corners included.
#[test]
fn regular_handles_are_drawn_on_every_edge_and_squares_on_internal_corners_only() {
    fn marks(shapes: &[egui::epaint::ClippedShape]) -> (usize, usize) {
        fn walk(shape: &egui::Shape, counts: &mut (usize, usize)) {
            match shape {
                egui::Shape::Vec(list) => list.iter().for_each(|shape| walk(shape, counts)),
                egui::Shape::Rect(rect) => {
                    let size = rect.rect.size();
                    if (size.x - 7.0).abs() < 0.01 && (size.y - 7.0).abs() < 0.01 {
                        counts.0 += 1;
                    } else if ((size.x - 4.0).abs() < 0.01 && (size.y - 18.0).abs() < 0.01)
                        || ((size.x - 18.0).abs() < 0.01 && (size.y - 4.0).abs() < 0.01)
                    {
                        counts.1 += 1;
                    }
                }
                _ => {}
            }
        }
        let mut counts = (0, 0);
        for clipped in shapes {
            walk(&clipped.shape, &mut counts);
        }
        counts
    }
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let spec = spec_of(&fixture);
    view.set_active_panel(0, &spec);
    let out = hover_at(
        &context,
        &mut view,
        &fixture,
        Pos2::new(-100.0, -100.0),
        1.0,
    );
    assert_eq!(
        marks(&out.shapes),
        (3, 4),
        "squares, pills of the top-left graph"
    );
    assert_eq!(l_corners(&out.shapes), 0, "no L page corner");
    let single = Fixture::grid(1, 1, false, false, false);
    let (context, mut view) = in_mode(&single);
    let out = hover_at(&context, &mut view, &single, Pos2::new(-100.0, -100.0), 1.0);
    assert_eq!(marks(&out.shapes), (0, 4));
    assert_eq!(l_corners(&out.shapes), 0, "even on a one-cell figure");
}

/// With empty space around the grid the mode draws the page dashed (#505), and
/// a solid page when there is none. Witness: the dash drawn without slack.
#[test]
fn the_page_outline_is_dashed_only_when_a_grid_has_slack() {
    fn page_dashes(shapes: &[egui::epaint::ClippedShape]) -> usize {
        fn walk(shape: &egui::Shape, count: &mut usize) {
            match shape {
                egui::Shape::Vec(list) => list.iter().for_each(|shape| walk(shape, count)),
                egui::Shape::LineSegment { stroke, .. }
                    if stroke.color == Color32::from_rgba_unmultiplied(110, 110, 125, 170) =>
                {
                    *count += 1;
                }
                _ => {}
            }
        }
        let mut count = 0;
        for clipped in shapes {
            walk(&clipped.shape, &mut count);
        }
        count
    }
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let away = Pos2::new(-100.0, -100.0);
    let plain = hover_at(&context, &mut view, &fixture, away, 1.0);
    assert_eq!(page_dashes(&plain.shapes), 0, "no slack, a solid page");
    let mut spec = spec_of(&fixture);
    spec.grid_slack = Some(stokesforge_plot::GridSlack {
        bottom: 40.0,
        ..Default::default()
    });
    fixture.replace(spec);
    let (context, mut view) = in_mode(&fixture);
    let slacked = hover_at(&context, &mut view, &fixture, away, 1.0);
    assert!(page_dashes(&slacked.shapes) > 4, "a dashed page");
}

// ---------------------------------------------------------------------------
// #512: an outer edge or an Alt line pulled outward grows the page
// ---------------------------------------------------------------------------

/// A pointer driving a drag frame by frame inside a drawing area (`window`),
/// the way the application feeds the view.
struct Driver<'a> {
    context: &'a egui::Context,
    view: &'a mut GraphView,
    fixture: &'a Fixture,
    window: Rect,
    modifiers: egui::Modifiers,
    time: f64,
    events: Vec<GraphEvent>,
    commands: Vec<egui::ViewportCommand>,
}

impl<'a> Driver<'a> {
    fn new(
        context: &'a egui::Context,
        view: &'a mut GraphView,
        fixture: &'a Fixture,
        window: Rect,
        modifiers: egui::Modifiers,
    ) -> Self {
        Self {
            context,
            view,
            fixture,
            window,
            modifiers,
            time: 0.1,
            events: Vec::new(),
            commands: Vec::new(),
        }
    }

    fn run(&mut self, events: Vec<egui::Event>) {
        self.time += 0.016;
        let out = frame_in(
            self.context,
            self.view,
            self.fixture,
            events,
            self.time,
            self.modifiers,
            1.0,
            Some(self.window),
        );
        self.events.extend(out.events);
        self.commands.extend(out.commands);
    }

    fn press(&mut self, at: Pos2) {
        let modifiers = self.modifiers;
        self.run(vec![
            egui::Event::PointerMoved(at),
            button(at, true, modifiers),
        ]);
    }

    fn to(&mut self, at: Pos2) {
        self.run(vec![egui::Event::PointerMoved(at)]);
    }

    fn release(&mut self, at: Pos2) {
        let modifiers = self.modifiers;
        self.run(vec![button(at, false, modifiers)]);
    }

    /// The figure `(width, height)` in points as previewed now.
    fn figure(&mut self) -> (f32, f32) {
        let size = layout_of(self.context, self.view, self.fixture).size;
        (size.0 as f32, size.1 as f32)
    }

    fn shown(&self) -> Rect {
        self.view.display_rect().expect("a drawn figure")
    }
}

/// The 2 x 2 grid in the mode, its page `(width, height)` and the press point
/// on the middle of its right edge, one point inside the outline.
fn right_edge() -> (Fixture, f32, f32, Pos2) {
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let layout = layout_of(&context, &mut view, &fixture);
    let (w, h) = (layout.size.0 as f32, layout.size.1 as f32);
    let y = layout.title_band as f32 + layout.row_breaks[1] as f32 / 2.0;
    (fixture, w, h, Pos2::new(w - 1.0, y))
}

/// #512 (G7): the right edge pushed past the drawing area grows the page 1:1
/// with the pointer, the display zooms out, the left page edge stays where it
/// is on the screen and nothing is signalled before the release, which sends
/// one `GridFramesEdited`; the system cursor is never grabbed or moved.
/// Witness: the zoom-out removed (the figure leaves the area), the follow not
/// born at the press (the page stays), or the cap at the slack back.
#[test]
fn the_right_edge_pushed_past_the_area_grows_the_page_and_zooms_out() {
    let (fixture, w, h, from) = right_edge();
    let (context, mut view) = in_mode(&fixture);
    let window = Rect::from_min_max(Pos2::new(-500.0, -500.0), Pos2::new(w + 40.0, h + 500.0));
    let mut d = Driver::new(&context, &mut view, &fixture, window, egui::Modifiers::NONE);
    d.press(from);
    let mut at = from;
    for _ in 0..8 {
        at.x += 60.0;
        d.to(at);
    }
    let (grown, _) = d.figure();
    assert!(
        grown > w + 300.0,
        "the page grew past the pointer travel: {grown}"
    );
    let shown = d.shown();
    assert!(
        shown.min.x.abs() < 0.01,
        "the left page edge stays: {shown:?}"
    );
    assert!(
        shown.max.x <= window.max.x + 0.5,
        "inside the area: {shown:?}"
    );
    assert!(shown.width() < grown, "zoomed out");
    assert!(d.events.is_empty(), "nothing before the release");
    d.release(at);
    let [GraphEvent::GridFramesEdited {
        widths,
        heights,
        slack: Some(_),
        ..
    }] = d.events.as_slice()
    else {
        panic!("one event expected, got {:?}", d.events);
    };
    assert!(widths[1] > 200.0 + 300.0, "{widths:?}");
    assert_eq!(widths[0], 200.0);
    assert_eq!(heights, &vec![150.0, 150.0]);
    assert!(
        !d.commands.iter().any(|command| matches!(
            command,
            egui::ViewportCommand::CursorGrab(_) | egui::ViewportCommand::CursorPosition(_)
        )),
        "{:?}",
        d.commands
    );
}

/// #512: the left edge pulled out grows the page to the left while the right
/// page edge stays on the screen. Witness: the anchor on the left edge.
#[test]
fn the_left_edge_pushed_past_the_area_keeps_the_right_page_edge_fixed() {
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let layout = layout_of(&context, &mut view, &fixture);
    let (w, h) = (layout.size.0 as f32, layout.size.1 as f32);
    let y = layout.title_band as f32 + layout.row_breaks[1] as f32 / 2.0;
    let from = Pos2::new(1.0, y);
    let window = Rect::from_min_max(Pos2::new(-40.0, -500.0), Pos2::new(w + 500.0, h + 500.0));
    let mut d = Driver::new(&context, &mut view, &fixture, window, egui::Modifiers::NONE);
    d.press(from);
    let mut at = from;
    for _ in 0..8 {
        at.x -= 60.0;
        d.to(at);
    }
    let (grown, _) = d.figure();
    assert!(grown > w + 300.0, "{grown}");
    let shown = d.shown();
    assert!(
        (shown.max.x - w).abs() < 0.01,
        "the right edge stays: {shown:?}"
    );
    assert!(
        shown.min.x >= window.min.x - 0.5,
        "inside the area: {shown:?}"
    );
    d.release(at);
    let [GraphEvent::GridFramesEdited { widths, .. }] = d.events.as_slice() else {
        panic!("one event expected, got {:?}", d.events);
    };
    assert!(widths[0] > 200.0 + 300.0, "{widths:?}");
    assert_eq!(widths[1], 200.0);
}

/// #512: with the pointer outside the area, moving back shrinks nothing and
/// the display does not zoom back in; back inside, the handle follows the
/// pointer again; a hand held still changes nothing. Witness: the old rule
/// (the length follows the pointer at once) shrinks the page on the way back.
#[test]
fn outside_the_area_moving_back_shrinks_nothing_and_inside_it_follows_again() {
    let (fixture, w, h, from) = right_edge();
    let (context, mut view) = in_mode(&fixture);
    let window = Rect::from_min_max(Pos2::new(-500.0, -500.0), Pos2::new(w + 40.0, h + 500.0));
    let mut d = Driver::new(&context, &mut view, &fixture, window, egui::Modifiers::NONE);
    d.press(from);
    let far = Pos2::new(w + 240.0, from.y);
    d.to(Pos2::new(w + 40.0, from.y));
    d.to(far);
    let (grown, _) = d.figure();
    let scale = d.shown().width() / grown;
    assert!(grown > w + 200.0);
    // Held still: nothing moves.
    d.to(far);
    d.to(far);
    assert_eq!(d.figure().0, grown, "a still hand grows nothing");
    // Back, still outside the area: nothing shrinks, no zoom back in.
    d.to(Pos2::new(w + 120.0, from.y));
    assert_eq!(d.figure().0, grown, "nothing shrinks outside the area");
    assert!((d.shown().width() / grown - scale).abs() < 1e-4);
    // Out again, short of the farthest point reached: still nothing grows.
    d.to(Pos2::new(w + 200.0, from.y));
    assert_eq!(d.figure().0, grown, "no growth short of the farthest reach");
    d.to(Pos2::new(w + 120.0, from.y));
    // Back inside, 30 points under the edge: the handle follows the pointer.
    let inside = Pos2::new(w + 10.0, from.y);
    d.to(inside);
    let (now, _) = d.figure();
    assert!(
        now < grown,
        "the page follows the pointer again: {now} < {grown}"
    );
    let edge = d.shown().max.x;
    assert!(
        (edge - (inside.x + 1.0)).abs() < 1.5,
        "under the pointer: {edge}"
    );
    assert!(
        d.shown().width() / now <= scale + 1e-4,
        "never zooms back in"
    );
    d.release(inside);
}

/// #512: each axis stops at the longest page the geometry accepts and the
/// display freezes there: past 2000 points the frame stays at its maximum and
/// the figure no longer moves. Witness: the maximum not probed at the press
/// (the page would go on growing and the sanitizer would scale every frame).
#[test]
fn the_growth_stops_at_the_geometry_maximum_and_the_display_freezes() {
    let (fixture, w, h, from) = right_edge();
    let (context, mut view) = in_mode(&fixture);
    let window = Rect::from_min_max(Pos2::new(-500.0, -500.0), Pos2::new(w + 40.0, h + 500.0));
    let mut d = Driver::new(&context, &mut view, &fixture, window, egui::Modifiers::NONE);
    d.press(from);
    let mut at = from;
    for _ in 0..30 {
        at.x += 400.0;
        d.to(at);
    }
    let (stopped, _) = d.figure();
    let frozen = d.shown();
    assert!(
        frozen.width() > 100.0 && frozen.max.x <= window.max.x + 0.5,
        "the display stays in the area at the maximum: {frozen:?}"
    );
    at.x += 400.0;
    d.to(at);
    assert_eq!(d.figure().0, stopped, "no longer grows");
    assert_eq!(d.shown(), frozen, "the display is frozen");
    d.release(at);
    let [GraphEvent::GridFramesEdited { widths, .. }] = d.events.as_slice() else {
        panic!("one event expected, got {:?}", d.events);
    };
    assert_eq!(widths[1], stokesforge_plot::MAX_FRAME_SIZE);
}

/// #512: leaving the mode (Esc) in the middle of the drag commits nothing: no
/// event at the release either. Witness: the preview committed on leaving.
#[test]
fn leaving_the_mode_in_the_middle_of_a_growing_drag_commits_nothing() {
    let (fixture, w, h, from) = right_edge();
    let (context, mut view) = in_mode(&fixture);
    let window = Rect::from_min_max(Pos2::new(-500.0, -500.0), Pos2::new(w + 40.0, h + 500.0));
    let at = Pos2::new(w + 200.0, from.y);
    {
        let mut d = Driver::new(&context, &mut view, &fixture, window, egui::Modifiers::NONE);
        d.press(from);
        d.to(at);
        d.to(at + egui::vec2(60.0, 0.0));
        assert!(d.figure().0 > w + 100.0, "the drag was growing the page");
    }
    view.set_layout_mode(false);
    let mut d = Driver::new(&context, &mut view, &fixture, window, egui::Modifiers::NONE);
    d.time = 5.0;
    d.release(at);
    assert!(d.events.is_empty(), "{:?}", d.events);
    assert_eq!(spec_of(&fixture).frame_widths, vec![200.0, 200.0]);
}

/// #512 (P2): Alt on an internal column line pulled out grows the page too:
/// the column on its left takes the whole change, the others keep their size.
/// Without Alt the two columns trade and the page keeps its size. Witness: the
/// line follow born for an ordinary line (it would not trade any more).
#[test]
fn an_alt_line_pushed_past_the_area_grows_the_page_and_a_plain_line_does_not() {
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let layout = layout_of(&context, &mut view, &fixture);
    let (w, h) = (layout.size.0 as f32, layout.size.1 as f32);
    let y = layout.title_band as f32 + layout.row_breaks[1] as f32 / 2.0;
    let from = Pos2::new(layout.column_breaks[1] as f32, y);
    let window = Rect::from_min_max(Pos2::new(-500.0, -500.0), Pos2::new(w + 40.0, h + 500.0));
    let to = Pos2::new(w + 300.0, y);
    let mut d = Driver::new(&context, &mut view, &fixture, window, egui::Modifiers::ALT);
    d.press(from);
    for step in 1..=6 {
        d.to(from + (to - from) * (step as f32 / 6.0));
    }
    let (grown, _) = d.figure();
    assert!(grown > w + 100.0, "the page grew");
    assert!(d.shown().min.x.abs() < 0.01, "the left page edge stays");
    assert!(d.shown().width() < grown * 0.8, "the display zoomed out");
    d.release(to);
    let [GraphEvent::GridFramesEdited { widths, .. }] = d.events.as_slice() else {
        panic!("one event expected, got {:?}", d.events);
    };
    assert!(widths[0] > 200.0 + 200.0, "{widths:?}");
    assert_eq!(widths[1], 200.0);
    // Without Alt: the two columns trade, the page keeps its size.
    let (context, mut view) = in_mode(&fixture);
    let mut d = Driver::new(&context, &mut view, &fixture, window, egui::Modifiers::NONE);
    d.press(from);
    for step in 1..=6 {
        d.to(from + (to - from) * (step as f32 / 6.0));
    }
    assert_eq!(d.figure().0, w, "a plain line never grows the page");
    d.release(to);
    let [GraphEvent::GridFramesEdited { widths, .. }] = d.events.as_slice() else {
        panic!("one event expected, got {:?}", d.events);
    };
    assert_eq!(widths.iter().sum::<f64>(), 400.0);
}

/// #512: pulled inward the edge behaves as before: the frame shrinks and the
/// freed space stays as empty space, the page keeps its size, in the area or
/// not. Witness: the page shrinking with the edge.
#[test]
fn an_outer_edge_pulled_inward_keeps_the_page_size() {
    let (fixture, w, h, from) = right_edge();
    let (context, mut view) = in_mode(&fixture);
    let window = Rect::from_min_max(Pos2::new(-500.0, -500.0), Pos2::new(w + 40.0, h + 500.0));
    let mut d = Driver::new(&context, &mut view, &fixture, window, egui::Modifiers::NONE);
    d.press(from);
    let to = from - egui::vec2(60.0, 0.0);
    d.to(to);
    d.to(to);
    assert_eq!(d.figure().0, w, "the page keeps its size");
    d.release(to);
    let [GraphEvent::GridFramesEdited {
        widths,
        slack: Some(slack),
        ..
    }] = d.events.as_slice()
    else {
        panic!("one event expected, got {:?}", d.events);
    };
    assert_eq!(widths, &vec![200.0, 140.0]);
    assert_eq!(slack.right, 60.0);
}

// ---------------------------------------------------------------------------
// Free placement
// ---------------------------------------------------------------------------

/// Dragging the inside of a box moves it: one event at the release with the
/// moved frame, the same size, and the page left exactly as it was.
#[test]
fn dragging_a_box_moves_it_and_keeps_the_page() {
    let fixture = Fixture::free_two_layers();
    let (context, mut view) = in_mode(&fixture);
    let page = view.layout_page().expect("page");
    let before = box_of(&view, 1);
    let from = middle(&view, 1);
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        from,
        from + egui::vec2(20.0, 0.0),
        SHIFT,
    );
    let (frames, new_page) = edited(&signals);
    assert_eq!(new_page, Some(page), "the figure keeps its size");
    let [(base, frame)] = frames else {
        panic!("one frame expected");
    };
    assert_eq!(*base, 1);
    assert!(
        (frame.left - before.frame.left - 20.0).abs() < 0.02,
        "{frame:?}"
    );
    assert_eq!(
        (frame.top, frame.width, frame.height),
        (before.frame.top, before.frame.width, before.frame.height)
    );
}

/// The selected box's handles win over a box in front of it, and pulling a
/// corner keeps the opposite one and the page.
#[test]
fn a_corner_handle_of_the_selected_box_resizes_it() {
    let fixture = Fixture::free_two_layers();
    let (context, mut view) = in_mode(&fixture);
    let spec = spec_of(&fixture);
    view.set_active_panel(1, &spec);
    frame(
        &context,
        &mut view,
        &fixture,
        vec![],
        0.5,
        egui::Modifiers::NONE,
    );
    let page = view.layout_page().expect("page");
    let before = box_of(&view, 1);
    let corner = screen(
        &view,
        before.outer.left + before.outer.width,
        before.outer.top + before.outer.height,
    );
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        corner,
        corner - egui::vec2(30.0, 20.0),
        SHIFT,
    );
    let (frames, new_page) = edited(&signals);
    assert_eq!(new_page, Some(page));
    let [(1, frame)] = frames else {
        panic!("one frame expected");
    };
    assert!(
        (before.frame.width - frame.width - 30.0).abs() < 0.02,
        "{frame:?}"
    );
    assert!(
        (before.frame.height - frame.height - 20.0).abs() < 0.02,
        "{frame:?}"
    );
    assert_eq!(
        (frame.left, frame.top),
        (before.frame.left, before.frame.top)
    );
}

/// Centre band: only the two graphs on the line move, in a 2 x 2. Side band:
/// only the graph on the pointer's side. Beyond the bands, the box moves.
/// Witness: the whole-line group restored.
#[test]
fn in_a_two_by_two_the_centre_band_moves_two_graphs_and_a_side_band_one() {
    let fixture = Fixture::free_two_by_two();
    // Vertical line between bases 0 and 1: pointer d points across it.
    let at = |view: &GraphView, d: f64| {
        let low = box_of(view, 0);
        screen(
            view,
            low.outer.left + low.outer.width + d,
            low.outer.top + low.outer.height / 2.0,
        )
    };
    for (d, bases) in [
        (0.0, vec![0, 1]),
        (2.9, vec![0, 1]),
        (-2.9, vec![0, 1]),
        (-3.1, vec![0]),
        (-22.9, vec![0]),
        (3.1, vec![1]),
        (22.9, vec![1]),
    ] {
        let (context, mut view) = in_mode(&fixture);
        let from = at(&view, d);
        let signals = drag(
            &context,
            &mut view,
            &fixture,
            from,
            from + egui::vec2(10.0, 0.0),
            SHIFT,
        );
        assert!(!signals.is_empty(), "no event for d {d}");
        let (frames, _) = edited(&signals);
        let mut got: Vec<usize> = frames.iter().map(|(b, _)| *b).collect();
        got.sort_unstable();
        assert_eq!(got, bases, "d {d}");
    }
    let (context, mut view) = in_mode(&fixture);
    let from = at(&view, 23.5);
    let signals = drag(
        &context,
        &mut view,
        &fixture,
        from,
        from - egui::vec2(10.0, 0.0),
        SHIFT,
    );
    let (frames, _) = edited(&signals);
    assert_eq!(
        frames.len(),
        1,
        "beyond the band: the box under the pointer moves"
    );
}

/// The cursors: single arrows pointing out of the graph on a side band,
/// double arrows on the centre band, the box cursor beyond. Witness: the old
/// 2 and 10 point constants.
#[test]
fn the_cursors_follow_the_bands() {
    use egui::CursorIcon::*;
    for (stacked, double, low_side, high_side) in [
        (false, ResizeHorizontal, ResizeEast, ResizeWest),
        (true, ResizeVertical, ResizeSouth, ResizeNorth),
    ] {
        let fixture = Fixture::touching(stacked);
        let (context, mut view) = in_mode(&fixture);
        let mut time = 1.0;
        let mut cursor = |view: &mut GraphView, d: f64| {
            time += 0.1;
            let at = across(view, stacked, d);
            hover(&context, view, &fixture, at, time, 1.0).cursor
        };
        assert_eq!(cursor(&mut view, 0.0), double);
        assert_eq!(cursor(&mut view, -2.9), double);
        assert_eq!(cursor(&mut view, 2.9), double);
        assert_eq!(cursor(&mut view, -3.2), low_side);
        assert_eq!(cursor(&mut view, 3.2), high_side);
        assert_eq!(cursor(&mut view, -22.5), low_side);
        assert_eq!(cursor(&mut view, 22.5), high_side);
        assert_eq!(cursor(&mut view, -23.5), Move);
        assert_eq!(cursor(&mut view, 23.5), Move);
    }
}

/// A click in a band, side or centre, selects the graph on the pointer's side.
#[test]
fn a_click_on_a_line_selects_the_pointer_side() {
    let fixture = Fixture::touching(false);
    let (context, mut view) = in_mode(&fixture);
    let spec = spec_of(&fixture);
    let mut time = 1.0;
    for (d, wanted) in [(-6.0, 1), (6.0, 0), (-2.0, 1), (2.0, 0)] {
        time += 0.5;
        let at = across(&view, false, d);
        click(
            &context,
            &mut view,
            &fixture,
            at,
            egui::Modifiers::NONE,
            time,
        );
        assert_eq!(view.active_panel(&spec), wanted, "d {d}");
    }
}

/// A burst of arrow keys is one event, committed after 0.7 s of quiet.
#[test]
fn a_nudge_burst_is_one_event_after_the_quiet_time() {
    let fixture = Fixture::free_two_layers();
    let (context, mut view) = in_mode(&fixture);
    let spec = spec_of(&fixture);
    view.set_active_panel(1, &spec);
    frame(
        &context,
        &mut view,
        &fixture,
        vec![],
        0.5,
        egui::Modifiers::NONE,
    );
    let before = box_of(&view, 1);
    view.nudge((1, 0), 1.0);
    view.nudge((1, 0), 1.1);
    let mut signals = Vec::new();
    for time in [1.3, 1.6] {
        signals.extend(frame(
            &context,
            &mut view,
            &fixture,
            vec![],
            time,
            egui::Modifiers::NONE,
        ));
    }
    assert!(signals.is_empty(), "quiet time not elapsed: {signals:?}");
    assert!(box_of(&view, 1).frame.left > before.frame.left, "previewed");
    for time in [2.0, 2.1] {
        signals.extend(frame(
            &context,
            &mut view,
            &fixture,
            vec![],
            time,
            egui::Modifiers::NONE,
        ));
    }
    let (frames, _) = edited(&signals);
    let step = 5.0 * 72.0 / 25.4;
    let [(1, frame)] = frames else {
        panic!("one frame expected: {frames:?}");
    };
    assert!(
        (frame.left - before.frame.left - 2.0 * step).abs() < 0.02,
        "{frame:?}"
    );
}

/// A pending nudge is committed by `commit_layout_edit` (the shell calls it
/// before a placement change) and by leaving the mode. Witness: the commit
/// removed: the burst is lost when the placement changes.
#[test]
fn a_pending_nudge_is_committed_before_a_placement_change_and_on_leaving() {
    let fixture = Fixture::free_two_layers();
    let (context, mut view) = in_mode(&fixture);
    let spec = spec_of(&fixture);
    view.set_active_panel(1, &spec);
    frame(
        &context,
        &mut view,
        &fixture,
        vec![],
        0.5,
        egui::Modifiers::NONE,
    );
    view.nudge((1, 0), 1.0);
    view.commit_layout_edit();
    let signals = view.take_events();
    assert!(
        matches!(signals.as_slice(), [GraphEvent::LayoutEdited { .. }]),
        "{signals:?}"
    );

    let (context, mut view) = in_mode(&fixture);
    view.set_active_panel(1, &spec);
    frame(
        &context,
        &mut view,
        &fixture,
        vec![],
        0.5,
        egui::Modifiers::NONE,
    );
    view.nudge((1, 0), 1.0);
    view.set_layout_mode(false);
    let signals = view.take_events();
    assert!(
        matches!(signals.as_slice(), [GraphEvent::LayoutEdited { .. }]),
        "{signals:?}"
    );
}

/// A placement change during a drag (an Undo, a toggle) drops the gesture:
/// nothing is sent at the release and the view reads the new placement from
/// the figure. Witness: the reconcile removed.
#[test]
fn a_placement_change_drops_the_gesture_in_progress() {
    let fixture = Fixture::free_two_layers();
    let (context, mut view) = in_mode(&fixture);
    assert_eq!(view.layout_placement(), Some(LayerPlacement::Free));
    let from = middle(&view, 1);
    frame(
        &context,
        &mut view,
        &fixture,
        vec![egui::Event::PointerMoved(from), button(from, true, SHIFT)],
        0.1,
        SHIFT,
    );
    frame(
        &context,
        &mut view,
        &fixture,
        vec![egui::Event::PointerMoved(from + egui::vec2(10.0, 0.0))],
        0.2,
        SHIFT,
    );
    let mut grid = spec_of(&fixture);
    grid.layer_placement = LayerPlacement::Grid;
    fixture.replace(grid);
    let mut signals = Vec::new();
    for (time, dx) in [(0.3, 20.0), (0.4, 30.0)] {
        signals.extend(frame(
            &context,
            &mut view,
            &fixture,
            vec![egui::Event::PointerMoved(from + egui::vec2(dx, 0.0))],
            time,
            SHIFT,
        ));
    }
    signals.extend(frame(
        &context,
        &mut view,
        &fixture,
        vec![button(from + egui::vec2(30.0, 0.0), false, SHIFT)],
        0.5,
        SHIFT,
    ));
    assert!(signals.is_empty(), "{signals:?}");
    assert_eq!(view.layout_placement(), Some(LayerPlacement::Grid));
}

/// Handles: solid on the selected graph, faint under the pointer, none on the
/// others; none faint during a drag.
fn handles(shapes: &[egui::epaint::ClippedShape]) -> (usize, usize) {
    fn walk(shape: &egui::Shape, counts: &mut (usize, usize)) {
        match shape {
            egui::Shape::Vec(list) => list.iter().for_each(|shape| walk(shape, counts)),
            egui::Shape::Rect(rect) => {
                let size = rect.rect.size();
                if (size.x - 7.0).abs() < 0.01 && (size.y - 7.0).abs() < 0.01 {
                    if rect.fill == egui::Color32::WHITE {
                        counts.0 += 1;
                    } else if rect.fill.a() > 0 {
                        counts.1 += 1;
                    }
                }
            }
            _ => {}
        }
    }
    let mut counts = (0, 0);
    for clipped in shapes {
        walk(&clipped.shape, &mut counts);
    }
    counts
}

#[test]
fn only_the_selected_and_the_hovered_graph_show_handles() {
    let fixture = Fixture::touching(false);
    let (context, mut view) = in_mode(&fixture);
    let spec = spec_of(&fixture);
    view.set_active_panel(0, &spec);
    let quiet = hover_at(
        &context,
        &mut view,
        &fixture,
        Pos2::new(-100.0, -100.0),
        1.0,
    );
    assert_eq!(handles(&quiet.shapes), (4, 0), "the selected graph only");
    let over = middle(&view, 1);
    assert_eq!(
        handles(&hover_at(&context, &mut view, &fixture, over, 1.2).shapes),
        (4, 4)
    );
    let own = middle(&view, 0);
    assert_eq!(
        handles(&hover_at(&context, &mut view, &fixture, own, 1.4).shapes),
        (4, 0)
    );
    let band = across(&view, false, 0.5);
    frame(
        &context,
        &mut view,
        &fixture,
        vec![egui::Event::PointerMoved(band), button(band, true, SHIFT)],
        2.0,
        SHIFT,
    );
    for step in 1..=3 {
        let out = frame_with(
            &context,
            &mut view,
            &fixture,
            vec![egui::Event::PointerMoved(
                band + egui::vec2(4.0 * step as f32, 0.0),
            )],
            2.0 + 0.1 * step as f64,
            SHIFT,
            1.0,
        );
        assert_eq!(handles(&out.shapes), (4, 0), "step {step}");
    }
}

/// Hovering over the lines never touches the cache, the model or the events.
#[test]
fn hovering_leaves_the_cache_and_the_model_alone_in_free() {
    let fixture = Fixture::touching(false);
    let (context, mut view) = in_mode(&fixture);
    let stored = spec_of(&fixture);
    let generation = view.view().generation();
    let mut time = 1.0;
    for d in [-30.0, -6.0, 0.0, 6.0, 30.0] {
        time += 0.1;
        let at = across(&view, false, d);
        let out = hover(&context, &mut view, &fixture, at, time, 1.0);
        assert!(out.cached && out.events.is_empty(), "d {d}");
    }
    assert_eq!(view.view().generation(), generation);
    assert_eq!(spec_of(&fixture), stored);
}

/// The magnets' guides of a box drag are drawn while the pointer is down and
/// gone at the release; Shift (no magnets) shows none. Witness: reading the
/// guides from anything but the mode's own drag.
#[test]
fn the_guides_of_a_box_drag_show_while_the_pointer_is_down() {
    let guides_during = |modifiers: egui::Modifiers| {
        let fixture = Fixture::free_two_layers();
        let (context, mut view) = in_mode(&fixture);
        // Box 1 sits left of box 0: pulling box 0 left until its frame is 3 pt
        // from the right edge of box 1's frame meets the magnet.
        let from = middle(&view, 0);
        let gap = box_of(&view, 0).frame.left
            - (box_of(&view, 1).frame.left + box_of(&view, 1).frame.width);
        frame(
            &context,
            &mut view,
            &fixture,
            vec![
                egui::Event::PointerMoved(from),
                button(from, true, modifiers),
            ],
            0.1,
            modifiers,
        );
        let to = from + egui::vec2(-(gap as f32) + 3.0, 0.0);
        let mut shown = 0;
        for (step, time) in [(0.5, 0.15), (1.0, 0.2)] {
            let pos = from + (to - from) * step;
            frame(
                &context,
                &mut view,
                &fixture,
                vec![egui::Event::PointerMoved(pos)],
                time,
                modifiers,
            );
            shown = view.magnet_guides().len();
        }
        let signals = frame(
            &context,
            &mut view,
            &fixture,
            vec![button(to, false, modifiers)],
            0.3,
            modifiers,
        );
        assert_eq!(signals.len(), 1, "{signals:?}");
        assert!(
            view.magnet_guides().is_empty(),
            "guides end with the gesture"
        );
        shown
    };
    assert!(guides_during(egui::Modifiers::NONE) > 0, "a guide shows");
    assert_eq!(guides_during(SHIFT), 0, "Shift: no magnets, no guide");
}

/// How many rectangles of the preview carry the "under the pointer" fill.
fn active_band_rects(
    context: &egui::Context,
    view: &GraphView,
    place: Option<stokesforge_render_egui::edge_band::DropPlace>,
) -> Vec<Rect> {
    let output = context.run_ui(egui::RawInput::default(), |ui| {
        view.paint_drop_places(ui.painter(), place);
    });
    fn walk(shape: &egui::Shape, found: &mut Vec<Rect>) {
        match shape {
            egui::Shape::Vec(list) => list.iter().for_each(|shape| walk(shape, found)),
            egui::Shape::Path(path)
                if path.fill == stokesforge_render_egui::edge_band::edge_band_fill() =>
            {
                found.push(Rect::from_points(&path.points))
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, &mut found);
    }
    found
}

/// The bottom band of a 2 x 2 has one segment per column, a drop under a
/// column takes that segment's reference cell, and only that segment is
/// filled (#503). Witness: filling the whole band (every segment active) gives
/// two filled rectangles.
#[test]
fn a_bottom_band_has_one_segment_per_column_and_only_the_one_under_the_pointer_is_filled() {
    use stokesforge_render_egui::edge_band::{DropAnchor, DropPlace};
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let layout = layout_of(&context, &mut view, &fixture);
    let segments = view.band_segments(CellSide::Below);
    assert_eq!(segments.len(), 2);
    assert_eq!(
        segments.iter().map(|s| s.cell).collect::<Vec<_>>(),
        vec![Some((1, 0)), Some((1, 1))]
    );
    let bounds = |polygon: &[Pos2]| Rect::from_points(polygon);
    for column in [0, 1] {
        let pointer = Pos2::new(
            bounds(&segments[column].polygon).center().x,
            layout.size.1 as f32 - 4.0,
        );
        let place = view.drop_place(pointer, None).expect("a drop place");
        assert_eq!(
            place,
            DropPlace {
                anchor: DropAnchor::Cell { row: 1, column },
                side: CellSide::Below,
                band: Some(CellSide::Below),
                segment: column,
            }
        );
        let filled = active_band_rects(&context, &view, Some(place));
        assert_eq!(filled.len(), 1, "exactly the segment under the pointer");
        assert!(
            filled[0].center().x > bounds(&segments[column].polygon).min.x
                && filled[0].center().x < bounds(&segments[column].polygon).max.x,
            "the filled one lies under the pointer's column"
        );
    }
    assert!(active_band_rects(&context, &view, None).is_empty());
}

/// With empty space under the grid (#505), the drop bands stick to the graphs,
/// not to the page edge (V3): the bottom segments lie just under the last row,
/// and a pointer in the empty space drops nowhere. Witness: building the bands
/// on the whole image rect puts them at the image bottom.
#[test]
fn the_drop_bands_stick_to_the_grid_outline_when_the_page_has_slack() {
    let fixture = Fixture::grid(2, 2, false, false, false);
    let mut spec = spec_of(&fixture);
    spec.grid_slack = Some(stokesforge_plot::GridSlack {
        bottom: 50.0,
        ..Default::default()
    });
    fixture.replace(spec);
    let (context, mut view) = in_mode(&fixture);
    let layout = layout_of(&context, &mut view, &fixture);
    let (_, _, _, outline_bottom) = layout.grid_outline().expect("a grid");
    let image_bottom = layout.size.1;
    assert_eq!(image_bottom, outline_bottom + 50, "50 of empty space");
    let segments = view.band_segments(CellSide::Below);
    assert_eq!(segments.len(), 2);
    for segment in &segments {
        let bounds = Rect::from_points(&segment.polygon);
        assert!(
            (bounds.max.y - outline_bottom as f32).abs() < 0.5,
            "the band ends at the last row ({}), not the page ({}): {bounds:?}",
            outline_bottom,
            image_bottom
        );
    }
    let in_slack = Pos2::new(100.0, image_bottom as f32 - 4.0);
    assert!(view.drop_place(in_slack, None).is_none());
    let under_last_row = Pos2::new(100.0, outline_bottom as f32 - 4.0);
    assert!(view.drop_place(under_last_row, None).is_some());
}

// ---------------------------------------------------------------------------
// #512: the page has no corner handle; the cursor stays free
// ---------------------------------------------------------------------------

/// #512: moving a graph (`MoveCell`) keeps the absolute pointer: raw motion
/// changes nothing. Witness: motion applied as a pointer movement in the drag.
#[test]
fn moving_a_cell_ignores_the_raw_motion() {
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let from = middle(&view, 0);
    let target = middle(&view, 3);
    let none = egui::Modifiers::NONE;
    let mut time = 0.1;
    let mut events = Vec::new();
    for step in [
        vec![egui::Event::PointerMoved(from), button(from, true, none)],
        vec![egui::Event::PointerMoved(target)],
        vec![egui::Event::MouseMoved(egui::vec2(5000.0, 0.0))],
        vec![egui::Event::MouseMoved(egui::vec2(5000.0, 0.0))],
        vec![button(target, false, none)],
    ] {
        time += 0.05;
        events.extend(frame(&context, &mut view, &fixture, step, time, none));
    }
    assert_eq!(moved(&events), (0, MoveTarget::Cell { row: 1, column: 1 }));
}

/// #512: the system cursor stays free for a whole drag, inside the drawing area
/// and past it: no `CursorGrab` / `CursorPosition` command and never a hidden
/// cursor. Witness: one `CursorGrab` send added to the drag fails the first
/// assertion.
#[test]
fn a_drag_never_grabs_nor_moves_the_cursor_nor_hides_it() {
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let layout = layout_of(&context, &mut view, &fixture);
    let (w, h) = (layout.size.0 as f32, layout.size.1 as f32);
    let contain = Rect::from_min_max(Pos2::ZERO, Pos2::new(w + 100.0, h + 400.0));
    let from = middle(&view, 0);
    let none = egui::Modifiers::NONE;
    let mut frames = Vec::new();
    let mut time = 0.1;
    let mut at = from;
    let mut run = |view: &mut GraphView, events: Vec<egui::Event>| {
        time += 0.016;
        frames.push(frame_in(
            &context,
            view,
            &fixture,
            events,
            time,
            none,
            1.0,
            Some(contain),
        ));
    };
    run(
        &mut view,
        vec![egui::Event::PointerMoved(from), button(from, true, none)],
    );
    // Inside the area, then well past its right edge, then back.
    for step in [20.0, 20.0, 150.0, 150.0, -200.0] {
        at += egui::vec2(step, 0.0);
        run(&mut view, vec![egui::Event::PointerMoved(at)]);
    }
    run(&mut view, vec![button(at, false, none)]);
    let commands: Vec<_> = frames.iter().flat_map(|out| &out.commands).collect();
    assert!(
        !commands.iter().any(|command| matches!(
            command,
            egui::ViewportCommand::CursorGrab(_) | egui::ViewportCommand::CursorPosition(_)
        )),
        "{commands:?}"
    );
    assert!(
        frames
            .iter()
            .all(|out| out.cursor != egui::CursorIcon::None),
        "the cursor is never hidden"
    );
}

// ---------------------------------------------------------------------------
// #512: the growth past the edge of the drawing area
// ---------------------------------------------------------------------------

/// #512 (L1): the four L-shaped page corners are gone, on purpose. A press at
/// the place where one used to be, a few points outside the page, starts no
/// drag (no event, in Free, on a regular grid, on a compact fallback grid), the
/// hover cursor there is not a resize cursor and no L polyline is drawn.
/// Witness: the page corner hit test put back.
#[test]
fn a_press_at_the_former_page_corner_starts_no_drag() {
    fn fixture_is_grid(fixture: &Fixture) -> bool {
        spec_of(fixture).layer_placement == LayerPlacement::Grid
    }
    for fixture in [
        Fixture::grid(2, 2, false, false, false),
        Fixture::free_two_layers(),
        Fixture::compact(),
    ] {
        let (context, mut view) = in_mode(&fixture);
        let layout = layout_of(&context, &mut view, &fixture);
        let (w, h) = (layout.size.0 as f32, layout.size.1 as f32);
        for corner in [
            Pos2::new(w + 4.0, h + 4.0),
            Pos2::new(-4.0, h + 4.0),
            Pos2::new(w + 4.0, -4.0),
            Pos2::new(-4.0, -4.0),
        ] {
            // A fresh view per corner: the helpers restart the clock.
            let (context, mut view) = in_mode(&fixture);
            // In Free the page corner is also the corner of a graph box, which
            // keeps its own resize handle there: only the drawing is checked.
            if fixture_is_grid(&fixture) {
                let signals = drag(
                    &context,
                    &mut view,
                    &fixture,
                    corner,
                    corner + egui::vec2(40.0, 30.0),
                    egui::Modifiers::NONE,
                );
                assert!(signals.is_empty(), "{corner:?}: {signals:?}");
            }
            let out = hover_at(&context, &mut view, &fixture, corner, 3.0);
            if fixture_is_grid(&fixture) {
                assert_eq!(out.cursor, egui::CursorIcon::Default, "{corner:?}");
            }
            assert_eq!(l_corners(&out.shapes), 0, "no corner is drawn");
        }
    }
}

// ---------------------------------------------------------------------------
// #512: a graph box moved or resized past the page grows the page
// ---------------------------------------------------------------------------

/// The two free layers in the mode, the figure size and the press point on
/// the middle of layer 0 (the right one: its outer right edge is the page's).
fn free_press() -> (Fixture, f32, f32, Pos2) {
    let fixture = Fixture::free_two_layers();
    let (context, mut view) = in_mode(&fixture);
    let layout = layout_of(&context, &mut view, &fixture);
    let (w, h) = (layout.size.0 as f32, layout.size.1 as f32);
    let from = middle(&view, 0);
    (fixture, w, h, from)
}

/// Moving a box past the right of the drawing area grows the page 1:1 with the
/// pointer, the display zooms out, the page's left edge stays on the screen,
/// the other graph keeps its frame, and one `LayoutEdited` carries the moved
/// frame and the grown page at the release; the system cursor is never
/// grabbed or moved. Witness: the box held inside the page again (the page
/// stays), the follow not born for a box (the figure leaves the area), or the
/// page left changed.
#[test]
fn a_box_moved_past_the_area_grows_the_page_and_zooms_out() {
    let (fixture, w, h, from) = free_press();
    let (context, mut view) = in_mode(&fixture);
    let before = box_of(&view, 0).frame;
    let old_left = view.layout_page().expect("page").left;
    let window = Rect::from_min_max(Pos2::new(-500.0, -500.0), Pos2::new(w + 40.0, h + 500.0));
    let mut d = Driver::new(&context, &mut view, &fixture, window, egui::Modifiers::NONE);
    d.press(from);
    let mut at = from;
    for _ in 0..8 {
        at.x += 60.0;
        d.to(at);
    }
    let (grown, _) = d.figure();
    assert!(grown > w + 300.0, "the page grew past the travel: {grown}");
    let shown = d.shown();
    assert!(shown.min.x.abs() < 0.01, "the left edge stays: {shown:?}");
    assert!(shown.max.x <= window.max.x + 0.5, "inside: {shown:?}");
    assert!(shown.width() < grown, "zoomed out");
    assert!(d.events.is_empty(), "nothing before the release");
    d.release(at);
    let (frames, page) = edited(&d.events);
    let page = page.expect("the grown page");
    let [(0, frame)] = frames else {
        panic!("only the moved frame expected: {frames:?}");
    };
    assert!(frame.left > before.left + 300.0, "{frame:?}");
    assert_eq!((frame.width, frame.height), (before.width, before.height));
    assert!(page.width > f64::from(w) + 300.0, "{page:?}");
    assert_eq!(page.left, old_left, "the page left stays");
    assert!(
        !d.commands.iter().any(|command| matches!(
            command,
            egui::ViewportCommand::CursorGrab(_) | egui::ViewportCommand::CursorPosition(_)
        )),
        "{:?}",
        d.commands
    );
}

/// A box moved past the left of the area lowers the page's left and keeps its
/// right edge on the screen, whichever side the box went out of. Witness: the
/// anchor kept on the left page edge.
#[test]
fn a_box_moved_past_the_left_keeps_the_right_page_edge_fixed() {
    let fixture = Fixture::free_two_layers();
    let (context, mut view) = in_mode(&fixture);
    let layout = layout_of(&context, &mut view, &fixture);
    let (w, h) = (layout.size.0 as f32, layout.size.1 as f32);
    let from = middle(&view, 1);
    let window = Rect::from_min_max(Pos2::new(-40.0, -500.0), Pos2::new(w + 500.0, h + 500.0));
    let old_left = view.layout_page().expect("page").left;
    let mut d = Driver::new(&context, &mut view, &fixture, window, egui::Modifiers::NONE);
    d.press(from);
    let mut at = from;
    for _ in 0..8 {
        at.x -= 60.0;
        d.to(at);
    }
    let (grown, _) = d.figure();
    assert!(grown > w + 300.0, "{grown}");
    let shown = d.shown();
    assert!(
        (shown.max.x - w).abs() < 0.01,
        "the right edge stays: {shown:?}"
    );
    assert!(shown.min.x >= window.min.x - 0.5, "inside: {shown:?}");
    d.release(at);
    let (frames, page) = edited(&d.events);
    let page = page.expect("the grown page");
    assert!(page.left < old_left - 300.0, "{page:?}");
    assert!((page.left + page.width - (f64::from(w) + old_left)).abs() < 0.01);
    assert_eq!(frames.len(), 1);
}

/// The leading edge of a moved box is the handle: while it is pinned at the
/// edge of the area, moving back shrinks nothing and the display does not zoom
/// back in; a hand held still changes nothing; once the edge is back inside,
/// the box follows the pointer again. Witness: the length following the pointer
/// at once.
#[test]
fn a_moved_box_pinned_at_the_edge_shrinks_nothing_and_inside_it_follows_again() {
    let (fixture, w, h, from) = free_press();
    let (context, mut view) = in_mode(&fixture);
    let outer = box_of(&view, 0).outer;
    // The pointer that puts the right outer edge of the box at screen x `edge`.
    let offset = screen(&view, outer.left + outer.width, outer.top).x - from.x;
    let at = |edge: f32| Pos2::new(edge - offset, from.y);
    let window = Rect::from_min_max(Pos2::new(-500.0, -500.0), Pos2::new(w + 40.0, h + 500.0));
    let mut d = Driver::new(&context, &mut view, &fixture, window, egui::Modifiers::NONE);
    d.press(from);
    d.to(at(w + 40.0));
    d.to(at(w + 240.0));
    let (grown, _) = d.figure();
    let scale = d.shown().width() / grown;
    assert!(grown > w + 100.0);
    d.to(at(w + 240.0));
    d.to(at(w + 240.0));
    assert_eq!(d.figure().0, grown, "a still hand grows nothing");
    d.to(at(w + 120.0));
    assert_eq!(d.figure().0, grown, "nothing shrinks while pinned");
    assert!((d.shown().width() / grown - scale).abs() < 1e-4);
    d.to(at(w + 200.0));
    assert_eq!(d.figure().0, grown, "no growth short of the farthest reach");
    d.to(at(w - 40.0));
    let (now, _) = d.figure();
    assert!(now < grown, "the box follows the pointer again: {now}");
    assert!(
        d.shown().width() / now <= scale + 1e-4,
        "never zooms back in"
    );
    d.release(at(w - 40.0));
}

/// The growth stops at the geometry maximum and the display freezes there.
/// Witness: the maximum not probed at the press.
#[test]
fn a_moved_box_stops_at_the_geometry_maximum_and_the_display_freezes() {
    let (fixture, w, h, from) = free_press();
    let (context, mut view) = in_mode(&fixture);
    let window = Rect::from_min_max(Pos2::new(-500.0, -500.0), Pos2::new(w + 40.0, h + 500.0));
    let mut d = Driver::new(&context, &mut view, &fixture, window, egui::Modifiers::NONE);
    d.press(from);
    let mut at = from;
    for _ in 0..80 {
        at.x += 400.0;
        d.to(at);
    }
    let (stopped, _) = d.figure();
    let frozen = d.shown();
    assert!(
        f64::from(stopped) <= stokesforge_plot::MAX_FIGURE_EXTENT,
        "{stopped}"
    );
    assert!(frozen.max.x <= window.max.x + 0.5, "{frozen:?}");
    at.x += 400.0;
    d.to(at);
    assert_eq!(d.figure().0, stopped, "no longer grows");
    assert_eq!(d.shown(), frozen, "the display is frozen");
    d.release(at);
    let (_, page) = edited(&d.events);
    let page = page.expect("page");
    assert!(page.left + page.width <= stokesforge_plot::MAX_FIGURE_EXTENT / 2.0);
}

/// Leaving the mode in the middle of the drag commits nothing. Witness: the
/// preview committed on leaving.
#[test]
fn leaving_the_mode_in_the_middle_of_a_growing_box_drag_commits_nothing() {
    let (fixture, w, h, from) = free_press();
    let (context, mut view) = in_mode(&fixture);
    let window = Rect::from_min_max(Pos2::new(-500.0, -500.0), Pos2::new(w + 40.0, h + 500.0));
    let at = Pos2::new(from.x + 300.0, from.y);
    {
        let mut d = Driver::new(&context, &mut view, &fixture, window, egui::Modifiers::NONE);
        d.press(from);
        d.to(at);
        d.to(at + egui::vec2(60.0, 0.0));
        assert!(d.figure().0 > w + 100.0, "the drag was growing the page");
    }
    view.set_layout_mode(false);
    let mut d = Driver::new(&context, &mut view, &fixture, window, egui::Modifiers::NONE);
    d.time = 5.0;
    d.release(at);
    assert!(d.events.is_empty(), "{:?}", d.events);
    assert_eq!(spec_of(&fixture).free_page, None);
}

/// A corner handle pulled past the bottom-right of the page grows both axes;
/// the opposite corner stays on the screen. Witness: one axis only.
#[test]
fn a_corner_pulled_past_the_area_grows_both_axes() {
    let fixture = Fixture::free_two_layers();
    let (context, mut view) = in_mode(&fixture);
    let spec = spec_of(&fixture);
    view.set_active_panel(0, &spec);
    frame(
        &context,
        &mut view,
        &fixture,
        vec![],
        0.5,
        egui::Modifiers::NONE,
    );
    let layout = layout_of(&context, &mut view, &fixture);
    let (w, h) = (layout.size.0 as f32, layout.size.1 as f32);
    let before = box_of(&view, 0);
    let corner = screen(
        &view,
        before.outer.left + before.outer.width,
        before.outer.top + before.outer.height,
    );
    let window = Rect::from_min_max(Pos2::new(-500.0, -500.0), Pos2::new(w + 40.0, h + 40.0));
    let mut d = Driver::new(&context, &mut view, &fixture, window, egui::Modifiers::NONE);
    d.press(corner);
    let mut at = corner;
    for _ in 0..6 {
        at += egui::vec2(60.0, 60.0);
        d.to(at);
    }
    let (gw, gh) = d.figure();
    assert!(gw > w + 200.0 && gh > h + 200.0, "{gw} x {gh}");
    let shown = d.shown();
    assert!(
        shown.min.x.abs() < 0.01 && shown.min.y.abs() < 0.01,
        "{shown:?}"
    );
    assert!(shown.max.x <= window.max.x + 0.5 && shown.max.y <= window.max.y + 0.5);
    d.release(at);
    let (frames, page) = edited(&d.events);
    let page = page.expect("page");
    assert!(page.width > f64::from(w) + 200.0 && page.height > f64::from(h) + 200.0);
    let [(0, frame)] = frames else {
        panic!("one frame: {frames:?}");
    };
    assert_eq!(
        (frame.left, frame.top),
        (before.frame.left, before.frame.top),
        "the opposite corner stays"
    );
    assert!(frame.width > before.frame.width + 200.0);
}

/// An arrow key against the page edge grows the page, one step per nudge, and
/// the burst is one event carrying the grown page. Witness: the nudge held
/// inside the page again (the page stays, the frame does not move).
#[test]
fn a_nudge_past_the_page_grows_the_page() {
    let fixture = Fixture::free_two_layers();
    let (context, mut view) = in_mode(&fixture);
    let spec = spec_of(&fixture);
    view.set_active_panel(0, &spec);
    frame(
        &context,
        &mut view,
        &fixture,
        vec![],
        0.5,
        egui::Modifiers::NONE,
    );
    let before = box_of(&view, 0).frame;
    let page = view.layout_page().expect("page");
    view.nudge((1, 0), 1.0);
    view.nudge((1, 0), 1.1);
    let mut signals = Vec::new();
    for time in [2.0, 2.1] {
        signals.extend(frame(
            &context,
            &mut view,
            &fixture,
            vec![],
            time,
            egui::Modifiers::NONE,
        ));
    }
    let (frames, grown) = edited(&signals);
    let step = 5.0 * 72.0 / 25.4;
    let [(0, frame)] = frames else {
        panic!("one frame expected: {frames:?}");
    };
    assert!(
        (frame.left - before.left - 2.0 * step).abs() < 0.02,
        "{frame:?}"
    );
    let grown = grown.expect("page");
    assert!(
        (grown.width - page.width - 2.0 * step).abs() < 0.02,
        "{grown:?}"
    );
    assert_eq!(grown.left, page.left);
}

// ---------------------------------------------------------------------------
// The Object Manager header
// ---------------------------------------------------------------------------

/// A pointer gesture of the mode: from a point, further for a drag.
struct Gesture {
    what: &'static str,
    fixture: fn() -> Fixture,
    from: fn(&egui::Context, &mut GraphView, &Fixture) -> Pos2,
    drag: bool,
    modifiers: egui::Modifiers,
    /// The active layer once done, layer 1 being active before.
    active: usize,
}

/// The middle of the hole of [`grid_with_a_hole`].
fn in_the_hole(context: &egui::Context, view: &mut GraphView, fixture: &Fixture) -> Pos2 {
    let layout = layout_of(context, view, fixture);
    let (x, y, w, h) = layout.cell_rect(1, 1).expect("cell");
    Pos2::new(x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0)
}

fn header_gestures() -> [Gesture; 7] {
    let grid = || Fixture::grid(2, 2, false, false, false);
    let none = egui::Modifiers::NONE;
    [
        Gesture {
            what: "click on another cell",
            fixture: grid,
            from: |_, view, _| middle(view, 0),
            drag: false,
            modifiers: none,
            active: 0,
        },
        Gesture {
            what: "click off every cell",
            fixture: grid_with_a_hole,
            from: in_the_hole,
            drag: false,
            modifiers: none,
            active: 1,
        },
        Gesture {
            what: "grid line drag",
            fixture: grid,
            from: |context, view, fixture| {
                meeting(&layout_of(context, view, fixture), 1, 0) + egui::vec2(0.0, 60.0)
            },
            drag: true,
            modifiers: none,
            active: 1,
        },
        Gesture {
            what: "drag off every handle and cell",
            fixture: grid_with_a_hole,
            from: in_the_hole,
            drag: true,
            modifiers: none,
            active: 1,
        },
        Gesture {
            what: "drag of another graph",
            fixture: grid,
            from: |_, view, _| middle(view, 0),
            drag: true,
            modifiers: none,
            active: 0,
        },
        Gesture {
            what: "Shift + click on another layer",
            fixture: Fixture::free_two_by_two,
            from: |_, view, _| middle(view, 0),
            drag: false,
            modifiers: SHIFT,
            active: 1,
        },
        Gesture {
            what: "drag inside the selection of layers",
            fixture: Fixture::free_two_by_two,
            from: |context, view, fixture| {
                let other = middle(view, 0);
                click(context, view, fixture, other, SHIFT, 0.05);
                other
            },
            drag: true,
            modifiers: none,
            active: 1,
        },
    ]
}

/// #737: after any gesture of the mode the header of the active layer is the
/// node chosen in the Object Manager; with a curve selected none is kept.
/// Witness: drop `show_active_layer` at the end of `handle_navigation` (the
/// planted node stays); `show_active_layer` ignoring the selection (a node
/// shows once the curve is deselected).
#[test]
fn every_gesture_of_the_mode_leaves_the_header_of_the_active_layer() {
    use stokesforge_render_egui::TreeNode;
    for curve in [false, true] {
        for gesture in header_gestures() {
            let what = format!("{}, curve selected: {curve}", gesture.what);
            let fixture = (gesture.fixture)();
            let spec = spec_of(&fixture);
            let (context, mut view) = in_mode(&fixture);
            view.set_active_panel(1, &spec);
            if curve {
                view.select_series(Some(stokesforge_plot::SeriesRef::new(1, 0)), &spec);
                frame(
                    &context,
                    &mut view,
                    &fixture,
                    vec![],
                    0.04,
                    egui::Modifiers::NONE,
                );
            }
            let from = (gesture.from)(&context, &mut view, &fixture);
            view.choose_tree_node(Some(TreeNode::Series(0)));
            if gesture.drag {
                let to = from + egui::vec2(30.0, 25.0);
                drag(&context, &mut view, &fixture, from, to, gesture.modifiers);
            } else {
                click(&context, &mut view, &fixture, from, gesture.modifiers, 1.0);
            }
            assert_eq!(view.active_panel(&spec), gesture.active, "{what}");
            if curve {
                view.select_series(None, &spec);
                assert_eq!(view.chosen_tree_node(), None, "{what}");
            } else {
                assert_eq!(
                    view.chosen_tree_node(),
                    Some(TreeNode::Layer(gesture.active)),
                    "{what}"
                );
            }
        }
    }
}

/// #737: in the mode too, an empty frame, a hover and a Ctrl + wheel leave the
/// node chosen in the Object Manager. Witness: drop the guard of
/// `handle_navigation`.
#[test]
fn hovering_and_wheeling_in_the_mode_leave_the_chosen_node() {
    use stokesforge_render_egui::TreeNode;
    let fixture = Fixture::grid(2, 2, false, false, false);
    let (context, mut view) = in_mode(&fixture);
    let at = middle(&view, 0);
    view.choose_tree_node(Some(TreeNode::Series(0)));
    let wheel = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 40.0),
        modifiers: egui::Modifiers::COMMAND,
        phase: egui::TouchPhase::Move,
    };
    for (what, events, modifiers) in [
        ("idle", vec![], egui::Modifiers::NONE),
        (
            "hover",
            vec![egui::Event::PointerMoved(at)],
            egui::Modifiers::NONE,
        ),
        ("wheel", vec![wheel], egui::Modifiers::COMMAND),
        ("after the wheel", vec![], egui::Modifiers::COMMAND),
    ] {
        frame(&context, &mut view, &fixture, events, 0.5, modifiers);
        assert_eq!(view.chosen_tree_node(), Some(TreeNode::Series(0)), "{what}");
    }
}
