//! Window contents shared between the floating window and the detached
//! window (pitfall 6 of #115): [`tab_contents`] dispatches on the kind of
//! tab; [`note_contents`] and [`matrix_contents`] depend only on
//! `(ui, state, actions)`, never on a field of `StokesForgeApp` — the
//! `show_viewport_deferred` closure is `'static + Send + Sync`.
//!
//! Moved out of `app.rs` as is (#121).

use std::collections::HashMap;

use eframe::egui;
use stokesforge_core::{NodeId, Tree};
use stokesforge_render_egui::GraphView;

use stokesforge_app_state::state::{Action, AppState};
use stokesforge_app_state::tr;

use super::graph_window::graph_drop_target;
use super::settings_contents::settings_contents;
use super::tab::Tab;
use super::workbook::book_contents;
use stokesforge_widgets::theme;

/// Paints the contents of tab `tab`, whatever its origin — the floating
/// windows loop and the maximize area
/// ([`StokesForgeApp::ui`](eframe::App::ui)) both call it: **one** function
/// that knows how to paint a tab, never two implementations to keep in
/// sync. Takes no `&egui::Context` any more since the script console (the
/// only kind that ever needed one, for its `request_repaint`) became a
/// fixed panel — see [`StokesForgeApp::script_panel`](crate::app::StokesForgeApp::script_panel).
pub(super) fn tab_contents(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    graph_views: &mut HashMap<NodeId, GraphView>,
    tab: Tab,
) {
    match tab {
        Tab::Book(id) => book_contents(ui, state, actions, id),
        Tab::Graph(id) => graph_drop_target(ui, state, actions, graph_views, id),
        Tab::Matrix(id) => matrix_contents(ui, state.tree(), id),
        Tab::Note(id) => note_contents(ui, state, actions, id),
        Tab::ScriptSettings(id) => settings_contents(ui, state, id),
    }
}

/// Contents of a [`Tab::Matrix`] — **documented placeholder**. Matrix
/// editing is explicitly out of scope for this task
/// (`docs/application/managers.md`): the window opens and takes focus
/// exactly like the three other kinds, but shows only a message instead of
/// an editor. `stokesforge-core::NodeKind::Matrix` has no content today
/// (just window metadata) — so there is literally nothing else to show
/// until this kind has values.
///
/// One implementation for the floating window and the detached window: it
/// reads only the tree, which both have at hand (`state.tree()` on one
/// side, the viewport snapshot on the other).
pub(super) fn matrix_contents(ui: &mut egui::Ui, _tree: &Tree, _matrix: NodeId) {
    ui.centered_and_justified(|ui| {
        ui.weak(tr!("matrix-unavailable"));
    });
}

/// Contents of a [`Tab::Note`]: a multi-line editor, on the same deferred
/// input principle as `cell_widget` (`grid.rs`) — the buffer
/// ([`stokesforge_app_state::state::
/// NoteEdit`]) reaches the model only on focus loss, never on each
/// keystroke (otherwise the history would count one entry per character).
/// Escape abandons the input without writing anything, as for a cell.
/// The text scrolls vertically under the fixed heading (long lines wrap), and a
/// press on the scroll bar keeps the edit open.
pub(super) fn note_contents(
    ui: &mut egui::Ui,
    state: &mut AppState,
    _actions: &mut Vec<Action>,
    note: NodeId,
) {
    let Some(current_name) = state.tree().node(note).map(|node| node.name().to_string()) else {
        ui.centered_and_justified(|ui| {
            ui.weak(tr!("note-deleted"));
        });
        return;
    };
    ui.heading(current_name);
    ui.separator();

    let editing_here = state.note_editing().is_some_and(|edit| edit.note == note);
    let mut buffer = if editing_here {
        state
            .note_editing()
            .map(|edit| edit.buffer.clone())
            .unwrap_or_default()
    } else {
        state.note_text(note).unwrap_or_default()
    };

    // The text scrolls under the fixed heading; long lines wrap at the window
    // width, so there is only a vertical bar. The editor is at least as tall
    // as the viewport: a click in the blank area under a short text lands in
    // it and puts the caret at the end. The offset is kept per note by the
    // scroll area (two open notes do not share it) and not at reopen.
    let outer = ui.available_rect_before_wrap();
    let scrolled = theme::page_scroll_area()
        .id_salt(("stokesforge_note_text", note))
        .auto_shrink([false, false])
        .show_viewport(ui, |ui, viewport| {
            multiline_edit_in_scroll_area(
                ui,
                egui::TextEdit::multiline(&mut buffer)
                    .desired_width(f32::INFINITY)
                    // Less the area's bottom margin, else a short note would
                    // always overflow by that margin and show a bar.
                    .min_size(egui::vec2(
                        viewport.width(),
                        (viewport.height() - theme::SPACE_SECTION).max(0.0),
                    )),
            )
        });
    let response = scrolled.inner.clone();

    if response.gained_focus() && !editing_here {
        state.begin_note_edit(note);
    }
    if state.note_editing().is_some_and(|edit| edit.note == note) {
        if let Some(edit) = state.note_editing_mut() {
            edit.buffer = buffer;
        }
    }

    if response.lost_focus() {
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            state.cancel_note_edit();
        } else if keeps_edit_on_scroll_bar_press(ui, &scrolled, outer, response.id) {
            // The press was on the scroll bar: the edit goes on.
        } else {
            // Through the state, not an action: a blocking dialog that took the
            // focus empties the actions of the frame (#465, T1).
            if state.note_editing().is_some_and(|edit| edit.note == note) {
                state.commit_note_edit();
            }
        }
    }
}

/// Adds a multi-line text edit that sits in a scroll area, and keeps the view
/// on its caret: when the caret is out of view and the user types or moves it,
/// the view scrolls the least it can (a caret below ends on the bottom edge, a
/// caret above on the top edge, a visible caret changes nothing). Shared by
/// the note and Script Settings; pair it with [`keeps_edit_on_scroll_bar_press`].
///
/// Why the animation is off: egui follows the caret with `scroll_to_rect`,
/// which by default glides to its target over a few frames. A second key
/// pressed during the glide re-aims the glide from the half-way offset, and
/// the view overshoots (measured in the real application at the trial of
/// #675: two characters typed 40 ms apart put the caret 87 px short of the
/// edge instead of on it; a longer word ends near the centre). Without the
/// animation, each key's move is final and the minimum.
pub(super) fn multiline_edit_in_scroll_area(
    ui: &mut egui::Ui,
    edit: egui::TextEdit<'_>,
) -> egui::Response {
    ui.scope(|ui| {
        ui.style_mut().scroll_animation = egui::style::ScrollAnimation::none();
        ui.add(edit)
    })
    .inner
}

/// Keeps a text edit open when the pointer works the scroll bar of the
/// scroll area that holds it, and tells whether it did.
///
/// Why: egui drops the focus of a text field on any press or click that does
/// not hover the field, and the scroll bar is not the field. Without this,
/// grabbing the bar while typing would end the edit (a commit, one history
/// entry) and the user would have to click in the text again before typing on.
/// Here the focus goes back to the field (`text_id`); its cursor and the draft
/// buffer are untouched, and nothing is committed.
///
/// Call it only when the field has just lost focus. `outer` is the room of the
/// scroll area before it was shown. The bar is the strip between the content
/// viewport and the right edge of `outer`, and exists only when the content
/// overflows. A key (Escape, Tab) never counts: the pointer must be down or
/// just released. Shared by the note and Script Settings.
pub(super) fn keeps_edit_on_scroll_bar_press<R>(
    ui: &egui::Ui,
    scrolled: &egui::scroll_area::ScrollAreaOutput<R>,
    outer: egui::Rect,
    text_id: egui::Id,
) -> bool {
    let overflows = scrolled.content_size.y > scrolled.inner_rect.height() + 0.5;
    // A window wider than the area that shows it is clipped, and egui then
    // draws the bar against the clip's right edge, not the window's: the strip
    // keeps its width and slides back inside the clip (seen in the real
    // application at the trial of #675: the strip was 17 px beyond the bar).
    let width = outer.right() - scrolled.inner_rect.right();
    let clip_right = ui.clip_rect().right();
    let bar = egui::Rect::from_min_max(
        egui::pos2(
            scrolled.inner_rect.right().min(clip_right - width),
            outer.top(),
        ),
        egui::pos2(outer.right().min(clip_right), outer.bottom()),
    );
    let on_bar = ui.input(|input| {
        (input.pointer.any_down() || input.pointer.any_released())
            && input
                .pointer
                .latest_pos()
                .is_some_and(|pos| bar.contains(pos))
    });
    if overflows && on_bar {
        ui.memory_mut(|memory| memory.request_focus(text_id));
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::caret_row;
    use super::*;
    use std::cell::RefCell;
    use stokesforge_ui_testkit::painted;

    use stokesforge_core::Project;
    use stokesforge_session::Session;

    use super::super::project_manager::tests::find_text_center;

    /// A note "Log" with the text "Début" and a matrix.
    fn project() -> (Session, AppState, NodeId, NodeId) {
        project_with("Début")
    }

    /// The same project, with a note holding `text`.
    fn project_with(text: &str) -> (Session, AppState, NodeId, NodeId) {
        let mut project = Project::new("Contents").unwrap();
        let root = project.root();
        let note = project.add_note(root, Some("Log"), text).unwrap();
        let matrix = project.add_matrix(root, Some("Map")).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        (session, state, note, matrix)
    }

    /// A frame of `tab` on an 800 × 800 screen.
    fn paint(
        context: &egui::Context,
        state: &mut AppState,
        actions: &mut Vec<Action>,
        tab: Tab,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        paint_on(
            context,
            state,
            actions,
            tab,
            events,
            egui::vec2(800.0, 800.0),
        )
    }

    /// A frame of `tab` on a screen of `size`.
    fn paint_on(
        context: &egui::Context,
        state: &mut AppState,
        actions: &mut Vec<Action>,
        tab: Tab,
        events: Vec<egui::Event>,
        size: egui::Vec2,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        let mut graph_views = HashMap::new();
        let mut output = context.run_ui(input, |ui| {
            tab_contents(ui, state, actions, &mut graph_views, tab);
        });
        output.textures_delta.clear();
        output
    }

    /// `tab_contents` dispatches on the kind of tab: a note shows its name
    /// and its text, a matrix its placeholder message, and a vanished note
    /// says so instead of panicking.
    #[test]
    fn each_tab_paints_its_contents_and_a_vanished_note_says_so() {
        let (_session, mut state, note, matrix) = project();
        let context = egui::Context::default();
        let mut actions = Vec::new();
        let output = paint(
            &context,
            &mut state,
            &mut actions,
            Tab::Note(note),
            Vec::new(),
        );
        assert!(painted(&output, "Log") && painted(&output, "Début"));
        assert!(!painted(&output, &tr!("matrix-unavailable")));

        let output = paint(
            &context,
            &mut state,
            &mut actions,
            Tab::Matrix(matrix),
            Vec::new(),
        );
        assert!(painted(&output, &tr!("matrix-unavailable")));
        assert!(!painted(&output, "Log"));

        let gone = NodeId::from_raw(9999);
        let output = paint(
            &context,
            &mut state,
            &mut actions,
            Tab::Note(gone),
            Vec::new(),
        );
        assert!(painted(&output, &tr!("note-deleted")));
        assert!(actions.is_empty(), "painting writes nothing");
    }

    fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Deferred input of a note: typing does not reach the model, losing
    /// focus commits in **one** action, Escape abandons without writing
    /// anything — like a cell.
    #[test]
    fn the_note_writes_the_model_only_on_focus_loss_and_escape_abandons() {
        let (_session, state, note, _) = project();
        let state = RefCell::new(state);
        let actions = RefCell::new(Vec::new());
        let context = egui::Context::default();
        let image = |events| {
            paint(
                &context,
                &mut state.borrow_mut(),
                &mut actions.borrow_mut(),
                Tab::Note(note),
                events,
            )
        };
        let first = image(Vec::new());
        // To the right of the text, on its line: the cursor lands at the end of the text.
        let at = find_text_center(&first.shapes, "Début") + egui::vec2(200.0, 0.0);
        // On the heading: the text area now fills the window.
        let outside = find_text_center(&first.shapes, "Log");
        let edit = |text: &str| {
            image(vec![egui::Event::PointerMoved(at), pointer(at, true)]);
            image(vec![pointer(at, false)]);
            image(vec![egui::Event::Text(text.to_owned())]);
        };

        edit(" suite");
        assert!(
            actions.borrow().is_empty(),
            "typing does not write the model"
        );
        assert_eq!(
            state
                .borrow()
                .note_editing()
                .map(|edit| edit.buffer.clone()),
            Some("Début suite".to_owned())
        );
        image(vec![
            egui::Event::PointerMoved(outside),
            pointer(outside, true),
        ]);
        image(vec![pointer(outside, false)]);
        assert!(
            actions.borrow().is_empty(),
            "focus loss commits through the state, not an action"
        );
        assert_eq!(
            state.borrow().note_text(note),
            Some("Début suite".to_owned()),
            "focus loss commits"
        );
        assert!(state.borrow().note_editing().is_none());

        actions.borrow_mut().clear();
        edit(" dropped");
        image(vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert!(actions.borrow().is_empty(), "Escape writes nothing");
        assert!(
            state.borrow().note_editing().is_none(),
            "Escape abandons the input"
        );
    }

    const SMALL: egui::Vec2 = egui::vec2(400.0, 300.0);

    fn many_lines() -> String {
        (0..200)
            .map(|n| format!("line {n}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// A bench: a note on a `SMALL` screen, frame by frame.
    struct Bench {
        context: egui::Context,
        state: RefCell<AppState>,
        actions: RefCell<Vec<Action>>,
        note: NodeId,
        size: egui::Vec2,
        scroll_id: std::cell::Cell<Option<egui::Id>>,
        _session: Session,
    }

    impl Bench {
        fn new(text: &str, size: egui::Vec2) -> Self {
            let (session, state, note, _) = project_with(text);
            let bench = Self {
                context: stokesforge_ui_testkit::context(),
                state: RefCell::new(state),
                actions: RefCell::new(Vec::new()),
                note,
                size,
                scroll_id: std::cell::Cell::new(None),
                _session: session,
            };
            bench.image(Vec::new());
            bench
        }

        fn image(&self, events: Vec<egui::Event>) -> egui::FullOutput {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
                events,
                ..Default::default()
            };
            let mut graph_views = HashMap::new();
            let mut output = self.context.run_ui(input, |ui| {
                // The scroll area derives its id from this `Ui`.
                self.scroll_id
                    .set(Some(ui.make_persistent_id(egui::IdSalt::new((
                        "stokesforge_note_text",
                        self.note,
                    )))));
                tab_contents(
                    ui,
                    &mut self.state.borrow_mut(),
                    &mut self.actions.borrow_mut(),
                    &mut graph_views,
                    Tab::Note(self.note),
                );
            });
            output.textures_delta.clear();
            output
        }

        fn offset(&self) -> egui::Vec2 {
            egui::scroll_area::State::load(&self.context, self.scroll_id.get().unwrap())
                .map(|state| state.offset)
                .unwrap_or_default()
        }

        fn wheel(&self, at: egui::Pos2, dy: f32) {
            self.image(vec![
                egui::Event::PointerMoved(at),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, dy),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
            // egui spreads a wheel move over a few frames.
            for _ in 0..40 {
                self.image(Vec::new());
            }
        }

        fn click(&self, at: egui::Pos2) {
            self.image(vec![egui::Event::PointerMoved(at), pointer(at, true)]);
            self.image(vec![pointer(at, false)]);
        }

        fn type_text(&self, text: &str) {
            self.image(vec![egui::Event::Text(text.to_owned())]);
        }

        fn buffer(&self) -> Option<String> {
            self.state
                .borrow()
                .note_editing()
                .map(|edit| edit.buffer.clone())
        }
    }

    /// The text of a painted galley containing `needle`: its top and bottom.
    fn galley_span(output: &egui::FullOutput, needle: &str) -> (f32, f32) {
        output
            .shapes
            .iter()
            .find_map(|painted| match &painted.shape {
                egui::Shape::Text(shape) if shape.galley.job.text.contains(needle) => Some((
                    shape.pos.y + shape.galley.rect.min.y,
                    shape.pos.y + shape.galley.rect.max.y,
                )),
                _ => None,
            })
            .expect("the text is painted")
    }

    /// The wheel scrolls a long note, down to its last line, inside the screen.
    #[test]
    fn the_wheel_scrolls_a_long_note_to_its_last_line() {
        let bench = Bench::new(&many_lines(), SMALL);
        assert_eq!(bench.offset().y, 0.0);
        let over = egui::pos2(100.0, 150.0);
        bench.wheel(over, -200.0);
        assert!(bench.offset().y > 0.0, "{:?}", bench.offset());
        bench.wheel(over, -100_000.0);
        let output = bench.image(Vec::new());
        let (_, bottom) = galley_span(&output, "line 199");
        assert!(
            bottom <= SMALL.y + 0.5,
            "the last line is reached inside the screen: {bottom}"
        );
    }

    /// The heading stays where it is while the text scrolls.
    #[test]
    fn the_heading_does_not_scroll() {
        let bench = Bench::new(&many_lines(), SMALL);
        let before = find_text_center(&bench.image(Vec::new()).shapes, "Log");
        bench.wheel(egui::pos2(100.0, 150.0), -300.0);
        assert!(bench.offset().y > 0.0);
        let after = find_text_center(&bench.image(Vec::new()).shapes, "Log");
        assert_eq!(before, after);
    }

    /// The wheel alone never starts an edit.
    #[test]
    fn the_wheel_does_not_start_an_edit() {
        let bench = Bench::new(&many_lines(), SMALL);
        bench.wheel(egui::pos2(100.0, 150.0), -300.0);
        assert!(bench.offset().y > 0.0);
        assert!(bench.state.borrow().note_editing().is_none());
    }

    /// Scrolling while typing keeps the draft: nothing is committed.
    #[test]
    fn scrolling_while_editing_keeps_the_draft_uncommitted() {
        let mut text = many_lines();
        text.push_str(" Début");
        let bench = Bench::new(&text, SMALL);
        let at = egui::pos2(100.0, 100.0);
        bench.click(at);
        bench.type_text(" suite");
        let draft = bench.buffer().expect("editing");
        assert!(draft.contains(" suite"));
        bench.wheel(at, -300.0);
        assert!(bench.offset().y > 0.0);
        assert_eq!(bench.buffer(), Some(draft));
        assert_eq!(bench.state.borrow().note_text(bench.note), Some(text));
        assert!(bench.actions.borrow().is_empty());
    }

    /// A long line wraps at the window width: no horizontal scroll.
    #[test]
    fn a_long_line_wraps_at_the_window_width() {
        let text = "word ".repeat(60);
        let bench = Bench::new(&text, SMALL);
        let output = bench.image(Vec::new());
        let galley = output
            .shapes
            .iter()
            .find_map(|painted| match &painted.shape {
                egui::Shape::Text(shape) if shape.galley.job.text.contains("word word") => {
                    Some(shape.galley.clone())
                }
                _ => None,
            })
            .expect("the note text");
        assert!(galley.rows.len() > 1, "{} rows", galley.rows.len());
        assert!(galley.rect.width() <= SMALL.x, "{}", galley.rect.width());
        bench.wheel(egui::pos2(100.0, 150.0), -300.0);
        assert_eq!(bench.offset().x, 0.0);
    }

    /// A short note does not overflow its window, even by the scroll area's
    /// bottom margin: nothing scrolls, so no bar is shown.
    #[test]
    fn a_short_note_has_nothing_to_scroll() {
        let bench = Bench::new("Début", SMALL);
        bench.wheel(egui::pos2(100.0, 150.0), -200.0);
        assert_eq!(bench.offset().y, 0.0, "{:?}", bench.offset());
    }

    /// A click in the blank area under a short text edits it, caret at the end.
    #[test]
    fn a_click_under_a_short_text_puts_the_caret_at_its_end() {
        let bench = Bench::new("Début", egui::vec2(400.0, 800.0));
        bench.click(egui::pos2(100.0, 700.0));
        assert_eq!(bench.buffer(), Some("Début".to_owned()), "the edit began");
        bench.type_text("!");
        assert_eq!(bench.buffer(), Some("Début!".to_owned()));
    }

    /// Pressing and dragging the scroll bar while typing keeps the edit open:
    /// the text scrolls, the caret and the draft stay, nothing is committed,
    /// and typing goes on without a new click.
    #[test]
    fn a_press_on_the_scroll_bar_keeps_the_edit_open() {
        let text = many_lines();
        let bench = Bench::new(&text, SMALL);
        bench.click(egui::pos2(100.0, 100.0));
        bench.type_text("X");
        let draft = bench.buffer().expect("editing");
        let bar = egui::pos2(SMALL.x - 3.0, 90.0);
        bench.image(vec![egui::Event::PointerMoved(bar), pointer(bar, true)]);
        bench.image(vec![pointer(bar, false)]);
        let down = egui::pos2(SMALL.x - 3.0, 280.0);
        // A plain click on the bar (a press and a release, no drag).
        bench.image(vec![egui::Event::PointerMoved(down), pointer(down, true)]);
        bench.image(vec![pointer(down, false)]);
        assert_eq!(bench.buffer(), Some(draft.clone()), "a click on the bar");
        bench.image(vec![egui::Event::PointerMoved(bar), pointer(bar, true)]);
        let dragged = egui::pos2(SMALL.x - 3.0, 250.0);
        bench.image(vec![egui::Event::PointerMoved(dragged)]);
        bench.image(vec![pointer(dragged, false)]);
        bench.image(Vec::new());
        assert!(bench.offset().y > 0.0, "the bar scrolled the text");
        assert_eq!(bench.buffer(), Some(draft.clone()), "the draft stays");
        assert_eq!(bench.state.borrow().note_text(bench.note), Some(text));
        assert!(bench.actions.borrow().is_empty());
        bench.type_text("Y");
        let typed = bench.buffer().expect("still editing");
        assert!(typed.contains("XY"), "the caret stayed after the X");
        assert_eq!(typed.len(), draft.len() + 1);
    }

    /// A note of 60 lines.
    fn sixty_lines() -> String {
        (0..60)
            .map(|n| format!("line {n}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Puts the caret by a click at `at` while the view is at `from_bottom`
    /// (or the top), scrolls the other way and types: the view moves the least
    /// it can to show the caret (asked at the trial of #675).
    fn type_after_scrolling_away(caret_at_bottom: bool) -> egui::FullOutput {
        let bench = Bench::new(&sixty_lines(), SMALL);
        let over = egui::pos2(100.0, 150.0);
        if caret_at_bottom {
            // Half way down, so the caret is not near the end of the text
            // (the end would clamp the scroll and hide an overshoot).
            bench.wheel(over, -300.0);
            bench.click(egui::pos2(100.0, SMALL.y - 20.0));
            bench.wheel(over, 100_000.0);
        } else {
            bench.click(egui::pos2(100.0, 100.0));
            bench.wheel(over, -100_000.0);
        }
        assert!(bench.buffer().is_some(), "editing");
        // Several keys, a few frames apart: the view must not re-aim from a
        // half-way offset (the real cause of the overshoot).
        for _ in 0..4 {
            bench.type_text("Z");
            bench.image(Vec::new());
        }
        for _ in 0..40 {
            bench.image(Vec::new());
        }
        bench.image(Vec::new())
    }

    /// Caret below the view: typing scrolls down just enough, the caret ends
    /// on the bottom edge.
    #[test]
    fn typing_with_the_caret_below_scrolls_it_to_the_bottom_edge() {
        let settled = type_after_scrolling_away(true);
        let (top, bottom) = caret_row(&settled, 'Z');
        assert!(
            (SMALL.y - 20.0..=SMALL.y + 0.5).contains(&bottom),
            "the caret row ends at the bottom edge: {top}..{bottom}"
        );
    }

    /// Caret above the view: the caret ends on the top edge of the view.
    #[test]
    fn typing_with_the_caret_above_scrolls_it_to_the_top_edge() {
        let settled = type_after_scrolling_away(false);
        let (top, _) = caret_row(&settled, 'Z');
        // The view starts under the heading and its separator.
        assert!(
            (0.0..=90.0).contains(&top),
            "the caret row is at the top edge: {top}"
        );
    }

    /// Caret already visible: typing does not move the view.
    #[test]
    fn typing_with_the_caret_visible_does_not_scroll() {
        let bench = Bench::new(&sixty_lines(), SMALL);
        bench.click(egui::pos2(100.0, 150.0));
        bench.wheel(egui::pos2(100.0, 150.0), 40.0);
        let before = bench.offset();
        bench.type_text("Z");
        for _ in 0..40 {
            bench.image(Vec::new());
        }
        assert_eq!(bench.offset(), before);
    }

    /// A click elsewhere still commits, and Escape after a scroll abandons.
    #[test]
    fn a_click_elsewhere_commits_and_escape_after_a_scroll_abandons() {
        let bench = Bench::new(&many_lines(), SMALL);
        let at = egui::pos2(100.0, 100.0);
        bench.click(at);
        bench.type_text("X");
        let heading = find_text_center(&bench.image(Vec::new()).shapes, "Log");
        bench.click(heading);
        assert!(bench.state.borrow().note_editing().is_none());
        assert!(bench
            .state
            .borrow()
            .note_text(bench.note)
            .unwrap()
            .contains('X'));

        bench.click(at);
        bench.type_text("Z");
        bench.wheel(at, -300.0);
        bench.image(vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert!(bench.state.borrow().note_editing().is_none());
        assert!(!bench
            .state
            .borrow()
            .note_text(bench.note)
            .unwrap()
            .contains('Z'));
    }
}
