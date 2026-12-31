//! Esc clears the selection of the figure (#791), one thing per press: it is
//! left to whatever else has a use for it. The gates are tested on
//! [`graph_view_contents`] alone, the windows on
//! [`Bench`](super::test_support::bench::Bench), like the application.

use eframe::egui;
use stokesforge_core::{NodeId, Project};
use stokesforge_plot::{
    PanelSpec, PlotSpec, SeriesSpec, ShapeKind, ShapeRef, ShapeSpec, TextTarget,
};
use stokesforge_render_egui::{AnnotationRef, AnnotationSpec, GraphTool, GraphView, ObjectRef};
use stokesforge_session::{Session, Snapshot};
use stokesforge_ui_testkit::{context, frame_of, key, xy_columns};

use stokesforge_app_state::state::Action;

use super::graph_window::{graph_view_contents, open_shape_properties};
use super::tab::Tab;
use super::test_support::bench::{Bench, Pass};
use super::{page_layout, pick_mode, project_manager};

const SCREEN: egui::Vec2 = egui::vec2(900.0, 700.0);
const LEGEND: TextTarget = TextTarget::Legend { panel: 0 };

/// A graph with a curve (hence a legend), a free text and a shape.
struct Rig {
    session: Session,
    snapshot: Snapshot,
    graph: NodeId,
    ctx: egui::Context,
    view: GraphView,
}

impl Rig {
    fn new() -> Self {
        let mut project = Project::new("Keys").unwrap();
        let root = project.root();
        let (x, y) = xy_columns(&mut project);
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new_xy(x, y));
        panel
            .annotations
            .push(AnnotationSpec::new("Peak", 1.0, 1.0));
        panel
            .shapes
            .push(ShapeSpec::new(ShapeKind::Rectangle, 0.0, 0.0, 1.0, 1.0));
        let graph = project
            .add_graph(root, None, PlotSpec::empty("Keys").with_panels(panel))
            .unwrap();
        let session = Session::spawn(project, None).unwrap();
        let snapshot = session.handle().snapshot().unwrap();
        let mut rig = Self {
            session,
            snapshot,
            graph,
            ctx: context(),
            view: GraphView::new(),
        };
        rig.ctx
            .set_fonts(stokesforge_render_egui::font_definitions());
        for _ in 0..3 {
            rig.pass(Vec::new());
        }
        rig
    }

    fn spec(&self) -> PlotSpec {
        stokesforge_core::compose::current_plot_spec(&self.snapshot.tree, self.graph).unwrap()
    }

    /// One frame, ending like a root pass: the focus and popup marks are noted.
    fn pass(&mut self, events: Vec<egui::Event>) {
        let (view, snapshot, graph) = (&mut self.view, &self.snapshot, self.graph);
        frame_of(&self.ctx, SCREEN, events, |ui| {
            graph_view_contents(ui, view, snapshot, graph, &mut Vec::new());
            page_layout::note_field_focus(ui.ctx());
        });
    }

    fn escape(&mut self) {
        self.pass(vec![key(egui::Key::Escape)]);
    }

    fn select_legend(&mut self) {
        let spec = self.spec();
        self.view.select_text(Some(LEGEND), &spec);
        assert_eq!(self.view.selected_text(), Some(LEGEND));
    }

    fn selected(&self) -> bool {
        self.view.has_selection(&self.spec())
    }

    fn finish(self) {
        self.session.shutdown().unwrap();
    }
}

/// The plain case: the legend goes, and nothing is written. Witness: remove the
/// call of `escape_deselects`.
#[test]
fn escape_deselects_the_legend_without_an_action() {
    let mut rig = Rig::new();
    rig.select_legend();
    let mut actions = Vec::<Action>::new();
    let (view, snapshot, graph) = (&mut rig.view, &rig.snapshot, rig.graph);
    frame_of(&rig.ctx, SCREEN, vec![key(egui::Key::Escape)], |ui| {
        graph_view_contents(ui, view, snapshot, graph, &mut actions);
    });
    assert!(!rig.selected());
    assert!(actions.is_empty(), "{actions:?}");
    rig.finish();
}

/// Several objects at once go in one press, and the tool stays. Witnesses: clear
/// the lead only; deselect with `select_annotation(None)`.
#[test]
fn escape_clears_a_set_and_keeps_the_tool() {
    let mut rig = Rig::new();
    let spec = rig.spec();
    rig.view.select_object_set(
        ObjectRef::Annotation(AnnotationRef { panel: 0, index: 0 }),
        &[ObjectRef::Shape(ShapeRef { panel: 0, index: 0 })],
        None,
        &spec,
    );
    assert_eq!(rig.view.selected_object_set().len(), 2);
    rig.view.set_tool(GraphTool::ZoomBox);
    rig.escape();
    assert!(!rig.selected());
    assert_eq!(rig.view.tool(), GraphTool::ZoomBox);
    rig.finish();
}

/// Each owner of the key keeps it, and the selection stays. Witness: drop the
/// gate named by the case.
#[test]
fn escape_leaves_the_selection_to_the_other_owners_of_the_key() {
    type Setup = fn(&mut Rig);
    let cases: [(&str, Setup); 4] = [
        ("field_had_focus", |rig| {
            page_layout::set_field_had_focus(&rig.ctx, true)
        }),
        ("pick_mode", |rig| pick_mode::publish_for_test(&rig.ctx)),
        ("layout_mode", |rig| rig.view.set_layout_mode(true)),
        ("project_manager", |rig| {
            project_manager::set_focus_for_test(&rig.ctx, true)
        }),
    ];
    for (name, setup) in cases {
        let mut rig = Rig::new();
        rig.select_legend();
        setup(&mut rig);
        rig.escape();
        assert!(rig.selected(), "{name}");
        rig.finish();
    }
}

/// A press in progress keeps what it holds. Witness: drop `any_down`.
#[test]
fn escape_during_a_press_keeps_the_selection() {
    let mut rig = Rig::new();
    let at = egui::pos2(5.0, 5.0);
    rig.pass(vec![egui::Event::PointerMoved(at)]);
    rig.pass(vec![egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }]);
    rig.select_legend();
    rig.escape();
    assert!(rig.selected());
    rig.finish();
}

/// The Esc that closes the context menu only closes it. Witness: drop
/// `popup_was_open`.
#[test]
fn escape_closes_an_open_menu_and_keeps_the_selection() {
    let mut rig = Rig::new();
    let at = egui::pos2(450.0, 300.0);
    rig.pass(vec![egui::Event::PointerMoved(at)]);
    for pressed in [true, false] {
        rig.pass(vec![egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]);
    }
    rig.pass(Vec::new());
    assert!(
        egui::Popup::is_any_open(&rig.ctx),
        "witness: the menu is open"
    );
    rig.select_legend();
    rig.escape();
    assert!(!egui::Popup::is_any_open(&rig.ctx), "the menu closed");
    assert!(rig.selected(), "that press was the menu's");
    rig.escape();
    assert!(!rig.selected(), "the next one deselects");
    rig.finish();
}

/// The Esc that closes the Properties window of a shape does nothing else.
/// Witness: drop `modal_shown`.
#[test]
fn escape_closes_the_properties_window_and_keeps_the_selection() {
    let mut rig = Rig::new();
    let spec = rig.spec();
    let shape = ShapeRef { panel: 0, index: 0 };
    open_shape_properties(&rig.ctx, &mut rig.view, &spec, shape);
    for _ in 0..3 {
        rig.pass(Vec::new());
    }
    // Twice: the first may only give a field of the window back.
    rig.escape();
    assert_eq!(rig.view.selected_shape(), Some(shape));
    rig.escape();
    assert_eq!(rig.view.selected_shape(), Some(shape));
    for _ in 0..3 {
        rig.pass(Vec::new());
    }
    rig.escape();
    assert_eq!(rig.view.selected_shape(), None, "once the window is gone");
    rig.finish();
}

fn floating_bench() -> Bench {
    let mut bench = Bench::floating_graph();
    bench.app.open_tab(Tab::Graph(bench.graph));
    for _ in 0..4 {
        bench.root(Pass::root().focused(true));
    }
    bench
}

fn press(bench: &mut Bench, key_code: egui::Key) {
    bench.root(Pass::root().focused(true).events(vec![key(key_code)]));
    for _ in 0..3 {
        bench.root(Pass::root().focused(true));
    }
}

fn select_curve(view: &mut GraphView, bench_spec: &PlotSpec) {
    view.select_series(Some(stokesforge_plot::SeriesRef::new(0, 0)), bench_spec);
}

fn bench_spec(bench: &Bench) -> PlotSpec {
    stokesforge_core::compose::current_plot_spec(bench.app.state.tree(), bench.graph).unwrap()
}

/// A window behind takes no key (#727). Witness: drop `!front`.
#[test]
fn escape_does_nothing_to_a_graph_behind_a_workbook() {
    let mut bench = floating_bench();
    let book = Tab::Book(bench.app.state.books()[0].0);
    bench.app.open_tab(book);
    let spec = bench_spec(&bench);
    let graph = bench.graph;
    select_curve(bench.app.graph_views.entry(graph).or_default(), &spec);
    press(&mut bench, egui::Key::Escape);
    assert!(bench.app.graph_views[&graph].selected_series().is_some());
    bench.app.open_tab(Tab::Graph(graph));
    press(&mut bench, egui::Key::Escape);
    assert_eq!(bench.app.graph_views[&graph].selected_series(), None);
    bench.finish();
}

/// The Esc that closes the name editor (F2) of a curve keeps the curve
/// selected; the next one deselects. Witness: drop `field_had_focus` and
/// `keyboard_focus_outside_grid`.
#[test]
fn escape_closes_the_editor_first_then_deselects() {
    let mut bench = floating_bench();
    let spec = bench_spec(&bench);
    let graph = bench.graph;
    select_curve(bench.app.graph_views.entry(graph).or_default(), &spec);
    press(&mut bench, egui::Key::F2);
    let editing = |bench: &Bench| {
        super::graph_text_edit::text_editor(&bench.ctx, &bench.app.graph_views[&graph]).is_some()
    };
    assert!(editing(&bench), "witness: the editor is open");
    press(&mut bench, egui::Key::Escape);
    assert!(!editing(&bench), "the editor closed");
    assert!(bench.app.graph_views[&graph].selected_series().is_some());
    press(&mut bench, egui::Key::Escape);
    assert_eq!(bench.app.graph_views[&graph].selected_series(), None);
    bench.finish();
}

/// A detached graph is in front in its own window; the root's Esc does not
/// reach it. Witness: `front = false` from `paint_detached_graph`.
#[test]
fn escape_deselects_in_the_detached_window_that_reads_it() {
    let mut bench = Bench::new();
    bench.start();
    let spec = bench_spec(&bench);
    let graph = bench.graph;
    select_curve(
        &mut bench.app.detached_graphs.get_mut(&graph).unwrap().view,
        &spec,
    );
    let curve = |bench: &Bench| bench.app.detached_graphs[&graph].view.selected_series();
    bench.root(
        Pass::root()
            .focused(true)
            .events(vec![key(egui::Key::Escape)]),
    );
    assert!(curve(&bench).is_some(), "another viewport");
    bench.child(Pass::child().events(vec![key(egui::Key::Escape)]));
    assert_eq!(curve(&bench), None);
    bench.finish();
}
