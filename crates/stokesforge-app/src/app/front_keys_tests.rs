//! Keys read without egui focus go to the content window in front of its
//! viewport only (#727). A workbook behind a graph no longer takes Delete, Esc,
//! Ctrl+A, the arrows, typing, Backspace or a paste aimed at the figure, and a
//! graph behind with a selected curve no longer takes the figure's Delete aimed
//! at the workbook in front. The root is driven through
//! [`Bench`](super::test_support::bench::Bench), like the application: floating
//! windows painted in stack order, no widget with the focus.

use eframe::egui;
use stokesforge_core::NodeId;
use stokesforge_plot::SeriesRef;
use stokesforge_ui_testkit::key;

use super::graph_window::tests::plotted_graph;
use super::tab::Tab;
use super::test_support::bench::{Bench, Pass};
use super::StokesForgeApp;

/// The stack of floating windows, first to last (the last one is in front).
fn bench_with(stack: &[fn(NodeId, NodeId) -> Tab]) -> Bench {
    let (session, graph) = plotted_graph();
    let state =
        stokesforge_app_state::state::AppState::new(session.handle(), String::new()).unwrap();
    let mut app = StokesForgeApp::new(state);
    let book = app.state.books()[0].0;
    for tab in stack {
        app.open_tab(tab(book, graph));
    }
    Bench::from_app(session, app, graph)
}

fn book_tab(book: NodeId, _graph: NodeId) -> Tab {
    Tab::Book(book)
}

fn graph_tab(_book: NodeId, graph: NodeId) -> Tab {
    Tab::Graph(graph)
}

/// A few root passes with no widget focused: everything is painted.
fn settle(bench: &mut Bench) {
    for _ in 0..4 {
        bench.root(Pass::root().focused(true));
    }
}

fn press(bench: &mut Bench, events: Vec<egui::Event>) {
    bench.root(Pass::root().focused(true).events(events));
    settle(bench);
}

fn sheet_and_column(bench: &Bench) -> (NodeId, NodeId) {
    let book = bench.book();
    let sheet = bench.app.state.selected_sheet_in(book).unwrap();
    let column = bench.app.state.tree().children(sheet).unwrap()[0];
    (sheet, column)
}

fn select_cell(bench: &mut Bench, row: usize) {
    let (sheet, column) = sheet_and_column(bench);
    bench.app.state.select_cell(sheet, column, row);
    settle(bench);
}

fn cell(bench: &Bench, row: usize) -> String {
    let (_, column) = sheet_and_column(bench);
    bench.app.state.cell_text(column, row)
}

fn select_curve(bench: &mut Bench) {
    let graph = bench.graph;
    let spec = stokesforge_core::compose::current_plot_spec(bench.app.state.tree(), graph).unwrap();
    bench
        .app
        .graph_views
        .entry(graph)
        .or_default()
        .select_series(Some(SeriesRef::new(0, 0)), &spec);
    settle(bench);
}

fn curves(bench: &Bench) -> usize {
    stokesforge_core::compose::current_plot_spec(bench.app.state.tree(), bench.graph)
        .unwrap()
        .panels
        .iter()
        .map(|panel| panel.series.len())
        .sum()
}

/// A book behind a graph: the curve goes, the cells stay. Witness: drop
/// `|| !front` in `grid_inputs`.
#[test]
fn delete_with_a_graph_in_front_removes_the_curve_and_leaves_the_cells() {
    let mut bench = bench_with(&[book_tab, graph_tab]);
    settle(&mut bench);
    select_cell(&mut bench, 1);
    select_curve(&mut bench);
    let before = cell(&bench, 1);
    assert!(!before.is_empty());
    assert_eq!(curves(&bench), 1);
    press(&mut bench, vec![key(egui::Key::Delete)]);
    assert_eq!(curves(&bench), 0, "the curve of the front graph is removed");
    assert_eq!(cell(&bench, 1), before, "the cells behind are untouched");
    bench.finish();
}

/// The other keys of the grid stay out of a workbook behind a graph. Witness:
/// the same as above.
#[test]
fn the_other_grid_keys_do_nothing_in_a_workbook_behind_a_graph() {
    let mut bench = bench_with(&[book_tab, graph_tab]);
    settle(&mut bench);
    select_cell(&mut bench, 1);
    let (sheet, _) = sheet_and_column(&bench);
    let selection = bench.app.state.selection(sheet).cloned();
    let cells: Vec<String> = (0..3).map(|row| cell(&bench, row)).collect();
    let ctrl_a = egui::Event::Key {
        key: egui::Key::A,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    let events = [
        ("Esc", key(egui::Key::Escape)),
        ("Ctrl+A", ctrl_a),
        ("typing", egui::Event::Text("7".into())),
        ("ArrowDown", key(egui::Key::ArrowDown)),
        ("Backspace", key(egui::Key::Backspace)),
        ("Paste", egui::Event::Paste("5".into())),
    ];
    for (name, event) in events {
        press(&mut bench, vec![event]);
        assert!(bench.app.state.editing().is_none(), "{name} opened an edit");
        assert_eq!(
            bench.app.state.selection(sheet).cloned(),
            selection,
            "{name} moved the selection"
        );
        let now: Vec<String> = (0..3).map(|row| cell(&bench, row)).collect();
        assert_eq!(now, cells, "{name} changed a cell");
    }
    bench.finish();
}

/// A book in front still answers. Witness: pass `front = false` from
/// `show_floating_tab`.
#[test]
fn delete_with_the_book_in_front_clears_the_cell() {
    let mut bench = bench_with(&[graph_tab, book_tab]);
    settle(&mut bench);
    select_cell(&mut bench, 1);
    press(&mut bench, vec![key(egui::Key::Delete)]);
    assert_eq!(cell(&bench, 1), "", "the cell is cleared");
    bench.finish();
}

/// A maximized book still answers. Witness: `show_maximized` passes `false`.
#[test]
fn delete_in_a_maximized_book_clears_the_cell() {
    let mut bench = bench_with(&[book_tab]);
    let book = bench.book();
    bench.app.maximized_tab = Some(Tab::Book(book));
    settle(&mut bench);
    select_cell(&mut bench, 1);
    press(&mut bench, vec![key(egui::Key::Delete)]);
    assert_eq!(cell(&bench, 1), "", "the cell is cleared");
    bench.finish();
}

/// A detached workbook is always in front in its own viewport, even with a
/// graph in front in the root; the root's graph takes its own Delete. Witness:
/// the detached window passes `false`.
#[test]
fn a_detached_book_takes_its_keys_while_the_root_graph_takes_its_own() {
    let mut bench = Bench::with_detached_book();
    bench.app.open_tab(Tab::Graph(bench.graph));
    bench.start_book();
    settle(&mut bench);
    select_cell(&mut bench, 1);
    select_curve(&mut bench);
    let book_window = bench.book_id();
    bench.child_in(
        book_window,
        Pass::child().events(vec![key(egui::Key::Delete)]),
    );
    for _ in 0..2 {
        bench.root(Pass::root().focused(true));
    }
    assert_eq!(
        cell(&bench, 1),
        "",
        "Delete cleared the cell in the book window"
    );
    assert_eq!(curves(&bench), 1, "the root graph did not see that key");
    press(&mut bench, vec![key(egui::Key::Delete)]);
    assert_eq!(curves(&bench), 0, "the root graph takes the next one");
    bench.finish();
}

/// A graph behind a workbook with a selected curve: Delete clears the cells,
/// the curve stays. Witness: remove the graph's front gate.
#[test]
fn delete_with_a_book_in_front_keeps_the_curve_of_the_graph_behind() {
    let mut bench = bench_with(&[graph_tab, book_tab]);
    settle(&mut bench);
    select_curve(&mut bench);
    select_cell(&mut bench, 1);
    assert_eq!(curves(&bench), 1);
    press(&mut bench, vec![key(egui::Key::Delete)]);
    assert_eq!(cell(&bench, 1), "", "the cell of the front book is cleared");
    assert_eq!(curves(&bench), 1, "the curve behind is kept");
    bench.finish();
}

/// A free text selected in a graph behind a workbook in front: Delete clears
/// the cells, the text stays. Witness: drop `!front ||` from the `typing` term
/// of `annotation_interactions`.
#[test]
fn delete_with_a_book_in_front_keeps_the_selected_text_of_the_graph_behind() {
    let mut bench = bench_with(&[graph_tab, book_tab]);
    settle(&mut bench);
    let graph = bench.graph;
    let mut spec =
        stokesforge_core::compose::current_plot_spec(bench.app.state.tree(), graph).unwrap();
    spec.panels
        .get_mut(0)
        .unwrap()
        .annotations
        .push(stokesforge_render_egui::AnnotationSpec::new(
            "Peak", 0.0, 0.0,
        ));
    bench
        .app
        .state
        .dispatch(stokesforge_app_state::state::Action::SetPlotSpec {
            graph,
            spec: spec.clone(),
        });
    settle(&mut bench);
    let spec = stokesforge_core::compose::current_plot_spec(bench.app.state.tree(), graph).unwrap();
    bench
        .app
        .graph_views
        .entry(graph)
        .or_default()
        .select_annotation(
            Some(stokesforge_render_egui::AnnotationRef { panel: 0, index: 0 }),
            &spec,
        );
    select_cell(&mut bench, 1);
    let texts = |bench: &Bench| {
        stokesforge_core::compose::current_plot_spec(bench.app.state.tree(), bench.graph)
            .unwrap()
            .panels[0]
            .annotations
            .len()
    };
    assert_eq!(texts(&bench), 1);
    press(&mut bench, vec![key(egui::Key::Delete)]);
    assert_eq!(cell(&bench, 1), "", "the cell of the front book is cleared");
    assert_eq!(texts(&bench), 1, "the text behind is kept");
    bench.finish();
}
