//! Navigation — tasks R7.1 to R7.4, checked with real egui events replayed
//! over several frames rather than by a direct call to the private methods
//! of `GraphView` (they are precisely not public: what is under test here
//! is the wiring from egui input to `ViewState`, not the geometry — already
//! covered, independently of egui, by `stokesforge-render/src/interact.rs`).
//!
//! # Why two frames for one gesture
//!
//! `egui` computes the interactions of a frame from the widget rectangles
//! **of the previous frame** (`egui::interaction`: *"Calculated at the start
//! of each frame based on: Widget rects from previous frame"*). A first
//! blank frame (no event) is therefore used only to make the view's
//! interactive rectangle exist; the pointer events themselves are sent from
//! the second frame on.

use egui::{Event, MouseWheelUnit, PointerButton, Pos2, Rect, Vec2};
use stokesforge_core::column::{Column, ColumnMeta, ColumnType, ValueBlock};
use stokesforge_core::{NodeId, Project};
use stokesforge_plot::{PanelSpec, PlotSpec, SeriesSpec};
use stokesforge_render_egui::{font_definitions, GraphView};
use stokesforge_session::{Session, Snapshot};

const RECT: Rect = Rect {
    min: Pos2::ZERO,
    max: Pos2::new(800.0, 600.0),
};

/// A graph with one series, framed on `0..100` on both sides once the 5 %
/// margin of `pipeline::padded` is mentally removed — the tests depend only
/// on the sign of the movements, never on the exact margin.
fn fixture() -> (Session, NodeId) {
    let mut project = Project::new("Navigation").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("sheet");
    let xs: Vec<f64> = (0..=100).map(|i| i as f64).collect();
    let ys = xs.clone();
    let x = project
        .add_column(sheet, None, Some("X"), numeric(&xs))
        .expect("X");
    let y = project
        .add_column(sheet, None, Some("Y"), numeric(&ys))
        .expect("Y");
    let panel = {
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new_xy(x, y));
        panel
    };
    let spec = PlotSpec::empty("Navigation").with_panels(panel);
    let graph = project.add_graph(root, None, spec).expect("graph");
    (Session::spawn(project, None).expect("session"), graph)
}

fn numeric(values: &[f64]) -> Column {
    Column::from_block(
        ColumnType::Numeric,
        ValueBlock::Float(values.to_vec()),
        ColumnMeta::default(),
    )
    .expect("column")
}

fn new_context() -> egui::Context {
    let context = egui::Context::default();
    context.set_fonts(font_definitions());
    context
}

/// Paints a frame with the given events, and returns whether it came from
/// the cache. Always consumes the `TexturesDelta`: without a window nobody
/// else does, and `epaint` panics on a delta left aside (see
/// `tests/cache_session.rs`).
fn paint_frame(
    context: &egui::Context,
    view: &mut GraphView,
    snapshot: &Snapshot,
    graph: NodeId,
    events: Vec<Event>,
) -> bool {
    let mut from_cache = false;
    let input = egui::RawInput {
        events,
        ..Default::default()
    };
    let mut output = context.run_ui(input, |ui| {
        from_cache = view.paint(ui, RECT, snapshot, graph).expect("painting");
    });
    output.textures_delta.clear();
    from_cache
}

fn pointer_moved(pos: Pos2) -> Event {
    Event::PointerMoved(pos)
}

fn pointer_button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: egui::Modifiers::default(),
    }
}

/// A scroll whose unit is `Point` and whose amplitude is **under 8.0**:
/// this is the exact condition (`egui::input_state::wheel_state`,
/// `is_smooth`) under which `smooth_scroll_delta` receives the whole delta
/// in the frame where the event arrives, without smoothing over several
/// frames — which makes the test deterministic in a single frame. Above 8.0,
/// `egui` spreads the delta over several frames (meant for a physical wheel,
/// which moves in large notches), and the test would have to wait several
/// frames to see the whole effect.
fn wheel(delta_y: f32) -> Event {
    wheel_with(delta_y, egui::Modifiers::CTRL)
}

fn wheel_with(delta_y: f32, modifiers: egui::Modifiers) -> Event {
    Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: Vec2::new(0.0, delta_y),
        modifiers,
        phase: egui::TouchPhase::Move,
    }
}

/// A point of the panel, in pixels — the center of the test rectangle,
/// arbitrary but fixed.
const UNDER_CURSOR: Pos2 = Pos2::new(400.0, 300.0);

#[test]
fn wheel_zoom_shrinks_the_framing_and_advances_the_generation() {
    let (session, graph) = fixture();
    let snapshot = session.handle().snapshot().expect("snapshot");
    let context = new_context();
    let mut view = GraphView::new();

    // Frame 0: blank, so that the interactive rectangle exists.
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let before = view.last_drawn().expect("a figure was drawn").x_range();
    assert_eq!(view.view().generation(), 0);

    // Frame 1: the wheel, hovering over the figure. The sign is the one
    // that, with `handle_navigation` (`factor = exp(-scroll × k)`), gives a
    // factor `< 1` — hence a shrink; the opposite would enlarge, which
    // `wheel_state.rs` does not physically tell apart from one direction or
    // the other (R7 imposes no convention).
    paint_frame(
        &context,
        &mut view,
        &snapshot,
        graph,
        vec![pointer_moved(UNDER_CURSOR), wheel(7.9)],
    );
    // A second frame is needed for the pipeline to replay with the new
    // framing (the generation changed the cache key **during** the frame
    // where the gesture happened, so `outcome.cached` of that frame may
    // still carry the old figure depending on the exact order of the steps;
    // this test fixes only the stable result, one frame later).
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);

    assert!(
        view.view().generation() > 0,
        "the wheel did not advance the view generation"
    );
    let after = view.last_drawn().expect("a figure was drawn").x_range();
    assert!(
        (after.1 - after.0) < (before.1 - before.0),
        "the framing did not shrink: before {before:?}, after {after:?}"
    );
}

/// Ctrl as a real keyboard delivers it: `ctrl` and `command` together.
fn ctrl(on: bool) -> Event {
    Event::ModifiersChanged(if on {
        egui::Modifiers {
            ctrl: true,
            command: true,
            ..egui::Modifiers::NONE
        }
    } else {
        egui::Modifiers::NONE
    })
}

/// A drag replayed over five frames (#318): press at `start`, two moves,
/// release at `end`. `ctrl_on_press`: Ctrl held down before the press;
/// `ctrl_midway`: its state from the frame of the first move. Returns,
/// frame by frame, whether the figure came from the cache.
#[allow(clippy::too_many_arguments)]
fn drag(
    context: &egui::Context,
    view: &mut GraphView,
    snapshot: &Snapshot,
    graph: NodeId,
    start: Pos2,
    end: Pos2,
    button: PointerButton,
    ctrl_on_press: bool,
    ctrl_midway: bool,
) -> Vec<bool> {
    let mid = start + (end - start) * 0.5;
    let mut press = Vec::new();
    if ctrl_on_press {
        press.push(ctrl(true));
    }
    press.push(pointer_moved(start));
    press.push(pointer_button(start, button, true));
    let mut midway = Vec::new();
    if ctrl_midway != ctrl_on_press {
        midway.push(ctrl(ctrl_midway));
    }
    midway.push(pointer_moved(mid));
    let mut finish = vec![pointer_button(end, button, false)];
    if ctrl_midway {
        finish.push(ctrl(false));
    }
    [press, midway, vec![pointer_moved(end)], finish, vec![]]
        .into_iter()
        .map(|events| paint_frame(context, view, snapshot, graph, events))
        .collect()
}

fn width_of(range: (f64, f64)) -> f64 {
    range.1 - range.0
}

/// The basic framing drag, on the background, for the #318 tests.
fn pan_on_background(
    tool: stokesforge_render_egui::GraphTool,
    button: PointerButton,
    ctrl_on_press: bool,
    ctrl_midway: bool,
) -> ((f64, f64), (f64, f64), u64, Vec<bool>) {
    let (session, graph) = fixture();
    let snapshot = session.handle().snapshot().expect("snapshot");
    let context = new_context();
    let mut view = GraphView::new();
    view.set_tool(tool);
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let before = view.last_drawn().expect("figure").x_range();
    let cache = drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        Pos2::new(300.0, 300.0),
        Pos2::new(500.0, 300.0),
        button,
        ctrl_on_press,
        ctrl_midway,
    );
    let after = view.last_drawn().expect("figure").x_range();
    (before, after, view.view().generation(), cache)
}

/// #318: Ctrl + drag pans the framing, anywhere in the plot and whatever the
/// Pointer tool; dragging to the right reveals what was on the left (both
/// bounds go down), without changing the width.
#[test]
fn ctrl_drag_pans_the_framing() {
    use stokesforge_render_egui::GraphTool;
    let (before, after, generation, _) =
        pan_on_background(GraphTool::Pointer, PointerButton::Primary, true, true);
    assert!(generation > 0, "the drag advanced no generation");
    assert!(
        after.0 < before.0 && after.1 < before.1,
        "wrong direction: before {before:?}, after {after:?}"
    );
    assert!(
        (width_of(after) - width_of(before)).abs() < 1e-6,
        "a pan is not a zoom"
    );
}

/// #318: middle click + drag does the same pan, without Ctrl.
#[test]
fn middle_click_drag_pans_the_framing() {
    use stokesforge_render_egui::GraphTool;
    let (before, after, generation, _) =
        pan_on_background(GraphTool::Pointer, PointerButton::Middle, false, false);
    assert!(generation > 0, "the middle drag framed nothing");
    assert!(
        after.0 < before.0 && after.1 < before.1,
        "{before:?} -> {after:?}"
    );
    assert!((width_of(after) - width_of(before)).abs() < 1e-6);
}

/// #318: a plain drag (primary button, no Ctrl) no longer pans with the
/// Pointer: framing and generation unchanged, and the figure stays served
/// from the cache during the whole gesture (nothing to rebuild).
#[test]
fn plain_drag_on_the_background_does_nothing() {
    use stokesforge_render_egui::GraphTool;
    let (before, after, generation, cache) =
        pan_on_background(GraphTool::Pointer, PointerButton::Primary, false, false);
    assert_eq!(generation, 0, "a plain drag framed");
    assert_eq!(before, after);
    assert!(
        cache.iter().all(|c| *c),
        "the figure was rebuilt: {cache:?}"
    );
}

/// #318: with Ctrl released midway, the pan continues; with Ctrl pressed
/// midway, it does not start (the gesture is decided at the press).
#[test]
fn ctrl_is_read_at_press_not_midway() {
    use stokesforge_render_egui::GraphTool;
    let (before, after, generation, _) =
        pan_on_background(GraphTool::Pointer, PointerButton::Primary, true, false);
    assert!(
        generation > 0 && after.0 < before.0,
        "the pan stopped with Ctrl"
    );
    let (_, _, generation, _) =
        pan_on_background(GraphTool::Pointer, PointerButton::Primary, false, true);
    assert_eq!(generation, 0, "Ctrl pressed midway triggered a pan");
}

/// #318: the Zoom tool keeps its rectangle on a plain drag; Ctrl or middle
/// click pan there, without a rectangle (the framing width does not change).
#[test]
fn zoom_tool_ctrl_drag_pans_without_rectangle() {
    use stokesforge_render_egui::GraphTool;
    let (before, after, _, _) =
        pan_on_background(GraphTool::ZoomBox, PointerButton::Primary, false, false);
    assert!(
        width_of(after) < width_of(before),
        "the zoom rectangle is gone"
    );
    for (button, ctrl_on_press) in [
        (PointerButton::Primary, true),
        (PointerButton::Middle, false),
    ] {
        let (before, after, _, _) =
            pan_on_background(GraphTool::ZoomBox, button, ctrl_on_press, ctrl_on_press);
        assert!(
            after.0 < before.0 && after.1 < before.1,
            "no pan: {before:?} -> {after:?}"
        );
        assert!(
            (width_of(after) - width_of(before)).abs() < 1e-6,
            "a rectangle zoomed during the pan: {before:?} -> {after:?}"
        );
    }
}

/// #318: with a drawing tool, Ctrl + drag pans without drawing anything and
/// the tool stays active; Ctrl + click places neither a shape nor a text.
#[test]
fn drawing_tools_do_not_draw_under_ctrl() {
    use stokesforge_render_egui::{GraphEvent, GraphTool};
    for tool in [GraphTool::Rectangle, GraphTool::Line] {
        let (session, graph) = fixture();
        let snapshot = session.handle().snapshot().expect("snapshot");
        let context = new_context();
        let mut view = GraphView::new();
        view.set_tool(tool);
        paint_frame(&context, &mut view, &snapshot, graph, vec![]);
        let before = view.last_drawn().expect("figure").x_range();
        drag(
            &context,
            &mut view,
            &snapshot,
            graph,
            Pos2::new(300.0, 300.0),
            Pos2::new(500.0, 300.0),
            PointerButton::Primary,
            true,
            true,
        );
        assert!(
            view.take_events().is_empty(),
            "{tool:?}: an event under Ctrl"
        );
        assert_eq!(view.tool(), tool, "the tool handed control back");
        assert!(view.shape_preview().is_none());
        let after = view.last_drawn().expect("figure").x_range();
        assert!(after.0 < before.0, "{tool:?}: no pan");

        // Plain Ctrl + click: no shape.
        for events in [
            vec![
                ctrl(true),
                pointer_moved(UNDER_CURSOR),
                pointer_button(UNDER_CURSOR, PointerButton::Primary, true),
            ],
            vec![pointer_button(UNDER_CURSOR, PointerButton::Primary, false)],
            vec![ctrl(false)],
            vec![],
        ] {
            paint_frame(&context, &mut view, &snapshot, graph, events);
        }
        let events = view.take_events();
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, GraphEvent::ShapeChanged { .. })),
            "{tool:?}: a shape under Ctrl + click: {events:?}"
        );
        assert_eq!(view.tool(), tool);
    }
}

/// #318: Ctrl + click with the Text tool places no text.
#[test]
fn ctrl_click_with_the_text_tool_places_nothing() {
    let (session, graph) = fixture();
    let snapshot = session.handle().snapshot().expect("snapshot");
    let context = new_context();
    let mut view = GraphView::new();
    view.set_tool(stokesforge_render_egui::GraphTool::Text);
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    for events in [
        vec![
            ctrl(true),
            pointer_moved(UNDER_CURSOR),
            pointer_button(UNDER_CURSOR, PointerButton::Primary, true),
        ],
        vec![pointer_button(UNDER_CURSOR, PointerButton::Primary, false)],
        vec![ctrl(false)],
        vec![],
    ] {
        paint_frame(&context, &mut view, &snapshot, graph, events);
    }
    assert!(
        view.take_events().is_empty(),
        "a text placed under Ctrl + click"
    );
    // A plain drag with the Text tool does nothing either.
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        Pos2::new(300.0, 300.0),
        Pos2::new(500.0, 300.0),
        PointerButton::Primary,
        false,
        false,
    );
    assert_eq!(view.view().generation(), 0);
}

#[test]
fn rubber_band_rectangle_zooms_on_the_chosen_area() {
    let (session, graph) = fixture();
    let snapshot = session.handle().snapshot().expect("snapshot");
    let context = new_context();
    let mut view = GraphView::new();
    view.set_tool(stokesforge_render_egui::GraphTool::ZoomBox);

    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    // The expected framing is read on the transform from *before* the
    // gesture: it is what translates the two chosen corners into data.
    let panel_before = view
        .last_drawn()
        .expect("a figure was drawn")
        .panel(0)
        .expect("a panel")
        .clone();
    let transform_before =
        stokesforge_render_egui::PanelTransform::of(&panel_before).expect("panel of non-zero size");

    let start = Pos2::new(300.0, 200.0);
    let end = Pos2::new(500.0, 400.0);
    let expected = transform_before
        .range_between(
            (start.x as f64, start.y as f64),
            (end.x as f64, end.y as f64),
        )
        .expect("both corners are inside the framing");

    paint_frame(
        &context,
        &mut view,
        &snapshot,
        graph,
        vec![
            pointer_moved(start),
            pointer_button(start, PointerButton::Primary, true),
        ],
    );
    paint_frame(
        &context,
        &mut view,
        &snapshot,
        graph,
        vec![pointer_moved(end)],
    );
    paint_frame(
        &context,
        &mut view,
        &snapshot,
        graph,
        vec![pointer_button(end, PointerButton::Primary, false)],
    );
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);

    assert!(
        view.view().generation() > 0,
        "the rubber-band rectangle advanced no view generation"
    );
    let framing = view
        .view()
        .framing(panel_before.index)
        .expect("the panel should carry an explicit framing");
    assert!(
        (framing.x.unwrap().0 - expected.0 .0).abs() < 1e-6
            && (framing.x.unwrap().1 - expected.0 .1).abs() < 1e-6,
        "x_range = {:?}, expected {:?}",
        framing.x,
        expected.0
    );
    assert!(
        (framing.y.unwrap().0 - expected.1 .0).abs() < 1e-6
            && (framing.y.unwrap().1 - expected.1 .1).abs() < 1e-6,
        "y_range = {:?}, expected {:?}",
        framing.y,
        expected.1
    );
}

#[test]
fn hovering_does_not_increase_the_computation_counter() {
    // The central property of task 7.3: the crosshair is painted over the
    // cache, without invalidating it (`crate::cache`, module head). Moving
    // only the cursor must not cause any new computation of the Plotters
    // pipeline.
    let (session, graph) = fixture();
    let snapshot = session.handle().snapshot().expect("snapshot");
    let context = new_context();
    let mut view = GraphView::new();

    let first = paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    assert!(!first, "the first frame is necessarily a computation");
    let computations = view.cache().misses();

    for pos in [
        Pos2::new(200.0, 200.0),
        Pos2::new(210.0, 205.0),
        Pos2::new(600.0, 450.0),
        Pos2::new(400.0, 300.0),
    ] {
        let from_cache = paint_frame(
            &context,
            &mut view,
            &snapshot,
            graph,
            vec![pointer_moved(pos)],
        );
        assert!(from_cache, "a hover triggered a computation at {pos:?}");
    }

    assert_eq!(
        view.cache().misses(),
        computations,
        "moving the crosshair raised the number of pipeline computations"
    );
}

#[test]
fn hovering_over_a_known_point_hits_it() {
    let (session, graph) = fixture();
    let snapshot = session.handle().snapshot().expect("snapshot");
    let context = new_context();
    let mut view = GraphView::new();

    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let panel = view
        .last_drawn()
        .expect("a figure was drawn")
        .panel(0)
        .expect("a panel");
    let transform =
        stokesforge_render_egui::PanelTransform::of(panel).expect("panel of non-zero size");
    // The datum (50, 50) exists in the series (`fixture`, X = Y = 0..=100):
    // its pixel is a guaranteed hit point, unlike a randomly chosen pixel
    // that could fall between two points on a decimated figure.
    let (px, py) = transform
        .data_to_pixel(50.0, 50.0)
        .expect("(50, 50) is inside the framing");
    let pixel = Pos2::new(px as f32, py as f32);

    paint_frame(
        &context,
        &mut view,
        &snapshot,
        graph,
        vec![pointer_moved(pixel)],
    );

    let hit = view.hovered_point().expect("a point should have been hit");
    assert_eq!(hit.data, (50.0, 50.0));
    assert!(hit.distance < 1.0, "distance = {}", hit.distance);
}

#[test]
fn double_click_resets_the_zoom() {
    let (session, graph) = fixture();
    let snapshot = session.handle().snapshot().expect("snapshot");
    let context = new_context();
    let mut view = GraphView::new();

    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    paint_frame(
        &context,
        &mut view,
        &snapshot,
        graph,
        vec![pointer_moved(UNDER_CURSOR), wheel(7.9)],
    );
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    assert!(!view.view().is_empty(), "the zoom set no framing");

    let double_click = vec![
        pointer_moved(UNDER_CURSOR),
        pointer_button(UNDER_CURSOR, PointerButton::Primary, true),
        pointer_button(UNDER_CURSOR, PointerButton::Primary, false),
        pointer_button(UNDER_CURSOR, PointerButton::Primary, true),
        pointer_button(UNDER_CURSOR, PointerButton::Primary, false),
    ];
    paint_frame(&context, &mut view, &snapshot, graph, double_click);
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);

    assert!(
        view.view().is_empty(),
        "the double click did not reset the framing"
    );
}

#[test]
fn wheel_alone_no_longer_zooms() {
    let (session, graph) = fixture();
    let snapshot = session.handle().snapshot().expect("snapshot");
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    paint_frame(
        &context,
        &mut view,
        &snapshot,
        graph,
        vec![
            pointer_moved(UNDER_CURSOR),
            wheel_with(7.9, egui::Modifiers::default()),
        ],
    );
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    assert_eq!(view.view().generation(), 0, "the wheel alone zoomed");
}

#[test]
fn secondary_drag_no_longer_draws_a_rectangle() {
    let (session, graph) = fixture();
    let snapshot = session.handle().snapshot().expect("snapshot");
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (start, end) = (Pos2::new(300.0, 200.0), Pos2::new(500.0, 400.0));
    for events in [
        vec![
            pointer_moved(start),
            pointer_button(start, PointerButton::Secondary, true),
        ],
        vec![pointer_moved(end)],
        vec![pointer_button(end, PointerButton::Secondary, false)],
        vec![],
    ] {
        paint_frame(&context, &mut view, &snapshot, graph, events);
    }
    assert_eq!(view.view().generation(), 0, "the right click zoomed");
}

#[test]
fn text_tool_asks_for_text_on_click_and_does_not_scroll() {
    let (session, graph) = fixture();
    let snapshot = session.handle().snapshot().expect("snapshot");
    let context = new_context();
    let mut view = GraphView::new();
    view.set_tool(stokesforge_render_egui::GraphTool::Text);
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    for events in [
        vec![
            pointer_moved(UNDER_CURSOR),
            pointer_button(UNDER_CURSOR, PointerButton::Primary, true),
        ],
        vec![pointer_button(UNDER_CURSOR, PointerButton::Primary, false)],
        vec![],
    ] {
        paint_frame(&context, &mut view, &snapshot, graph, events);
    }
    let events = view.take_events();
    assert!(
        events
            .iter()
            .any(|event| matches!(event, stokesforge_render_egui::GraphEvent::PlaceText { .. })),
        "no PlaceText: {events:?}"
    );
    assert_eq!(view.view().generation(), 0);
}

/// #529: the automatic framing draws the first point on the left edge of the
/// plot area; a click on the half of its marker that lies outside the frame
/// still picks the series (a double click then opens it, not the axis).
#[test]
fn a_point_on_the_frame_edge_is_picked_from_outside_the_frame() {
    use stokesforge_plot::SeriesRef;
    let (session, graph) = fixture();
    let snapshot = session.handle().snapshot().unwrap();
    let stokesforge_core::node::NodeKind::Graph { spec, .. } =
        snapshot.tree.node(graph).unwrap().kind()
    else {
        panic!("graph")
    };
    let spec = spec.clone();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let panel = &view.last_drawn().unwrap().panels[0];
    let first = panel.series_geometry[0].paths[0][0];
    let origin = f64::from(panel.pixel_origin.0);
    assert!(
        (first.0 - origin).abs() < 1.5,
        "the first point is on the edge"
    );
    let outside = Pos2::new((origin - 3.0) as f32, first.1 as f32);
    assert_eq!(view.series_at(outside, &spec), Some(SeriesRef::new(0, 0)));
    let far = Pos2::new((origin - 12.0) as f32, first.1 as f32);
    assert_eq!(view.series_at(far, &spec), None);
}

#[test]
fn series_selection_by_click_and_tree_without_mutation_or_rebuild() {
    use stokesforge_plot::SeriesRef;
    let (session, graph) = fixture();
    let snapshot = session.handle().snapshot().unwrap();
    let stokesforge_core::node::NodeKind::Graph { spec, .. } =
        snapshot.tree.node(graph).unwrap().kind()
    else {
        panic!("graph")
    };
    let spec = spec.clone();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let panel = &view.last_drawn().unwrap().panels[0];
    let point = panel.series_geometry[0].paths[0][50];
    let pos = Pos2::new(point.0 as f32, point.1 as f32);
    assert_eq!(view.series_at(pos, &spec), Some(SeriesRef::new(0, 0)));
    paint_frame(
        &context,
        &mut view,
        &snapshot,
        graph,
        vec![
            pointer_moved(pos),
            pointer_button(pos, PointerButton::Primary, true),
        ],
    );
    paint_frame(
        &context,
        &mut view,
        &snapshot,
        graph,
        vec![pointer_button(pos, PointerButton::Primary, false)],
    );
    assert_eq!(view.selected_series(), Some(SeriesRef::new(0, 0)));
    assert!(view.selected_annotation().is_none());
    assert!(view.selected_text().is_none());
    view.select_series(None, &spec);
    assert!(view.selected_series().is_none());
    view.select_series(Some(SeriesRef::new(0, 0)), &spec);
    assert!(
        paint_frame(&context, &mut view, &snapshot, graph, vec![]),
        "selection outside the figure cache"
    );
    view.select_series(Some(SeriesRef::new(8, 8)), &spec);
    assert!(view.selected_series().is_none());
    assert_eq!(
        session.handle().snapshot().unwrap().revision,
        snapshot.revision
    );
}

#[test]
fn selection_layer_right_axis_bars_and_hidden_series() {
    use stokesforge_commands::Command;
    use stokesforge_plot::{OverlaySpec, PlotType, SeriesRef};
    let (session, graph) = fixture();
    let handle = session.handle();
    let snapshot = handle.snapshot().unwrap();
    let stokesforge_core::node::NodeKind::Graph { spec, .. } =
        snapshot.tree.node(graph).unwrap().kind()
    else {
        panic!("graph")
    };
    let first = spec.panels[0].clone();
    let mut second = first.clone();
    second.row = 1;
    second.series[0].visible = false;
    let mut right = PanelSpec::overlay_on(&second, OverlaySpec::new(false, true));
    right.series.push(second.series[0].clone());
    right.series[0].visible = true;
    right.left.auto_range = false;
    right.left.range_min = Some(0.0);
    right.left.range_max = Some(1000.0);
    let mut spec = spec.clone().with_panels(vec![first, second, right]);
    handle
        .execute(Command::SetPlotSpec {
            graph,
            spec: spec.clone(),
        })
        .unwrap();
    let snapshot = handle.snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let panel = &view.last_drawn().unwrap().panels[2];
    assert_eq!(panel.series_geometry.len(), 1);
    assert_eq!(panel.series_geometry[0].index, 0);
    let point = panel.series_geometry[0].paths[0][50];
    let pos = Pos2::new(point.0 as f32, point.1 as f32);
    assert_eq!(view.series_at(pos, &spec), Some(SeriesRef::new(2, 0)));
    paint_frame(
        &context,
        &mut view,
        &snapshot,
        graph,
        vec![
            pointer_moved(pos),
            pointer_button(pos, PointerButton::Primary, true),
        ],
    );
    paint_frame(
        &context,
        &mut view,
        &snapshot,
        graph,
        vec![pointer_button(pos, PointerButton::Primary, false)],
    );
    assert_eq!(view.selected_series(), Some(SeriesRef::new(2, 0)));
    // Bars are also picked inside, not only at the top.
    spec.series_at_mut(SeriesRef::new(2, 0)).unwrap().plot_type = PlotType::Bar;
    handle
        .execute(Command::SetPlotSpec {
            graph,
            spec: spec.clone(),
        })
        .unwrap();
    let snapshot = handle.snapshot().unwrap();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let panel = &view.last_drawn().unwrap().panels[2];
    let (a, b) = panel.series_geometry[0].bars[50];
    let pos = Pos2::new((a.0 + b.0) as f32 / 2.0, (a.1 + b.1) as f32 / 2.0);
    assert_eq!(view.series_at(pos, &spec), Some(SeriesRef::new(2, 0)));
    // Hiding keeps the tree selection and removes all geometry.
    spec.series_at_mut(SeriesRef::new(2, 0)).unwrap().visible = false;
    handle
        .execute(Command::SetPlotSpec {
            graph,
            spec: spec.clone(),
        })
        .unwrap();
    let snapshot = handle.snapshot().unwrap();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    assert_eq!(view.selected_series(), Some(SeriesRef::new(2, 0)));
    assert!(view.last_drawn().unwrap().panels[2]
        .series_geometry
        .is_empty());
    assert!(view.series_at(pos, &spec).is_none());
}

#[test]
fn object_manager_selects_hidden_contents_without_two_selections() {
    use stokesforge_plot::{
        AnnotationRef, AnnotationSpec, SeriesRef, SeriesSpec, ShapeKind, ShapeRef, ShapeSpec,
        TextTarget,
    };
    let mut spec = stokesforge_plot::PlotSpec::empty("Title");
    let panel = spec.panels.get_mut(0).unwrap();
    panel
        .series
        .push(SeriesSpec::new(stokesforge_core::NodeId::from_raw(900)));
    panel
        .annotations
        .push(AnnotationSpec::new("Text", 0.0, 0.0));
    panel.annotations[0].visible = false;
    panel
        .shapes
        .push(ShapeSpec::new(ShapeKind::Rectangle, 0.0, 0.0, 1.0, 1.0));
    panel.shapes[0].visible = false;
    spec.title_visible = false;
    let annotation = AnnotationRef { panel: 0, index: 0 };
    let shape = ShapeRef { panel: 0, index: 0 };
    let mut view = stokesforge_render_egui::GraphView::new();
    view.select_series(Some(SeriesRef::new(0, 0)), &spec);
    view.select_annotation(Some(annotation), &spec);
    assert_eq!(view.selected_annotation(), Some(annotation));
    assert_eq!(view.selected_series(), None);
    view.select_shape(Some(shape));
    assert_eq!(view.selected_shape(), Some(shape));
    assert_eq!(view.selected_annotation(), None);
    view.select_text(Some(TextTarget::Title), &spec);
    assert_eq!(view.selected_text(), Some(TextTarget::Title));
    assert_eq!(view.selected_shape(), None);
    view.select_series(Some(SeriesRef::new(0, 0)), &spec);
    assert_eq!(view.selected_text(), None);
    view.select_annotation(
        Some(AnnotationRef {
            index: 99,
            ..annotation
        }),
        &spec,
    );
    assert_eq!(view.selected_annotation(), None);
}

/// Paints a frame without events and returns the shapes produced, flattened,
/// and whether the figure came from the cache.
fn painted_shapes(
    context: &egui::Context,
    view: &mut GraphView,
    snapshot: &Snapshot,
    graph: NodeId,
) -> (Vec<egui::Shape>, bool) {
    let mut from_cache = false;
    let mut output = context.run_ui(egui::RawInput::default(), |ui| {
        from_cache = view.paint(ui, RECT, snapshot, graph).expect("painting");
    });
    output.textures_delta.clear();
    fn flatten(shape: egui::Shape, out: &mut Vec<egui::Shape>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.into_iter().for_each(|s| flatten(s, out)),
            shape => out.push(shape),
        }
    }
    let mut out = Vec::new();
    for clipped in output.shapes {
        flatten(clipped.shape, &mut out);
    }
    (out, from_cache)
}

/// The handles: filled squares of side `HANDLE_SIDE`, color `ink`.
fn handles_of(shapes: &[egui::Shape], ink: (u8, u8, u8)) -> Vec<Rect> {
    let side = stokesforge_render::series_selection::HANDLE_SIDE as f32;
    let ink = egui::Color32::from_rgb(ink.0, ink.1, ink.2);
    shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Rect(rect)
                if rect.fill == ink
                    && (rect.rect.width() - side).abs() < 1e-3
                    && (rect.rect.height() - side).abs() < 1e-3 =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
        .collect()
}

/// #98: a selected series carries small squares laid along its plot, in the
/// background's automatic ink, without the figure (the curve's plot
/// included) changing or being rebuilt.
#[test]
fn selected_series_carries_handles_without_changing_its_plot() {
    use stokesforge_commands::Command;
    use stokesforge_plot::SeriesRef;
    use stokesforge_render::color::{DARK_INK, LIGHT_INK};
    use stokesforge_render::series_selection::HANDLE_SPACING;
    let (session, graph) = fixture();
    let handle = session.handle();
    let snapshot = handle.snapshot().unwrap();
    let stokesforge_core::node::NodeKind::Graph { spec, .. } =
        snapshot.tree.node(graph).unwrap().kind()
    else {
        panic!("graph")
    };
    let mut spec = spec.clone();
    let context = new_context();
    let mut view = GraphView::new();
    let (without, _) = painted_shapes(&context, &mut view, &snapshot, graph);
    assert!(handles_of(&without, DARK_INK).is_empty());

    view.select_series(Some(SeriesRef::new(0, 0)), &spec);
    let (with_selection, from_cache) = painted_shapes(&context, &mut view, &snapshot, graph);
    assert!(from_cache, "selecting rebuilt the figure");
    let squares = handles_of(&with_selection, DARK_INK);
    // The diagonal is several hundred pixels long: several handles, each
    // laid on the drawn curve.
    assert!(squares.len() >= 5, "{squares:?}");
    let scale = view.display_scale().unwrap();
    let origin = view.display_rect().unwrap().min;
    let path = &view.last_drawn().unwrap().panels[0].series_geometry[0].paths[0];
    let (first, last) = (path[0], path[path.len() - 1]);
    let a = origin + Vec2::new(first.0 as f32, first.1 as f32) * scale;
    let b = origin + Vec2::new(last.0 as f32, last.1 as f32) * scale;
    let direction = (b - a).normalized();
    for square in &squares {
        let c = square.center() - a;
        let offset = (c.x * direction.y - c.y * direction.x).abs();
        assert!(offset < 2.0, "handle off the curve: {square:?}");
    }
    // Spaced HANDLE_SPACING apart on screen (up to pixel rounding).
    let step = squares[0].center().distance(squares[1].center());
    assert!((step - HANDLE_SPACING as f32).abs() <= 1.5, "step : {step}");
    // The rest of the frame is exactly what it was: the curve is neither
    // repainted nor highlighted.
    let rest: Vec<_> = with_selection
        .iter()
        .filter(|shape| !matches!(shape, egui::Shape::Rect(r) if squares.contains(&r.rect)))
        .cloned()
        .collect();
    assert_eq!(rest, without);

    // Dark background: the handles turn white.
    spec.background = "#101828".to_owned();
    handle
        .execute(Command::SetPlotSpec {
            graph,
            spec: spec.clone(),
        })
        .unwrap();
    let snapshot = handle.snapshot().unwrap();
    let (dark, _) = painted_shapes(&context, &mut view, &snapshot, graph);
    assert!(handles_of(&dark, DARK_INK).is_empty());
    assert_eq!(handles_of(&dark, LIGHT_INK).len(), squares.len());

    // Deselecting removes them.
    view.select_series(None, &spec);
    let (after, _) = painted_shapes(&context, &mut view, &snapshot, graph);
    assert!(handles_of(&after, LIGHT_INK).is_empty());
}

/// #98: the handles are view state, not model state — the spec the
/// application exports (`framed_spec`) is the same, selected or not.
#[test]
fn selection_does_not_enter_the_exported_spec() {
    use stokesforge_plot::SeriesRef;
    let (session, graph) = fixture();
    let snapshot = session.handle().snapshot().unwrap();
    let stokesforge_core::node::NodeKind::Graph { spec, .. } =
        snapshot.tree.node(graph).unwrap().kind()
    else {
        panic!("graph")
    };
    let mut view = GraphView::new();
    let before = view.framed_spec(spec);
    view.select_series(Some(SeriesRef::new(0, 0)), spec);
    assert!(view.selected_series().is_some());
    assert_eq!(view.framed_spec(spec), before);
}

/// #153: a click inserts a visible object, a drag keeps its free drawing.
/// The events are published only once, on commit.
#[test]
fn shapes_insert_on_click_with_a_visible_size() {
    use stokesforge_commands::Command;
    use stokesforge_render_egui::{GraphEvent, GraphTool};
    for (tool, width, height) in [
        (GraphTool::Rectangle, 48.0, 48.0),
        (GraphTool::Ellipse, 48.0, 48.0),
        (GraphTool::Line, 80.0, 0.0),
        (GraphTool::Arrow, 80.0, 0.0),
    ] {
        let (session, graph) = fixture();
        let handle = session.handle();
        let snapshot = handle.snapshot().unwrap();
        let context = new_context();
        let mut view = GraphView::new();
        paint_frame(&context, &mut view, &snapshot, graph, vec![]);
        view.set_tool(tool);
        let at = Pos2::new(350.0, 300.0);
        paint_frame(
            &context,
            &mut view,
            &snapshot,
            graph,
            vec![
                pointer_moved(at),
                pointer_button(at, PointerButton::Primary, true),
            ],
        );
        assert!(view.take_events().is_empty());
        paint_frame(
            &context,
            &mut view,
            &snapshot,
            graph,
            vec![pointer_button(at, PointerButton::Primary, false)],
        );
        let events = view.take_events();
        assert_eq!(events.len(), 1);
        let GraphEvent::ShapeChanged { target, shape } = &events[0] else {
            panic!("insertion")
        };
        assert_eq!(view.tool(), GraphTool::Pointer);
        let stokesforge_core::node::NodeKind::Graph { spec, .. } =
            snapshot.tree.node(graph).unwrap().kind()
        else {
            panic!("graph")
        };
        let mut updated = spec.clone();
        assert!(target.set(&mut updated, shape.clone()));
        handle
            .execute(Command::SetPlotSpec {
                graph,
                spec: updated,
            })
            .unwrap();
        paint_frame(
            &context,
            &mut view,
            &handle.snapshot().unwrap(),
            graph,
            vec![],
        );
        let drawn = view.drawn_shape(*target).unwrap();
        assert!(((drawn.p2.0 - drawn.p1.0).abs() - width).abs() <= 1.0);
        assert!(((drawn.p2.1 - drawn.p1.1).abs() - height).abs() <= 1.0);
        handle.undo().unwrap();
        assert_eq!(
            handle.snapshot().unwrap().tree.node(graph).unwrap().kind(),
            snapshot.tree.node(graph).unwrap().kind()
        );
        handle.redo().unwrap();
        paint_frame(
            &context,
            &mut view,
            &handle.snapshot().unwrap(),
            graph,
            vec![],
        );
        assert!(view.drawn_shape(*target).is_some());
    }
}

/// Tests the egui wiring of Shift and its change during the gesture; the
/// ratio is that of a shape that is not square at the start, never the
/// default's.
#[test]
fn shift_constrains_resizing_and_releases_during_the_gesture() {
    use stokesforge_commands::Command;
    use stokesforge_plot::{ShapeKind, ShapeRef, ShapeSpec};
    use stokesforge_render_egui::GraphEvent;
    let (session, graph) = fixture();
    let handle = session.handle();
    let snapshot = handle.snapshot().unwrap();
    let stokesforge_core::node::NodeKind::Graph { spec, .. } =
        snapshot.tree.node(graph).unwrap().kind()
    else {
        panic!("graph")
    };
    let mut spec = spec.clone();
    spec.panels.get_mut(0).unwrap().shapes.push(ShapeSpec::new(
        ShapeKind::Rectangle,
        30.0,
        40.0,
        55.0,
        65.0,
    ));
    handle
        .execute(Command::SetPlotSpec { graph, spec })
        .unwrap();
    let snapshot = handle.snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    let target = ShapeRef { panel: 0, index: 0 };
    view.select_shape(Some(target));
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let drawn = *view.drawn_shape(target).unwrap();
    let ratio = (drawn.p2.0 - drawn.p1.0).abs() / (drawn.p2.1 - drawn.p1.1).abs();
    assert!(
        (ratio - 1.0).abs() > 0.1,
        "initial shape not square on screen"
    );
    let scale = view.display_scale().unwrap();
    let origin = view.display_rect().unwrap().min;
    let at = origin
        + Vec2::new(
            drawn.p1.0.max(drawn.p2.0) as f32,
            drawn.p1.1.max(drawn.p2.1) as f32,
        ) * scale;
    paint_frame(
        &context,
        &mut view,
        &snapshot,
        graph,
        vec![
            pointer_moved(at),
            pointer_button(at, PointerButton::Primary, true),
        ],
    );
    let end = at + Vec2::new(90.0, 15.0);
    let paint = |view: &mut GraphView, shift| {
        let input = egui::RawInput {
            events: vec![
                Event::ModifiersChanged(egui::Modifiers {
                    shift,
                    ..Default::default()
                }),
                pointer_moved(end),
            ],
            ..Default::default()
        };
        let mut output = context.run_ui(input, |ui| {
            view.paint(ui, RECT, &snapshot, graph).unwrap();
        });
        output.textures_delta.clear();
    };
    paint(&mut view, true);
    assert!(view.take_events().is_empty());
    // The preview is drawn on the next frame.
    paint(&mut view, true);
    let resized = view.drawn_shape(target).unwrap();
    let constrained = (resized.p2.0 - resized.p1.0).abs() / (resized.p2.1 - resized.p1.1).abs();
    assert!(
        (ratio - constrained).abs() < 0.03,
        "{ratio} != {constrained}"
    );
    paint(&mut view, false);
    paint(&mut view, false);
    let resized = view.drawn_shape(target).unwrap();
    let free = (resized.p2.0 - resized.p1.0).abs() / (resized.p2.1 - resized.p1.1).abs();
    assert!((ratio - free).abs() > 0.1);
    paint_frame(
        &context,
        &mut view,
        &snapshot,
        graph,
        vec![pointer_button(end, PointerButton::Primary, false)],
    );
    assert!(
        matches!(view.take_events().as_slice(), [GraphEvent::ShapeChanged { target: changed, .. }] if *changed == target)
    );
}

#[test]
fn dragging_a_shape_keeps_the_free_drawing() {
    use stokesforge_render_egui::{GraphEvent, GraphTool};
    let (session, graph) = fixture();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    view.set_tool(GraphTool::Rectangle);
    let start = Pos2::new(300.0, 250.0);
    let end = Pos2::new(420.0, 280.0);
    paint_frame(
        &context,
        &mut view,
        &snapshot,
        graph,
        vec![
            pointer_moved(start),
            pointer_button(start, PointerButton::Primary, true),
        ],
    );
    paint_frame(
        &context,
        &mut view,
        &snapshot,
        graph,
        vec![pointer_moved(end)],
    );
    assert!(view.take_events().is_empty());
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (target, _) = view.shape_preview().unwrap();
    let drawn = view.drawn_shape(*target).unwrap();
    let scale = view.display_scale().unwrap() as f64;
    assert!(((drawn.p2.0 - drawn.p1.0).abs() * scale - 120.0).abs() < 2.0);
    assert!(((drawn.p2.1 - drawn.p1.1).abs() * scale - 30.0).abs() < 2.0);
    paint_frame(
        &context,
        &mut view,
        &snapshot,
        graph,
        vec![pointer_button(end, PointerButton::Primary, false)],
    );
    assert!(matches!(
        view.take_events().as_slice(),
        [GraphEvent::ShapeChanged { .. }]
    ));
}

/// Three layers in the same cell: the base layer, a layer with its own axes
/// (X on top, Y on the right) and a layer whose X axis is linked.
fn three_layers() -> (Session, NodeId) {
    use stokesforge_plot::{OverlaySpec, Panels};
    let mut project = Project::new("Layers").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("sheet");
    let mut column = |name: &str, values: Vec<f64>| {
        project
            .add_column(sheet, None, Some(name), numeric(&values))
            .expect("column")
    };
    let xs: Vec<f64> = (0..=100).map(f64::from).collect();
    let x = column("X", xs.clone());
    let y = column("Y", xs.clone());
    let x2 = column("X2", xs.iter().map(|v| 400.0 + 4.0 * v).collect());
    let y2 = column("Y2", xs.iter().map(|v| v / 100.0).collect());
    let mut base = PanelSpec::at(0, 0);
    base.series.push(SeriesSpec::new_xy(x, y));
    let mut own = PanelSpec::overlay_on(&base, OverlaySpec::new(true, true));
    own.series.push(SeriesSpec::new_xy(x2, y2));
    let mut linked = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
    linked.series.push(SeriesSpec::new_xy(x, y2));
    let spec = PlotSpec::empty("").with_panels(Panels::new(vec![base, own, linked]));
    let graph = project.add_graph(root, None, spec).expect("graph");
    (Session::spawn(project, None).expect("session"), graph)
}

/// #167: a framing gesture applies to the **scales** of all the layers of
/// the cell, not only to the touched layer — an overlay layer with its own
/// axes keeps its ticks aligned with those of the base layer, and a linked
/// scale (axis not shown) has no framing of its own.
#[test]
fn zoom_frames_the_scales_of_all_layers_in_the_cell() {
    let (session, graph) = three_layers();
    let snapshot = session.handle().snapshot().expect("snapshot");
    let context = new_context();
    let mut view = GraphView::new();
    view.set_tool(stokesforge_render_egui::GraphTool::ZoomBox);
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);

    let before = view.last_drawn().expect("figure").clone();
    let (start, end) = (Pos2::new(300.0, 200.0), Pos2::new(500.0, 400.0));
    let expected = |i: usize| {
        stokesforge_render_egui::PanelTransform::of(before.panel(i).expect("layer"))
            .expect("transform")
            .range_between(
                (start.x as f64, start.y as f64),
                (end.x as f64, end.y as f64),
            )
            .expect("corners inside the framing")
    };
    for events in [
        vec![
            pointer_moved(start),
            pointer_button(start, PointerButton::Primary, true),
        ],
        vec![pointer_moved(end)],
        vec![pointer_button(end, PointerButton::Primary, false)],
        vec![],
    ] {
        paint_frame(&context, &mut view, &snapshot, graph, events);
    }

    let close = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6;
    let base = view.view().framing(0).expect("framing of the base layer");
    assert!(close(base.x.unwrap(), expected(0).0) && close(base.y.unwrap(), expected(0).1));
    let own = view
        .view()
        .framing(1)
        .expect("framing of the layer with its own axes");
    assert!(
        close(own.x.unwrap(), expected(1).0) && close(own.y.unwrap(), expected(1).1),
        "the own scales follow the same gesture: {own:?}"
    );
    let linked = view.view().framing(2).expect("framing of the own Y axis");
    assert!(
        linked.x.is_none(),
        "the linked X scale has no framing of its own"
    );
    assert!(close(linked.y.unwrap(), expected(2).1));

    // The ticks stay aligned: the same fraction of each axis is visible in
    // the base layer and in the overlay layer.
    let after = view.last_drawn().expect("figure").clone();
    let fraction = |panel: usize, full: (f64, f64), visible: (f64, f64)| {
        let _ = panel;
        (
            (visible.0 - full.0) / (full.1 - full.0),
            (visible.1 - full.0) / (full.1 - full.0),
        )
    };
    let (b0, b1) = (
        before.panel(0).unwrap().x_range,
        after.panel(0).unwrap().x_range,
    );
    let (p0, p1) = (
        before.panel(1).unwrap().x_range,
        after.panel(1).unwrap().x_range,
    );
    let (fb, fp) = (fraction(0, b0, b1), fraction(1, p0, p1));
    assert!(
        close(fb, fp),
        "visible fractions: base {fb:?}, overlay {fp:?}"
    );
    assert_eq!(
        after.panel(2).unwrap().x_range,
        after.panel(0).unwrap().x_range
    );
}

/// #167: over an axis, the wheel and the drag frame only that scale; the
/// other scales of the cell, linked or not, do not move.
#[test]
fn wheel_and_drag_on_an_axis_frame_only_that_scale() {
    let (session, graph) = three_layers();
    let snapshot = session.handle().snapshot().expect("snapshot");
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let panel = view.last_drawn().expect("figure").panel(0).unwrap().clone();
    let center_x = panel.pixel_origin.0 as f32 + panel.pixel_size.0 as f32 / 2.0;
    let below = Pos2::new(
        center_x,
        (panel.pixel_origin.1 + panel.pixel_size.1 as i32) as f32 + 8.0,
    );
    let above = Pos2::new(center_x, panel.pixel_origin.1 as f32 - 8.0);

    // Wheel on the bottom X axis (base layer).
    paint_frame(
        &context,
        &mut view,
        &snapshot,
        graph,
        vec![pointer_moved(below), wheel(7.9)],
    );
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let base = view.view().framing(0).expect("the bottom X axis is framed");
    assert!(base.x.is_some(), "{base:?}");
    assert!(
        base.y.is_none(),
        "the Y axis of the base layer did not move"
    );
    assert!(
        view.view().framing(1).is_none() && view.view().framing(2).is_none(),
        "the other layers do not move"
    );

    // Plain drag started from an axis: nothing (#318).
    let arrival = Pos2::new(above.x + 80.0, above.y);
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        above,
        arrival,
        PointerButton::Primary,
        false,
        false,
    );
    assert!(
        view.view().framing(1).is_none(),
        "a plain drag on an axis framed"
    );
    // Ctrl + drag, then middle click + drag, started from the top X axis
    // (layer with its own axes): that scale only.
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        above,
        arrival,
        PointerButton::Primary,
        true,
        true,
    );
    let after_ctrl = view.view().framing(1).expect("the top X axis is framed").x;
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        above,
        arrival,
        PointerButton::Middle,
        false,
        false,
    );
    assert_ne!(
        view.view().framing(1).unwrap().x,
        after_ctrl,
        "the middle click did not frame the axis"
    );
    let own = view.view().framing(1).expect("the top X axis is framed");
    assert!(own.x.is_some() && own.y.is_none(), "{own:?}");
    assert_eq!(
        view.view().framing(0).unwrap().x,
        base.x,
        "the base layer did not follow"
    );
}

/// #197: a series group is selected through its first series; selecting any
/// other curve — even of the same group — or an absent group lifts it.
#[test]
fn a_group_is_selected_by_its_first_series_and_another_curve_lifts_it() {
    use stokesforge_plot::{PanelSpec, PlotSpec, SeriesGroupRef, SeriesRef, SeriesSpec};
    let mut panel = PanelSpec::default();
    panel.push_series_batch(vec![SeriesSpec::new(stokesforge_core::NodeId::from_raw(1))]);
    panel.push_series_batch(
        (2..=3)
            .map(|n| SeriesSpec::new(stokesforge_core::NodeId::from_raw(n)))
            .collect(),
    );
    let spec = PlotSpec::default().with_panels(panel);
    let mut view = GraphView::new();
    let group = SeriesGroupRef::new(0, 1);
    view.select_series_group(Some(group), &spec);
    assert_eq!(view.selected_group(), Some(group));
    assert_eq!(view.selected_series(), Some(SeriesRef::new(0, 1)));

    view.select_series(Some(SeriesRef::new(0, 2)), &spec);
    assert_eq!(view.selected_group(), None, "another curve lifts the group");
    assert_eq!(view.selected_series(), Some(SeriesRef::new(0, 2)));

    view.select_series_group(Some(group), &spec);
    view.select_series(Some(SeriesRef::new(0, 1)), &spec);
    assert_eq!(
        view.selected_group(),
        None,
        "re-selecting the same curve alone does too"
    );

    view.select_series_group(Some(SeriesGroupRef::new(0, 9)), &spec);
    assert_eq!(view.selected_group(), None);
    assert_eq!(view.selected_series(), None, "absent group: nothing");
}

/// #318, invariant 6: feathering is cut only by a real gesture. A plain drag
/// with no effect (Pointer on the background) leaves it in place; a pan
/// (Ctrl) cuts it for the duration of the gesture and restores it on
/// release.
#[test]
fn feathering_is_cut_only_during_a_real_gesture() {
    use stokesforge_render_egui::feathering;
    let (session, graph) = fixture();
    let snapshot = session.handle().snapshot().expect("snapshot");
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (start, mid, end) = (
        Pos2::new(300.0, 300.0),
        Pos2::new(400.0, 300.0),
        Pos2::new(500.0, 300.0),
    );
    for (ctrl_on, cut) in [(false, false), (true, true)] {
        let mut press = vec![
            pointer_moved(start),
            pointer_button(start, PointerButton::Primary, true),
        ];
        if ctrl_on {
            press.insert(0, ctrl(true));
        }
        paint_frame(&context, &mut view, &snapshot, graph, press);
        paint_frame(
            &context,
            &mut view,
            &snapshot,
            graph,
            vec![pointer_moved(mid)],
        );
        paint_frame(
            &context,
            &mut view,
            &snapshot,
            graph,
            vec![pointer_moved(end)],
        );
        assert_eq!(
            feathering::current(&context).is_on(),
            !cut,
            "Ctrl={ctrl_on}: feathering during the drag"
        );
        paint_frame(
            &context,
            &mut view,
            &snapshot,
            graph,
            vec![
                pointer_button(end, PointerButton::Primary, false),
                ctrl(false),
            ],
        );
        paint_frame(&context, &mut view, &snapshot, graph, vec![]);
        assert!(
            feathering::current(&context).is_on(),
            "not restored at rest"
        );
    }
}

/// Two crossing curves on one layer: `Y1 = x` and `Y2 = 100 - x`.
fn two_curves() -> (Session, NodeId) {
    let mut project = Project::new("Curves").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("sheet");
    let xs: Vec<f64> = (0..=100).map(|i| i as f64).collect();
    let down: Vec<f64> = xs.iter().map(|x| 100.0 - x).collect();
    let x = project
        .add_column(sheet, None, Some("X"), numeric(&xs))
        .expect("X");
    let up = project
        .add_column(sheet, None, Some("Y1"), numeric(&xs))
        .expect("Y1");
    let low = project
        .add_column(sheet, None, Some("Y2"), numeric(&down))
        .expect("Y2");
    let mut panel = PanelSpec::at(0, 0);
    panel.series.push(SeriesSpec::new_xy(x, up));
    panel.series.push(SeriesSpec::new_xy(x, low));
    let spec = PlotSpec::empty("Curves").with_panels(panel);
    let graph = project.add_graph(root, None, spec).expect("graph");
    (Session::spawn(project, None).expect("session"), graph)
}

/// A point of curve `index`, away from the crossing.
fn curve_point(view: &GraphView, index: usize) -> Pos2 {
    let panel = &view.last_drawn().expect("figure").panels[0];
    let point = panel.series_geometry[index].paths[0][20];
    Pos2::new(point.0 as f32, point.1 as f32)
}

/// A click at `pos`, Ctrl held down while it lasts if `with_ctrl`.
fn click(
    context: &egui::Context,
    view: &mut GraphView,
    snapshot: &Snapshot,
    graph: NodeId,
    pos: Pos2,
    with_ctrl: bool,
) {
    let mut press = Vec::new();
    if with_ctrl {
        press.push(ctrl(true));
    }
    press.extend([
        pointer_moved(pos),
        pointer_button(pos, PointerButton::Primary, true),
    ]);
    paint_frame(context, view, snapshot, graph, press);
    // Ctrl is let go in a frame of its own: the click is read on the release.
    paint_frame(
        context,
        view,
        snapshot,
        graph,
        vec![pointer_button(pos, PointerButton::Primary, false)],
    );
    paint_frame(
        context,
        view,
        snapshot,
        graph,
        if with_ctrl { vec![ctrl(false)] } else { vec![] },
    );
}

/// Ctrl + click on the curves of the figure builds a selection of several (#705):
/// the curve toggled in leads, toggling it out gives the lead back.
/// Witness: the `modifiers.command` test removed from the click branch: the
/// second click replaces the selection, the set is [B] instead of [A, B].
#[test]
fn ctrl_click_toggles_curves_in_the_selection() {
    use stokesforge_plot::SeriesRef;
    let (session, graph) = two_curves();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (a, b) = (SeriesRef::new(0, 0), SeriesRef::new(0, 1));
    let (pos_a, pos_b) = (curve_point(&view, 0), curve_point(&view, 1));
    click(&context, &mut view, &snapshot, graph, pos_a, false);
    assert_eq!(view.selected_series_set(), vec![a]);
    click(&context, &mut view, &snapshot, graph, pos_b, true);
    assert_eq!(view.selected_series_set(), vec![a, b]);
    assert_eq!(view.selected_series(), Some(b), "the toggled curve leads");
    click(&context, &mut view, &snapshot, graph, pos_b, true);
    assert_eq!(view.selected_series_set(), vec![a]);
    assert_eq!(view.selected_series(), Some(a));
    // A plain click replaces the whole selection.
    click(&context, &mut view, &snapshot, graph, pos_b, true);
    click(&context, &mut view, &snapshot, graph, pos_b, false);
    assert_eq!(view.selected_series_set(), vec![b]);
}

/// Empty frames until egui forgets the last click: the next one starts a new
/// double-click count.
fn settle(context: &egui::Context, view: &mut GraphView, snapshot: &Snapshot, graph: NodeId) {
    for _ in 0..40 {
        paint_frame(context, view, snapshot, graph, vec![]);
    }
}

/// Both clicks of a double-click at `pos`, in one frame.
fn double_click(
    context: &egui::Context,
    view: &mut GraphView,
    snapshot: &Snapshot,
    graph: NodeId,
    pos: Pos2,
) {
    let press = |pressed| pointer_button(pos, PointerButton::Primary, pressed);
    let events = vec![
        pointer_moved(pos),
        press(true),
        press(false),
        press(true),
        press(false),
    ];
    paint_frame(context, view, snapshot, graph, events);
    paint_frame(context, view, snapshot, graph, vec![]);
}

/// A double-click on a curve of a selection of two keeps the set, the curve
/// double-clicked leading, and asks for its Properties (#705): the first click
/// of the double-click is a plain click, which replaces the set. Witness: the
/// restore removed from the double-click branch: the set is [A] alone. The second
/// part: a selection reset between the two clicks (`remap_layers`) must not
/// bring the stale set back; witness: `set_before_click` kept by `remap_layers`.
#[test]
fn a_double_click_on_a_curve_of_the_set_keeps_the_set() {
    use stokesforge_plot::SeriesRef;
    let (session, graph) = two_curves();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (a, b) = (SeriesRef::new(0, 0), SeriesRef::new(0, 1));
    let (pos_a, pos_b) = (curve_point(&view, 0), curve_point(&view, 1));
    click(&context, &mut view, &snapshot, graph, pos_b, false);
    click(&context, &mut view, &snapshot, graph, pos_a, true);
    assert_eq!(view.selected_series_set(), vec![a, b]);
    view.take_events();
    // The two clicks of a double-click, in one frame as `double_click_resets_the_zoom`.
    settle(&context, &mut view, &snapshot, graph);
    double_click(&context, &mut view, &snapshot, graph, pos_b);
    assert_eq!(view.selected_series_set(), vec![a, b], "the set is kept");
    assert_eq!(
        view.selected_series(),
        Some(b),
        "the double-clicked curve leads"
    );
    assert!(
        view.take_events().iter().any(
            |e| matches!(e, stokesforge_render_egui::GraphEvent::OpenSeriesProperties(s) if *s == b)
        ),
        "Properties asked for"
    );
    // A reset after the first click forgets the set it kept.
    settle(&context, &mut view, &snapshot, graph);
    click(&context, &mut view, &snapshot, graph, pos_b, false);
    click(&context, &mut view, &snapshot, graph, pos_a, true);
    assert_eq!(view.selected_series_set(), vec![a, b]);
    settle(&context, &mut view, &snapshot, graph);
    click(&context, &mut view, &snapshot, graph, pos_b, false);
    view.remap_layers(&[Some(0)]);
    click(&context, &mut view, &snapshot, graph, pos_b, false);
    assert_eq!(view.selected_series_set(), vec![b], "no stale set");
}

/// Ctrl + drag still pans (#318), also from a curve: the selection is not
/// touched. Witness: the toggle done on `drag_started` instead of `clicked`:
/// curve B joins the selection.
#[test]
fn ctrl_drag_from_a_curve_pans_and_keeps_the_selection() {
    use stokesforge_plot::SeriesRef;
    let (session, graph) = two_curves();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (pos_a, pos_b) = (curve_point(&view, 0), curve_point(&view, 1));
    click(&context, &mut view, &snapshot, graph, pos_a, false);
    let before = view.last_drawn().unwrap().x_range();
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        pos_b,
        pos_b + Vec2::new(200.0, 0.0),
        PointerButton::Primary,
        true,
        true,
    );
    assert_ne!(view.last_drawn().unwrap().x_range(), before, "it panned");
    assert_eq!(view.selected_series_set(), vec![SeriesRef::new(0, 0)]);
}

/// Ctrl + click on empty space leaves the selection of curves alone (#705); a
/// plain click there clears it. Witness: the `else if command` branch of the
/// click removed: the Ctrl + click clears the set.
#[test]
fn ctrl_click_on_empty_space_keeps_the_selection() {
    use stokesforge_plot::SeriesRef;
    let (session, graph) = two_curves();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (a, b) = (SeriesRef::new(0, 0), SeriesRef::new(0, 1));
    let (pos_a, pos_b) = (curve_point(&view, 0), curve_point(&view, 1));
    click(&context, &mut view, &snapshot, graph, pos_a, false);
    click(&context, &mut view, &snapshot, graph, pos_b, true);
    let panel = view.last_drawn().unwrap().panels[0].clone();
    // Top middle of the plot area: the curves cross at the centre, far away.
    let empty = Pos2::new(
        panel.pixel_origin.0 as f32 + panel.pixel_size.0 as f32 / 2.0,
        panel.pixel_origin.1 as f32 + panel.pixel_size.1 as f32 * 0.04,
    );
    click(&context, &mut view, &snapshot, graph, empty, true);
    assert_eq!(view.selected_series_set(), vec![a, b]);
    assert_eq!(view.selected_series(), Some(b));
    click(&context, &mut view, &snapshot, graph, empty, false);
    assert!(
        view.selected_series_set().is_empty(),
        "a plain click clears"
    );
}

/// One layer with a curve `Y = x`, three free texts and one line, none of them
/// near the curve.
fn free_objects() -> (Session, NodeId) {
    free_objects_on(false)
}

/// The same figure with a base-10 logarithmic X axis (`log_x`), the abscissae
/// then running from 1.
fn free_objects_on(log_x: bool) -> (Session, NodeId) {
    free_objects_figure(log_x, false, false)
}

/// The figure of [`free_objects_on`] with, when `hide_gamma`, the third text
/// hidden and, when `right_beta`, a right axis layer (layer 1) ranging
/// 0..1000 that holds the second text (at 850, the height of the left 85);
/// the third text is then the second of layer 0.
fn free_objects_figure(log_x: bool, hide_gamma: bool, right_beta: bool) -> (Session, NodeId) {
    free_objects_build(log_x, hide_gamma, right_beta, false)
}

/// The figure of [`free_objects_on`] with a rectangle (shape 1) under the
/// texts, away from the curve and the line.
fn free_objects_with_rectangle() -> (Session, NodeId) {
    free_objects_build(false, false, false, true)
}

fn free_objects_build(
    log_x: bool,
    hide_gamma: bool,
    right_beta: bool,
    rectangle: bool,
) -> (Session, NodeId) {
    use stokesforge_plot::{AnnotationSpec, AxisScale, OverlaySpec, Panels, ShapeKind, ShapeSpec};
    let mut project = Project::new("Objects").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("sheet");
    let xs: Vec<f64> = (if log_x { 1..=100 } else { 0..=100 })
        .map(|i| i as f64)
        .collect();
    let x = project
        .add_column(sheet, None, Some("X"), numeric(&xs))
        .expect("X");
    let y = project
        .add_column(sheet, None, Some("Y"), numeric(&xs))
        .expect("Y");
    let mut panel = PanelSpec::at(0, 0);
    if log_x {
        panel.bottom.scale = AxisScale::Log;
    }
    panel.series.push(SeriesSpec::new_xy(x, y));
    panel
        .annotations
        .push(AnnotationSpec::new("Alpha", 20.0, 85.0));
    let beta = AnnotationSpec::new("Beta", 60.0, 85.0);
    if !right_beta {
        panel.annotations.push(beta.clone());
    }
    let mut gamma = AnnotationSpec::new("Gamma", 80.0, 35.0);
    gamma.visible = !hide_gamma;
    panel.annotations.push(gamma);
    panel
        .shapes
        .push(ShapeSpec::new(ShapeKind::Line, 5.0, 40.0, 30.0, 60.0));
    if rectangle {
        panel
            .shapes
            .push(ShapeSpec::new(ShapeKind::Rectangle, 45.0, 10.0, 70.0, 25.0));
    }
    let mut panels = vec![panel];
    if right_beta {
        let mut right = PanelSpec::overlay_on(&panels[0], OverlaySpec::new(false, true));
        right.series.push(SeriesSpec::new_xy(x, y));
        right.left.auto_range = false;
        right.left.range_min = Some(0.0);
        right.left.range_max = Some(1000.0);
        right.annotations.push(AnnotationSpec { y: 850.0, ..beta });
        panels.push(right);
    }
    let spec = PlotSpec::empty("Objects").with_panels(Panels::new(panels));
    let graph = project.add_graph(root, None, spec).expect("graph");
    (Session::spawn(project, None).expect("session"), graph)
}

fn text_centre(view: &GraphView, index: usize) -> Pos2 {
    view.annotation_screen_box(stokesforge_plot::AnnotationRef { panel: 0, index })
        .expect("text drawn")
        .0
}

fn line_middle(view: &GraphView) -> Pos2 {
    let drawn = view
        .drawn_shape(stokesforge_plot::ShapeRef { panel: 0, index: 0 })
        .expect("line drawn");
    // Figure pixels to egui points: the figure is drawn at scale one from the
    // origin of the display rectangle in these tests.
    let origin = view.display_rect().expect("display").min;
    let scale = view.display_scale().expect("scale");
    origin
        + egui::vec2(
            (drawn.p1.0 + drawn.p2.0) as f32 / 2.0 * scale,
            (drawn.p1.1 + drawn.p2.1) as f32 / 2.0 * scale,
        )
}

/// Ctrl + click on the texts and shapes of the figure builds a selection of
/// several (#705): texts and shapes together (one kind of free objects), the
/// object toggled in leads, toggling it out gives the lead back, a curve
/// replaces the whole set. Witness: `toggle_object` replaced by a plain
/// selection in the click branch: the set is [Beta] instead of [Alpha, Beta].
#[test]
fn ctrl_click_toggles_texts_and_shapes_in_the_selection() {
    use stokesforge_plot::{AnnotationRef, ShapeRef};
    use stokesforge_render_egui::ObjectRef;
    let (session, graph) = free_objects();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let text = |index| ObjectRef::Annotation(AnnotationRef { panel: 0, index });
    let line = ObjectRef::Shape(ShapeRef { panel: 0, index: 0 });
    let (alpha, beta) = (text_centre(&view, 0), text_centre(&view, 1));
    click(&context, &mut view, &snapshot, graph, alpha, false);
    assert_eq!(view.selected_object_set(), vec![text(0)]);
    click(&context, &mut view, &snapshot, graph, beta, true);
    assert_eq!(view.selected_object_set(), vec![text(0), text(1)]);
    assert_eq!(
        view.selected_annotation(),
        Some(AnnotationRef { panel: 0, index: 1 })
    );
    {
        let at = line_middle(&view);
        click(&context, &mut view, &snapshot, graph, at, true);
    }
    assert_eq!(view.selected_object_set(), vec![text(0), text(1), line]);
    assert_eq!(view.selected_shape(), Some(ShapeRef { panel: 0, index: 0 }));
    {
        let at = line_middle(&view);
        click(&context, &mut view, &snapshot, graph, at, true);
    }
    assert_eq!(view.selected_object_set(), vec![text(0), text(1)]);
    assert_eq!(
        view.selected_annotation(),
        Some(AnnotationRef { panel: 0, index: 1 }),
        "the last added before the shape leads again"
    );
    // A plain click on a member replaces the whole selection.
    click(&context, &mut view, &snapshot, graph, beta, false);
    assert_eq!(view.selected_object_set(), vec![text(1)]);
    // A curve replaces a set of texts (one kind at a time).
    click(&context, &mut view, &snapshot, graph, alpha, true);
    let curve = curve_point(&view, 0);
    click(&context, &mut view, &snapshot, graph, curve, true);
    assert_eq!(
        view.selected_object_set(),
        vec![ObjectRef::Series(stokesforge_plot::SeriesRef::new(0, 0))]
    );
    assert_eq!(view.selected_annotation(), None);
}

/// Ctrl + drag still pans (#318), also from a text of the figure: the
/// selection is not touched. Witness: the toggle done on `drag_started`: the
/// text joins the set (or moves).
#[test]
fn ctrl_drag_over_a_text_pans_and_keeps_the_selection() {
    use stokesforge_plot::AnnotationRef;
    use stokesforge_render_egui::ObjectRef;
    let (session, graph) = free_objects();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (alpha, beta) = (text_centre(&view, 0), text_centre(&view, 1));
    click(&context, &mut view, &snapshot, graph, alpha, false);
    let before = view.last_drawn().unwrap().x_range();
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        beta,
        beta + Vec2::new(150.0, 0.0),
        PointerButton::Primary,
        true,
        true,
    );
    assert_ne!(view.last_drawn().unwrap().x_range(), before, "it panned");
    assert_eq!(
        view.selected_object_set(),
        vec![ObjectRef::Annotation(AnnotationRef { panel: 0, index: 0 })]
    );
}

/// Ctrl + click on empty space keeps a set of texts; a plain click clears it
/// (#705). Witness: the objects restore removed from the `else if command`
/// branch.
#[test]
fn ctrl_click_on_empty_space_keeps_a_set_of_texts() {
    let (session, graph) = free_objects();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (alpha, beta) = (text_centre(&view, 0), text_centre(&view, 1));
    click(&context, &mut view, &snapshot, graph, alpha, false);
    click(&context, &mut view, &snapshot, graph, beta, true);
    let panel = view.last_drawn().unwrap().panels[0].clone();
    let empty = Pos2::new(
        panel.pixel_origin.0 as f32 + panel.pixel_size.0 as f32 * 0.9,
        panel.pixel_origin.1 as f32 + panel.pixel_size.1 as f32 * 0.9,
    );
    click(&context, &mut view, &snapshot, graph, empty, true);
    assert_eq!(view.selected_object_set().len(), 2);
    click(&context, &mut view, &snapshot, graph, empty, false);
    assert!(view.selected_object_set().is_empty());
}

/// A double-click on a text of a set of two keeps the set, the text
/// double-clicked leading, and asks to edit it (#705). Witness: the
/// restore removed from the double-click branch: the set is [Beta] alone.
#[test]
fn a_double_click_on_a_text_of_the_set_keeps_the_set() {
    use stokesforge_plot::AnnotationRef;
    use stokesforge_render_egui::ObjectRef;
    let (session, graph) = free_objects();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (alpha, beta) = (text_centre(&view, 0), text_centre(&view, 1));
    click(&context, &mut view, &snapshot, graph, beta, false);
    click(&context, &mut view, &snapshot, graph, alpha, true);
    view.take_events();
    settle(&context, &mut view, &snapshot, graph);
    double_click(&context, &mut view, &snapshot, graph, beta);
    let set = view.selected_object_set();
    assert_eq!(set.len(), 2, "the set is kept: {set:?}");
    assert_eq!(
        view.selected_annotation(),
        Some(AnnotationRef { panel: 0, index: 1 }),
        "the double-clicked text leads"
    );
    assert!(set.contains(&ObjectRef::Annotation(AnnotationRef { panel: 0, index: 0 })));
    assert!(view
        .take_events()
        .iter()
        .any(|e| matches!(e, stokesforge_render_egui::GraphEvent::EditAnnotation(_))));
}

/// A set of groups is read, extended and replaced through the generic API
/// (#705): every `select_*` clears it. Witness: `select_series` not clearing
/// `extra_objects`.
#[test]
fn every_selection_call_clears_the_extra_objects() {
    use stokesforge_plot::AnnotationRef;
    use stokesforge_render_egui::ObjectRef;
    let (session, graph) = free_objects();
    let snapshot = session.handle().snapshot().unwrap();
    let spec = session
        .handle()
        .snapshot()
        .map(|s| stokesforge_core::compose::current_plot_spec(&s.tree, graph).unwrap())
        .unwrap();
    let _ = (snapshot, graph);
    let text = |index| ObjectRef::Annotation(AnnotationRef { panel: 0, index });
    let mut view = GraphView::new();
    view.select_object_set(text(0), &[text(1), text(2)], None, &spec);
    assert_eq!(view.selected_object_set(), vec![text(0), text(1), text(2)]);
    assert_eq!(view.selected_anchor(), Some(text(0)));
    view.select_object_set(text(2), &[text(0)], None, &spec);
    assert_eq!(view.selected_object_set(), vec![text(0), text(2)]);
    assert_eq!(
        view.selected_annotation(),
        Some(AnnotationRef { panel: 0, index: 2 })
    );
    view.select_shape(Some(stokesforge_plot::ShapeRef { panel: 0, index: 0 }));
    assert_eq!(view.selected_object_set().len(), 1);
    view.select_object_set(text(0), &[text(1)], None, &spec);
    view.select_series(None, &spec);
    assert_eq!(
        view.selected_object_set(),
        vec![text(0)],
        "the extras are gone"
    );
    view.select_object_set(text(0), &[text(1)], None, &spec);
    view.select_annotation(Some(AnnotationRef { panel: 0, index: 1 }), &spec);
    assert_eq!(view.selected_object_set(), vec![text(1)]);
    view.select_object_set(text(0), &[text(1)], None, &spec);
    view.select_text(Some(stokesforge_plot::TextTarget::Title), &spec);
    assert_eq!(
        view.selected_object_set(),
        vec![ObjectRef::Text(stokesforge_plot::TextTarget::Title)],
        "the extras are gone"
    );
}

/// Dragging a text of a set of texts moves the whole set (#705): ONE event
/// with both, each moved by the same pixel gap on a logarithmic X axis (a
/// data gap would move them by different pixels). Witness: the gap applied in
/// data to every member: the moved centres are not both 20 px away.
#[test]
fn dragging_a_member_of_a_set_moves_all_by_the_same_pixels_on_a_log_axis() {
    use stokesforge_render_egui::GraphEvent;
    let (session, graph) = free_objects_on(true);
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (alpha, beta) = (text_centre(&view, 0), text_centre(&view, 1));
    click(&context, &mut view, &snapshot, graph, alpha, false);
    click(&context, &mut view, &snapshot, graph, beta, true);
    settle(&context, &mut view, &snapshot, graph);
    view.take_events();
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        beta,
        beta + Vec2::new(20.0, 0.0),
        PointerButton::Primary,
        false,
        false,
    );
    let events = view.take_events();
    assert_eq!(events.len(), 1, "one event for the gesture: {events:?}");
    let GraphEvent::FreeObjectsMoved {
        annotations,
        shapes,
    } = &events[0]
    else {
        panic!("expected FreeObjectsMoved: {events:?}");
    };
    assert_eq!(annotations.len(), 2);
    assert!(shapes.is_empty());
    // The figure shows the preview until the model changes.
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    for (index, before) in [(0, alpha), (1, beta)] {
        let after = text_centre(&view, index);
        assert!(
            (after.x - before.x - 20.0).abs() < 0.6 && (after.y - before.y).abs() < 0.6,
            "text {index} moved from {before:?} to {after:?}"
        );
    }
    assert_eq!(view.selected_object_set().len(), 2, "the set stays");
}

/// A shape moved together with a text keeps its exact size on linear axes
/// (#705): its gap is carried in data. Witness: the shape moved through
/// the rounded drawn points: its size drifts by a fraction of a pixel.
#[test]
fn a_shape_moved_with_a_text_keeps_its_size() {
    use stokesforge_plot::ShapeRef;
    use stokesforge_render_egui::GraphEvent;
    use stokesforge_render_egui::ObjectRef;
    let (session, graph) = free_objects();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let alpha = text_centre(&view, 0);
    click(&context, &mut view, &snapshot, graph, alpha, false);
    let at = line_middle(&view);
    click(&context, &mut view, &snapshot, graph, at, true);
    settle(&context, &mut view, &snapshot, graph);
    view.take_events();
    assert_eq!(view.selected_object_set().len(), 2);
    let at = line_middle(&view);
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        at,
        at + Vec2::new(17.0, 11.0),
        PointerButton::Primary,
        false,
        false,
    );
    let events = view.take_events();
    let [GraphEvent::FreeObjectsMoved {
        annotations,
        shapes,
    }] = events.as_slice()
    else {
        panic!("one FreeObjectsMoved expected: {events:?}");
    };
    assert_eq!(annotations.len(), 1);
    let [(target, shape)] = shapes.as_slice() else {
        panic!("one shape expected");
    };
    assert_eq!(*target, ShapeRef { panel: 0, index: 0 });
    assert!(((shape.x2 - shape.x1) - 25.0).abs() < 1e-9, "{shape:?}");
    assert!(((shape.y2 - shape.y1) - 20.0).abs() < 1e-9, "{shape:?}");
    assert!(shape.x1 > 5.0, "it moved");
    let _ = ObjectRef::Shape(*target);
}

/// Dragging a text that is not in the selection moves that text alone and it
/// becomes the selection (#705). Witness: the set kept moving: two events
/// of texts, or the old set still selected.
#[test]
fn dragging_a_text_outside_the_set_moves_it_alone() {
    use stokesforge_plot::AnnotationRef;
    use stokesforge_render_egui::GraphEvent;
    use stokesforge_render_egui::ObjectRef;
    let (session, graph) = free_objects();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (alpha, beta, gamma) = (
        text_centre(&view, 0),
        text_centre(&view, 1),
        text_centre(&view, 2),
    );
    click(&context, &mut view, &snapshot, graph, alpha, false);
    click(&context, &mut view, &snapshot, graph, beta, true);
    settle(&context, &mut view, &snapshot, graph);
    view.take_events();
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        gamma,
        gamma + Vec2::new(0.0, 30.0),
        PointerButton::Primary,
        false,
        false,
    );
    let events = view.take_events();
    let [GraphEvent::AnnotationMoved { target, .. }] = events.as_slice() else {
        panic!("Gamma alone expected: {events:?}");
    };
    assert_eq!(*target, AnnotationRef { panel: 0, index: 2 });
    assert_eq!(
        view.selected_object_set(),
        vec![ObjectRef::Annotation(AnnotationRef { panel: 0, index: 2 })]
    );
}

/// A line of a set of texts and shapes that is not the lead is marked along
/// its stroke, at both endpoints, never by a box from end to end (#705).
/// Witness: the branch of `paint_shape_selection` that draws every member as a
/// rectangle: no mark of side 8 at the endpoints, one big rectangle instead.
#[test]
fn a_line_in_a_set_is_marked_at_its_endpoints() {
    use stokesforge_plot::ShapeRef;
    let (session, graph) = free_objects();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let at = line_middle(&view);
    click(&context, &mut view, &snapshot, graph, at, false);
    let alpha = text_centre(&view, 0);
    click(&context, &mut view, &snapshot, graph, alpha, true);
    assert_eq!(view.selected_object_set().len(), 2);
    assert_eq!(view.selected_shape(), None, "the text leads");
    let (shapes, _) = painted_shapes(&context, &mut view, &snapshot, graph);
    let blue = egui::Color32::from_rgb(90, 150, 255);
    let strokes: Vec<Rect> = shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Rect(rect) if rect.stroke.color == blue => Some(rect.rect),
            _ => None,
        })
        .collect();
    let drawn = view.drawn_shape(ShapeRef { panel: 0, index: 0 }).unwrap();
    let origin = view.display_rect().unwrap().min;
    let scale = view.display_scale().unwrap();
    for end in [drawn.p1, drawn.p2] {
        let centre = origin + egui::vec2(end.0 as f32 * scale, end.1 as f32 * scale);
        assert!(
            strokes.iter().any(|rect| {
                (rect.center() - centre).length() < 0.6 && (rect.width() - 8.0).abs() < 0.6
            }),
            "a mark at {centre:?} among {strokes:?}"
        );
    }
    assert!(
        strokes
            .iter()
            .all(|rect| rect.width() < 40.0 || rect.height() < 40.0),
        "no box from end to end of the line: {strokes:?}"
    );
}

/// Members on a right axis layer move by the same pixels as the pointer
/// (#705): through the transform of their layer (0..1000), not that of the
/// layer it covers (0..100). Witness: the first layer's transform used for
/// every member: the texts move ten times too little on screen.
#[test]
fn a_member_on_the_right_axis_moves_by_the_same_pixels() {
    use stokesforge_render_egui::GraphEvent;
    let (session, graph) = free_objects_figure(false, false, true);
    // Alpha joins Beta on the right axis layer, at the height of the left 85.
    let handle = session.handle();
    let mut spec =
        stokesforge_core::compose::current_plot_spec(&handle.snapshot().unwrap().tree, graph)
            .unwrap();
    let mut alpha = spec.panels.get_mut(0).unwrap().annotations.remove(0);
    alpha.y = 850.0;
    spec.panels.get_mut(1).unwrap().annotations.insert(0, alpha);
    handle
        .execute(stokesforge_commands::Command::SetPlotSpec { graph, spec })
        .unwrap();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let right_text = |view: &GraphView, index| {
        view.annotation_screen_box(stokesforge_plot::AnnotationRef { panel: 1, index })
            .expect("text drawn")
            .0
    };
    let (alpha, beta) = (right_text(&view, 0), right_text(&view, 1));
    click(&context, &mut view, &snapshot, graph, alpha, false);
    click(&context, &mut view, &snapshot, graph, beta, true);
    settle(&context, &mut view, &snapshot, graph);
    view.take_events();
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        beta,
        beta + Vec2::new(20.0, 30.0),
        PointerButton::Primary,
        false,
        false,
    );
    let events = view.take_events();
    assert!(
        matches!(events.as_slice(), [GraphEvent::FreeObjectsMoved { annotations, .. }] if annotations.len() == 2),
        "{events:?}"
    );
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    for (index, before) in [(0, alpha), (1, beta)] {
        let after = right_text(&view, index);
        assert!(
            (after.x - before.x - 20.0).abs() < 0.6 && (after.y - before.y - 30.0).abs() < 0.6,
            "text {index} moved from {before:?} to {after:?}"
        );
    }
}

/// The right handle of text `index`, in egui points.
fn right_handle(view: &GraphView, index: usize) -> Pos2 {
    let (centre, size, _) = view
        .annotation_screen_box(stokesforge_plot::AnnotationRef { panel: 0, index })
        .expect("text drawn");
    centre + Vec2::new(size.x / 2.0 + 3.0, 0.0)
}

/// The white squares of the handles (width handles and shape handles), painted
/// as filled rectangles.
fn white_handles(shapes: &[egui::Shape]) -> usize {
    shapes
        .iter()
        .filter(
            |shape| matches!(shape, egui::Shape::Rect(rect) if rect.fill == egui::Color32::WHITE),
        )
        .count()
}

/// Two selected texts have no width handle, painted or grabbable (#705): a
/// drag from the spot where the lead's handle was sends no width event. The
/// two white squares are those of the set box (#731), flat in Y here.
/// Witness: `lead_has_handles` answering true again: handles painted and a
/// width event from the drag.
#[test]
fn a_set_of_texts_has_no_width_handle() {
    use stokesforge_render_egui::GraphEvent;
    let (session, graph) = free_objects();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (alpha, beta) = (text_centre(&view, 0), text_centre(&view, 1));
    click(&context, &mut view, &snapshot, graph, beta, false);
    let (single, _) = painted_shapes(&context, &mut view, &snapshot, graph);
    assert_eq!(white_handles(&single), 2, "one text: two width handles");
    click(&context, &mut view, &snapshot, graph, alpha, true);
    settle(&context, &mut view, &snapshot, graph);
    view.take_events();
    assert_eq!(view.selected_object_set().len(), 2);
    let (set, _) = painted_shapes(&context, &mut view, &snapshot, graph);
    assert_eq!(white_handles(&set), 2, "the two sides of the set box");
    let handle = right_handle(&view, 0);
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        handle,
        handle + Vec2::new(-12.0, 0.0),
        PointerButton::Primary,
        false,
        false,
    );
    let events = view.take_events();
    assert!(
        !events.iter().any(|event| matches!(event,
            GraphEvent::AnnotationMoved { annotation, .. } if annotation.width.is_some())),
        "no width event: {events:?}"
    );
}

/// A rectangle that leads a set has no corner handle of its own: a drag from its corner
/// moves the whole set, in one event, and resizes nothing (#705). Witness:
/// `starts_set_drag` returning false for a press on a member: no
/// `FreeObjectsMoved` (the handle gate has its own test below).
#[test]
fn a_drag_from_the_corner_of_a_rectangle_in_a_set_moves_the_set() {
    use stokesforge_plot::ShapeRef;
    use stokesforge_render_egui::GraphEvent;
    let (session, graph) = free_objects_with_rectangle();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let alpha = text_centre(&view, 0);
    let drawn = *view.drawn_shape(ShapeRef { panel: 0, index: 1 }).unwrap();
    let origin = view.display_rect().unwrap().min;
    let scale = view.display_scale().unwrap();
    let corner = origin + egui::vec2(drawn.p2.0 as f32 * scale, drawn.p2.1 as f32 * scale);
    click(&context, &mut view, &snapshot, graph, alpha, false);
    click(&context, &mut view, &snapshot, graph, corner, true);
    settle(&context, &mut view, &snapshot, graph);
    view.take_events();
    assert_eq!(view.selected_shape(), Some(ShapeRef { panel: 0, index: 1 }));
    assert_eq!(view.selected_object_set().len(), 2);
    let (set, _) = painted_shapes(&context, &mut view, &snapshot, graph);
    assert_eq!(white_handles(&set), 8, "the set box only");
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        corner,
        corner + Vec2::new(10.0, 12.0),
        PointerButton::Primary,
        false,
        false,
    );
    let events = view.take_events();
    assert!(
        matches!(events.as_slice(), [GraphEvent::FreeObjectsMoved { annotations, shapes }]
            if annotations.len() == 1 && shapes.len() == 1),
        "one move of the set expected: {events:?}"
    );
}

/// A rectangle that leads a set has no corner handle: a press just outside its
/// corner, inside the grab radius but off the rectangle, grabs nothing, so
/// the drag moves and resizes nothing (#705). Witness: the
/// `.filter(|_| self.lead_has_handles())` of `handle_shape_drag` removed: a
/// `ShapeChanged`.
#[test]
fn a_press_just_outside_the_corner_of_a_rectangle_in_a_set_grabs_no_handle() {
    use stokesforge_plot::ShapeRef;
    let (session, graph) = free_objects_with_rectangle();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let alpha = text_centre(&view, 0);
    let drawn = *view.drawn_shape(ShapeRef { panel: 0, index: 1 }).unwrap();
    let origin = view.display_rect().unwrap().min;
    let scale = view.display_scale().unwrap();
    let corner = origin + egui::vec2(drawn.p2.0 as f32 * scale, drawn.p2.1 as f32 * scale);
    click(&context, &mut view, &snapshot, graph, alpha, false);
    click(&context, &mut view, &snapshot, graph, corner, true);
    settle(&context, &mut view, &snapshot, graph);
    view.take_events();
    assert_eq!(view.selected_object_set().len(), 2);
    let outside = corner + Vec2::new(5.0, 5.0);
    assert!(
        view.shape_at(outside).is_none(),
        "the press is off the rectangle"
    );
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        outside,
        outside + Vec2::new(10.0, 12.0),
        PointerButton::Primary,
        false,
        false,
    );
    let events = view.take_events();
    assert!(events.is_empty(), "nothing grabbed: {events:?}");
}

/// A line that leads a set is marked at both endpoints like the other
/// members, with no filled handle of its own (#705): the eight white squares
/// are the set box's (#731). Witness: the lead's handle loop of
/// `paint_shape_selection` left ungated: ten white squares.
#[test]
fn a_line_leading_a_set_is_marked_at_its_endpoints_without_handles() {
    use stokesforge_plot::ShapeRef;
    let (session, graph) = free_objects();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let alpha = text_centre(&view, 0);
    click(&context, &mut view, &snapshot, graph, alpha, false);
    let at = line_middle(&view);
    click(&context, &mut view, &snapshot, graph, at, true);
    assert_eq!(view.selected_shape(), Some(ShapeRef { panel: 0, index: 0 }));
    assert_eq!(view.selected_object_set().len(), 2);
    let (shapes, _) = painted_shapes(&context, &mut view, &snapshot, graph);
    assert_eq!(white_handles(&shapes), 8, "the set box only");
    let blue = egui::Color32::from_rgb(90, 150, 255);
    let drawn = view.drawn_shape(ShapeRef { panel: 0, index: 0 }).unwrap();
    let origin = view.display_rect().unwrap().min;
    let scale = view.display_scale().unwrap();
    for end in [drawn.p1, drawn.p2] {
        let centre = origin + egui::vec2(end.0 as f32 * scale, end.1 as f32 * scale);
        assert!(
            shapes
                .iter()
                .any(|shape| matches!(shape, egui::Shape::Rect(rect)
                if rect.stroke.color == blue
                    && (rect.rect.center() - centre).length() < 0.6
                    && (rect.rect.width() - 8.0).abs() < 0.6)),
            "a mark at {centre:?}"
        );
    }
}

/// With one object left, the handles come back and resize (#705). Witness:
/// `lead_has_handles` latched on false: no handle painted, no width event.
#[test]
fn the_handles_come_back_when_one_object_is_left() {
    use stokesforge_render_egui::GraphEvent;
    let (session, graph) = free_objects();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (alpha, beta) = (text_centre(&view, 0), text_centre(&view, 1));
    click(&context, &mut view, &snapshot, graph, beta, false);
    click(&context, &mut view, &snapshot, graph, alpha, true);
    click(&context, &mut view, &snapshot, graph, beta, true);
    settle(&context, &mut view, &snapshot, graph);
    view.take_events();
    assert_eq!(view.selected_object_set().len(), 1);
    let (single, _) = painted_shapes(&context, &mut view, &snapshot, graph);
    assert_eq!(white_handles(&single), 2);
    let handle = right_handle(&view, 0);
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        handle,
        handle + Vec2::new(-12.0, 0.0),
        PointerButton::Primary,
        false,
        false,
    );
    let events = view.take_events();
    assert!(
        matches!(events.as_slice(), [GraphEvent::AnnotationMoved { annotation, .. }] if annotation.width.is_some()),
        "{events:?}"
    );
}

/// A drag that starts on empty space and passes over a member does not move
/// the set: the set drag starts only on the first frame of a drag (#705). Witness:
/// the `drag_started_by` test removed from `handle_set_drag`: a move of the
/// set once the pointer is over the member.
#[test]
fn a_drag_from_empty_space_across_a_member_does_not_move_the_set() {
    let (session, graph) = free_objects();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (alpha, gamma) = (text_centre(&view, 0), text_centre(&view, 2));
    click(&context, &mut view, &snapshot, graph, alpha, false);
    click(&context, &mut view, &snapshot, graph, gamma, true);
    settle(&context, &mut view, &snapshot, graph);
    view.take_events();
    let start = gamma + Vec2::new(90.0, 0.0);
    let frames = [
        vec![
            pointer_moved(start),
            pointer_button(start, PointerButton::Primary, true),
        ],
        vec![pointer_moved(gamma + Vec2::new(30.0, 0.0))],
        vec![pointer_moved(gamma)],
        vec![pointer_moved(gamma + Vec2::new(-4.0, 0.0))],
        vec![pointer_button(
            gamma + Vec2::new(-4.0, 0.0),
            PointerButton::Primary,
            false,
        )],
    ];
    for events in frames {
        paint_frame(&context, &mut view, &snapshot, graph, events);
    }
    // The single-object drag starts on any frame of a drag, as before #705
    // (`handle_annotation_drag`, `handle_shape_drag`), so it may still pick
    // the text up once the pointer is over it; the set must not move.
    let events = view.take_events();
    assert!(
        !events.iter().any(|event| matches!(
            event,
            stokesforge_render_egui::GraphEvent::FreeObjectsMoved { .. }
        )),
        "{events:?}"
    );
}

/// A member that is not drawn (a hidden text) does not turn the drag of the
/// set into a single drag: the drawn members move and the set is kept (#705).
/// Witness: `members.len() < 2` back in `handle_set_drag`: an
/// `AnnotationMoved` and a set cleared to one text.
#[test]
fn a_hidden_member_does_not_break_the_set_drag() {
    use stokesforge_plot::AnnotationRef;
    use stokesforge_render_egui::{GraphEvent, ObjectRef};
    let (session, graph) = free_objects_figure(false, true, false);
    let snapshot = session.handle().snapshot().unwrap();
    let spec = stokesforge_core::compose::current_plot_spec(&snapshot.tree, graph).unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let text = |index| ObjectRef::Annotation(AnnotationRef { panel: 0, index });
    view.select_object_set(text(0), &[text(2)], None, &spec);
    assert_eq!(view.selected_object_set().len(), 2);
    let alpha = text_centre(&view, 0);
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        alpha,
        alpha + Vec2::new(20.0, 0.0),
        PointerButton::Primary,
        false,
        false,
    );
    let events = view.take_events();
    let [GraphEvent::FreeObjectsMoved { annotations, .. }] = events.as_slice() else {
        panic!("one FreeObjectsMoved expected: {events:?}");
    };
    assert_eq!(annotations.len(), 1, "the drawn member moves");
    assert_eq!(view.selected_object_set().len(), 2, "the set stays");
}

// Resizing a set by its box (#731).

/// The figure of [`free_objects`] with `shapes` in place of its line, each
/// on the right axis layer (0..1000) if its flag says so, and Beta given a
/// width of 0.2 on layer 0.
fn resize_figure(log_x: bool, shapes: &[(stokesforge_plot::ShapeSpec, bool)]) -> (Session, NodeId) {
    let (session, graph) = free_objects_figure(log_x, false, true);
    let handle = session.handle();
    let snapshot = handle.snapshot().unwrap();
    let mut spec = stokesforge_core::compose::current_plot_spec(&snapshot.tree, graph).unwrap();
    let mut beta = spec.panels.get_mut(1).unwrap().annotations.remove(0);
    beta.y = 85.0;
    beta.width = Some(0.2);
    spec.panels.get_mut(0).unwrap().annotations.insert(1, beta);
    spec.panels.get_mut(0).unwrap().shapes.clear();
    for (shape, right) in shapes {
        let mut shape = shape.clone();
        if *right {
            shape.y1 *= 10.0;
            shape.y2 *= 10.0;
        }
        let layer = usize::from(*right);
        spec.panels.get_mut(layer).unwrap().shapes.push(shape);
    }
    handle
        .execute(stokesforge_commands::Command::SetPlotSpec { graph, spec })
        .unwrap();
    (session, graph)
}

fn rectangle(x1: f64, y1: f64, x2: f64, y2: f64) -> stokesforge_plot::ShapeSpec {
    stokesforge_plot::ShapeSpec::new(stokesforge_plot::ShapeKind::Rectangle, x1, y1, x2, y2)
}

fn line(x1: f64, y1: f64, x2: f64, y2: f64) -> stokesforge_plot::ShapeSpec {
    stokesforge_plot::ShapeSpec::new(stokesforge_plot::ShapeKind::Line, x1, y1, x2, y2)
}

fn two_shapes(log_x: bool, right: bool) -> (Session, NodeId) {
    resize_figure(
        log_x,
        &[
            (rectangle(20.0, 20.0, 30.0, 30.0), right),
            (line(40.0, 35.0, 50.0, 45.0), right),
        ],
    )
}

/// The two shapes of a [`resize_figure`], selected on their layer: layer 0,
/// or the right axis layer if `right`.
fn set_of_two(figure: (Session, NodeId), right: bool) -> Set {
    let layer = usize::from(right);
    let objects = [0, 1].map(|index| {
        stokesforge_render_egui::ObjectRef::Shape(stokesforge_plot::ShapeRef {
            panel: layer,
            index,
        })
    });
    let mut set = Set::new(figure, &objects);
    set.layer = layer;
    set
}

fn two_shapes_set(log_x: bool, right: bool) -> Set {
    set_of_two(two_shapes(log_x, right), right)
}

/// A figure painted once, with `objects` selected.
struct Set {
    /// The layer of the shapes read back by `ends` and `original`.
    layer: usize,
    _session: Session,
    graph: NodeId,
    snapshot: Snapshot,
    context: egui::Context,
    view: GraphView,
}

impl Set {
    fn new(
        (session, graph): (Session, NodeId),
        objects: &[stokesforge_render_egui::ObjectRef],
    ) -> Self {
        let snapshot = session.handle().snapshot().unwrap();
        let spec = stokesforge_core::compose::current_plot_spec(&snapshot.tree, graph).unwrap();
        let context = new_context();
        let mut view = GraphView::new();
        paint_frame(&context, &mut view, &snapshot, graph, vec![]);
        view.select_object_set(objects[0], &objects[1..], None, &spec);
        paint_frame(&context, &mut view, &snapshot, graph, vec![]);
        view.take_events();
        Self {
            layer: 0,
            _session: session,
            graph,
            snapshot,
            context,
            view,
        }
    }

    fn on_screen(&self, p: (f64, f64)) -> Pos2 {
        let origin = self.view.display_rect().unwrap().min;
        origin + egui::vec2(p.0 as f32, p.1 as f32) * self.view.display_scale().unwrap()
    }

    /// Both ends of every drawn shape of `ranks`, in egui points.
    fn ends(&self, ranks: &[usize]) -> Vec<Pos2> {
        ranks
            .iter()
            .flat_map(|&index| {
                let target = stokesforge_plot::ShapeRef {
                    panel: self.layer,
                    index,
                };
                let drawn = self.view.drawn_shape(target).unwrap();
                [drawn.p1, drawn.p2].map(|p| self.on_screen(p))
            })
            .collect()
    }

    /// The box of the shapes `ranks`, without the padding of the handles.
    fn bounds(&self, ranks: &[usize]) -> Rect {
        Rect::from_points(&self.ends(ranks))
    }

    fn drag(&mut self, from: Pos2, to: Pos2, shift: bool) {
        self.frame(vec![Event::ModifiersChanged(egui::Modifiers {
            shift,
            ..egui::Modifiers::NONE
        })]);
        drag(
            &self.context,
            &mut self.view,
            &self.snapshot,
            self.graph,
            from,
            to,
            PointerButton::Primary,
            false,
            false,
        );
    }

    fn frame(&mut self, events: Vec<Event>) {
        paint_frame(
            &self.context,
            &mut self.view,
            &self.snapshot,
            self.graph,
            events,
        );
    }

    /// The one event of the gesture.
    #[allow(clippy::type_complexity)]
    fn moved(
        &mut self,
    ) -> (
        Vec<(
            stokesforge_plot::AnnotationRef,
            stokesforge_plot::AnnotationSpec,
        )>,
        Vec<(stokesforge_plot::ShapeRef, stokesforge_plot::ShapeSpec)>,
    ) {
        let events = self.view.take_events();
        let [stokesforge_render_egui::GraphEvent::FreeObjectsMoved {
            annotations,
            shapes,
        }] = events.as_slice()
        else {
            panic!("one FreeObjectsMoved expected: {events:?}");
        };
        (annotations.clone(), shapes.clone())
    }

    fn spec(&self) -> PlotSpec {
        stokesforge_core::compose::current_plot_spec(&self.snapshot.tree, self.graph).unwrap()
    }

    fn original(&self, index: usize) -> stokesforge_plot::ShapeSpec {
        self.spec().panels[self.layer].shapes[index].clone()
    }

    fn white(&mut self) -> usize {
        white_handles(&painted_shapes(&self.context, &mut self.view, &self.snapshot, self.graph).0)
    }
}

fn shape_ref(index: usize) -> stokesforge_render_egui::ObjectRef {
    stokesforge_render_egui::ObjectRef::Shape(stokesforge_plot::ShapeRef { panel: 0, index })
}

/// The padding of the handles around the members.
const PAD: f32 = 9.0;

/// Each point of `after` is `before` scaled by `factor` about `anchor`.
fn assert_scaled(before: &[Pos2], after: &[Pos2], anchor: Pos2, factor: Vec2) {
    for (before, after) in before.iter().zip(after) {
        let want = anchor + (*before - anchor) * factor;
        assert!(
            (*after - want).length() < 2.5,
            "{before:?} went to {after:?}, expected {want:?}"
        );
    }
}

/// Pulling the bottom-right corner of the box to twice its size doubles the
/// sizes and the gap, in one event; the same on a log X axis with a member on
/// the right axis layer, since the mapping is in pixels, through the axes of
/// that layer. Witnesses: the members scaled about their own corner (gap
/// kept); the first layer's transform used for the members.
#[test]
fn a_corner_of_the_set_box_scales_objects_and_gaps() {
    for (log_x, right) in [(false, false), (true, true)] {
        let mut set = two_shapes_set(log_x, right);
        assert_eq!(set.white(), 8);
        let before = set.ends(&[0, 1]);
        let bounds = set.bounds(&[0, 1]);
        let handle = bounds.max + Vec2::splat(PAD);
        set.drag(handle, handle + bounds.size(), false);
        let (annotations, shapes) = set.moved();
        assert!(annotations.is_empty());
        assert_eq!(shapes.len(), 2);
        set.frame(vec![]);
        assert_scaled(&before, &set.ends(&[0, 1]), bounds.min, Vec2::splat(2.0));
    }
}

/// Shift keeps the proportions: one factor for both directions. Witness:
/// Shift not passed on to the mapping.
#[test]
fn shift_keeps_the_proportions_of_the_set() {
    let mut set = Set::new(two_shapes(false, false), &[shape_ref(0), shape_ref(1)]);
    let before = set.ends(&[0, 1]);
    let bounds = set.bounds(&[0, 1]);
    let handle = bounds.max + Vec2::splat(PAD);
    set.drag(handle, handle + egui::vec2(bounds.width() * 0.5, 4.0), true);
    set.moved();
    set.frame(vec![]);
    assert_scaled(&before, &set.ends(&[0, 1]), bounds.min, Vec2::splat(1.5));
}

/// A side handle scales one direction and leaves the other exactly as it
/// was. Witness: both factors taken from the pointer.
#[test]
fn a_side_of_the_set_box_scales_one_direction() {
    let mut set = Set::new(two_shapes(false, false), &[shape_ref(0), shape_ref(1)]);
    let bounds = set.bounds(&[0, 1]);
    let handle = egui::pos2(bounds.max.x + PAD, bounds.center().y);
    set.drag(handle, handle + egui::vec2(bounds.width(), 30.0), false);
    let (_, shapes) = set.moved();
    for (target, shape) in shapes {
        let original = set.original(target.index);
        assert_eq!((shape.y1, shape.y2), (original.y1, original.y2));
        assert!(shape.x2 - shape.x1 > 1.5 * (original.x2 - original.x1));
    }
}

/// Two aligned horizontal lines make a flat box: the two side handles only,
/// and a finite result. Witness: the flat guard removed (eight handles, a
/// division by zero).
#[test]
fn a_flat_set_has_two_handles() {
    let lines = [
        (line(20.0, 30.0, 30.0, 30.0), false),
        (line(40.0, 30.0, 50.0, 30.0), false),
    ];
    let mut set = Set::new(resize_figure(false, &lines), &[shape_ref(0), shape_ref(1)]);
    assert_eq!(set.white(), 2);
    let bounds = set.bounds(&[0, 1]);
    let handle = egui::pos2(bounds.max.x + PAD, bounds.center().y);
    set.drag(handle, handle + egui::vec2(bounds.width(), 20.0), true);
    let (_, shapes) = set.moved();
    for (target, shape) in shapes {
        let original = set.original(target.index);
        assert_eq!((shape.y1, shape.y2), (original.y1, original.y2));
        assert!(shape.x1.is_finite() && shape.x2.is_finite());
        assert!(shape.x2 - shape.x1 > 1.5 * (original.x2 - original.x1));
    }
}

/// Past the opposite edge the set is mirrored; brought back to the press
/// point it is the original, with no event. Witness: each frame computed from
/// the previous preview.
#[test]
fn the_set_mirrors_and_comes_back() {
    let mut set = Set::new(two_shapes(false, false), &[shape_ref(0), shape_ref(1)]);
    let before = set.ends(&[0, 1]);
    let bounds = set.bounds(&[0, 1]);
    let handle = egui::pos2(bounds.max.x + PAD, bounds.center().y);
    let past = handle - egui::vec2(2.0 * bounds.width(), 0.0);
    set.frame(vec![
        pointer_moved(handle),
        pointer_button(handle, PointerButton::Primary, true),
    ]);
    set.frame(vec![pointer_moved(past)]);
    set.frame(vec![]);
    assert_scaled(
        &before,
        &set.ends(&[0, 1]),
        bounds.min,
        egui::vec2(-1.0, 1.0),
    );
    set.frame(vec![pointer_moved(handle)]);
    set.frame(vec![pointer_button(handle, PointerButton::Primary, false)]);
    set.frame(vec![]);
    let events = set.view.take_events();
    assert!(events.is_empty(), "{events:?}");
    assert_scaled(&before, &set.ends(&[0, 1]), bounds.min, Vec2::splat(1.0));
}

/// A release on the opposite edge leaves the members distinct. Witness: the
/// minimum size removed: every abscissa merges.
#[test]
fn the_set_keeps_a_minimum_size() {
    let mut set = Set::new(two_shapes(false, false), &[shape_ref(0), shape_ref(1)]);
    let bounds = set.bounds(&[0, 1]);
    let handle = egui::pos2(bounds.max.x + PAD, bounds.center().y);
    set.drag(handle, handle - egui::vec2(bounds.width(), 0.0), false);
    let (_, shapes) = set.moved();
    let [(_, a), (_, b)] = shapes.as_slice() else {
        panic!("two shapes");
    };
    assert!(a.x2 - a.x1 > 0.1 && b.x2 - b.x1 > 0.1 && b.x1 - a.x1 > 0.1);
}

/// A hidden member is left out of the box and unchanged. Witness: the fixture
/// (`hidden.visible = true`), not a code mutation, since a hidden shape is not
/// in the drawn figure: the box's corner is elsewhere and three shapes move.
#[test]
fn a_hidden_member_is_left_out_of_the_box() {
    let mut hidden = rectangle(70.0, 5.0, 90.0, 15.0);
    hidden.visible = false;
    let shapes = [
        (rectangle(20.0, 20.0, 30.0, 30.0), false),
        (line(40.0, 35.0, 50.0, 45.0), false),
        (hidden, false),
    ];
    let mut set = Set::new(
        resize_figure(false, &shapes),
        &[shape_ref(0), shape_ref(1), shape_ref(2)],
    );
    let bounds = set.bounds(&[0, 1]);
    let handle = bounds.max + Vec2::splat(PAD);
    set.drag(handle, handle + bounds.size(), false);
    let (_, moved) = set.moved();
    let ranks: Vec<_> = moved.iter().map(|(target, _)| target.index).collect();
    assert_eq!(ranks, [0, 1]);
}

/// A text in a resized set has its centre mapped and keeps its font; its
/// width is scaled when it has one and stays absent otherwise. Witnesses: the
/// text arm of the mapping answering `None` (the texts stay); the width
/// always written.
#[test]
fn a_text_of_a_resized_set_moves_and_only_its_width_scales() {
    let mut set = Set::new(resize_figure(false, &[]), &[text_ref(0), text_ref(1)]);
    let boxes = |set: &Set| {
        [0, 1].map(|index| {
            let target = stokesforge_plot::AnnotationRef { panel: 0, index };
            let (centre, size, _) = set.view.annotation_screen_box(target).unwrap();
            Rect::from_center_size(centre, size)
        })
    };
    let before = boxes(&set);
    let bounds = before[0].union(before[1]);
    // Both texts are at the same ordinate: the two side handles only.
    assert_eq!(set.white(), 2);
    let handle = egui::pos2(bounds.max.x + PAD, bounds.center().y);
    let apart = before[1].center().x - before[0].center().x;
    set.drag(handle, handle + egui::vec2(apart, 0.0), false);
    let (annotations, shapes) = set.moved();
    assert!(shapes.is_empty());
    let originals = set.spec().panels[0].annotations.clone();
    let [(_, alpha), (_, beta)] = annotations.as_slice() else {
        panic!("two texts");
    };
    assert_eq!(alpha.width, None);
    let width = beta.width.expect("width kept");
    assert!((width - 0.4).abs() < 0.01, "{width}");
    assert_eq!(
        (alpha.size, beta.size),
        (originals[0].size, originals[1].size)
    );
    assert_eq!((alpha.y, beta.y), (originals[0].y, originals[1].y));
    set.frame(vec![]);
    let left = before[0].center().x;
    for (before, after) in before.iter().zip(boxes(&set)) {
        let want = left + (before.center().x - left) * 2.0;
        assert!(
            (after.center().x - want).abs() < 2.5,
            "{before:?} went to {after:?}, expected x {want}"
        );
    }
}

/// A click or a double-click on a handle of the set box, which stands outside
/// every member, keeps the set, the zoom and sends nothing. Witness: the
/// `on_set_handle` guard of `handle_navigation` removed.
#[test]
fn a_click_on_a_set_handle_keeps_the_set_and_the_zoom() {
    let mut set = Set::new(two_shapes(false, false), &[shape_ref(0), shape_ref(1)]);
    let unzoomed = set.view.last_drawn().unwrap().x_range();
    set.frame(vec![pointer_moved(UNDER_CURSOR), wheel(7.9)]);
    set.frame(vec![Event::ModifiersChanged(egui::Modifiers::NONE)]);
    settle(&set.context, &mut set.view, &set.snapshot, set.graph);
    let zoomed = set.view.last_drawn().unwrap().x_range();
    assert_ne!(zoomed, unzoomed);
    let selected = set.view.selected_object_set();
    let handle = set.bounds(&[0, 1]).max + Vec2::splat(PAD);
    assert!(set.view.shape_at(handle).is_none(), "off the members");
    click(
        &set.context,
        &mut set.view,
        &set.snapshot,
        set.graph,
        handle,
        false,
    );
    assert_eq!(set.view.selected_object_set(), selected, "after a click");
    settle(&set.context, &mut set.view, &set.snapshot, set.graph);
    double_click(
        &set.context,
        &mut set.view,
        &set.snapshot,
        set.graph,
        handle,
    );
    assert_eq!(set.view.selected_object_set(), selected);
    assert_eq!(set.view.last_drawn().unwrap().x_range(), zoomed);
    let events = set.view.take_events();
    assert!(events.is_empty(), "{events:?}");
}

/// A text rotated by 90 degrees: the box fits its rotated outline, and a side
/// handle in X, across the text, leaves its width alone. Witnesses: cos and
/// sin swapped in `SetMap::width`; the rotation ignored in `set_box`.
#[test]
fn a_rotated_text_keeps_its_width_across_and_bounds_the_box() {
    let (session, graph) = resize_figure(false, &[]);
    let handle = session.handle();
    let snapshot = handle.snapshot().unwrap();
    let mut spec = stokesforge_core::compose::current_plot_spec(&snapshot.tree, graph).unwrap();
    spec.panels.get_mut(0).unwrap().annotations[1].rotation = 90.0;
    handle
        .execute(stokesforge_commands::Command::SetPlotSpec { graph, spec })
        .unwrap();
    let mut set = Set::new((session, graph), &[text_ref(0), text_ref(1)]);
    let outline = |index| {
        let target = stokesforge_plot::AnnotationRef { panel: 0, index };
        let (centre, size, rotation) = set.view.annotation_screen_box(target).unwrap();
        let size = if rotation == 90.0 {
            egui::vec2(size.y, size.x)
        } else {
            size
        };
        Rect::from_center_size(centre, size)
    };
    let bounds = outline(0).union(outline(1));
    let sides = [
        egui::pos2(bounds.min.x - PAD, bounds.center().y),
        egui::pos2(bounds.max.x + PAD, bounds.center().y),
    ];
    let (shapes, _) = painted_shapes(&set.context, &mut set.view, &set.snapshot, set.graph);
    for side in sides {
        assert!(
            shapes
                .iter()
                .any(|shape| matches!(shape, egui::Shape::Rect(rect)
                    if rect.fill == egui::Color32::WHITE
                        && (rect.rect.center() - side).length() < 1.0)),
            "a handle at {side:?}"
        );
    }
    set.drag(sides[1], sides[1] + egui::vec2(bounds.width(), 0.0), false);
    let (annotations, _) = set.moved();
    assert_eq!(annotations[1].1.width, Some(0.2));
    assert!(annotations[1].1.x > set.spec().panels[0].annotations[1].x);
}

/// On a small set where a corner and a side are both in reach, the corner
/// wins even when the side is nearer. Witness: the side comparison of
/// `set_box_handle_at` removed.
#[test]
fn a_corner_wins_over_a_nearer_side() {
    let lines = [
        (line(20.0, 30.0, 30.0, 30.0), false),
        (line(40.0, 31.0, 50.0, 31.0), false),
    ];
    let mut set = Set::new(resize_figure(false, &lines), &[shape_ref(0), shape_ref(1)]);
    let bounds = set.bounds(&[0, 1]);
    let corner = bounds.max + Vec2::splat(PAD);
    let side = egui::pos2(corner.x, bounds.center().y);
    let press = side + (corner - side) * 0.4;
    let (to_side, to_corner) = ((press - side).length(), (press - corner).length());
    assert!(
        to_side < to_corner && to_corner < 8.0,
        "{to_side} {to_corner}"
    );
    set.drag(press, press + bounds.size(), false);
    let (_, shapes) = set.moved();
    let [(_, a), (_, b)] = shapes.as_slice() else {
        panic!("two shapes");
    };
    assert!(b.x2 - a.x1 > 45.0, "X scaled: {a:?} {b:?}");
    assert!(b.y1 - a.y1 > 1.5, "Y scaled: {a:?} {b:?}");
}

fn text_ref(index: usize) -> stokesforge_render_egui::ObjectRef {
    stokesforge_render_egui::ObjectRef::Annotation(stokesforge_plot::AnnotationRef {
        panel: 0,
        index,
    })
}

/// With Shift a side handle scales both directions by one factor, about the
/// middle of the other direction. Witness: Shift not passed on.
#[test]
fn shift_on_a_side_of_the_set_box_scales_both_directions() {
    let mut set = Set::new(two_shapes(false, false), &[shape_ref(0), shape_ref(1)]);
    let before = set.ends(&[0, 1]);
    let bounds = set.bounds(&[0, 1]);
    let handle = egui::pos2(bounds.max.x + PAD, bounds.center().y);
    set.drag(handle, handle + egui::vec2(bounds.width(), 0.0), true);
    set.moved();
    set.frame(vec![]);
    let anchor = egui::pos2(bounds.min.x, bounds.center().y);
    assert_scaled(&before, &set.ends(&[0, 1]), anchor, Vec2::splat(2.0));
}

/// The fixed edge of a set stays put under a strong factor, there and back:
/// the anchor comes from the stored values, not from the rounded drawn
/// points. Witness: the drawn points put back in `set_box`.
#[test]
fn the_fixed_edge_does_not_drift() {
    let shapes = [
        (rectangle(20.07, 20.07, 21.0, 21.0), false),
        (
            stokesforge_plot::ShapeSpec::new(
                stokesforge_plot::ShapeKind::Ellipse,
                21.5,
                21.5,
                22.43,
                22.43,
            ),
            false,
        ),
    ];
    let mut set = Set::new(resize_figure(false, &shapes), &[shape_ref(0), shape_ref(1)]);
    let drawn = set.view.last_drawn().unwrap();
    let transform = stokesforge_render::PanelTransform::of(&drawn.panels[0]).unwrap();
    // The left and top edges, fixed while the bottom-right corner is pulled.
    let fixed = |x: f64, y: f64| transform.data_to_pixel(x, y).unwrap();
    let before = fixed(20.07, 22.43);
    let pull = egui::vec2(250.0, 80.0);
    let mut from = set.bounds(&[0, 1]).max + Vec2::splat(PAD);
    for delta in [pull, -pull] {
        set.drag(from, from + delta, false);
        let (_, moved) = set.moved();
        let (rect, ellipse) = (&moved[0].1, &moved[1].1);
        let after = fixed(rect.x1, ellipse.y2);
        assert!(
            (after.0 - before.0).abs() < 0.1 && (after.1 - before.1).abs() < 0.1,
            "{before:?} went to {after:?}"
        );
        let graph = set.graph;
        let mut spec = set.spec();
        let panel = spec.panels.get_mut(0).unwrap();
        for (target, shape) in moved {
            panel.shapes[target.index] = shape;
        }
        set._session
            .handle()
            .execute(stokesforge_commands::Command::SetPlotSpec { graph, spec })
            .unwrap();
        set.snapshot = set._session.handle().snapshot().unwrap();
        settle(&set.context, &mut set.view, &set.snapshot, graph);
        set.view.take_events();
        from = set.bounds(&[0, 1]).max + Vec2::splat(PAD);
    }
}

/// Two texts: pulling a corner keeps the opposite text where it is and moves
/// the other centre by exactly the pointer's travel. Witness: the outline
/// used in `set_map`.
#[test]
fn a_corner_pulls_a_text_by_the_pointer_travel() {
    let (session, graph) = resize_figure(false, &[]);
    let handle = session.handle();
    let snapshot = handle.snapshot().unwrap();
    let mut spec = stokesforge_core::compose::current_plot_spec(&snapshot.tree, graph).unwrap();
    spec.panels.get_mut(0).unwrap().annotations[1].y = 50.0;
    handle
        .execute(stokesforge_commands::Command::SetPlotSpec { graph, spec })
        .unwrap();
    let mut set = Set::new((session, graph), &[text_ref(0), text_ref(1)]);
    let boxes = |set: &Set| {
        [0, 1].map(|index| {
            let target = stokesforge_plot::AnnotationRef { panel: 0, index };
            let (centre, size, _) = set.view.annotation_screen_box(target).unwrap();
            Rect::from_center_size(centre, size)
        })
    };
    let before = boxes(&set);
    let corner = before[0].union(before[1]).max + Vec2::splat(PAD);
    let travel = egui::vec2(60.0, 40.0);
    set.drag(corner, corner + travel, false);
    set.moved();
    set.frame(vec![]);
    let after = boxes(&set);
    let moved = |index: usize| after[index].center() - before[index].center();
    assert!(moved(0).length() < 0.8, "{:?}", moved(0));
    assert!((moved(1) - travel).length() < 1.2, "{:?}", moved(1));
}

/// A drag that starts slowly (2 px a frame) travels from the press point, for
/// the move of a set as for its resize. Witness: the press taken as
/// `pos - drag_delta()`.
#[test]
fn a_slow_drag_of_a_set_keeps_the_whole_travel() {
    for resize in [false, true] {
        let mut set = Set::new(two_shapes(false, false), &[shape_ref(0), shape_ref(1)]);
        let before = set.ends(&[0, 1]);
        let bounds = set.bounds(&[0, 1]);
        let from = if resize {
            egui::pos2(bounds.max.x + PAD, bounds.center().y)
        } else {
            set.ends(&[1])[0].lerp(set.ends(&[1])[1], 0.5)
        };
        set.frame(vec![
            pointer_moved(from),
            pointer_button(from, PointerButton::Primary, true),
        ]);
        for step in 1..=15 {
            set.frame(vec![pointer_moved(
                from + egui::vec2(2.0 * step as f32, 0.0),
            )]);
        }
        let to = from + egui::vec2(30.0, 0.0);
        set.frame(vec![pointer_button(to, PointerButton::Primary, false)]);
        set.moved();
        set.frame(vec![]);
        let after = set.ends(&[0, 1]);
        // The right end of the line: the pulled edge, or a moved point.
        let right = |ends: &[Pos2]| ends.iter().map(|p| p.x).fold(f32::MIN, f32::max);
        let travel = right(&after) - right(&before);
        assert!((travel - 30.0).abs() < 1.5, "resize {resize}: {travel}");
    }
}

// Ctrl on a resize handle keeps the centres (#731).

fn modifiers(command: bool, shift: bool) -> egui::Modifiers {
    egui::Modifiers {
        ctrl: command,
        command,
        shift,
        ..egui::Modifiers::NONE
    }
}

impl Set {
    fn drag_with(&mut self, from: Pos2, to: Pos2, held: egui::Modifiers, button: PointerButton) {
        self.frame(vec![Event::ModifiersChanged(held)]);
        drag(
            &self.context,
            &mut self.view,
            &self.snapshot,
            self.graph,
            from,
            to,
            button,
            false,
            false,
        );
    }

    /// The one `ShapeChanged` of a single-shape gesture.
    fn changed(&mut self) -> stokesforge_plot::ShapeSpec {
        let events = self.view.take_events();
        let [stokesforge_render_egui::GraphEvent::ShapeChanged { shape, .. }] = events.as_slice()
        else {
            panic!("one ShapeChanged expected: {events:?}");
        };
        shape.clone()
    }
}

/// One selected object: `spec` as the only shape of the figure.
fn one_shape(spec: stokesforge_plot::ShapeSpec) -> Set {
    let mut set = Set::new(resize_figure(false, &[(spec, false)]), &[shape_ref(0)]);
    set.frame(vec![]);
    set
}

/// Middle and size on screen of the drawn shapes of `ranks`.
fn middles(set: &Set, ranks: &[usize]) -> Vec<(Pos2, Vec2)> {
    set.ends(ranks)
        .chunks(2)
        .map(|pair| (pair[0].lerp(pair[1], 0.5), (pair[1] - pair[0]).abs()))
        .collect()
}

/// Ctrl on a corner of one rectangle keeps its centre and moves both sides;
/// Ctrl+Shift also keeps the ratio. Witness: Ctrl ignored.
#[test]
fn ctrl_on_a_corner_keeps_the_centre_of_a_shape() {
    for shift in [false, true] {
        let mut set = one_shape(rectangle(30.0, 30.0, 50.0, 40.0));
        let (centre, size) = middles(&set, &[0])[0];
        let corner = set.bounds(&[0]).max;
        set.drag_with(
            corner,
            corner + egui::vec2(30.0, 5.0),
            modifiers(true, shift),
            PointerButton::Primary,
        );
        set.changed();
        set.frame(vec![]);
        let (now, grown) = middles(&set, &[0])[0];
        assert!((now - centre).length() < 1.5, "{centre:?} to {now:?}");
        // The corner is grabbed at its rounded drawn pixel: 1 px a side.
        assert!((grown.x - size.x - 60.0).abs() < 3.0, "{size:?} {grown:?}");
        if shift {
            assert!(
                (grown.x / grown.y - size.x / size.y).abs() < 0.15,
                "{grown:?}"
            );
        } else {
            assert!((grown.y - size.y - 10.0).abs() < 2.0, "{size:?} {grown:?}");
        }
    }
}

/// Ctrl on the end of an arrow keeps its middle: the tail mirrors the tip.
/// Witness: the endpoint arm ignoring Ctrl.
#[test]
fn ctrl_on_an_arrow_end_keeps_its_middle() {
    let mut arrow = line(30.0, 30.0, 50.0, 40.0);
    arrow.kind = stokesforge_plot::ShapeKind::Arrow;
    let mut set = one_shape(arrow);
    let (centre, _) = middles(&set, &[0])[0];
    let tip = set.ends(&[0])[1];
    set.drag_with(
        tip,
        tip + egui::vec2(40.0, -10.0),
        modifiers(true, false),
        PointerButton::Primary,
    );
    set.changed();
    set.frame(vec![]);
    let (now, _) = middles(&set, &[0])[0];
    assert!((now - centre).length() < 1.5, "{centre:?} to {now:?}");
    assert!((set.ends(&[0])[1] - tip - egui::vec2(40.0, -10.0)).length() < 1.5);
}

/// A free text lying on the end of the selected arrow does not take the drag:
/// the handle wins, with and without Ctrl. Witness: the test of the handle
/// removed from `handle_annotation_drag`.
#[test]
fn a_handle_wins_over_a_text_lying_on_it() {
    for command in [false, true] {
        let text = one_shape(line(30.0, 30.0, 50.0, 40.0)).spec().panels[0].annotations[0].clone();
        let mut arrow = line(text.x - 15.0, text.y - 15.0, text.x, text.y);
        arrow.kind = stokesforge_plot::ShapeKind::Arrow;
        let mut set = one_shape(arrow);
        let tip = set.ends(&[0])[1];
        set.drag_with(
            tip,
            tip + egui::vec2(30.0, 10.0),
            modifiers(command, false),
            PointerButton::Primary,
        );
        set.changed();
        set.frame(vec![]);
        assert!((set.ends(&[0])[1] - tip - egui::vec2(30.0, 10.0)).length() < 1.5);
    }
}

/// Ctrl on a set of two rectangles of different sizes: each keeps its own
/// centre and grows by the same factor, also on a log X axis and the right
/// axis layer, the centres judged in pixels. Witness: scaled about the set's centre.
#[test]
fn ctrl_on_a_set_keeps_each_centre() {
    for (log_x, right) in [(false, false), (true, true)] {
        let shapes = [
            (rectangle(20.0, 20.0, 30.0, 30.0), right),
            (rectangle(40.0, 35.0, 60.0, 55.0), right),
        ];
        let mut set = set_of_two(resize_figure(log_x, &shapes), right);
        let before = middles(&set, &[0, 1]);
        let corner = set.bounds(&[0, 1]).max + Vec2::splat(PAD);
        set.drag_with(
            corner,
            corner + egui::vec2(40.0, 30.0),
            modifiers(true, false),
            PointerButton::Primary,
        );
        set.moved();
        set.frame(vec![]);
        let after = middles(&set, &[0, 1]);
        let factor = after[0].1 / before[0].1;
        assert!(factor.x > 1.1 && factor.y > 1.1, "{factor:?}");
        for (before, after) in before.iter().zip(&after) {
            assert!((after.0 - before.0).length() < 1.5, "{before:?} {after:?}");
            assert!((after.1 - before.1 * factor).length() < 3.0, "{factor:?}");
        }
    }
}

/// With Ctrl a text of the set without a width is unchanged, one with a width
/// only changes its width. Witness: the texts scaled about the set's centre.
#[test]
fn ctrl_on_a_set_leaves_the_text_centres() {
    let mut set = Set::new(resize_figure(false, &[]), &[text_ref(0), text_ref(1)]);
    let originals = set.spec().panels[0].annotations.clone();
    let target = |index| stokesforge_plot::AnnotationRef { panel: 0, index };
    let [a, b] = [0, 1].map(|index| {
        let (centre, size, _) = set.view.annotation_screen_box(target(index)).unwrap();
        Rect::from_center_size(centre, size)
    });
    let bounds = a.union(b);
    let side = egui::pos2(bounds.max.x + PAD, bounds.center().y);
    set.drag_with(
        side,
        side + egui::vec2(60.0, 0.0),
        modifiers(true, false),
        PointerButton::Primary,
    );
    let (annotations, _) = set.moved();
    assert_eq!(annotations[0].1, originals[0]);
    let beta = &annotations[1].1;
    assert_eq!((beta.x, beta.y), (originals[1].x, originals[1].y));
    assert!(beta.width.unwrap() > 0.2);
}

/// Ctrl let go during the gesture gives the plain resize.
#[test]
fn ctrl_released_during_the_gesture_resizes_plainly() {
    let run = |held_midway: bool| {
        let mut set = Set::new(two_shapes(false, false), &[shape_ref(0), shape_ref(1)]);
        let from = set.bounds(&[0, 1]).max + Vec2::splat(PAD);
        let to = from + egui::vec2(40.0, 30.0);
        set.frame(vec![Event::ModifiersChanged(modifiers(true, false))]);
        set.frame(vec![
            pointer_moved(from),
            pointer_button(from, PointerButton::Primary, true),
        ]);
        set.frame(vec![pointer_moved(from.lerp(to, 0.5))]);
        set.frame(vec![Event::ModifiersChanged(modifiers(held_midway, false))]);
        set.frame(vec![pointer_moved(to)]);
        set.frame(vec![pointer_button(to, PointerButton::Primary, false)]);
        set.moved().1
    };
    let mut plain = Set::new(two_shapes(false, false), &[shape_ref(0), shape_ref(1)]);
    let from = plain.bounds(&[0, 1]).max + Vec2::splat(PAD);
    plain.drag(from, from + egui::vec2(40.0, 30.0), false);
    let plain = plain.moved().1;
    assert_eq!(run(false), plain);
    assert_ne!(run(true), plain);
}

/// Ctrl + drag beside a handle or on a member still pans, and the middle
/// button pans from a handle: nothing is resized. Witnesses: the predicate
/// always true; the middle button left out of the pan.
#[test]
fn ctrl_drag_away_from_a_handle_still_pans() {
    for case in ["beside", "member", "middle"] {
        let mut set = Set::new(two_shapes(false, false), &[shape_ref(0), shape_ref(1)]);
        let handle = set.bounds(&[0, 1]).max + Vec2::splat(PAD);
        let (from, held, button) = match case {
            "beside" => (
                handle + egui::vec2(30.0, 30.0),
                modifiers(true, false),
                PointerButton::Primary,
            ),
            "member" => (
                middles(&set, &[1])[0].0,
                modifiers(true, false),
                PointerButton::Primary,
            ),
            _ => (handle, modifiers(false, false), PointerButton::Middle),
        };
        let before = set.view.view().generation();
        set.drag_with(from, from + egui::vec2(40.0, 30.0), held, button);
        assert!(set.view.view().generation() > before, "{case}: no pan");
        let events = set.view.take_events();
        assert!(events.is_empty(), "{case}: {events:?}");
    }
}

// A drag of one object starts from the press point (#758).

/// The figure of [`resize_figure`] with a line as only shape, a title on the
/// bottom axis, and nothing selected.
fn lone_objects() -> Set {
    let (session, graph) = resize_figure(false, &[(line(40.0, 35.0, 50.0, 45.0), false)]);
    let handle = session.handle();
    let snapshot = handle.snapshot().unwrap();
    let mut spec = stokesforge_core::compose::current_plot_spec(&snapshot.tree, graph).unwrap();
    spec.panels.get_mut(0).unwrap().bottom.label = "Wavelength".to_owned();
    handle
        .execute(stokesforge_commands::Command::SetPlotSpec { graph, spec })
        .unwrap();
    let mut set = Set::new((session, graph), &[shape_ref(0)]);
    let spec = set.spec();
    set.view.select_text(None, &spec);
    set.frame(vec![]);
    set
}

/// A primary drag that leaves its press point a little each frame, as a hand
/// does: egui only calls it a drag some frames later.
fn slow_drag(set: &mut Set, from: Pos2, travel: Vec2) {
    set.frame(vec![pointer_moved(from)]);
    set.frame(vec![
        pointer_moved(from),
        pointer_button(from, PointerButton::Primary, true),
    ]);
    for step in 1..=15 {
        set.frame(vec![pointer_moved(from + travel * (step as f32 / 15.0))]);
    }
    set.frame(vec![pointer_button(
        from + travel,
        PointerButton::Primary,
        false,
    )]);
    set.frame(vec![]);
}

/// The full pointer travel, for a free text, a shape, an axis title and the
/// legend dragged alone. Witness: the press point taken as
/// `pos - drag_delta()`, which loses the travel egui spends telling a drag
/// from a click.
#[test]
fn a_slow_drag_of_one_object_keeps_the_whole_travel() {
    use stokesforge_plot::{AnnotationRef, AxisSide, TextTarget};
    type Centre = fn(&Set) -> Pos2;
    let objects: [(&str, Centre); 4] = [
        ("free text", |set| {
            let target = AnnotationRef { panel: 0, index: 0 };
            set.view.annotation_screen_box(target).unwrap().0
        }),
        ("shape", |set| {
            let ends = set.ends(&[0]);
            ends[0].lerp(ends[1], 0.5)
        }),
        ("axis title", |set| {
            let target = TextTarget::AxisTitle {
                panel: 0,
                side: AxisSide::Bottom,
            };
            set.view.text_screen_box(target).unwrap().0
        }),
        ("legend", |set| {
            let target = TextTarget::Legend { panel: 0 };
            set.view.text_screen_box(target).unwrap().0
        }),
    ];
    let travel = egui::vec2(-30.0, -18.0);
    let mut lost = Vec::new();
    for (name, centre) in objects {
        let mut set = lone_objects();
        let before = centre(&set);
        slow_drag(&mut set, before, travel);
        let moved = centre(&set) - before;
        if (moved - travel).length() >= 1.5 {
            lost.push((name, moved));
        }
    }
    assert!(lost.is_empty(), "{lost:?} instead of {travel:?}");
}

/// A shape drawn with a slow start begins at the press point, also when the
/// first move reaches the view in the frame of the press. Witness: the press
/// taken as `pos - drag_delta()`, the pointer of the first frame seen.
#[test]
fn a_slow_start_draws_the_shape_from_the_press_point() {
    use stokesforge_render_egui::{GraphEvent, GraphTool};
    let from = egui::pos2(300.0, 250.0);
    let to = from + egui::vec2(60.0, 40.0);
    let mut set = lone_objects();
    set.view.set_tool(GraphTool::Rectangle);
    set.frame(vec![pointer_moved(from)]);
    set.frame(vec![
        pointer_button(from, PointerButton::Primary, true),
        pointer_moved(from + egui::vec2(4.0, 3.0)),
    ]);
    set.frame(vec![pointer_moved(to)]);
    set.frame(vec![pointer_button(to, PointerButton::Primary, false)]);
    set.frame(vec![]);
    let events = set.view.take_events();
    let [GraphEvent::ShapeChanged { target, .. }] = events.as_slice() else {
        panic!("one ShapeChanged expected: {events:?}");
    };
    let drawn = set.view.drawn_shape(*target).unwrap();
    let corner = set.on_screen((drawn.p1.0.min(drawn.p2.0), drawn.p1.1.min(drawn.p2.1)));
    assert!((corner - from).length() < 1.5, "drawn from {corner:?}");
}

/// The zoom rectangle of a slow start frames what the same rectangle made in
/// one move frames. Witness: its start taken as `pos - drag_delta()`.
#[test]
fn a_slow_start_draws_the_zoom_rectangle_from_the_press_point() {
    use stokesforge_render_egui::GraphTool;
    let from = egui::pos2(300.0, 250.0);
    let travel = egui::vec2(60.0, 40.0);
    let framing = |slow: bool| {
        let mut set = lone_objects();
        set.view.set_tool(GraphTool::ZoomBox);
        if slow {
            slow_drag(&mut set, from, travel);
        } else {
            set.drag(from, from + travel, false);
            set.frame(vec![]);
        }
        set.view.last_drawn().unwrap().x_range()
    };
    let (slow, fast) = (framing(true), framing(false));
    assert!(
        (slow.0 - fast.0).abs() < 0.5 && (slow.1 - fast.1).abs() < 0.5,
        "slow {slow:?}, fast {fast:?}"
    );
}

/// A width handle pressed near the edge of its reach, pulled slowly outward, is
/// still the handle grabbed, for a free text and an axis title. Witness: the
/// handle judged at `pos - drag_delta()`, some pixels beyond the press.
#[test]
fn a_slow_start_grabs_the_width_handle_pressed() {
    use stokesforge_plot::{AnnotationRef, AxisSide, TextTarget};
    use stokesforge_render_egui::GraphEvent;
    let text = AnnotationRef { panel: 0, index: 0 };
    let title = TextTarget::AxisTitle {
        panel: 0,
        side: AxisSide::Bottom,
    };
    let mut lost = Vec::new();
    for on_title in [false, true] {
        let mut set = lone_objects();
        let spec = set.spec();
        let (centre, size, _) = if on_title {
            set.view.select_text(Some(title), &spec);
            set.view.text_screen_box(title).unwrap()
        } else {
            set.view.select_annotation(Some(text), &spec);
            set.view.annotation_screen_box(text).unwrap()
        };
        set.frame(vec![]);
        // The handle sits 3 px past the edge and reaches 7 px around.
        let from = centre + egui::vec2(size.x / 2.0 + 3.0 + 5.0, 0.0);
        slow_drag(&mut set, from, egui::vec2(30.0, 0.0));
        let events = set.view.take_events();
        let resized = match events.as_slice() {
            [GraphEvent::TextResized { .. }] => on_title,
            [GraphEvent::AnnotationMoved { annotation, .. }] => {
                !on_title && annotation.width.is_some()
            }
            _ => false,
        };
        if !resized {
            lost.push((on_title, events));
        }
    }
    assert!(lost.is_empty(), "{lost:?}");
}

/// Two layers side by side, each with a curve, a title, axis titles and a
/// legend, under a graph title. Layer 2 is the right axis layer (with its
/// title) over layer 0; layer 1 has a colour bar.
fn titled_figure() -> (Session, NodeId) {
    titled_figure_with(|_| {})
}

/// [`titled_figure`] after `edit`.
fn titled_figure_with(edit: impl FnOnce(&mut PlotSpec)) -> (Session, NodeId) {
    use stokesforge_plot::{ColorBarSegment, ColorBarSpec, OverlaySpec, Panels};
    let mut project = Project::new("Titles").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("sheet");
    let xs: Vec<f64> = (0..=100).map(f64::from).collect();
    let x = project
        .add_column(sheet, None, Some("X"), numeric(&xs))
        .expect("X");
    let y = project
        .add_column(sheet, None, Some("Y"), numeric(&xs))
        .expect("Y");
    let panels: Vec<PanelSpec> = (0..2)
        .map(|column| {
            let mut panel = PanelSpec::at(0, column);
            panel.title = format!("Layer {column}");
            panel.bottom.label = "Time".into();
            panel.left.label = "Signal".into();
            let mut series = SeriesSpec::new_xy(x, y);
            if column == 1 {
                series.group = Some(1);
                panel.color_bar = Some(ColorBarSpec {
                    segments: vec![ColorBarSegment {
                        from: Some(0.0),
                        to: Some(100.0),
                        ..ColorBarSegment::new(1)
                    }],
                    title: "Bar".into(),
                    ..ColorBarSpec::default()
                });
            }
            panel.series.push(series);
            panel
        })
        .collect();
    let mut panels = panels;
    let mut right = PanelSpec::overlay_on(&panels[0], OverlaySpec::new(false, true));
    right.left.label = "Right".into();
    // Another range, so that its curve does not lie on the one below.
    right.left.auto_range = false;
    right.left.range_min = Some(-100.0);
    right.left.range_max = Some(100.0);
    right.series.push(SeriesSpec::new_xy(x, y));
    panels.push(right);
    let mut spec = PlotSpec::empty("Graph title").with_panels(Panels::new(panels));
    edit(&mut spec);
    let graph = project.add_graph(root, None, spec).expect("graph");
    (Session::spawn(project, None).expect("session"), graph)
}

fn title_centre(view: &GraphView, target: stokesforge_plot::TextTarget) -> Pos2 {
    view.text_screen_box(target)
        .unwrap_or_else(|| panic!("{target:?} drawn"))
        .0
}

fn linked(target: stokesforge_plot::TextTarget) -> stokesforge_render_egui::ObjectRef {
    stokesforge_render_egui::ObjectRef::Text(target)
}

/// Ctrl + click builds a set of titles and legends across layers (#732), the
/// one toggled in leading; Ctrl + click on a member takes it out; a curve
/// replaces the set, so does a free text. Witnesses: `same_selection` always
/// true (the free text joins the set); the panel compared for linked texts in
/// `same_selection`: the second click leaves [legend] alone.
#[test]
fn ctrl_click_gathers_titles_and_legends_across_layers() {
    use stokesforge_plot::{AxisSide, TextTarget};
    let (session, graph) = titled_figure_with(|spec| {
        spec.panels
            .get_mut(0)
            .unwrap()
            .annotations
            .push(stokesforge_plot::AnnotationSpec::new("Note", 70.0, 30.0));
    });
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let title = TextTarget::Title;
    let legend = TextTarget::Legend { panel: 1 };
    let right = TextTarget::AxisTitle {
        panel: 2,
        side: AxisSide::Left,
    };
    let (at_title, at_legend, at_right) = (
        title_centre(&view, title),
        title_centre(&view, legend),
        title_centre(&view, right),
    );
    click(&context, &mut view, &snapshot, graph, at_title, false);
    click(&context, &mut view, &snapshot, graph, at_legend, true);
    assert_eq!(
        view.selected_object_set(),
        vec![linked(title), linked(legend)]
    );
    assert_eq!(view.selected_text(), Some(legend), "the toggled one leads");
    click(&context, &mut view, &snapshot, graph, at_right, true);
    click(&context, &mut view, &snapshot, graph, at_right, true);
    assert_eq!(
        view.selected_object_set(),
        vec![linked(title), linked(legend)]
    );
    assert_eq!(view.selected_text(), Some(legend));
    let note = stokesforge_plot::AnnotationRef { panel: 0, index: 0 };
    let at_note = view.annotation_screen_box(note).expect("text drawn").0;
    click(&context, &mut view, &snapshot, graph, at_note, true);
    assert_eq!(
        view.selected_object_set(),
        vec![stokesforge_render_egui::ObjectRef::Annotation(note)],
        "a free text replaces a set of titles"
    );
    click(&context, &mut view, &snapshot, graph, at_title, false);
    let curve = curve_point(&view, 0);
    click(&context, &mut view, &snapshot, graph, curve, true);
    assert_eq!(
        view.selected_object_set(),
        vec![stokesforge_render_egui::ObjectRef::Series(
            stokesforge_plot::SeriesRef::new(0, 0)
        )],
        "a curve replaces a set of titles"
    );
}

/// Ctrl + click on empty space keeps a set of legends, and Ctrl + drag from
/// one of them (in its plot area) pans without touching it (#732). Witnesses: `selected_text` not
/// restored in the Ctrl branch (the set is emptied); the toggle done when the
/// drag starts (the legend leaves the set).
#[test]
fn ctrl_on_empty_space_or_drag_keeps_a_set_of_titles() {
    use stokesforge_plot::TextTarget;
    let (session, graph) = titled_figure();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (a, b) = (
        TextTarget::Legend { panel: 0 },
        TextTarget::Legend { panel: 1 },
    );
    let (at_a, at_b) = (title_centre(&view, a), title_centre(&view, b));
    click(&context, &mut view, &snapshot, graph, at_a, false);
    click(&context, &mut view, &snapshot, graph, at_b, true);
    let panel = view.last_drawn().unwrap().panels[0].clone();
    let empty = Pos2::new(
        panel.pixel_origin.0 as f32 + panel.pixel_size.0 as f32 * 0.9,
        panel.pixel_origin.1 as f32 + panel.pixel_size.1 as f32 * 0.9,
    );
    click(&context, &mut view, &snapshot, graph, empty, true);
    assert_eq!(view.selected_object_set(), vec![linked(a), linked(b)]);
    let before = view.last_drawn().unwrap().x_range();
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        at_a,
        at_a + Vec2::new(150.0, 0.0),
        PointerButton::Primary,
        true,
        true,
    );
    assert_ne!(view.last_drawn().unwrap().x_range(), before, "it panned");
    assert_eq!(view.selected_object_set(), vec![linked(a), linked(b)]);
}

/// A double-click on a title of a set of two keeps the set, the title
/// double-clicked leading, and asks to edit it (#732). Witness: the restore
/// removed for linked texts: the set is [B] alone.
#[test]
fn a_double_click_on_a_title_of_the_set_keeps_the_set() {
    use stokesforge_plot::TextTarget;
    let (session, graph) = titled_figure();
    let snapshot = session.handle().snapshot().unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (a, b) = (
        TextTarget::PanelTitle { panel: 0 },
        TextTarget::PanelTitle { panel: 1 },
    );
    let (at_a, at_b) = (title_centre(&view, a), title_centre(&view, b));
    click(&context, &mut view, &snapshot, graph, at_b, false);
    click(&context, &mut view, &snapshot, graph, at_a, true);
    view.take_events();
    settle(&context, &mut view, &snapshot, graph);
    double_click(&context, &mut view, &snapshot, graph, at_b);
    assert_eq!(view.selected_object_set(), vec![linked(a), linked(b)]);
    assert_eq!(
        view.selected_text(),
        Some(b),
        "the double-clicked one leads"
    );
    assert!(view
        .take_events()
        .iter()
        .any(|e| matches!(e, stokesforge_render_egui::GraphEvent::EditText(t) if *t == b)));
}

/// White squares painted over the figure: the width handles of a text and the
/// resize handles of a colour bar.
fn white_squares(shapes: &[egui::Shape]) -> usize {
    shapes
        .iter()
        .filter(|shape| {
            matches!(shape, egui::Shape::Rect(rect)
                if rect.fill == egui::Color32::WHITE
                    && rect.rect.width() <= 9.0
                    && (rect.rect.width() - rect.rect.height()).abs() < 1e-3)
        })
        .count()
}

/// A title or a colour bar has its handles when selected alone, none while
/// several linked texts are selected, and a press where a handle would be
/// resizes nothing (#732). Witness: the handle test on the lead alone
/// (`lead_has_handles` ignoring linked texts).
#[test]
fn a_set_of_titles_has_no_resize_handle() {
    use stokesforge_plot::TextTarget;
    let (session, graph) = titled_figure();
    let snapshot = session.handle().snapshot().unwrap();
    let spec = stokesforge_core::compose::current_plot_spec(&snapshot.tree, graph).unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let title = TextTarget::PanelTitle { panel: 0 };
    let bar = TextTarget::ColorBar { panel: 1 };
    for alone in [title, bar] {
        view.select_text(Some(alone), &spec);
        let (shapes, _) = painted_shapes(&context, &mut view, &snapshot, graph);
        assert!(white_squares(&shapes) >= 1, "handles of {alone:?} alone");
    }
    for (lead, other) in [(title, bar), (bar, title)] {
        view.select_object_set(linked(lead), &[linked(other)], None, &spec);
        let (shapes, _) = painted_shapes(&context, &mut view, &snapshot, graph);
        assert_eq!(white_squares(&shapes), 0, "no handle, {lead:?} leading");
    }
    // Where the right width handle of the title would be.
    view.select_object_set(linked(title), &[linked(bar)], None, &spec);
    let (centre, size, _) = view.text_screen_box(title).unwrap();
    let handle = centre + Vec2::new(size.x / 2.0 + 3.0, 0.0);
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        handle,
        handle + Vec2::new(40.0, 0.0),
        PointerButton::Primary,
        false,
        false,
    );
    let events = view.take_events();
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, stokesforge_render_egui::GraphEvent::TextResized { .. })),
        "{events:?}"
    );
}

/// Dragging a member of a set of titles and legends moves them all by the same
/// pixel gap, in ONE event (#732). The graph title, the right axis title, the title and the legend of layer 1 keep their spacing although
/// each has its own frame. Witnesses: one transform shared by every member
/// (the title of layer 1 moves elsewhere); `pos - drag_delta()` as the press
/// point (the gap loses the first pixels).
#[test]
fn dragging_a_set_of_titles_moves_each_by_the_same_pixels() {
    use stokesforge_plot::{AxisSide, TextTarget};
    use stokesforge_render_egui::GraphEvent;
    let (session, graph) = titled_figure();
    let snapshot = session.handle().snapshot().unwrap();
    let spec = stokesforge_core::compose::current_plot_spec(&snapshot.tree, graph).unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let title = TextTarget::Title;
    let right = TextTarget::AxisTitle {
        panel: 2,
        side: AxisSide::Left,
    };
    let (other, legend) = (
        TextTarget::PanelTitle { panel: 1 },
        TextTarget::Legend { panel: 1 },
    );
    let members = [title, right, other, legend];
    view.select_object_set(
        linked(title),
        &[linked(right), linked(other), linked(legend)],
        None,
        &spec,
    );
    let before = members.map(|member| title_centre(&view, member));
    let gap = Vec2::new(-30.0, 25.0);
    let start = before[0];
    // The pointer creeps a few pixels before egui calls it a drag: the gap is
    // counted from the press, not from the frame the drag starts in.
    for events in [
        vec![
            pointer_moved(start),
            pointer_button(start, PointerButton::Primary, true),
        ],
        vec![pointer_moved(start + Vec2::new(-4.0, 3.0))],
        vec![pointer_moved(start + gap)],
        vec![pointer_button(start + gap, PointerButton::Primary, false)],
    ] {
        paint_frame(&context, &mut view, &snapshot, graph, events);
    }
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    for (member, was) in members.into_iter().zip(before) {
        let moved = title_centre(&view, member) - was;
        assert!(
            (moved - gap).length() < 2.0,
            "{member:?} moved by {moved:?}, not {gap:?}"
        );
    }
    assert_eq!(view.selected_object_set().len(), 4, "the set stays");
    let events = view.take_events();
    let [GraphEvent::LinkedTextsMoved { anchors, offsets }] = events.as_slice() else {
        panic!("one LinkedTextsMoved expected: {events:?}");
    };
    assert_eq!(anchors.len(), 3, "{anchors:?}");
    assert_eq!(offsets.len(), 1, "{offsets:?}");
    assert_eq!(offsets[0].0, 1);
}

/// A member that is not drawn (a hidden title) does not stop the drag of the
/// others (#732). Witness: the drag refused when a member has no drawn box:
/// no event.
#[test]
fn a_hidden_title_does_not_break_the_set_drag() {
    use stokesforge_plot::TextTarget;
    use stokesforge_render_egui::GraphEvent;
    let (session, graph) = titled_figure_with(|spec| spec.title_visible = false);
    let snapshot = session.handle().snapshot().unwrap();
    let spec = stokesforge_core::compose::current_plot_spec(&snapshot.tree, graph).unwrap();
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let (a, b) = (
        TextTarget::PanelTitle { panel: 0 },
        TextTarget::PanelTitle { panel: 1 },
    );
    view.select_object_set(
        linked(a),
        &[linked(TextTarget::Title), linked(b)],
        None,
        &spec,
    );
    assert_eq!(view.selected_object_set().len(), 3);
    let start = title_centre(&view, a);
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        start,
        start + Vec2::new(20.0, 10.0),
        PointerButton::Primary,
        false,
        false,
    );
    let events = view.take_events();
    let [GraphEvent::LinkedTextsMoved { anchors, .. }] = events.as_slice() else {
        panic!("one LinkedTextsMoved expected: {events:?}");
    };
    let moved: Vec<_> = anchors.iter().map(|(target, _)| *target).collect();
    assert_eq!(moved, vec![a, b]);
    assert_eq!(view.selected_object_set().len(), 3, "the set stays");
}

/// `has_selection` and `clear_selection` (#791) count and drop every kind of
/// selection, alone or several at once, and leave the tool and the active layer
/// alone. Witness: `clear_selection` clears the lead only.
#[test]
fn clearing_the_selection_drops_every_kind_of_it() {
    use stokesforge_plot::{
        AnnotationSpec, ColorBarSpec, LayerPlacement, SeriesRef, ShapeKind, ShapeRef, ShapeSpec,
        TextTarget,
    };
    use stokesforge_render_egui::{AnnotationRef, GraphTool, ObjectRef, TreeNode};

    let (session, graph) = fixture();
    let snapshot = session.handle().snapshot().unwrap();
    let base = stokesforge_core::compose::current_plot_spec(&snapshot.tree, graph).unwrap();
    let mut panel = base.panels[0].clone();
    panel.title = "Layer".into();
    panel.color_bar = Some(ColorBarSpec::default());
    let mut curve = panel.series[0].clone();
    curve.group = Some(1);
    panel.series = vec![panel.series[0].clone(), curve.clone(), curve];
    panel
        .annotations
        .push(AnnotationSpec::new("Peak", 1.0, 1.0));
    panel.annotations.push(AnnotationSpec::new("Dip", 2.0, 2.0));
    panel
        .shapes
        .push(ShapeSpec::new(ShapeKind::Line, 0.0, 0.0, 1.0, 1.0));
    let mut second = panel.clone();
    second.column = 1;
    let mut spec = PlotSpec::empty("Title").with_panels(panel);
    spec.panels.push(second);
    spec.title_visible = true;
    spec.layer_placement = LayerPlacement::Free;

    let text = |index| ObjectRef::Annotation(AnnotationRef { panel: 0, index });
    let shape = ObjectRef::Shape(ShapeRef { panel: 0, index: 0 });
    let legend = ObjectRef::Text(TextTarget::Legend { panel: 0 });
    let title = ObjectRef::Text(TextTarget::Title);
    let curves = [SeriesRef::new(0, 0), SeriesRef::new(0, 1)];
    type Select<'a> = Box<dyn Fn(&mut GraphView) + 'a>;
    let spec = &spec;
    let object = |lead: ObjectRef, others: Vec<ObjectRef>| -> Select<'_> {
        Box::new(move |view| view.select_object_set(lead, &others, None, spec))
    };
    let cases: Vec<(&str, Select<'_>)> = vec![
        ("curve", object(ObjectRef::Series(curves[0]), vec![])),
        (
            "curves",
            object(
                ObjectRef::Series(curves[0]),
                vec![ObjectRef::Series(curves[1])],
            ),
        ),
        (
            "group",
            object(
                ObjectRef::Group(stokesforge_plot::SeriesGroupRef::new(0, 1)),
                vec![],
            ),
        ),
        ("text", object(text(0), vec![])),
        ("shape", object(shape, vec![])),
        ("texts and shape", object(text(0), vec![text(1), shape])),
        ("title", object(title, vec![])),
        ("legend", object(legend, vec![])),
        (
            "colour bar",
            object(ObjectRef::Text(TextTarget::ColorBar { panel: 0 }), vec![]),
        ),
        ("linked texts", object(title, vec![legend])),
        (
            "other layers",
            Box::new(move |view| view.toggle_extra_layer(1, spec)),
        ),
        (
            "tree node",
            Box::new(|view| view.choose_tree_node(Some(TreeNode::Axes(0)))),
        ),
    ];
    for (name, select) in cases {
        let mut view = GraphView::new();
        assert!(!view.has_selection(spec), "{name}: a new view");
        select(&mut view);
        assert!(view.has_selection(spec), "{name}: selected");
        view.set_tool(GraphTool::ZoomBox);
        let layer = view.active_panel(spec);
        view.clear_selection();
        assert!(!view.has_selection(spec), "{name}: cleared");
        assert_eq!(view.selected_object(), None, "{name}");
        assert!(view.selected_object_set().is_empty(), "{name}");
        assert_eq!(view.selected_anchor(), None, "{name}");
        assert_eq!(view.tool(), GraphTool::ZoomBox, "{name}: the tool stays");
        assert_eq!(view.active_panel(spec), layer, "{name}: the layer stays");
    }
    session.shutdown().unwrap();
}

/// A text and a line fixed to the plot frame (#775), near its top left corner.
fn fixed_objects() -> (Session, NodeId) {
    use stokesforge_plot::{AnnotationSpec, LegendPosition, ShapeKind, ShapeSpec};
    let (session, graph) = fixture();
    let snapshot = session.handle().snapshot().expect("snapshot");
    let mut spec =
        stokesforge_core::compose::current_plot_spec(&snapshot.tree, graph).expect("spec");
    let panel = spec.panels.get_mut(0).expect("layer");
    let mut line = ShapeSpec::new(ShapeKind::Line, 30.0, 30.0, 110.0, 30.0);
    line.frame_corner = Some(LegendPosition::TopLeft);
    panel.shapes = vec![line];
    let mut text = AnnotationSpec::new("fixed", 70.0, 70.0);
    text.frame_corner = Some(LegendPosition::TopLeft);
    panel.annotations = vec![text];
    session
        .handle()
        .execute(stokesforge_commands::Command::SetPlotSpec { graph, spec })
        .expect("executed");
    (session, graph)
}

/// A dragged fixed object lands under the pointer and is then counted from
/// the corner it is nearest to, for a shape and for a text. Witnesses: the
/// corner kept; the drag read as data.
#[test]
fn dragging_a_fixed_object_moves_it_and_chooses_its_corner_again() {
    use stokesforge_plot::{AnnotationRef, LegendPosition, ShapeRef};
    use stokesforge_render_egui::GraphEvent;
    let (session, graph) = fixed_objects();
    let snapshot = session.handle().snapshot().expect("snapshot");
    let context = new_context();
    let mut view = GraphView::new();
    paint_frame(&context, &mut view, &snapshot, graph, vec![]);
    let plot = view.plot_rect_screen(0).expect("plot area");
    let scale = view.display_scale().expect("scale");
    let origin = view.display_rect().expect("figure").min;
    let on_screen = |p: (f64, f64)| origin + egui::vec2(p.0 as f32, p.1 as f32) * scale;
    let shape = ShapeRef { panel: 0, index: 0 };
    let text = AnnotationRef { panel: 0, index: 0 };
    let line_ends = |view: &GraphView| {
        let drawn = view.drawn_shape(shape).expect("drawn");
        [on_screen(drawn.p1), on_screen(drawn.p2)]
    };
    let text_centre = |view: &GraphView| view.annotation_screen_box(text).expect("drawn").0;

    let before = line_ends(&view);
    let start = before[0] + (before[1] - before[0]) * 0.5;
    let end = plot.max - egui::vec2(100.0, 100.0);
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        start,
        end,
        PointerButton::Primary,
        false,
        false,
    );
    let events = view.take_events();
    let [GraphEvent::ShapeChanged { shape: moved, .. }] = events.as_slice() else {
        panic!("one ShapeChanged expected: {events:?}");
    };
    assert_eq!(moved.frame_corner, Some(LegendPosition::BottomRight));
    let after = line_ends(&view);
    for (now, was) in after.iter().zip(before) {
        assert!(
            (*now - (was + (end - start))).length() <= 2.0,
            "{after:?} against {before:?}"
        );
    }

    let before = text_centre(&view);
    let end = egui::pos2(plot.max.x - 100.0, plot.min.y + 60.0);
    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        before,
        end,
        PointerButton::Primary,
        false,
        false,
    );
    let events = view.take_events();
    let [GraphEvent::AnnotationMoved { annotation, .. }] = events.as_slice() else {
        panic!("one AnnotationMoved expected: {events:?}");
    };
    assert_eq!(annotation.frame_corner, Some(LegendPosition::TopRight));
    assert!(
        (text_centre(&view) - end).length() <= 2.0,
        "{:?} against {end:?}",
        text_centre(&view)
    );
}

/// #775: a legend of the whole figure lying over a cell in front of its own is
/// dragged and double-clicked like anywhere else. Witness: the whole-figure
/// pass of the hit test removed.
#[test]
fn the_legend_of_the_whole_figure_over_a_front_cell_is_dragged_and_edited() {
    use stokesforge_plot::{FreeFrame, LayerPlacement, SeriesRef, TextTarget};
    use stokesforge_render_egui::{GraphEvent, PlotComponent};

    let mut project = Project::new("Navigation").unwrap();
    let root = project.root();
    let book = project.add_empty_workbook(root, None).unwrap();
    let sheet = project.add_worksheet(book, None).unwrap();
    let values = numeric(&[0.0, 1.0, 2.0]);
    let x = project
        .add_column(sheet, None, Some("X"), values.clone())
        .unwrap();
    let y = project.add_column(sheet, None, Some("Y"), values).unwrap();
    let series = SeriesSpec::new_xy(x, y);
    let frame = |left, top, width, height, stack| {
        Some(FreeFrame {
            left,
            top,
            width,
            height,
            stack,
        })
    };
    let mut below = PanelSpec::at(0, 0);
    below.series = vec![series];
    below.free_frame = frame(100.0, 50.0, 300.0, 200.0, 0);
    let mut front = PanelSpec::at(0, 1);
    front.free_frame = frame(250.0, 40.0, 200.0, 150.0, 1);
    let mut spec = PlotSpec::empty("Navigation").with_panels(below);
    spec.panels.push(front);
    spec.layer_placement = LayerPlacement::Free;
    spec.set_legend_whole_figure(0, true);
    let graph = project.add_graph(root, None, spec).unwrap();
    let session = Session::spawn(project, None).unwrap();
    let snapshot = session.handle().snapshot().unwrap();

    let context = new_context();
    let mut view = GraphView::new();
    let frames = |view: &mut GraphView, events| {
        paint_frame(&context, view, &snapshot, graph, events);
    };
    frames(&mut view, vec![]);
    let curve = SeriesRef::new(0, 0);
    let (at, _) = view.legend_entry_screen_box(0, curve).expect("a line");
    assert!(matches!(
        view.component_at(at),
        Some(PlotComponent::LegendEntry { panel: 0, .. })
    ));
    assert_eq!(
        view.text_target_at(at),
        Some(TextTarget::Legend { panel: 0 })
    );

    for _ in 0..2 {
        click(&context, &mut view, &snapshot, graph, at, false);
    }
    assert!(view.take_events().iter().any(|event| matches!(
        event,
        GraphEvent::EditLegendEntry { legend: 0, curve: edited } if *edited == curve
    )));

    drag(
        &context,
        &mut view,
        &snapshot,
        graph,
        at,
        at + Vec2::new(-40.0, 40.0),
        PointerButton::Primary,
        false,
        false,
    );
    assert!(view
        .take_events()
        .iter()
        .any(|event| matches!(event, GraphEvent::LegendMoved { panel: 0, .. })));
    session.shutdown().unwrap();
}
