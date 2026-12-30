//! The worksheet grid on its screen (#700): the real workbook ([`book_contents`]:
//! tab strip, Results pane, transpose band, scroll bars) painted without a window,
//! keyboard and mouse injected, reading what is **painted** (texts, positions)
//! or the pushed actions, never the source text. The grid alone, without the
//! shell, is proved on the crate's own bench (`stokesforge-grid`).

use eframe::egui;
use egui_extras::{Column as TableColumn, TableBuilder};
use stokesforge_app_state::column_move::ColumnMove;
use stokesforge_app_state::selection::{GridCursor, Selection};
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_app_state::tr;
use stokesforge_core::ColumnRole;
use stokesforge_core::NodeId;
use stokesforge_ui_testkit::frame_in_after;

use super::workbook::book_contents;
use stokesforge_app_state::state::*;
use stokesforge_core::{Column, Project};
use stokesforge_grid::grid::*;
use stokesforge_session::Session;
use stokesforge_ui_memory::DragPayload;
use stokesforge_widgets::theme;

/// The header text of a column role, as the catalogue spells it (the grid's own
/// mapping is private to its crate: the screen proof reads what is painted).
fn role_label(role: ColumnRole) -> String {
    match role {
        ColumnRole::X => tr!("workbook-role-x"),
        ColumnRole::Y => tr!("workbook-role-y"),
        ColumnRole::X2 => tr!("workbook-role-x2"),
        ColumnRole::Y2 => tr!("workbook-role-y2"),
        ColumnRole::X3 => tr!("workbook-role-x3"),
        ColumnRole::Y3 => tr!("workbook-role-y3"),
        ColumnRole::X4 => tr!("workbook-role-x4"),
        ColumnRole::Y4 => tr!("workbook-role-y4"),
        ColumnRole::Z => tr!("workbook-role-z"),
        ColumnRole::XError => tr!("column-role-x-error"),
        ColumnRole::YError => tr!("column-role-y-error"),
        ColumnRole::Label => tr!("workbook-role-label"),
        ColumnRole::None => tr!("workbook-role-none"),
    }
}

/// A neighboring button ("before", the first focusable widget of the frame, so
/// the one egui would pick on a Tab) then a workbook of three columns of four
/// rows, values 101..104, 201..204, 301..304.
struct Bench {
    _session: Session,
    /// The preferences file of the bench: no test writes the user's.
    _preferences_dir: tempfile::TempDir,
    context: egui::Context,
    state: AppState,
    actions: Vec<Action>,
    book: NodeId,
    sheet: NodeId,
    columns: Vec<NodeId>,
    /// The graph of a [`Bench::with_graph`] project.
    graph: Option<NodeId>,
    /// Runs inside each frame, right before the workbook is painted: what a
    /// surface painted earlier in the same pass (the Project Manager) does.
    in_frame: Option<fn(&egui::Context)>,
    neighbor_focused: bool,
    last_frame: Option<egui::FullOutput>,
    /// How many `Action::SetColumnWidth` the grid emitted, all frames together
    /// (#325).
    widths_sent: usize,
    /// All the actions the grid pushed, all frames together (`actions` keeps only
    /// the last).
    seen: Vec<Action>,
    /// Size of the simulated window (700 x 420 by default); changing it enlarges
    /// the workbook in the next frame.
    size: egui::Vec2,
    /// A modal window painted after the workbook, in the same frame, as in
    /// `StokesForgeApp::ui` (#406).
    modal: Option<TestModal>,
    /// How many frames the modal answered Cancel / Close.
    cancels: usize,
    /// The viewport the bench paints in (the root unless a test moves it
    /// to a detached window).
    viewport: egui::ViewportId,
    /// Seconds between two frames (`None`: egui's 1/60 s), for the drags that
    /// scroll with time (#535).
    step: Option<f64>,
    /// The time of the last timed frame.
    clock: f64,
}

/// The natures of modal window the bench can paint under the workbook.
#[derive(Clone, Copy, Debug)]
enum TestModal {
    /// The real Formula Functions window (a read-only modal).
    FormulaFunctions,
    Settings,
    Draft,
    Wizard,
    LiveSettings,
    ReadOnly,
    Confirm,
}

impl TestModal {
    /// Paints the window; true when it answered Cancel (or Close).
    fn paint(self, ctx: &egui::Context, state: &AppState, actions: &mut Vec<Action>) -> bool {
        use super::dialogs::{
            modal_confirm, modal_dialog, modal_dialog_with, modal_live_settings, modal_read_only,
            modal_wizard, ConfirmOutcome, DialogFooter, DialogNature, DialogOutcome,
            InteractiveSize, PlainSize,
        };
        let id = egui::Id::new("grid_test_modal");
        let mut text = String::from("abc");
        let field = |ui: &mut egui::Ui| {
            ui.text_edit_singleline(&mut text);
        };
        let footer = DialogFooter::always("Go", "Go hint");
        let size = InteractiveSize::Free(egui::vec2(300.0, 200.0));
        let outcome = match self {
            Self::FormulaFunctions => {
                super::formula_functions_window::formula_functions_window(ctx, state, actions);
                return false;
            }
            Self::Settings => modal_dialog(ctx, id, "Modal", size, field),
            Self::Draft => modal_dialog_with(
                ctx,
                id,
                "Modal",
                DialogNature::Draft(size),
                footer,
                |_| {},
                field,
            ),
            Self::Wizard => modal_wizard(ctx, id, "Modal", size, footer, |_| {}, field),
            Self::LiveSettings => modal_live_settings(ctx, id, "Modal", size, field),
            Self::ReadOnly => modal_read_only(
                ctx,
                id,
                "Modal",
                PlainSize::Content(egui::vec2(300.0, 200.0)),
                |ui| {
                    ui.label("content");
                },
            ),
            Self::Confirm => {
                let outcome = modal_confirm(
                    ctx,
                    id,
                    "Modal",
                    PlainSize::Content(egui::vec2(300.0, 200.0)),
                    "Delete",
                    "Delete hint",
                    |ui| {
                        ui.label("content");
                    },
                );
                return outcome == ConfirmOutcome::Cancel;
            }
        };
        outcome == DialogOutcome::Cancel
    }
}

impl Bench {
    fn new() -> Self {
        Self::with_values(4, |c, r| f64::from(c * 100 + r))
    }

    /// Like `new`, with `rows` rows where the value of row `r` (1..=rows) of
    /// column `c` (1..=3) is given by `value`: wide numbers make the measured
    /// content of a cell grow beyond the default width.
    fn with_values(rows: u32, value: impl Fn(u32, u32) -> f64) -> Self {
        Self::with_shape(3, rows, value)
    }

    /// Like `with_values`, with `column_count` columns.
    fn with_shape(column_count: u32, rows: u32, value: impl Fn(u32, u32) -> f64) -> Self {
        Self::shaped(column_count, rows, value, false)
    }

    /// A bench whose project also holds an empty graph ([`Bench::graph`]).
    fn with_graph() -> Self {
        Self::shaped(3, 4, |c, r| f64::from(c * 100 + r), true)
    }

    fn shaped(
        column_count: u32,
        rows: u32,
        value: impl Fn(u32, u32) -> f64,
        with_graph: bool,
    ) -> Self {
        let mut project = Project::new("Keyboard").unwrap();
        let root = project.root();
        let book = project.add_empty_workbook(root, None).unwrap();
        let sheet = project.add_worksheet(book, None).unwrap();
        let columns = (1..=column_count)
            .map(|c| {
                let values: Vec<f64> = (1..=rows).map(|r| value(c, r)).collect();
                project
                    .add_column(sheet, None, None, Column::from_f64(&values))
                    .unwrap()
            })
            .collect();
        let graph = with_graph.then(|| {
            project
                .add_graph(root, None, stokesforge_plot::PlotSpec::empty("Plot A"))
                .unwrap()
        });
        let session = Session::spawn(project, None).unwrap();
        let preferences_dir = tempfile::tempdir().unwrap();
        let preferences = stokesforge_app_state::preferences::Preferences::load_from(Some(
            preferences_dir.path().join("preferences.json"),
        ));
        let mut state =
            AppState::new_with_preferences(session.handle(), "test.stf".to_string(), preferences)
                .unwrap();
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        theme::install(&context);
        // All the header rows, through the preferences new workbooks follow: the
        // layout under test is the full one.
        state.dispatch(Action::SetWorkbookHeaderDefaults {
            metadata: true,
            x_prime: true,
        });
        state.dispatch(Action::SetWorkbookResultsRowDefault(true));
        let mut bench = Bench {
            _session: session,
            _preferences_dir: preferences_dir,
            context,
            state,
            actions: Vec::new(),
            book,
            sheet,
            columns,
            graph,
            in_frame: None,
            neighbor_focused: false,
            last_frame: None,
            widths_sent: 0,
            seen: Vec::new(),
            size: egui::vec2(700.0, 420.0),
            modal: None,
            cancels: 0,
            viewport: egui::ViewportId::ROOT,
            step: None,
            clock: 0.0,
        };
        for _ in 0..3 {
            bench.image(Vec::new());
        }
        bench
    }

    fn image(&mut self, events: Vec<egui::Event>) {
        self.actions.clear();
        let (state, actions, book) = (&mut self.state, &mut self.actions, self.book);
        let modal = self.modal;
        let in_frame = self.in_frame;
        let mut neighbor = false;
        let mut cancelled = false;
        // Each viewport keeps its own clock: the bench's one is monotone.
        let time = self.step.map(|step| {
            self.clock = self.clock.max(self.context.input(|input| input.time)) + step;
            self.clock
        });
        let output = frame_in_after(
            &self.context,
            self.viewport,
            self.size,
            events,
            time,
            |ui| {
                neighbor = ui.button("before").has_focus();
                if let Some(earlier) = in_frame {
                    earlier(ui.ctx());
                }
                book_contents(ui, state, actions, book, true);
                if let Some(modal) = modal {
                    cancelled |= modal.paint(ui.ctx(), state, actions);
                }
            },
        );
        self.cancels += usize::from(cancelled);
        self.neighbor_focused = neighbor;
        self.last_frame = Some(output);
        self.seen.extend(self.actions.iter().cloned());
        self.widths_sent += self
            .actions
            .iter()
            .filter(|action| matches!(action, Action::SetColumnWidth { .. }))
            .count();
    }

    fn press_key(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        // Explicit `ModifiersChanged`: an `Event::Key` does not update
        // `InputState::modifiers`, which the grid reads for Shift.
        let press_key = |pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        self.image(vec![
            egui::Event::ModifiersChanged(modifiers),
            press_key(true),
        ]);
        self.image(vec![
            press_key(false),
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
        ]);
        // One more frame, without events: the focus given back to another widget by
        // `end_pass` would show here.
        self.image(Vec::new());
    }

    fn tab(&mut self) {
        self.press_key(egui::Key::Tab, egui::Modifiers::NONE);
    }

    fn shift_tab(&mut self) {
        self.press_key(egui::Key::Tab, egui::Modifiers::SHIFT);
    }

    /// Center of the painted text exactly equal to `text` in the last frame, if
    /// there is one.
    fn center_of(&self, text: &str) -> Option<egui::Pos2> {
        self.last_frame
            .as_ref()
            .unwrap()
            .shapes
            .iter()
            .find_map(|painted| match &painted.shape {
                egui::Shape::Text(shape) if shape.galley.job.text == text => {
                    Some(shape.pos + shape.galley.rect.center().to_vec2())
                }
                _ => None,
            })
    }

    /// All the texts painted in the last frame.
    fn texts(&self) -> Vec<String> {
        self.last_frame
            .as_ref()
            .unwrap()
            .shapes
            .iter()
            .filter_map(|painted| match &painted.shape {
                egui::Shape::Text(shape) => Some(shape.galley.job.text.clone()),
                _ => None,
            })
            .collect()
    }

    /// Click on the painted text `text`, as with the mouse, with button
    /// `button`.
    fn click_button(&mut self, text: &str, button: egui::PointerButton) {
        let position = self
            .center_of(text)
            .unwrap_or_else(|| panic!("no painted text carries {text:?}"));
        self.image(vec![egui::Event::PointerMoved(position)]);
        for pressed in [true, false] {
            self.image(vec![egui::Event::PointerButton {
                pos: position,
                button,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        // Let the fall-back frames pass (focus, release).
        self.image(Vec::new());
    }

    /// Left click on the painted text `text`, `modifiers` held down (explicit
    /// `ModifiersChanged`: the grid reads `InputState::modifiers`).
    fn click_with(&mut self, text: &str, modifiers: egui::Modifiers) {
        let position = self
            .center_of(text)
            .unwrap_or_else(|| panic!("no painted text carries {text:?}"));
        self.image(vec![
            egui::Event::PointerMoved(position),
            egui::Event::ModifiersChanged(modifiers),
        ]);
        for pressed in [true, false] {
            self.image(vec![egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers,
            }]);
        }
        self.image(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
        self.image(Vec::new());
    }

    /// Left click on the painted cell carrying `text`.
    fn click_on(&mut self, text: &str) {
        self.click_button(text, egui::PointerButton::Primary);
    }

    fn cursor(&self) -> Option<GridCursor> {
        self.state
            .selection(self.sheet)
            .and_then(Selection::grid_cursor)
    }
}

// --- Entry row (#440) ---------------------------------------------------

/// Vertical distance between two painted rows.
fn row_pitch(bench: &Bench) -> f32 {
    bench.center_of("104").unwrap().y - bench.center_of("103").unwrap().y
}

/// Centre of the entry cell of the first column (nothing is painted in it):
/// one row below the last painted value.
fn entry_cell_of_first_column(bench: &Bench) -> egui::Pos2 {
    let last = bench.center_of("104").unwrap();
    egui::pos2(last.x, last.y + row_pitch(bench))
}

fn click_at(bench: &mut Bench, position: egui::Pos2) {
    bench.image(vec![egui::Event::PointerMoved(position)]);
    for pressed in [true, false] {
        bench.image(vec![egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]);
    }
    bench.image(Vec::new());
}

/// The grid pushed `CommitCellAndAdvance` for the first column at `row` (the
/// bench applies no action: the effect on the model is tested in `shell.rs`).
fn assert_commit_pushed(bench: &Bench, row: usize, text: &str) {
    assert!(
        bench.seen.iter().any(|action| matches!(action,
            Action::CommitCellAndAdvance { column, row: r, text: t, .. }
            if *column == bench.columns[0] && *r == row && t == text)),
        "seen: {:?}",
        bench.seen
    );
}

/// Enter pressed in the open editor.
fn enter(bench: &mut Bench) {
    bench.image(Vec::new());
    bench.image(vec![egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    bench.image(Vec::new());
}

#[test]
fn the_entry_row_shows_a_star_in_the_gutter_below_the_last_row() {
    let bench = Bench::new();
    let star = bench.center_of("*").expect("the entry gutter shows a star");
    let last = bench.center_of("4").expect("gutter of the last row");
    assert!(star.y > last.y, "the star is below the last row number");
}

/// Typing in the entry cell and pressing Enter creates the row; the cursor lands
/// on the new entry row.
#[test]
fn typing_in_the_entry_row_creates_the_row() {
    let mut bench = Bench::new();
    let position = entry_cell_of_first_column(&bench);
    click_at(&mut bench, position);
    assert_eq!(
        bench.cursor(),
        Some(GridCursor::Data(bench.columns[0], 4)),
        "the click selects the entry cell"
    );
    bench.image(vec![egui::Event::Text("7".into())]);
    assert!(bench.state.editing().is_some(), "typing opens the editor");
    enter(&mut bench);
    assert_commit_pushed(&bench, 4, "7");
}

fn enter_key() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

/// A character and Enter in the same input batch (a fast typist, a slow frame)
/// or in the next frame (the field's opening frame): Enter still validates and
/// advances, on a data cell and on the entry row (#440).
#[test]
fn enter_typed_right_after_a_character_commits_and_advances() {
    for (same_batch, entry_row) in [(true, false), (false, false), (true, true), (false, true)] {
        let mut bench = Bench::new();
        let row = if entry_row {
            let position = entry_cell_of_first_column(&bench);
            click_at(&mut bench, position);
            4
        } else {
            bench.click_on("101");
            0
        };
        if same_batch {
            bench.image(vec![egui::Event::Text("7".into()), enter_key()]);
        } else {
            bench.image(vec![egui::Event::Text("7".into())]);
            bench.image(vec![enter_key()]);
        }
        bench.image(Vec::new());
        assert_commit_pushed(&bench, row, "7");
        assert!(
            bench.state.editing().is_none(),
            "no edit left open (same batch: {same_batch}, entry row: {entry_row})"
        );
    }
}

fn tab_key() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

/// Opens the long-name field of the first column by typing in the same batch as
/// `key`; returns the column.
fn type_in_long_name_with(bench: &mut Bench, key: egui::Event) -> NodeId {
    let (sheet, column) = (bench.sheet, bench.columns[0]);
    // The grid holds the focus (a click), or Tab would move it away. The header
    // selection is set through the state: the bench has no header-click helper.
    bench.click_on("101");
    bench
        .state
        .select_header_field(sheet, column, HeaderField::LongName);
    bench.image(Vec::new());
    bench.image(vec![egui::Event::Text("k".into()), key]);
    bench.image(Vec::new());
    bench.image(Vec::new());
    column
}

/// A character and Tab in the same input batch on a data cell: the cell is
/// written and the cursor moves to the next column (#708). Witness: drop the
/// Tab arm in `start_grid_typing`.
#[test]
fn tab_typed_right_after_a_character_commits_a_cell_and_moves_on() {
    let mut bench = Bench::new();
    bench.click_on("101");
    bench.image(vec![egui::Event::Text("7".into()), tab_key()]);
    bench.image(Vec::new());
    bench.image(Vec::new());
    assert!(
        bench.seen.iter().any(|action| matches!(action,
        Action::CommitCell { column, row: 0, text } if *column == bench.columns[0] && text == "7"))
    );
    assert!(bench.state.editing().is_none());
    assert_eq!(bench.cursor(), Some(GridCursor::Data(bench.columns[1], 0)));
}

/// Same batch on a header field: Enter writes the long name and closes the
/// field (#708). Witness: the header painter passes `None`.
#[test]
fn enter_typed_right_after_a_character_ends_a_header_field() {
    let mut bench = Bench::new();
    let column = type_in_long_name_with(&mut bench, enter_key());
    assert!(bench.state.header_editing().is_none());
    assert_eq!(
        bench
            .state
            .header_field_display_text(column, HeaderField::LongName),
        "k"
    );
}

/// Same batch on a header field: Tab writes it and selects the same field of the
/// next column (#708). Witness: the header branch of `start_grid_typing` does
/// not write the value.
#[test]
fn tab_typed_right_after_a_character_ends_a_header_field_and_moves_on() {
    let mut bench = Bench::new();
    let column = type_in_long_name_with(&mut bench, tab_key());
    assert!(bench.state.header_editing().is_none());
    assert_eq!(
        bench
            .state
            .header_field_display_text(column, HeaderField::LongName),
        "k"
    );
    assert_eq!(
        bench.cursor(),
        Some(GridCursor::Header(bench.columns[1], HeaderField::LongName))
    );
}

/// #440 theft: an Enter kept by a cell edit is not taken by another field
/// opened before the cell is painted. Witness: `begin_header_edit` carries the
/// previous value over.
#[test]
fn a_kept_end_does_not_end_another_field_opened_before_the_paint() {
    let mut bench = Bench::new();
    bench.click_on("101");
    // The same batch that opens the cell: the end is kept in the edit.
    let column = bench.columns[0];
    let before = bench.seen.len();
    bench.image(vec![egui::Event::Text("7".into()), enter_key()]);
    bench.state.begin_header_edit(column, HeaderField::LongName);
    bench.image(Vec::new());
    bench.image(Vec::new());
    assert!(
        bench.state.header_editing().is_some(),
        "the header field is still open"
    );
    assert!(
        !bench.seen[before..].iter().any(|action| matches!(
            action,
            Action::CommitCell { .. } | Action::CommitCellAndAdvance { .. }
        )),
        "nothing committed"
    );
}

/// Shift+click on an entry cell, from a data row: the range stops at the last
/// data row, the anchor stays and nothing is selected in the entry row (#440).
#[test]
fn shift_click_on_the_entry_row_extends_to_the_last_data_row() {
    let mut bench = Bench::new();
    bench.click_on("102");
    let position = entry_cell_of_first_column(&bench);
    let shift = egui::Modifiers::SHIFT;
    bench.image(vec![
        egui::Event::PointerMoved(position),
        egui::Event::ModifiersChanged(shift),
    ]);
    for pressed in [true, false] {
        bench.image(vec![egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: shift,
        }]);
    }
    bench.image(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
    bench.image(Vec::new());
    let selection = bench.state.selection(bench.sheet).expect("a selection");
    let tree = bench.state.tree();
    let first = bench.columns[0];
    let rows: Vec<usize> = (0..=4)
        .filter(|&row| selection.contains(tree, bench.sheet, first, row))
        .collect();
    assert_eq!(rows, [1, 2, 3]);
}

/// #495: egui sends Ctrl+V, Ctrl+Shift+V and Ctrl+Alt+V as the same
/// `Event::Paste`; Alt is read before Shift, so Ctrl+Alt+V and
/// Ctrl+Shift+Alt+V paste transposed, the other two are unchanged.
#[test]
fn alt_turns_a_paste_event_into_a_transposed_paste() {
    let mut bench = Bench::new();
    bench.click_on("102");
    let mut pressed = |modifiers: egui::Modifiers| -> Vec<Action> {
        bench.image(vec![egui::Event::ModifiersChanged(modifiers)]);
        bench.image(vec![egui::Event::Paste("1\t2".to_string())]);
        let actions = bench.actions.clone();
        bench.image(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
        actions
    };
    let ctrl = egui::Modifiers::COMMAND;
    let plain = pressed(ctrl);
    assert!(
        matches!(plain.as_slice(), [Action::Paste { .. }]),
        "{plain:?}"
    );
    let absolute = pressed(ctrl.plus(egui::Modifiers::SHIFT));
    assert!(
        matches!(absolute.as_slice(), [Action::PasteAbsolute { .. }]),
        "{absolute:?}"
    );
    for modifiers in [
        ctrl.plus(egui::Modifiers::ALT),
        ctrl.plus(egui::Modifiers::ALT).plus(egui::Modifiers::SHIFT),
    ] {
        let transposed = pressed(modifiers);
        assert!(
            matches!(transposed.as_slice(), [Action::PasteTransposed { text, .. }] if text == "1\t2"),
            "{transposed:?}"
        );
    }
    // A slow clipboard owner: the paste and the key releases land in the
    // same pass, so Alt is no longer held at its end; held at the end of
    // the pass before, it still counts.
    bench.image(vec![egui::Event::ModifiersChanged(
        ctrl.plus(egui::Modifiers::ALT),
    )]);
    bench.image(vec![
        egui::Event::Paste("1\t2".to_string()),
        egui::Event::ModifiersChanged(egui::Modifiers::NONE),
    ]);
    assert!(
        matches!(bench.actions.as_slice(), [Action::PasteTransposed { .. }]),
        "{:?}",
        bench.actions
    );
}

/// An empty sheet (a new workbook) is editable: its entry row is row 0.
#[test]
fn an_empty_sheet_shows_and_takes_an_entry_row() {
    let mut bench = Bench::with_shape(2, 0, |_, _| 0.0);
    let star = bench.center_of("*").expect("star on an empty sheet");
    assert!(bench.state.row_count(bench.sheet) == 0);
    let position = egui::pos2(
        bench.center_of("A(Y)").expect("header of column A").x,
        star.y,
    );
    click_at(&mut bench, position);
    assert_eq!(bench.cursor(), Some(GridCursor::Data(bench.columns[0], 0)));
    bench.image(vec![egui::Event::Text("7".into())]);
    enter(&mut bench);
    bench.image(Vec::new());
    assert_commit_pushed(&bench, 0, "7");
}

/// Ctrl+A selects the data, never the entry row.
#[test]
fn select_all_does_not_paint_the_entry_row() {
    let mut bench = Bench::new();
    bench.state.select_all(bench.sheet);
    bench.image(Vec::new());
    let fill = bench
        .context
        .global_style()
        .visuals
        .selection
        .bg_fill
        .linear_multiply(0.35);
    let star_y = bench.center_of("*").unwrap().y;
    let last_y = bench.center_of("104").unwrap().y;
    let filled_at = |y: f32| {
        bench
            .last_frame
            .as_ref()
            .unwrap()
            .shapes
            .iter()
            .any(|painted| match &painted.shape {
                egui::Shape::Rect(rect) => {
                    rect.fill == fill && (rect.rect.center().y - y).abs() < 2.0
                }
                _ => false,
            })
    };
    assert!(filled_at(last_y), "control: the last data row is filled");
    assert!(!filled_at(star_y), "the entry row is not selected");
}

#[test]
fn clicking_the_entry_gutter_changes_nothing() {
    let mut bench = Bench::new();
    bench.click_on("102");
    let before = bench.cursor();
    bench.click_on("*");
    assert_eq!(bench.cursor(), before);
    assert!(!bench.state.is_row_selected(bench.sheet, 4));
    assert!(bench
        .state
        .selection(bench.sheet)
        .is_some_and(|s| !s.is_full_rows()));
}

#[test]
fn a_sheet_without_columns_keeps_its_empty_state_and_has_no_entry_row() {
    let bench = Bench::with_shape(0, 0, |_, _| 0.0);
    assert!(bench.texts().iter().any(|t| t.contains("No columns")));
    assert!(bench.center_of("*").is_none());
}

/// Enter (not editing) on the last data row goes to the entry row and inserts
/// no row.
#[test]
fn enter_on_the_last_row_moves_to_the_entry_row_without_inserting() {
    let mut bench = Bench::new();
    bench.click_on("104");
    enter(&mut bench);
    assert!(!bench
        .seen
        .iter()
        .any(|action| matches!(action, Action::InsertRows { .. })));
    assert_eq!(bench.state.row_count(bench.sheet), 4);
    assert_eq!(bench.cursor(), Some(GridCursor::Data(bench.columns[0], 4)));
}

// --- Keyboard focus (#38) ---------------------------------------------
//
// Tab and the arrows belong to the grid. egui handles them at the start of
// the frame (`Focus::begin_pass`) to move **its** focus, unless the focused
// widget claims them through an `EventFilter` ([`GRID_KEYS`]): without a
// filter, Tab made the focus leave the table for the rest of the interface
// instead of advancing the selection from cell to cell.

#[test]
fn f2_edits_the_cell_like_a_double_click() {
    let mut entries = Vec::new();
    for keyboard in [false, true] {
        let mut bench = Bench::new();
        bench.click_on("101");
        if keyboard {
            bench.press_key(egui::Key::F2, egui::Modifiers::NONE);
        } else {
            bench.click_on("101");
        }
        let edit = bench
            .state
            .editing()
            .unwrap_or_else(|| panic!("the gesture opens the editor (keyboard: {keyboard})"));
        assert_eq!(
            (edit.column, edit.row, edit.buffer.as_str()),
            (bench.columns[0], 0, "101")
        );
        assert!(
            keyboard_focus_outside_grid(&bench.context),
            "the field has the focus"
        );
        bench.image(vec![egui::Event::Text("7".into())]);
        let entry = bench.state.editing().unwrap().buffer.clone();
        assert_ne!(entry, "101");
        entries.push(entry.clone());
        bench.image(vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert!(bench.state.editing().is_none());
        assert!(bench.actions.iter().any(|action| matches!(action,
            Action::CommitCellAndAdvance { column, row: 0, text, .. }
            if *column == bench.columns[0] && text == &entry)));
    }
    assert_eq!(entries[0], entries[1], "same focus and same entry cursor");
}

#[test]
fn f2_edits_the_top_left_corner_of_a_reversed_header_range() {
    let mut bench = Bench::new();
    bench.click_on("303");
    bench
        .state
        .select_header_field(bench.sheet, bench.columns[2], HeaderField::Comment);
    bench
        .state
        .extend_header_field_selection(bench.sheet, bench.columns[0], HeaderField::LongName);
    bench.press_key(egui::Key::F2, egui::Modifiers::NONE);
    let edit = bench.state.header_editing().unwrap();
    assert_eq!(
        (edit.column, edit.field),
        (bench.columns[0], HeaderField::LongName)
    );
    assert!(bench.state.editing().is_none());
}

#[test]
fn f2_edits_the_top_left_corner_of_a_reversed_range() {
    let mut bench = Bench::new();
    bench.click_on("303");
    bench
        .state
        .extend_selection(bench.sheet, bench.columns[0], 0);
    bench.press_key(egui::Key::F2, egui::Modifiers::NONE);
    let edit = bench.state.editing().unwrap();
    assert_eq!(
        (edit.column, edit.row, edit.buffer.as_str()),
        (bench.columns[0], 0, "101")
    );
}

#[test]
fn f2_cancels_without_writing_and_does_not_steal_the_neighbor_focus() {
    let mut bench = Bench::new();
    bench.click_on("101");
    bench.press_key(egui::Key::F2, egui::Modifiers::NONE);
    assert!(bench.state.editing().is_some());
    bench.image(vec![egui::Event::Text("7".into())]);
    bench.image(vec![egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    assert!(bench.actions.is_empty(), "Escape submits no command");
    assert!(bench.state.editing().is_none());
    assert_eq!(bench.state.cell_text(bench.columns[0], 0), "101");
    bench.click_on("before");
    bench.press_key(egui::Key::F2, egui::Modifiers::NONE);
    assert!(bench.state.editing().is_none());
}

#[test]
fn tab_outside_editing_advances_the_selection_without_leaving_the_grid() {
    let mut bench = Bench::new();
    bench.click_on("101");
    assert_eq!(
        bench.cursor(),
        Some(GridCursor::Data(bench.columns[0], 0)),
        "the click selects the cell"
    );
    bench.tab();
    assert_eq!(
        bench.cursor(),
        Some(GridCursor::Data(bench.columns[1], 0)),
        "Tab advances by one column"
    );
    assert!(
        !bench.neighbor_focused,
        "Tab made the focus leave the grid for the neighboring widget"
    );
    bench.tab();
    assert_eq!(bench.cursor(), Some(GridCursor::Data(bench.columns[2], 0)));
    bench.shift_tab();
    assert_eq!(
        bench.cursor(),
        Some(GridCursor::Data(bench.columns[1], 0)),
        "Shift+Tab goes back"
    );
    assert!(!bench.neighbor_focused);
}

#[test]
fn the_arrows_move_the_selection_and_keep_the_focus_in_the_grid() {
    let mut bench = Bench::new();
    bench.click_on("102");
    for (key, expected) in [
        (egui::Key::ArrowRight, GridCursor::Data(bench.columns[1], 1)),
        (egui::Key::ArrowDown, GridCursor::Data(bench.columns[1], 2)),
        (egui::Key::ArrowLeft, GridCursor::Data(bench.columns[0], 2)),
        (egui::Key::ArrowUp, GridCursor::Data(bench.columns[0], 1)),
    ] {
        bench.press_key(key, egui::Modifiers::NONE);
        assert_eq!(bench.cursor(), Some(expected), "{key:?}");
        assert!(!bench.neighbor_focused, "{key:?} moved the egui focus");
    }
}

#[test]
fn tab_during_editing_validates_and_keeps_the_focus_in_the_grid() {
    let mut bench = Bench::new();
    bench.click_on("101");
    // A keystroke on a selected cell opens the edit.
    bench.image(vec![egui::Event::Text("7".to_string())]);
    bench.image(Vec::new());
    bench.image(Vec::new());
    assert!(
        bench.state.editing().is_some(),
        "the keystroke opens the edit"
    );
    bench.tab();
    assert!(bench.state.editing().is_none(), "Tab validates the entry");
    assert_eq!(
        bench.cursor(),
        Some(GridCursor::Data(bench.columns[1], 0)),
        "Tab validates *and* advances"
    );
    // And the grid keeps control for the following Tabs, outside editing.
    bench.tab();
    assert_eq!(
        bench.cursor(),
        Some(GridCursor::Data(bench.columns[2], 0)),
        "after validation, Tab keeps advancing in the grid"
    );
    assert!(!bench.neighbor_focused);
}

/// Tab validated in a cell puts the entry in the model in the very frame of
/// the key: the typed value is not lost along the way. The focus loss that
/// Tab causes ends the entry through the state (#465, T1).
#[test]
fn tab_during_editing_commits_the_entry_in_the_frame_of_the_key() {
    let mut bench = Bench::new();
    bench.click_on("101");
    bench.image(vec![egui::Event::Text("7".to_string())]);
    bench.image(Vec::new());
    bench.image(vec![
        egui::Event::ModifiersChanged(egui::Modifiers::NONE),
        egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        },
    ]);
    assert_eq!(
        bench.state.cell_text(bench.columns[0], 0),
        "7",
        "the entry must go to the model: {:?}",
        bench.actions
    );
}

/// #465, T1: a click elsewhere ends the entry through the state, in the frame
/// of the click. An action would be emptied by a blocking dialog that took
/// the focus (`blocking_confirmations`) and the typed value would be lost.
/// (Opening Properties also commits what is still open, #533.)
#[test]
fn a_click_elsewhere_commits_the_cell_through_the_state() {
    let mut bench = Bench::new();
    bench.click_on("101");
    bench.image(vec![egui::Event::Text("7".to_string())]);
    bench.image(Vec::new());
    assert!(
        bench.state.editing().is_some(),
        "witness: the entry is open"
    );
    bench.seen.clear();
    click_at(&mut bench, egui::pos2(690.0, 410.0));
    assert!(bench.state.editing().is_none(), "the entry ended");
    assert_eq!(bench.state.cell_text(bench.columns[0], 0), "7");
    assert!(
        !bench
            .seen
            .iter()
            .any(|action| matches!(action, Action::CommitCell { .. })),
        "no action to lose: {:?}",
        bench.seen
    );
}

/// #52: Tab on the last column adds a column whatever the header field,
/// outside editing as in editing — no longer only Formula.
#[test]
fn tab_on_the_last_column_adds_a_column_for_each_header_field() {
    for edit in [false, true] {
        for field in [
            HeaderField::LongName,
            HeaderField::Unit,
            HeaderField::Comment,
            HeaderField::Formula,
        ] {
            let mut bench = Bench::new();
            let (sheet, last) = (bench.sheet, bench.columns[2]);
            // The click gives the focus to the grid (otherwise Tab is not its own).
            bench.click_on("301");
            bench.state.select_header_field(sheet, last, field);
            if edit {
                bench.state.begin_header_edit(last, field);
            }
            for _ in 0..3 {
                bench.image(Vec::new());
            }
            bench.image(vec![
                egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                egui::Event::Key {
                    key: egui::Key::Tab,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
            assert!(
                bench.actions.iter().any(|action| matches!(
                    action,
                    Action::AddColumnAndSelectHeaderField { field: f, .. } if *f == field
                )),
                "Tab on {field:?} (edit: {edit}) must add a column"
            );
        }
    }
}

#[test]
fn tab_during_a_header_field_edit_validates_and_stays_in_the_grid() {
    let mut bench = Bench::new();
    let (sheet, first_column) = (bench.sheet, bench.columns[0]);
    bench
        .state
        .select_header_field(sheet, first_column, HeaderField::LongName);
    bench
        .state
        .begin_header_edit(first_column, HeaderField::LongName);
    for _ in 0..3 {
        bench.image(Vec::new());
    }
    assert!(bench.state.header_editing().is_some());
    bench.tab();
    assert!(
        bench.state.header_editing().is_none(),
        "Tab validates the field"
    );
    assert_eq!(
        bench.cursor(),
        Some(GridCursor::Header(bench.columns[1], HeaderField::LongName)),
        "Tab validates *and* moves to the next column"
    );
    bench.tab();
    assert_eq!(
        bench.cursor(),
        Some(GridCursor::Header(bench.columns[2], HeaderField::LongName)),
        "then continues outside editing"
    );
    assert!(!bench.neighbor_focused);
}

/// The grid's focus is not retained: a click elsewhere gives it back, and Tab
/// then takes back its egui role (move the focus), without touching the grid's
/// selection.
#[test]
fn a_click_outside_the_grid_takes_tab_away_from_it() {
    let mut bench = Bench::new();
    bench.click_on("101");
    assert!(!keyboard_focus_outside_grid(&bench.context));
    assert!(
        bench.context.memory(|memory| memory.focused()).is_some(),
        "a click in the grid gives it keyboard focus"
    );
    bench.click_on("before");
    let before = bench.cursor();
    bench.tab();
    assert_eq!(
        bench.cursor(),
        before,
        "Tab, outside the grid, does not move its selection"
    );
}

/// The grid's focus is not a text field for the rest of the application (Enter
/// of a dialog, Delete of an annotation): only another focused widget is.
#[test]
fn the_grid_focus_is_not_a_field_being_typed_in() {
    let mut bench = Bench::new();
    assert!(!keyboard_focus_outside_grid(&bench.context), "no focus");
    bench.click_on("101");
    assert!(!keyboard_focus_outside_grid(&bench.context), "grid focus");
    bench
        .context
        .memory_mut(|memory| memory.request_focus(egui::Id::new("foreign_field")));
    assert!(keyboard_focus_outside_grid(&bench.context), "foreign focus");
}

/// The keyboard focus of a field foreign to the grid (here a text field of a
/// dialog) stays its own: neither Tab nor arrow moves the selection. The
/// witness is `the_arrows_move_the_selection_…` and `tab_outside_editing_…`:
/// same keys, focused grid, selection moved.
#[test]
fn a_focused_foreign_field_keeps_tab_and_the_arrows() {
    let mut bench = Bench::new();
    bench.click_on("101");
    let field_id = egui::Id::new("foreign_field");
    let before = bench.cursor();
    let mut text = String::new();
    for key in [egui::Key::ArrowRight, egui::Key::Tab] {
        // Three frames so that the field is placed and focused, then the key.
        for frame in 0..4 {
            let events = if frame == 3 {
                vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }]
            } else {
                Vec::new()
            };
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(700.0, 420.0),
                )),
                events,
                ..Default::default()
            };
            let (state, actions, book) = (&mut bench.state, &mut bench.actions, bench.book);
            let mut output = bench.context.run_ui(input, |ui| {
                egui::Area::new(egui::Id::new("dialog")).show(ui.ctx(), |ui| {
                    ui.add(egui::TextEdit::singleline(&mut text).id(field_id));
                });
                if frame < 3 {
                    ui.ctx().memory_mut(|memory| memory.request_focus(field_id));
                }
                book_contents(ui, state, actions, book, true);
            });
            output.textures_delta.clear();
        }
        assert_eq!(
            bench.cursor(),
            before,
            "{key:?}: the grid stole the key from the focused text field"
        );
    }
}

// --- Edit menu ---------------------------------------------------

/// The same edit block on right-click on a cell and on a field label of the
/// gutter, with one difference: "Delete (Shift Up)" does not exist in the
/// header, where Delete has nothing to bring up. A right-click outside the
/// selection first reduces it to the targeted box.
#[test]
fn the_edit_menu_is_the_same_on_cell_and_header_except_delete_and_shift() {
    let common = [
        tr!("action-cut"),
        tr!("action-copy"),
        tr!("action-copy-with-header"),
        tr!("action-paste"),
        tr!("action-paste-in-place"),
        tr!("action-clear"),
    ];
    let shift_up = tr!("action-delete-shift-up");

    let mut cell_bench = Bench::new();
    cell_bench.click_button("102", egui::PointerButton::Secondary);
    let texts = cell_bench.texts();
    for entry in common.iter().chain([&shift_up]) {
        assert!(
            texts.contains(entry),
            "cell: {entry:?} missing from {texts:?}"
        );
    }
    for missing_entry in [tr!("history-undo"), tr!("history-redo")] {
        assert!(
            !texts.contains(&missing_entry),
            "Undo and Redo stay with Edit and the keyboard: {texts:?}"
        );
    }
    assert_eq!(
        cell_bench.cursor(),
        Some(GridCursor::Data(cell_bench.columns[0], 1)),
        "the right-click selects the targeted cell"
    );

    let mut header_bench = Bench::new();
    header_bench.click_button(&tr!("column-units"), egui::PointerButton::Secondary);
    let texts = header_bench.texts();
    for entry in &common {
        assert!(
            texts.contains(entry),
            "header: {entry:?} missing from {texts:?}"
        );
    }
    assert!(
        !texts.contains(&shift_up),
        "'Delete (Shift Up)' does not belong in the header: {texts:?}"
    );
}

/// On a selection of whole columns (or rows), the right-click of a cell is the
/// letters' one: Plot, type and role included; on a lone cell, it stays the
/// edit one (witness).
#[test]
fn the_right_click_of_a_column_or_row_selection_is_the_letters_one() {
    let letter_specific = [tr!("workbook-plot-menu"), tr!("column-type")];

    let mut columns_bench = Bench::new();
    columns_bench
        .state
        .select_column(columns_bench.sheet, columns_bench.columns[0]);
    columns_bench.image(Vec::new());
    columns_bench.click_button("102", egui::PointerButton::Secondary);
    let texts = columns_bench.texts();
    for entry in letter_specific.iter().chain([
        &tr!("action-copy"),
        &tr!("action-clear"),
        &tr!("menu-analysis"),
    ]) {
        assert!(
            texts.contains(entry),
            "selected column: {entry:?} missing from {texts:?}"
        );
    }
    assert!(
        columns_bench
            .state
            .is_column_selected(columns_bench.sheet, columns_bench.columns[0]),
        "a right-click inside the selection leaves it intact"
    );

    let mut rows_bench = Bench::new();
    rows_bench.state.select_row(rows_bench.sheet, 1);
    rows_bench.image(Vec::new());
    rows_bench.click_button("102", egui::PointerButton::Secondary);
    let texts = rows_bench.texts();
    // Whole rows have their own menu (#166, #493): Plot and Analysis, not
    // the type and role of the columns they cross.
    for entry in [tr!("workbook-plot-menu"), tr!("menu-analysis")] {
        assert!(
            texts.contains(&entry),
            "selected row: {entry:?} missing from {texts:?}"
        );
    }
    assert!(
        !texts.contains(&tr!("column-type")),
        "selected rows: no column type in {texts:?}"
    );

    let mut cell_bench = Bench::new();
    cell_bench.click_button("102", egui::PointerButton::Secondary);
    let texts = cell_bench.texts();
    for entry in &letter_specific {
        assert!(
            !texts.contains(entry),
            "witness: a lone cell does not have {entry:?}: {texts:?}"
        );
    }
}

/// The header of a column produced by an out-of-date calculation carries a
/// warning icon (#200); up to date, it carries none (witness).
#[test]
fn the_header_of_a_stale_column_carries_the_warning_icon() {
    use stokesforge_app_state::analysis::Preset;
    let mut bench = Bench::new();
    egui_extras::install_image_loaders(&bench.context);
    let icons = |bench: &mut Bench| {
        bench.image(Vec::new());
        bench.image(Vec::new());
        crate::app::window_chrome::tests::find_icon_centers(
            &bench.last_frame.as_ref().unwrap().shapes,
        )
        .len()
    };
    bench.state.dispatch(Action::OpenAnalysis {
        preset: Preset::Integrate,
        sheet: bench.sheet,
        columns: vec![bench.columns[0]],
    });
    {
        let form = bench.state.analysis_form_mut().unwrap();
        form.setup.integrate.cumulative = true;
        form.auto_recalc = false;
        form.auto_recalc_chosen = true;
    }
    bench.state.dispatch(Action::ApplyAnalysis);
    let up_to_date = icons(&mut bench);
    bench.state.dispatch(Action::CommitCell {
        column: bench.columns[0],
        row: 0,
        text: "999".to_string(),
    });
    assert_eq!(bench.state.stale_calculations().len(), 1);
    let stale = icons(&mut bench);
    assert_eq!(stale, up_to_date + 1, "one more warning icon");
}

/// Choosing "Clear" in a cell's menu pushes the clearing of the selection,
/// like Backspace.
#[test]
fn clear_in_a_cell_menu_clears_the_selection() {
    let mut bench = Bench::new();
    bench.click_button("102", egui::PointerButton::Secondary);
    let position = bench.center_of(&tr!("action-clear")).expect("menu open");
    let sheet = bench.sheet;
    bench.image(vec![egui::Event::PointerMoved(position)]);
    bench.image(vec![egui::Event::PointerButton {
        pos: position,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }]);
    bench.image(vec![egui::Event::PointerButton {
        pos: position,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    assert!(
        bench
            .actions
            .iter()
            .any(|action| matches!(action, Action::ClearSelectedCells { sheet: s } if *s == sheet)),
        "{:?}",
        bench.actions
    );
}

// --- Multiple selection (#159) ------------------------------------------

fn letter(bench: &Bench, index: usize) -> String {
    let role = bench.state.column_meta(bench.columns[index]).role;
    format!(
        "{}({})",
        stokesforge_core::spreadsheet_name(index),
        role_label(role)
    )
}

#[test]
fn ctrl_click_on_the_letters_places_a_non_contiguous_selection() {
    let mut bench = Bench::new();
    let (a, c) = (letter(&bench, 0), letter(&bench, 2));
    bench.click_on(&a);
    bench.click_with(&c, egui::Modifiers::COMMAND);
    let sheet = bench.sheet;
    assert!(bench.state.is_column_selected(sheet, bench.columns[0]));
    assert!(!bench.state.is_column_selected(sheet, bench.columns[1]));
    assert!(bench.state.is_column_selected(sheet, bench.columns[2]));
    // A second Ctrl+click removes the column.
    bench.click_with(&c, egui::Modifiers::COMMAND);
    assert!(!bench.state.is_column_selected(sheet, bench.columns[2]));
    assert!(bench.state.is_column_selected(sheet, bench.columns[0]));
    // A simple click replaces everything.
    bench.click_with(&c, egui::Modifiers::COMMAND);
    bench.click_on(&letter(&bench, 1));
    assert!(!bench.state.is_column_selected(sheet, bench.columns[0]));
    assert!(bench.state.is_column_selected(sheet, bench.columns[1]));
}

/// #457: after a detached window handed a gesture to the OS, the release
/// is played for egui, so hovering a letter does not extend the selection
/// as if the button were still held.
#[test]
fn hovering_a_letter_after_an_os_gesture_does_not_extend_the_selection() {
    let mut bench = Bench::new();
    let sheet = bench.sheet;
    let (a, c) = (letter(&bench, 0), letter(&bench, 2));
    bench.click_on(&a);
    assert!(bench.state.is_column_selected(sheet, bench.columns[0]));
    // The press of a window title outside the grid, taken over by the OS.
    let title = bench.center_of("before").unwrap();
    let at_c = bench.center_of(&c).unwrap();
    bench.image(vec![
        egui::Event::PointerMoved(title),
        egui::Event::PointerButton {
            pos: title,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
    ]);
    super::os_gesture::start_drag(&bench.context);
    bench.image(Vec::new());
    bench.image(vec![egui::Event::PointerMoved(at_c)]);
    bench.image(Vec::new());
    assert!(bench.state.is_column_selected(sheet, bench.columns[0]));
    assert!(!bench.state.is_column_selected(sheet, bench.columns[2]));
}

#[test]
fn shift_click_replaces_and_ctrl_shift_click_adds_a_range() {
    let mut bench = Bench::new();
    let sheet = bench.sheet;
    let (a, b, c) = (letter(&bench, 0), letter(&bench, 1), letter(&bench, 2));
    bench.click_on(&a);
    bench.click_with(&b, egui::Modifiers::COMMAND);
    // Shift+click: anchor (B) → C range, A disappears.
    bench.click_with(&c, egui::Modifiers::SHIFT);
    assert!(!bench.state.is_column_selected(sheet, bench.columns[0]));
    assert!(bench.state.is_column_selected(sheet, bench.columns[1]));
    assert!(bench.state.is_column_selected(sheet, bench.columns[2]));
    // Ctrl+Shift+click: adds it to the columns already placed.
    bench.click_on(&a);
    bench.click_with(&c, egui::Modifiers::COMMAND);
    bench.click_with(&b, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
    for column in &bench.columns {
        assert!(bench.state.is_column_selected(sheet, *column));
    }
}

#[test]
fn the_corner_box_selects_all_then_deselects() {
    let mut bench = Bench::new();
    let sheet = bench.sheet;
    bench.click_on("#");
    assert!(bench.state.is_all_selected(sheet));
    bench.click_on("#");
    assert!(bench.state.selection(sheet).is_none());
}

#[test]
fn ctrl_a_in_the_grid_pushes_select_all_and_escape_deselects() {
    let mut bench = Bench::new();
    bench.click_on("101");
    bench.image(vec![
        egui::Event::ModifiersChanged(egui::Modifiers::COMMAND),
        egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        },
    ]);
    assert!(bench
        .actions
        .contains(&Action::SelectAll { sheet: bench.sheet }));
    bench.image(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
    bench.press_key(egui::Key::Escape, egui::Modifiers::NONE);
    assert!(bench.state.selection(bench.sheet).is_none());
}

/// #406: a modal window painted after the workbook gets the Esc, the typing
/// and the other keys: the grid behind stands aside. Here the real Formula
/// Functions window. Witness: remove `!modal_shown` from the grid guard.
#[test]
fn escape_closes_the_formula_functions_window_over_a_workbook() {
    let mut bench = Bench::new();
    bench.click_on("101");
    bench.state.dispatch(Action::OpenFormulaFunctions);
    bench.modal = Some(TestModal::FormulaFunctions);
    bench.image(Vec::new());
    bench.image(Vec::new());
    bench.seen.clear();
    bench.press_key(egui::Key::Escape, egui::Modifiers::NONE);
    assert!(bench.seen.contains(&Action::CloseFormulaFunctions));
    assert!(
        bench.state.selection(bench.sheet).is_some(),
        "the grid behind keeps its selection"
    );
}

/// #406: typing under a modal does not start a cell edit behind it.
#[test]
fn typing_under_a_modal_does_not_edit_the_cell_behind() {
    let mut bench = Bench::new();
    bench.click_on("101");
    bench.state.dispatch(Action::OpenFormulaFunctions);
    bench.modal = Some(TestModal::FormulaFunctions);
    bench.image(Vec::new());
    bench.image(Vec::new());
    bench.image(vec![egui::Event::Text("7".to_string())]);
    bench.image(Vec::new());
    assert!(bench.state.editing().is_none());
}

/// #406, S-F7: Esc closes every nature of modal window over a workbook the
/// grid had focused: twice when the window put the focus in a field (the
/// first Esc leaves the field), once otherwise.
#[test]
fn escape_cancels_every_modal_nature_over_a_focused_workbook() {
    for (modal, escapes) in [
        (TestModal::Settings, 2),
        (TestModal::Draft, 2),
        (TestModal::Wizard, 2),
        (TestModal::LiveSettings, 2),
        (TestModal::ReadOnly, 1),
        (TestModal::Confirm, 1),
    ] {
        let mut bench = Bench::new();
        bench.click_on("101");
        bench.modal = Some(modal);
        for _ in 0..4 {
            bench.image(Vec::new());
        }
        for pressed in 1..=escapes {
            assert_eq!(
                bench.cancels, 0,
                "{modal:?}: not cancelled before Esc {pressed}"
            );
            bench.press_key(egui::Key::Escape, egui::Modifiers::NONE);
        }
        assert!(bench.cancels >= 1, "{modal:?}: Esc x{escapes} cancels");
        assert!(
            bench.state.selection(bench.sheet).is_some(),
            "{modal:?}: the grid keeps its selection"
        );
    }
}

/// #423: while the Project Manager has the keyboard, a workbook in front
/// neither pastes nor moves its selection; the keys come back once the
/// panel's focus is gone. Witness: remove `project_manager::has_focus` from
/// the grid key guard.
#[test]
fn a_focused_project_manager_keeps_paste_and_arrows() {
    let mut bench = Bench::new();
    bench.click_on("101");
    bench.image(Vec::new());
    super::project_manager::set_focus_for_test(&bench.context, true);
    bench.seen.clear();
    bench.image(vec![egui::Event::Paste("1\t2".into())]);
    bench.press_key(egui::Key::ArrowDown, egui::Modifiers::NONE);
    assert!(
        !bench
            .seen
            .iter()
            .any(|action| matches!(action, Action::Paste { .. })),
        "no cell paste: {:?}",
        bench.seen
    );
    super::project_manager::set_focus_for_test(&bench.context, false);
    bench.image(vec![egui::Event::Paste("1\t2".into())]);
    assert!(
        bench
            .seen
            .iter()
            .any(|action| matches!(action, Action::Paste { .. })),
        "witness: without the panel focus the grid pastes"
    );
}

/// #406: the grid answers again once the modal has been gone for two
/// frames (the one-frame lag after a close is intended, no more).
/// Witness: make `modal_shown` ignore the frame number.
#[test]
fn escape_deselects_again_two_frames_after_the_modal_closed() {
    let mut bench = Bench::new();
    bench.click_on("101");
    bench.modal = Some(TestModal::ReadOnly);
    bench.image(Vec::new());
    bench.image(Vec::new());
    bench.modal = None;
    bench.image(Vec::new());
    bench.image(Vec::new());
    bench.press_key(egui::Key::Escape, egui::Modifiers::NONE);
    assert!(bench.state.selection(bench.sheet).is_none());
}

/// #548: the Esc that gives a text field of a content window back (Script
/// Settings, painted after the grid) is not the Esc that lifts the selection.
/// Witness: remove `field_had_focus` from the grid guard.
#[test]
fn escape_that_gives_a_field_back_keeps_the_selection() {
    let mut bench = Bench::new();
    bench.click_on("101");
    bench.image(Vec::new());
    super::page_layout::set_field_had_focus(&bench.context, true);
    bench.press_key(egui::Key::Escape, egui::Modifiers::NONE);
    assert!(bench.state.selection(bench.sheet).is_some());
}

/// #700: the Project Manager, painted before the workbook in the same pass,
/// takes the keyboard in frame N: the grid ignores the key of frame N, not
/// only that of frame N+1. Witness: build the inputs record before the
/// Project Manager is painted (or from the last frame's value).
#[test]
fn a_project_manager_that_takes_focus_this_frame_stops_the_grid_this_frame() {
    let mut bench = Bench::new();
    bench.click_on("101");
    bench.image(Vec::new());
    bench.seen.clear();
    bench.in_frame = Some(|ctx| {
        super::project_manager::set_focus_for_test(ctx, true);
    });
    bench.image(vec![egui::Event::Paste("1\t2".into())]);
    assert!(
        !bench
            .seen
            .iter()
            .any(|action| matches!(action, Action::Paste { .. })),
        "the grid pasted in the frame the panel took the keyboard: {:?}",
        bench.seen
    );
    bench.in_frame = Some(|ctx| {
        super::project_manager::set_focus_for_test(ctx, false);
    });
    bench.image(vec![egui::Event::Paste("1\t2".into())]);
    assert!(
        bench
            .seen
            .iter()
            .any(|action| matches!(action, Action::Paste { .. })),
        "witness: once the panel gives the keyboard back the grid pastes"
    );
}

/// #700: with no choice of the workbook, the x' row follows the preference in
/// the frame it changes (the default is read from the state, not from a value
/// published a frame earlier). Witness: `header_rows` ignoring the state.
#[test]
fn the_x_prime_row_follows_the_preference_in_the_same_frame() {
    let mut bench = Bench::new();
    bench.state.dispatch(Action::SetWorkbookHeaderDefaults {
        metadata: true,
        x_prime: false,
    });
    bench.image(Vec::new());
    let label = tr!("column-x-prime");
    assert!(
        bench.center_of(&label).is_none(),
        "x' hidden by the preference: {:?}",
        bench.texts()
    );
    bench.state.dispatch(Action::SetWorkbookHeaderDefaults {
        metadata: true,
        x_prime: true,
    });
    bench.image(Vec::new());
    assert!(
        bench.center_of(&label).is_some(),
        "x' shown in the frame after the change: {:?}",
        bench.texts()
    );
}

/// #700: "Send to" a graph whose active layer is the second one carries that
/// layer: the shell fills it into the target. Witness: `panel: 0` in
/// `graph_targets::targets`.
#[test]
fn send_to_graph_carries_the_active_layer_of_the_graph() {
    let mut bench = Bench::with_graph();
    let graph = bench.graph.expect("the bench holds a graph");
    super::graph_targets::publish(&bench.context, &[super::tab::Tab::Graph(graph)], [].iter());
    super::graph_window::set_published_active_panel(&bench.context, graph, 1);
    bench.image(Vec::new());
    let letter = letter(&bench, 0);
    bench.click_button(&letter, egui::PointerButton::Primary);
    bench.click_button(&letter, egui::PointerButton::Secondary);
    let title = super::graph_targets::targets(&bench.context, bench.state.tree())
        .remove(0)
        .title;
    let entry = tr!("workbook-send-to-graph", graph = title);
    bench.click_button(&entry, egui::PointerButton::Primary);
    assert!(
        bench.seen.iter().any(|action| matches!(
            action,
            Action::AddSeriesToGraph { graph: g, panel: 1, .. } if *g == graph
        )),
        "seen: {:?}",
        bench.seen
    );
}

#[test]
fn ctrl_click_on_cells_and_rows_composes_a_multiple_selection() {
    let mut bench = Bench::new();
    let sheet = bench.sheet;
    bench.click_on("101");
    bench.click_with("303", egui::Modifiers::COMMAND);
    assert!(bench.state.is_selected(sheet, bench.columns[0], 0));
    assert!(bench.state.is_selected(sheet, bench.columns[2], 2));
    assert!(!bench.state.is_selected(sheet, bench.columns[1], 1));
    // Ctrl+click on an already selected cell removes it.
    bench.click_with("101", egui::Modifiers::COMMAND);
    assert!(!bench.state.is_selected(sheet, bench.columns[0], 0));
    assert!(bench.state.is_selected(sheet, bench.columns[2], 2));
    // The row numbers: a single kind at a time.
    bench.click_on("1");
    bench.click_with("3", egui::Modifiers::COMMAND);
    assert!(bench.state.is_row_selected(sheet, 0));
    assert!(!bench.state.is_row_selected(sheet, 1));
    assert!(bench.state.is_row_selected(sheet, 2));
    assert!(!bench.state.is_selected(sheet, bench.columns[2], 1));
}

// --- Column width by identifier (#325) ------------------------

/// The letter of the visible column of rank `index` (the list changes with
/// additions and deletions, `bench.columns` does not).
fn visible_letter(bench: &Bench, index: usize) -> String {
    let (id, _, _) = bench.state.visible_columns(bench.sheet)[index].clone();
    format!(
        "{}({})",
        stokesforge_core::spreadsheet_name(index),
        role_label(bench.state.column_meta(id).role)
    )
}

fn let_frames_pass(bench: &mut Bench) {
    for _ in 0..3 {
        bench.image(Vec::new());
    }
}

/// Open the worksheet and paint it: no width sent, the project is not marked
/// modified. Witness: pushing the rendered width on every frame.
#[test]
fn opening_the_worksheet_sends_no_width() {
    let mut bench = Bench::new();
    let_frames_pass(&mut bench);
    assert_eq!(bench.widths_sent, 0);
    let actor = bench._session.handle().snapshot().unwrap();
    assert!(actor.column_widths.is_empty());
    assert_eq!(actor.geometry_revision, 0, "the project is not modified");
}

// --- Move ▸ submenu of the column letters (#319) -----------------------

/// Right-click on the worksheet's tab: the worksheet entry, grayed out without
/// a width, active with one, pushes all the columns of the worksheet. Proven
/// witnesses: an always active entry, or a single targeted column (red).
#[test]
fn the_tab_right_click_resets_the_whole_sheet() {
    let mut bench = Bench::new();
    bench.context.enable_accesskit();
    let name = bench.state.worksheets_of(bench.book)[0].1.clone();
    bench.image(Vec::new());
    bench.click_button(&name, egui::PointerButton::Secondary);
    let menu = read_menu(&bench);
    assert!(!menu_entry(&menu, &tr!("action-reset-sheet-column-widths")).1);

    let mut bench = Bench::new();
    // A column with a width of its own (the drag that sets one is proved on the grid's
    // crate bench).
    let widened = bench.columns[1];
    bench.state.dispatch(Action::SetColumnWidth {
        column: widened,
        width: 84.0,
    });
    bench.context.enable_accesskit();
    bench.image(Vec::new());
    bench.click_button(&name, egui::PointerButton::Secondary);
    let menu = read_menu(&bench);
    assert!(menu_entry(&menu, &tr!("action-reset-sheet-column-widths")).1);
    bench.click_on(&tr!("action-reset-sheet-column-widths"));
    assert!(
        bench.seen.contains(&Action::ResetColumnWidths {
            columns: bench.columns.clone()
        }),
        "{:?}",
        bench.seen
    );
}

/// An entry of the painted menu, read through accesskit: `(label, active, center)`.
type MenuEntry = (String, bool, egui::Pos2);

fn read_menu(bench: &Bench) -> Vec<MenuEntry> {
    let update = bench
        .last_frame
        .as_ref()
        .unwrap()
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("accesskit enabled by `open_move`");
    update
        .nodes
        .iter()
        .filter_map(|(_, node)| {
            let label = node.label()?.to_string();
            let label = label.strip_suffix(" ⏵").unwrap_or(&label).to_string();
            let bounds = node.bounds()?;
            Some((
                label,
                !node.is_disabled(),
                egui::pos2(
                    ((bounds.x0 + bounds.x1) / 2.0) as f32,
                    ((bounds.y0 + bounds.y1) / 2.0) as f32,
                ),
            ))
        })
        .collect()
}

fn menu_entry<'a>(menu: &'a [MenuEntry], label: &str) -> &'a MenuEntry {
    // A shortcut is written after the label ("Copy Ctrl+C").
    menu.iter()
        .find(|(text, _, _)| {
            text == label
                || text
                    .strip_prefix(label)
                    .is_some_and(|rest| rest.starts_with(" Ctrl+"))
        })
        .unwrap_or_else(|| panic!("entry {label:?} missing from {menu:#?}"))
}

/// Labels of the four entries of `Move ▸`, in the menu's order.
fn move_entries() -> [String; 4] {
    [
        tr!("action-move-columns-first"),
        tr!("action-move-columns-left"),
        tr!("action-move-columns-right"),
        tr!("action-move-columns-last"),
    ]
}

/// Right-click on the letter of the visible column `index`, then opening of
/// `Move ▸`: returns the painted menu (main and submenu).
fn open_move(bench: &mut Bench, index: usize) -> Vec<MenuEntry> {
    bench.context.enable_accesskit();
    bench.image(Vec::new());
    bench.click_button(
        &visible_letter(bench, index),
        egui::PointerButton::Secondary,
    );
    bench.click_on(&tr!("column-move"));
    read_menu(bench)
}

/// `Move ▸` between the clipboard and `Type ▸`, with its four entries in the
/// submenu's order.
#[test]
fn move_sits_between_the_clipboard_and_type_with_four_entries() {
    let mut bench = Bench::new();
    let menu = open_move(&mut bench, 1);
    let y = |label: String| menu_entry(&menu, &label).2.y;
    assert!(y(tr!("action-copy")) < y(tr!("column-move")), "{menu:#?}");
    assert!(y(tr!("action-paste")) < y(tr!("column-move")), "{menu:#?}");
    assert!(y(tr!("column-move")) < y(tr!("column-type")), "{menu:#?}");
    assert!(y(tr!("column-type")) < y(tr!("column-role")), "{menu:#?}");
    let ys: Vec<f32> = move_entries().into_iter().map(y).collect();
    assert!(ys.windows(2).all(|pair| pair[0] < pair[1]), "{ys:?}");
    assert_eq!(
        menu.iter()
            .filter(|(text, _, _)| text.starts_with("Move"))
            .count(),
        5,
        "Move and its four entries, nothing more: {menu:#?}"
    );
}

/// Graying out: all or nothing, by the same computation as the execution.
#[test]
fn move_entries_are_grayed_out_when_the_gesture_would_change_nothing() {
    let actives = |menu: &[MenuEntry]| -> Vec<bool> {
        move_entries()
            .iter()
            .map(|label| menu_entry(menu, label).1)
            .collect()
    };
    // A alone: already first, neither First nor Left.
    let mut bench = Bench::new();
    let menu = open_move(&mut bench, 0);
    assert_eq!(actives(&menu), [false, false, true, true], "A alone");
    // B alone: everything is possible.
    let mut bench = Bench::new();
    let menu = open_move(&mut bench, 1);
    assert_eq!(actives(&menu), [true, true, true, true], "B alone");
    // C alone: already last.
    let mut bench = Bench::new();
    let menu = open_move(&mut bench, 2);
    assert_eq!(actives(&menu), [true, true, false, false], "C alone");
    // A and C (non-contiguous): A blocks Left, C blocks Right, all or nothing.
    let mut bench = Bench::new();
    let (sheet, a, c) = (bench.sheet, bench.columns[0], bench.columns[2]);
    bench.state.select_column(sheet, a);
    bench.state.toggle_column_selection(sheet, c);
    bench.image(Vec::new());
    let menu = open_move(&mut bench, 0);
    assert_eq!(actives(&menu), [true, false, false, true], "A and C");
    // Whole rows have their own menu (#493): no `Move ▸` at all.
    let mut bench = Bench::new();
    bench.context.enable_accesskit();
    bench.state.select_row(bench.sheet, 1);
    bench.image(Vec::new());
    bench.click_button("102", egui::PointerButton::Secondary);
    assert!(!bench.texts().contains(&tr!("column-move")), "whole rows");
}

/// #493: whole rows of a sheet with no x' have the rows menu, Analysis
/// active, Plot grayed out (a click on it pushes nothing). Witness: with
/// the old fall-back the menu is the columns' one (it has `Type`).
#[test]
fn whole_rows_without_x_prime_offer_analysis_and_a_grayed_out_plot() {
    let mut bench = Bench::new();
    bench.context.enable_accesskit();
    bench.state.select_row(bench.sheet, 1);
    bench.image(Vec::new());
    bench.click_button("102", egui::PointerButton::Secondary);
    let menu = read_menu(&bench);
    assert!(
        menu_entry(&menu, &tr!("menu-analysis")).1,
        "Analysis active"
    );
    let plot = menu_entry(&menu, &tr!("workbook-plot-menu"));
    assert!(!plot.1, "Plot grayed out");
    let position = plot.2;
    bench.actions.clear();
    bench.image(vec![
        egui::Event::PointerMoved(position),
        egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
        egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        },
    ]);
    assert!(
        !bench
            .actions
            .iter()
            .any(|a| matches!(a, Action::PlotRows { .. } | Action::PlotColumns { .. })),
        "{:?}",
        bench.actions
    );
    bench.image(Vec::new());
    assert!(
        bench.texts().contains(&tr!("workbook-plot-menu")),
        "a greyed entry leaves the menu open (#764)"
    );
    assert!(!bench.texts().contains(&tr!("column-type")));
}

/// The active entry pushes `MoveColumns` on the selection, the grayed one does not.
#[test]
fn a_move_entry_pushes_the_action_on_the_selection() {
    let mut bench = Bench::new();
    let (sheet, b) = (bench.sheet, bench.columns[1]);
    open_move(&mut bench, 1);
    bench.click_on(&tr!("action-move-columns-left"));
    assert_eq!(
        bench
            .seen
            .iter()
            .filter(|action| matches!(action, Action::MoveColumns { .. }))
            .cloned()
            .collect::<Vec<_>>(),
        vec![Action::MoveColumns {
            sheet,
            columns: vec![b],
            to: ColumnMove::Left
        }]
    );
    // A grayed-out entry pushes nothing.
    let mut bench = Bench::new();
    open_move(&mut bench, 0);
    bench.click_on(&tr!("action-move-columns-left"));
    assert!(
        !bench
            .seen
            .iter()
            .any(|action| matches!(action, Action::MoveColumns { .. })),
        "{:?}",
        bench.seen
    );
}

// --- Row drag to a graph (#166) ------------------------------------

// --- "?" help of the F(x)= cell (#404) ---------------------------------

/// The centers of the images (icons) published through accesskit in the
/// last frame.
fn image_centers(bench: &Bench) -> Vec<egui::Pos2> {
    let update = bench
        .last_frame
        .as_ref()
        .unwrap()
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("accesskit enabled");
    update
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == egui::accesskit::Role::Image)
        .filter_map(|(_, node)| {
            let bounds = node.bounds()?;
            Some(egui::pos2(
                ((bounds.x0 + bounds.x1) / 2.0) as f32,
                ((bounds.y0 + bounds.y1) / 2.0) as f32,
            ))
        })
        .collect()
}

/// The icons painted while `field` of the first column is edited, with the
/// column-formula help preference at `help`.
fn icons_while_editing(field: HeaderField, help: bool) -> (Bench, Vec<egui::Pos2>) {
    let mut bench = Bench::new();
    bench.context.enable_accesskit();
    bench
        .context
        .all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
    bench.state.dispatch(Action::SetShowColumnFormulaHelp(help));
    let column = bench.columns[0];
    bench.state.begin_header_edit(column, field);
    for _ in 0..4 {
        bench.image(Vec::new());
    }
    assert!(bench.state.header_editing().is_some());
    let icons = image_centers(&bench);
    (bench, icons)
}

/// The "?" icon of the F(x)= cell is the one image that appears with the
/// preference on, only for the Formula field.
fn help_icon(field: HeaderField, help: bool) -> (Bench, Option<egui::Pos2>) {
    let (bench, with) = icons_while_editing(field, help);
    let (_, without) = icons_while_editing(field, false);
    let icon = with.into_iter().find(|center| {
        !without
            .iter()
            .any(|other| (*other - *center).length() < 1.0)
    });
    (bench, icon)
}

#[test]
fn the_formula_cell_shows_the_help_icon_only_while_edited_and_when_the_preference_is_on() {
    let (_, icon) = help_icon(HeaderField::Formula, true);
    assert!(icon.is_some(), "edited F(x)= cell: the icon");
    // Preference off: nothing more than without it.
    let (_, off) = icons_while_editing(HeaderField::Formula, false);
    let (_, on) = icons_while_editing(HeaderField::Formula, true);
    assert_eq!(on.len(), off.len() + 1);
    // Not edited: no icon either way.
    let mut bench = Bench::new();
    bench.context.enable_accesskit();
    for _ in 0..3 {
        bench.image(Vec::new());
    }
    let idle = image_centers(&bench).len();
    assert_eq!(idle, off.len(), "the edited cell without help adds nothing");
}

#[test]
fn the_other_header_fields_have_no_formula_help_icon() {
    for field in [
        HeaderField::LongName,
        HeaderField::Unit,
        HeaderField::Comment,
    ] {
        let (_, icon) = help_icon(field, true);
        assert!(icon.is_none(), "{field:?}");
    }
}

/// A press on the icon asks for the Formula Functions window (#402); the
/// pointer merely resting on it asks for nothing.
#[test]
fn pressing_the_help_icon_opens_the_formula_functions_window() {
    let (mut bench, icon) = help_icon(HeaderField::Formula, true);
    let icon = icon.expect("the icon");
    for _ in 0..3 {
        bench.image(vec![egui::Event::PointerMoved(icon)]);
    }
    assert!(
        !bench.seen.contains(&Action::OpenFormulaFunctions),
        "hovering opens nothing"
    );
    bench.image(vec![egui::Event::PointerButton {
        pos: icon,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }]);
    assert!(bench.seen.contains(&Action::OpenFormulaFunctions));
}

/// The bounds of the text field being edited, from the accessibility tree.
fn edited_field_bounds(bench: &Bench) -> egui::Rect {
    let update = bench
        .last_frame
        .as_ref()
        .unwrap()
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("accesskit enabled");
    let bounds = update
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == egui::accesskit::Role::TextInput)
        .filter_map(|(_, node)| node.bounds())
        .next()
        .expect("the edited field");
    egui::Rect::from_min_max(
        egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
        egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
    )
}

/// #410: the field keeps the whole width of the cell, as without the icon.
#[test]
fn the_help_icon_leaves_the_field_the_whole_cell_width() {
    let (with, _) = icons_while_editing(HeaderField::Formula, true);
    let (without, _) = icons_while_editing(HeaderField::Formula, false);
    let (with, without) = (edited_field_bounds(&with), edited_field_bounds(&without));
    assert!(
        (with.width() - without.width()).abs() < 0.5,
        "with the icon {with:?}, without {without:?}"
    );
}

/// #410: a refused entry tints the whole cell and paints no red frame.
#[test]
fn a_refused_grid_entry_tints_the_cell_and_draws_no_frame() {
    let mut bench = Bench::new();
    bench.context.enable_accesskit();
    let column = bench.columns[0];
    bench.state.begin_header_edit(column, HeaderField::Formula);
    bench.state.header_editing_mut().expect("editing").buffer = "Q+1".to_string();
    for _ in 0..4 {
        bench.image(Vec::new());
    }
    assert!(bench.state.header_edit_issue().is_some(), "refused text");
    let field = edited_field_bounds(&bench);
    let shapes = &bench.last_frame.as_ref().unwrap().shapes;
    let fill = theme::field_refused_fill();
    let tint = shapes.iter().find_map(|painted| match &painted.shape {
        egui::Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
        _ => None,
    });
    let tint = tint.expect("the tint of the cell");
    assert!(
        (tint.left() - field.left()).abs() < 0.5 && (tint.right() - field.right()).abs() < 0.5,
        "tint {tint:?}, cell {field:?}"
    );
    let framed = shapes.iter().any(|painted| match &painted.shape {
        egui::Shape::Rect(rect) => {
            rect.stroke.color == theme::field_refused_color() && rect.stroke.width > 0.0
        }
        _ => false,
    });
    assert!(!framed, "no red frame in the grid");
    assert_no_grid_line_under(&bench, tint);
}

/// #433: Enter on a text the field cannot read closes the field and writes
/// it; the cell keeps its red tint outside the edit. Escape writes nothing.
#[test]
fn enter_on_an_unreadable_formula_closes_the_field_and_keeps_the_tint() {
    let mut bench = Bench::new();
    bench.context.enable_accesskit();
    let column = bench.columns[0];
    bench.state.begin_header_edit(column, HeaderField::Formula);
    bench.state.header_editing_mut().expect("editing").buffer = "Q+1".to_string();
    for _ in 0..4 {
        bench.image(Vec::new());
    }
    bench.press_key(egui::Key::Enter, egui::Modifiers::NONE);
    assert!(bench.state.header_editing().is_none(), "the field closed");
    assert_eq!(
        bench.state.tree().formula_letters(column).as_deref(),
        Some("Q+1"),
        "the text is kept"
    );
    for _ in 0..3 {
        bench.image(Vec::new());
    }
    let fill = theme::field_refused_fill();
    let shapes = &bench.last_frame.as_ref().unwrap().shapes;
    assert!(
        shapes
            .iter()
            .any(|painted| matches!(&painted.shape, egui::Shape::Rect(rect) if rect.fill == fill)),
        "the cell stays tinted outside the edit"
    );

    let other = bench.columns[1];
    bench.state.begin_header_edit(other, HeaderField::Formula);
    bench.state.header_editing_mut().expect("editing").buffer = "Q+2".to_string();
    for _ in 0..3 {
        bench.image(Vec::new());
    }
    bench.press_key(egui::Key::Escape, egui::Modifiers::NONE);
    assert!(bench.state.header_editing().is_none());
    assert_eq!(
        bench.state.tree().formula_letters(other),
        None,
        "Esc cancels"
    );
}

/// #433: a comma range rewritten by the field paints the cell orange, not
/// red. Witness: without the tint of `rewritten_formula_state` the grid
/// paints nothing.
#[test]
fn a_rewritten_comma_range_paints_the_cell_orange() {
    let mut bench = Bench::new();
    bench.context.enable_accesskit();
    let (x, column) = (bench.columns[0], bench.columns[2]);
    bench.state.dispatch(Action::SetColumnRole {
        column: x,
        role: stokesforge_core::ColumnRole::X,
    });
    bench.state.begin_header_edit(column, HeaderField::Formula);
    bench.state.header_editing_mut().expect("editing").buffer = "max(B,101,103)".to_string();
    for _ in 0..4 {
        bench.image(Vec::new());
    }
    bench.press_key(egui::Key::Enter, egui::Modifiers::NONE);
    assert_eq!(
        bench.state.tree().formula_letters(column).as_deref(),
        Some("max(B, 101, 103)")
    );
    for _ in 0..3 {
        bench.image(Vec::new());
    }
    let shapes = &bench.last_frame.as_ref().unwrap().shapes;
    let orange = theme::field_clamped_fill();
    let red = theme::field_refused_fill();
    let has = |fill| {
        shapes
            .iter()
            .any(|painted| matches!(&painted.shape, egui::Shape::Rect(rect) if rect.fill == fill))
    };
    assert!(
        has(orange),
        "orange cell; issue {:?}; status {:?}",
        bench.state.formula_issue(column),
        bench.state.status().map(|s| s.text.clone())
    );
    assert!(!has(red), "not red");
}

/// Frames until the comma rewrite of column `column` shows (or not).
fn orange_after(bench: &mut Bench, frames: usize) -> bool {
    for _ in 0..frames {
        bench.image(Vec::new());
    }
    let orange = theme::field_clamped_fill();
    bench
        .last_frame
        .as_ref()
        .unwrap()
        .shapes
        .iter()
        .any(|painted| matches!(&painted.shape, egui::Shape::Rect(rect) if rect.fill == orange))
}

/// #433: the orange lives only while the column holds the rewritten
/// formula. Undone while it still runs, it goes at once; typed while the
/// cell was red and undone, it never appears. Witness: without both
/// `clear_formula_rewrite` in Undo and the `formula_rewrite_holds` check of
/// `take_formula_warning` (reached through `formula_rewrite_notice`) the
/// notice stays for its 10 s.
#[test]
fn the_orange_goes_with_the_formula_it_was_about() {
    let mut bench = Bench::new();
    bench.context.enable_accesskit();
    let (x, column) = (bench.columns[0], bench.columns[2]);
    bench.state.dispatch(Action::SetColumnRole {
        column: x,
        role: stokesforge_core::ColumnRole::X,
    });
    let type_formula = |bench: &mut Bench, text: &str| {
        bench.state.begin_header_edit(column, HeaderField::Formula);
        bench.state.header_editing_mut().expect("editing").buffer = text.to_string();
        bench.state.commit_header_edit();
    };
    type_formula(&mut bench, "max(B,101,103)");
    assert!(orange_after(&mut bench, 4), "orange while it holds");
    bench.state.dispatch(Action::Undo);
    assert!(!orange_after(&mut bench, 3), "undone: no orange");

    // Red first (A is the X of nothing here: reading A as a column fails),
    // then undone before the cell is ever valid.
    type_formula(&mut bench, "max(A,1,5)");
    bench.image(Vec::new());
    bench.state.dispatch(Action::Undo);
    assert!(!orange_after(&mut bench, 4), "never appears later");
}

/// #433: type `max(B,1,5)`, Enter, retype it, Enter, Ctrl+Z at once: undo
/// returns to the same stored formula, yet the orange goes (the first
/// warning was about the gesture now undone); Redo shows none either.
/// Witness: without `clear_formula_rewrite` in Undo the orange stays.
#[test]
fn undo_right_after_a_retyped_rewrite_ends_the_orange() {
    let mut bench = Bench::new();
    bench.context.enable_accesskit();
    let (x, column) = (bench.columns[0], bench.columns[2]);
    bench.state.dispatch(Action::SetColumnRole {
        column: x,
        role: stokesforge_core::ColumnRole::X,
    });
    for _ in 0..2 {
        bench.state.begin_header_edit(column, HeaderField::Formula);
        bench.state.header_editing_mut().expect("editing").buffer = "max(B,101,103)".to_string();
        bench.state.commit_header_edit();
        assert!(orange_after(&mut bench, 3), "orange after the rewrite");
    }
    bench.state.dispatch(Action::Undo);
    assert!(!orange_after(&mut bench, 3), "undone: no orange");
    bench.state.dispatch(Action::Redo);
    assert!(!orange_after(&mut bench, 3), "redone: no orange");
}

/// #429: a number an f64 cannot hold, typed in a data cell (or in the entry
/// row), tints the cell like a refused header entry; Enter keeps it open and
/// sends nothing, so no row is created.
#[test]
fn a_refused_number_in_a_cell_tints_it_and_keeps_it_open() {
    let mut bench = Bench::new();
    bench.context.enable_accesskit();
    let column = bench.columns[0];
    let entry = bench.state.entry_row(bench.sheet);
    for row in [0, entry] {
        let rows = bench.state.row_count(bench.sheet);
        bench.seen.clear();
        bench.state.begin_edit(column, row);
        bench.state.editing_mut().expect("editing").buffer = "1e400".to_string();
        for _ in 0..4 {
            bench.image(Vec::new());
        }
        assert!(bench.state.cell_edit_refusal().is_some(), "refused text");
        let field = edited_field_bounds(&bench);
        let shapes = &bench.last_frame.as_ref().unwrap().shapes;
        let fill = theme::field_refused_fill();
        let tint = shapes.iter().find_map(|painted| match &painted.shape {
            egui::Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
            _ => None,
        });
        let tint = tint.expect("the tint of the cell");
        assert!(
            (tint.left() - field.left()).abs() < 0.5 && (tint.right() - field.right()).abs() < 0.5,
            "tint {tint:?}, cell {field:?}"
        );
        let framed = shapes.iter().any(|painted| match &painted.shape {
            egui::Shape::Rect(rect) => {
                rect.stroke.color == theme::field_refused_color() && rect.stroke.width > 0.0
            }
            _ => false,
        });
        assert!(!framed, "no red frame in the grid");

        bench.press_key(egui::Key::Enter, egui::Modifiers::NONE);
        assert!(bench.state.editing().is_some(), "row {row}: still open");
        assert!(
            !bench.seen.iter().any(|action| matches!(
                action,
                Action::CommitCell { .. } | Action::CommitCellAndAdvance { .. }
            )),
            "row {row}: nothing committed"
        );
        assert_eq!(bench.state.row_count(bench.sheet), rows, "row {row}");
        bench.state.cancel_edit();
    }
}

/// #429: a valid number still commits with Enter.
#[test]
fn a_valid_number_in_a_cell_still_commits() {
    let mut bench = Bench::new();
    let column = bench.columns[0];
    bench.state.begin_edit(column, 0);
    bench.state.editing_mut().expect("editing").buffer = "1e300".to_string();
    for _ in 0..3 {
        bench.image(Vec::new());
    }
    bench.press_key(egui::Key::Enter, egui::Modifiers::NONE);
    assert!(bench.state.editing().is_none());
    assert!(bench
        .seen
        .iter()
        .any(|action| matches!(action, Action::CommitCellAndAdvance { .. })));
}

/// #471: in a detached window, with a dialog open in the main window, Enter
/// on a typed value keeps the cell open with its text, sends nothing and
/// notes the refusal for the root; once the dialog is closed, Enter writes
/// it. Witnesses: removing the guard in `edit_cell_widget`; `false` instead
/// of `hold` in its `show_pinned` (#711).
#[test]
fn a_value_typed_in_a_detached_cell_stays_open_while_a_dialog_is_open() {
    use super::window_band::{publish_dialog, take_refusals};
    use stokesforge_app_state::state::open_dialog::OpenDialog;
    let mut bench = Bench::new();
    let window = egui::ViewportId::from_hash_of("detached-grid");
    bench.viewport = window;
    publish_dialog(&bench.context, Some(OpenDialog::GraphProperties));
    let column = bench.columns[0];
    bench.state.begin_edit(column, 0);
    bench.state.editing_mut().expect("editing").buffer = "42".to_string();
    for _ in 0..3 {
        bench.image(Vec::new());
    }
    assert!(take_refusals(&bench.context).is_empty(), "no end yet");
    bench.press_key(egui::Key::Enter, egui::Modifiers::NONE);
    assert_eq!(
        bench.state.editing().map(|edit| edit.buffer.as_str()),
        Some("42"),
        "still open with its text"
    );
    assert!(!bench.seen.iter().any(|action| matches!(
        action,
        Action::CommitCell { .. } | Action::CommitCellAndAdvance { .. }
    )));
    assert_eq!(take_refusals(&bench.context), vec![window]);
    // The cursor did not move: the text is not selected, a keystroke appends.
    for _ in 0..3 {
        bench.image(Vec::new());
    }
    bench.image(vec![egui::Event::Text("7".into())]);
    assert_eq!(
        bench.state.editing().map(|edit| edit.buffer.as_str()),
        Some("427"),
        "typing after the refusal appends"
    );
    publish_dialog(&bench.context, None);
    bench.press_key(egui::Key::Enter, egui::Modifiers::NONE);
    assert!(bench.state.editing().is_none());
    assert!(bench
        .seen
        .iter()
        .any(|action| matches!(action, Action::CommitCellAndAdvance { .. })));
}

/// #471, #711: the same for a header field, whose refused Enter keeps the
/// cursor where it was. Witness: `false` instead of `hold` in the header's
/// `show_pinned`.
#[test]
fn a_name_typed_in_a_detached_header_stays_open_while_a_dialog_is_open() {
    use super::window_band::{publish_dialog, take_refusals};
    use stokesforge_app_state::state::open_dialog::OpenDialog;
    let mut bench = Bench::new();
    let window = egui::ViewportId::from_hash_of("detached-grid");
    bench.viewport = window;
    publish_dialog(&bench.context, Some(OpenDialog::GraphProperties));
    let column = bench.columns[0];
    bench.state.begin_header_edit(column, HeaderField::Formula);
    bench.state.header_editing_mut().expect("editing").buffer = "B*2".to_string();
    for _ in 0..3 {
        bench.image(Vec::new());
    }
    assert!(take_refusals(&bench.context).is_empty(), "no end yet");
    bench.press_key(egui::Key::Enter, egui::Modifiers::NONE);
    assert_eq!(take_refusals(&bench.context), vec![window]);
    for _ in 0..3 {
        bench.image(Vec::new());
    }
    bench.image(vec![egui::Event::Text("7".into())]);
    assert_eq!(
        bench
            .state
            .header_editing()
            .map(|edit| edit.buffer.as_str()),
        Some("B*27"),
        "typing after the refusal appends"
    );
}

/// No line of the grid crosses `tint`: a translucent fill over a line would
/// darken it.
fn assert_no_grid_line_under(bench: &Bench, tint: egui::Rect) {
    let shapes = &bench.last_frame.as_ref().unwrap().shapes;
    for painted in shapes {
        let egui::Shape::LineSegment { points, stroke } = &painted.shape else {
            continue;
        };
        // Grid lines only, not the text cursor.
        let grid = bench
            .context
            .global_style()
            .visuals
            .widgets
            .noninteractive
            .bg_stroke;
        if stroke.color != grid.color {
            continue;
        }
        let band = egui::Rect::from_two_pos(points[0], points[1])
            .expand2(egui::vec2(0.0, stroke.width / 2.0));
        let band = if points[0].y == points[1].y {
            band
        } else {
            egui::Rect::from_two_pos(points[0], points[1])
                .expand2(egui::vec2(stroke.width / 2.0, 0.0))
        };
        assert!(
            !band.intersects(tint),
            "the tint {tint:?} covers a grid line {points:?}"
        );
    }
}

/// #410: a formula whose column was deleted shows `#REF` as a tinted cell
/// between the lines, without the red frame.
#[test]
fn a_formula_that_lost_a_column_tints_its_box_and_draws_no_frame() {
    let mut bench = Bench::new();
    bench.context.enable_accesskit();
    let column = bench.columns[2];
    bench.state.begin_header_edit(column, HeaderField::Formula);
    bench.state.header_editing_mut().expect("editing").buffer = "B*2".to_string();
    bench.state.commit_header_edit();
    bench.state.select_column(bench.sheet, bench.columns[1]);
    bench
        .state
        .dispatch(Action::DeleteSelectedCells { sheet: bench.sheet });
    for _ in 0..4 {
        bench.image(Vec::new());
    }
    assert!(bench.state.formula_issue(column).is_some(), "#REF expected");
    let shapes = &bench.last_frame.as_ref().unwrap().shapes;
    let fill = theme::field_refused_fill();
    let tint = shapes
        .iter()
        .find_map(|painted| match &painted.shape {
            egui::Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
            _ => None,
        })
        .expect("the tint of the box");
    let framed = shapes.iter().any(|painted| match &painted.shape {
        egui::Shape::Rect(rect) => {
            rect.stroke.color == theme::field_refused_color() && rect.stroke.width > 0.0
        }
        _ => false,
    });
    assert!(!framed, "no red frame");
    assert_no_grid_line_under(&bench, tint);
}

/// #392: the text typed in a header-row field is in the normal colour,
/// not dimmed; the row label on the left keeps the gutter colour.
#[test]
fn header_row_field_text_is_normal_and_the_row_label_keeps_the_gutter_colour() {
    let mut bench = Bench::new();
    let column = bench.columns[0];
    bench.state.begin_header_edit(column, HeaderField::LongName);
    bench.state.header_editing_mut().expect("editing").buffer = "Wavelength".to_string();
    bench.state.commit_header_edit();
    for _ in 0..4 {
        bench.image(Vec::new());
    }
    let color_of = |text: &str| {
        bench
            .last_frame
            .as_ref()
            .unwrap()
            .shapes
            .iter()
            .find_map(|painted| match &painted.shape {
                egui::Shape::Text(shape) if shape.galley.job.text == text => {
                    Some(shape.galley.job.sections[0].format.color)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{text:?} not painted"))
    };
    let weak = bench.context.global_style().visuals.weak_text_color();
    assert_ne!(color_of("Wavelength"), weak, "the field text is not dimmed");
    assert_eq!(
        color_of(&tr!("column-long-name")),
        theme::gutter_text_color()
    );
}

/// The icon is gone as soon as the edit ends: no leftover layer.
#[test]
fn the_help_icon_disappears_when_the_edit_ends() {
    let (mut bench, icon) = help_icon(HeaderField::Formula, true);
    let icon = icon.expect("the icon");
    bench.state.cancel_header_edit();
    for _ in 0..3 {
        bench.image(Vec::new());
    }
    let layer = bench.context.layer_id_at(icon);
    assert!(
        layer.is_none_or(|layer| layer.order != egui::Order::Foreground),
        "{layer:?}"
    );
}
// ---- #534: cost of a frame on a wide worksheet (bench, run by hand) ----

/// Median, in milliseconds, of `frames` frames after two warm-up frames.
fn median_frame_ms(bench: &mut Bench, frames: usize) -> f64 {
    let position = egui::pos2(400.0, 300.0);
    for _ in 0..2 {
        bench.image(vec![egui::Event::PointerMoved(position)]);
    }
    let mut times: Vec<f64> = (0..frames)
        .map(|index| {
            let moved = position + egui::vec2(index as f32 % 2.0, 0.0);
            let start = std::time::Instant::now();
            bench.image(vec![egui::Event::PointerMoved(moved)]);
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

/// Widgets registered by the last pass of the bench's viewport.
fn widgets_in_last_pass(bench: &Bench) -> usize {
    bench.context.viewport(|viewport| {
        viewport
            .prev_pass
            .widgets
            .layers()
            .map(|(_, rects)| rects.len())
            .sum()
    })
}

/// Selection variants of the #534 bench.
#[derive(Clone, Copy, Debug)]
enum WideSelection {
    Nothing,
    OneCell,
    CellRectangle,
    Columns,
    CtrlA,
    Rows,
}

fn apply_wide_selection(bench: &mut Bench, selection: WideSelection) {
    let (sheet, first, last) = (
        bench.sheet,
        bench.columns[0],
        *bench.columns.last().unwrap(),
    );
    match selection {
        WideSelection::Nothing => {}
        WideSelection::OneCell => bench.state.select_cell(sheet, first, 3),
        WideSelection::CellRectangle => {
            bench.state.select_cell(sheet, first, 3);
            bench.state.extend_selection(sheet, last, 20);
        }
        WideSelection::Columns => {
            bench.state.select_column(sheet, first);
            bench.state.extend_column_selection(sheet, last);
        }
        WideSelection::CtrlA => bench.state.select_all(sheet),
        WideSelection::Rows => {
            bench.state.select_row(sheet, 0);
            bench.state.extend_row_selection(sheet, 150);
        }
    }
    bench.image(Vec::new());
}

fn wide_bench(columns: u32, all_header_rows: bool) -> Bench {
    let mut bench = Bench::with_shape(columns, 200, |c, r| f64::from(c * 100 + r));
    bench.size = egui::vec2(1920.0, 1080.0);
    bench.state.dispatch(Action::SetWorkbookHeaderDefaults {
        metadata: all_header_rows,
        x_prime: all_header_rows,
    });
    bench
        .state
        .dispatch(Action::SetWorkbookResultsRowDefault(all_header_rows));
    bench.image(Vec::new());
    bench
}

/// #534: frame cost of the workbook grid by width and selection. Run with
/// `cargo test --release -p stokesforge-app wide_sheet_frame_cost -- --ignored --nocapture`.
#[test]
#[ignore = "bench: #534 wide sheet frame cost"]
fn wide_sheet_frame_cost() {
    use WideSelection::*;
    println!("variant | header rows | frame ms at 10 / 100 / 1000 columns | widgets at 1000");
    for (name, selection) in [
        ("none", Nothing),
        ("one cell", OneCell),
        ("cell rectangle", CellRectangle),
        ("columns 1..n", Columns),
        ("Ctrl+A", CtrlA),
        ("whole rows", Rows),
    ] {
        for all_header_rows in [true, false] {
            let mut line = Vec::new();
            let mut widgets = 0;
            for columns in [10, 100, 1000] {
                let mut bench = wide_bench(columns, all_header_rows);
                apply_wide_selection(&mut bench, selection);
                line.push(format!("{:.2}", median_frame_ms(&mut bench, 10)));
                widgets = widgets_in_last_pass(&bench);
            }
            println!(
                "{name} | {} | {} | {widgets}",
                if all_header_rows { "all" } else { "off" },
                line.join(" / ")
            );
        }
    }
}

/// #534: egui-only twin: `TableBuilder` of 1000 columns by 30 rows, empty cells
/// against one label per cell, with the widgets of the pass.
#[test]
#[ignore = "bench: #534 wide sheet frame cost"]
fn wide_table_builder_alone_cost() {
    for columns in [10usize, 100, 1000] {
        for labels in [false, true] {
            let context = egui::Context::default();
            context.set_fonts(stokesforge_render_egui::font_definitions());
            let frame = || {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1920.0, 1080.0),
                    )),
                    ..Default::default()
                };
                let mut output = context.run_ui(input, |ui| {
                    egui::ScrollArea::horizontal().show(ui, |ui| {
                        TableBuilder::new(ui)
                            .columns(TableColumn::initial(80.0).at_least(40.0), columns)
                            .auto_shrink([false, false])
                            .header(20.0, |mut header| {
                                for _ in 0..columns {
                                    header.col(|ui| {
                                        if labels {
                                            ui.label("A");
                                        }
                                    });
                                }
                            })
                            .body(|body| {
                                body.rows(20.0, 30, |mut row| {
                                    for _ in 0..columns {
                                        row.col(|ui| {
                                            if labels {
                                                ui.label("1.5");
                                            }
                                        });
                                    }
                                });
                            });
                    });
                });
                output.textures_delta.clear();
            };
            for _ in 0..3 {
                frame();
            }
            let mut times: Vec<f64> = (0..10)
                .map(|_| {
                    let start = std::time::Instant::now();
                    frame();
                    start.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            times.sort_by(f64::total_cmp);
            let widgets: usize = context.viewport(|viewport| {
                viewport
                    .prev_pass
                    .widgets
                    .layers()
                    .map(|(_, rects)| rects.len())
                    .sum()
            });
            println!(
                "table {columns} cols x 30 rows, {}: {:.2} ms, {widgets} widgets",
                if labels {
                    "label per cell"
                } else {
                    "empty cells"
                },
                times[5]
            );
        }
    }
}

/// #534: the state queries the grid makes per cell, 30 rows by 1000 columns.
#[test]
#[ignore = "bench: #534 wide sheet frame cost"]
fn wide_sheet_state_queries_cost() {
    use WideSelection::*;
    let time = |label: &str, work: &mut dyn FnMut()| {
        work();
        let start = std::time::Instant::now();
        for _ in 0..5 {
            work();
        }
        println!(
            "  {label}: {:.3} ms",
            start.elapsed().as_secs_f64() * 1000.0 / 5.0
        );
    };
    for (name, selection) in [
        ("none", Nothing),
        ("one cell", OneCell),
        ("cell rectangle", CellRectangle),
        ("columns 1..n", Columns),
        ("Ctrl+A", CtrlA),
        ("whole rows", Rows),
    ] {
        let mut bench = wide_bench(1000, true);
        apply_wide_selection(&mut bench, selection);
        let (state, sheet, columns) = (&bench.state, bench.sheet, bench.columns.clone());
        println!("selection {name}, 30 rows x 1000 columns:");
        time("is_selected", &mut || {
            let mut hits = 0;
            for row in 0..30 {
                for column in &columns {
                    hits += usize::from(state.is_selected(sheet, *column, row));
                }
            }
            std::hint::black_box(hits);
        });
        if matches!(selection, Nothing) {
            time("cell_display", &mut || {
                for row in 0..30 {
                    for column in &columns {
                        std::hint::black_box(state.cell_display(*column, row));
                    }
                }
            });
            time("cell_is_numeric", &mut || {
                for row in 0..30 {
                    for column in &columns {
                        std::hint::black_box(state.cell_is_numeric(*column, row));
                    }
                }
            });
            time(
                "column_staleness (1000 columns, once per header)",
                &mut || {
                    for column in &columns {
                        std::hint::black_box(state.column_staleness(*column));
                    }
                },
            );
            time("visible_columns", &mut || {
                std::hint::black_box(state.visible_columns(sheet));
            });
            time("layout_key build", &mut || {
                let ids: Vec<NodeId> = state
                    .visible_columns(sheet)
                    .iter()
                    .map(|(id, _, _)| *id)
                    .collect();
                let widths: Vec<Option<u32>> = ids
                    .iter()
                    .map(|id| state.column_width(*id).map(f32::to_bits))
                    .collect();
                std::hint::black_box((state.snapshot().epoch, ids.clone(), widths));
            });
        }
    }
}

// ---- #534: column virtualization and keyboard follow ----

/// Ranks of the visible columns whose letter is painted in the last frame.
fn painted_letters(bench: &Bench) -> Vec<usize> {
    let texts: std::collections::HashSet<String> = bench.texts().into_iter().collect();
    let count = bench.state.visible_columns(bench.sheet).len();
    (0..count)
        .filter(|index| texts.contains(&visible_letter(bench, *index)))
        .collect()
}

/// Right edge of the grid's viewport in the bench: the vertical bar's strip is
/// reserved on the right.
fn viewport_right(bench: &Bench) -> f32 {
    bench.size.x - theme::scroll_bar_allocated_width()
}

/// Scrolls the grid horizontally by `delta` points (positive: towards the
/// last column) with the wheel, then lets the smooth scrolling finish.
fn scroll_right_by(bench: &mut Bench, delta: f32) {
    bench.image(vec![egui::Event::PointerMoved(egui::pos2(400.0, 300.0))]);
    bench.image(vec![egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(-delta, 0.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    }]);
    for _ in 0..60 {
        bench.image(Vec::new());
    }
}

/// A frame at 1000 columns registers about as many widgets as at 20. Witness:
/// put every column back in the table.
#[test]
fn a_wide_sheet_registers_the_widgets_of_its_visible_columns() {
    let few = widgets_in_last_pass(&wide_bench(20, false));
    let many = widgets_in_last_pass(&wide_bench(1000, false));
    assert!(many > 0 && few > 0);
    assert!(
        many <= 2 * few,
        "{many} widgets at 1000 columns, {few} at 20"
    );
}

/// Text of the first-row cell of the visible column `index` in `wide_bench`.
fn cell_text_of(index: usize) -> String {
    format!("{}", (index + 1) * 100 + 1)
}

/// ↓ below the last visible row scrolls the table vertically. Witness: same.
#[test]
fn the_down_arrow_scrolls_to_the_next_row() {
    let mut bench = Bench::with_shape(3, 200, |c, r| f64::from(c * 1000 + r));
    let painted_rows = |bench: &Bench| -> Vec<u32> {
        let texts = bench.texts();
        (1..=200u32)
            .filter(|r| texts.contains(&format!("{}", 1000 + r)))
            .collect()
    };
    let last_row = *painted_rows(&bench).last().unwrap();
    let lowest_y = bench.center_of(&format!("{}", 1000 + last_row)).unwrap().y;
    let fully_visible = last_row - 1;
    bench.click_on(&format!("{}", 1000 + fully_visible));
    for _ in 0..4 {
        bench.press_key(egui::Key::ArrowDown, egui::Modifiers::NONE);
    }
    for _ in 0..3 {
        bench.image(Vec::new());
    }
    let target = fully_visible + 4;
    assert_eq!(
        bench.cursor(),
        Some(GridCursor::Data(bench.columns[0], target as usize - 1))
    );
    let at = bench
        .center_of(&format!("{}", 1000 + target))
        .expect("the active row is painted");
    assert!(
        at.y <= lowest_y + 0.5,
        "no lower than the lowest row that was painted: {at:?} for {lowest_y}"
    );
}

// ---- #534: an entry keeps working when its cell is scrolled out of view ----

/// Scrolls the grid vertically by `delta` points (positive: towards the last
/// row) with the wheel, then lets the smooth scrolling finish.
fn scroll_down_by(bench: &mut Bench, delta: f32) {
    bench.image(vec![egui::Event::PointerMoved(egui::pos2(400.0, 300.0))]);
    bench.image(vec![egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -delta),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    }]);
    for _ in 0..60 {
        bench.image(Vec::new());
    }
}

/// Opens the editor of the first cell of the first column (double click) and
/// scrolls it out of the painted window: far to the right, or far down.
fn edit_first_cell_then_scroll_away(bench: &mut Bench, down: bool, text: &str) {
    bench.click_on(text);
    bench.click_on(text);
    let edit = bench.state.editing().expect("the cell opens its editor");
    assert_eq!((edit.column, edit.row), (bench.columns[0], 0));
    if down {
        scroll_down_by(bench, 1.0e5);
    } else {
        scroll_right_by(bench, 1.0e7);
    }
    assert!(
        bench.center_of(text).is_none(),
        "the edited cell is out of the painted window"
    );
    assert!(bench.state.editing().is_some(), "the entry is still open");
}

fn type_text(bench: &mut Bench, text: &str) {
    bench.image(vec![egui::Event::Text(text.to_string())]);
    bench.image(Vec::new());
}

/// Typed characters and Backspace reach the buffer of a cell scrolled out of
/// view, horizontally and vertically, and the first key brings the cell back
/// with the smallest scroll: it ends on the nearest edge (#681, like Excel).
/// Witness: drop the call to `paint_unpainted_edit` (the buffer stays "101"),
/// or the call to `follow_edit` (the cell stays out of the window).
#[test]
fn typing_in_a_cell_scrolled_out_of_view_reaches_its_buffer_and_brings_it_back() {
    for down in [false, true] {
        let mut bench = if down {
            Bench::with_shape(3, 200, |c, r| f64::from(c * 1000 + r))
        } else {
            wide_bench(1000, false)
        };
        let text = if down { "1001" } else { "101" };
        edit_first_cell_then_scroll_away(&mut bench, down, text);
        type_text(&mut bench, "abc");
        for _ in 0..6 {
            bench.image(Vec::new());
        }
        type_text(&mut bench, "d");
        bench.press_key(egui::Key::Backspace, egui::Modifiers::NONE);
        let edit = bench.state.editing().expect("still open");
        assert_eq!(edit.buffer, "abc", "down: {down}");
        let at = bench
            .center_of("abc")
            .unwrap_or_else(|| panic!("the cell is painted again (down: {down})"));
        // The cell was left of (or above) the view: it ends on that edge.
        if down {
            assert!(at.y > 0.0 && at.y < 220.0, "{at:?}");
        } else {
            assert!(at.x > 0.0 && at.x < 260.0, "{at:?}");
        }
    }
}

/// An arrow key in the editor moves the caret: that alone brings the cell
/// back (#681). Witness: arm the follow on a buffer change only.
#[test]
fn an_arrow_key_in_a_cell_scrolled_out_of_view_brings_it_back() {
    let mut bench = wide_bench(1000, false);
    edit_first_cell_then_scroll_away(&mut bench, false, "101");
    bench.press_key(egui::Key::ArrowLeft, egui::Modifiers::NONE);
    for _ in 0..6 {
        bench.image(Vec::new());
    }
    assert!(
        bench.center_of("101").is_some(),
        "the cell is painted again"
    );
}

/// A cell in view does not move the grid when typed into (#681). The cell is
/// in the middle of the view, so that a wrong left or top alignment would show
/// (at the first column and row it is clamped to 0). Witness: `follow_edit`
/// ignoring visibility (always `Some(left)` / `Some(row_top)`).
#[test]
fn typing_in_a_visible_cell_does_not_move_the_grid() {
    let mut bench = wide_bench(1000, false);
    let numeric = |bench: &Bench, wanted: std::ops::Range<f32>| {
        bench
            .texts()
            .into_iter()
            .filter(|text| text.len() >= 3 && text.chars().all(|c| c.is_ascii_digit()))
            .find(|text| {
                bench
                    .center_of(text)
                    .is_some_and(|at| wanted.contains(&at.x) && at.y > 200.0 && at.y < 600.0)
            })
            .expect("a cell in that part of the view")
    };
    let cell = numeric(&bench, 700.0..1000.0);
    let other = numeric(&bench, 1200.0..1500.0);
    bench.click_on(&cell);
    bench.click_on(&cell);
    assert!(bench.state.editing().is_some(), "the cell is open");
    let before = bench.center_of(&other);
    assert!(before.is_some(), "another cell is painted");
    type_text(&mut bench, "abc");
    for _ in 0..6 {
        bench.image(Vec::new());
    }
    assert_eq!(bench.center_of(&other), before, "nothing moved");
}

/// Enter in a cell scrolled out of view writes what was typed, goes down one
/// row and the grid scrolls back to the new cursor cell, on both axes.
/// Witness: drop the call to `paint_unpainted_edit` (nothing is written), or
/// the call to `follow_cursor`.
#[test]
fn enter_in_a_cell_scrolled_out_of_view_writes_it_and_scrolls_to_the_cursor() {
    for down in [false, true] {
        let mut bench = if down {
            Bench::with_shape(3, 200, |c, r| f64::from(c * 1000 + r))
        } else {
            wide_bench(1000, false)
        };
        let text = if down { "1001" } else { "101" };
        edit_first_cell_then_scroll_away(&mut bench, down, text);
        type_text(&mut bench, "abc");
        enter(&mut bench);
        assert_commit_pushed(&bench, 0, "abc");
        assert!(bench.state.editing().is_none(), "Enter closes the entry");
        let commit = bench
            .seen
            .iter()
            .find(|action| matches!(action, Action::CommitCellAndAdvance { .. }))
            .cloned()
            .unwrap();
        bench.state.dispatch(commit);
        for _ in 0..6 {
            bench.image(Vec::new());
        }
        assert_eq!(
            bench.cursor(),
            Some(GridCursor::Data(bench.columns[0], 1)),
            "down: {down}"
        );
        let next = if down { "1002" } else { "102" };
        let at = bench
            .center_of(next)
            .unwrap_or_else(|| panic!("the new cursor cell is painted (down: {down})"));
        assert!(
            at.x > 0.0 && at.y > 0.0 && at.x < bench.size.x && at.y < bench.size.y,
            "{at:?}"
        );
    }
}

/// Tab in a cell scrolled out of view writes it, moves to the next column and
/// the grid scrolls to it. Witness: same.
#[test]
fn tab_in_a_cell_scrolled_out_of_view_moves_to_the_next_column_and_scrolls() {
    let mut bench = wide_bench(1000, false);
    edit_first_cell_then_scroll_away(&mut bench, false, "101");
    type_text(&mut bench, "abc");
    bench.tab();
    assert!(bench.state.editing().is_none(), "Tab closes the entry");
    assert!(
        bench.seen.iter().any(|action| matches!(action,
            Action::CommitCell { column, row: 0, text }
            if *column == bench.columns[0] && text == "abc")),
        "seen: {:?}",
        bench.seen
    );
    for _ in 0..6 {
        bench.image(Vec::new());
    }
    assert_eq!(bench.cursor(), Some(GridCursor::Data(bench.columns[1], 0)));
    assert!(
        bench.center_of(&cell_text_of(1)).is_some(),
        "the next column is painted again"
    );
}

/// Escape in a cell scrolled out of view cancels the entry, writes nothing and
/// leaves the grid where it is. Witness: drop the call to
/// `paint_unpainted_edit` (the entry stays open).
#[test]
fn escape_in_a_cell_scrolled_out_of_view_cancels_without_scrolling() {
    let mut bench = wide_bench(1000, false);
    edit_first_cell_then_scroll_away(&mut bench, false, "101");
    type_text(&mut bench, "abc");
    for _ in 0..6 {
        bench.image(Vec::new());
    }
    let neighbour = bench.center_of("201");
    assert!(neighbour.is_some(), "the cell was brought back");
    bench.press_key(egui::Key::Escape, egui::Modifiers::NONE);
    for _ in 0..4 {
        bench.image(Vec::new());
    }
    assert!(bench.state.editing().is_none(), "Escape closes the entry");
    assert!(
        !bench.seen.iter().any(|action| matches!(
            action,
            Action::CommitCell { .. } | Action::CommitCellAndAdvance { .. }
        )),
        "nothing is written: {:?}",
        bench.seen
    );
    assert_eq!(bench.center_of("201"), neighbour, "the grid did not move");
}

/// Escape in an editor scrolled out of view, with nothing typed, closes it,
/// writes nothing and leaves the grid where it is: the cell stays unpainted
/// (#681). Witness: `follow_edit` armed on the close.
#[test]
fn escape_without_typing_in_a_cell_scrolled_out_of_view_does_not_scroll() {
    let mut bench = wide_bench(1000, false);
    edit_first_cell_then_scroll_away(&mut bench, false, "101");
    bench.press_key(egui::Key::Escape, egui::Modifiers::NONE);
    for _ in 0..6 {
        bench.image(Vec::new());
    }
    assert!(bench.state.editing().is_none(), "Escape closes the entry");
    assert!(
        !bench.seen.iter().any(|action| matches!(
            action,
            Action::CommitCell { .. } | Action::CommitCellAndAdvance { .. }
        )),
        "nothing is written: {:?}",
        bench.seen
    );
    assert!(bench.center_of("101").is_none(), "the grid did not move");
}

/// F2 on a selected cell scrolled out of view opens its editor and brings the
/// grid back to it at once, before any key is typed (#681, form 681-2, like
/// Excel). Witness: follow a just-opened editor only when it was opened by a
/// keystroke (`None => typed` in `follow_edit`).
#[test]
fn f2_on_a_cell_scrolled_out_of_view_brings_it_back() {
    let mut bench = wide_bench(1000, false);
    bench.click_on("101");
    assert!(bench.state.editing().is_none(), "one click only selects");
    scroll_right_by(&mut bench, 1.0e7);
    assert!(bench.center_of("101").is_none(), "the cell is out of view");
    bench.press_key(egui::Key::F2, egui::Modifiers::NONE);
    for _ in 0..6 {
        bench.image(Vec::new());
    }
    let edit = bench.state.editing().expect("F2 opens the editor");
    assert_eq!((edit.column, edit.row), (bench.columns[0], 0));
    let at = bench
        .center_of("101")
        .expect("the cell is painted again, before any key");
    assert!(at.x > 0.0 && at.x < 260.0, "on the left edge: {at:?}");
}

/// The entry comes back where it was when its cell scrolls back into view:
/// same text, same focus (the identifier does not depend on the position in
/// the table). Witness: identifier taken from `ui.id()`.
#[test]
fn a_cell_scrolled_out_and_back_keeps_its_text_and_its_focus() {
    let mut bench = wide_bench(1000, false);
    edit_first_cell_then_scroll_away(&mut bench, false, "101");
    type_text(&mut bench, "abc");
    scroll_right_by(&mut bench, -1.0e7);
    assert!(bench.state.editing().is_some());
    type_text(&mut bench, "d");
    assert_eq!(bench.state.editing().unwrap().buffer, "abcd");
}

/// A header field (Long Name) scrolled out of view behaves like a cell: typing
/// reaches it and brings it back (#681), Tab writes it, moves to the next
/// column and the grid follows. Witness: drop the call to `paint_unpainted_edit`.
#[test]
fn a_header_field_scrolled_out_of_view_is_typed_in_and_tab_scrolls() {
    let mut bench = wide_bench(1000, false);
    let (sheet, first) = (bench.sheet, bench.columns[0]);
    bench
        .state
        .select_header_field(sheet, first, HeaderField::LongName);
    bench.state.begin_header_edit(first, HeaderField::LongName);
    for _ in 0..3 {
        bench.image(Vec::new());
    }
    scroll_right_by(&mut bench, 1.0e7);
    assert!(!painted_letters(&bench).contains(&0));
    type_text(&mut bench, "Zed");
    for _ in 0..6 {
        bench.image(Vec::new());
    }
    assert_eq!(bench.state.header_editing().unwrap().buffer, "Zed");
    assert!(
        painted_letters(&bench).contains(&0),
        "typing brought the field back (#681)"
    );
    bench.tab();
    assert!(
        bench.state.header_editing().is_none(),
        "Tab closes the field"
    );
    for _ in 0..6 {
        bench.image(Vec::new());
    }
    assert_eq!(
        bench.cursor(),
        Some(GridCursor::Header(bench.columns[1], HeaderField::LongName))
    );
    assert!(
        painted_letters(&bench).contains(&1),
        "the grid scrolled back to the next column"
    );
}

fn press_event(pos: egui::Pos2) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }
}

/// Presses at `from` and moves to `to` in four steps (the pointer only).
fn press_and_drag(bench: &mut Bench, from: egui::Pos2, to: egui::Pos2) {
    bench.image(vec![egui::Event::PointerMoved(from)]);
    bench.image(vec![press_event(from)]);
    for step in 1..=4 {
        bench.image(vec![egui::Event::PointerMoved(
            from + (to - from) * (step as f32 / 4.0),
        )]);
    }
}

fn hold(bench: &mut Bench, frames: usize) {
    for _ in 0..frames {
        bench.image(Vec::new());
    }
}

fn release_at(bench: &mut Bench, pos: egui::Pos2) {
    bench.image(vec![egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    bench.image(Vec::new());
}

/// A wide bench whose frames are 0.1 s apart.
fn timed_wide_bench() -> Bench {
    let mut bench = wide_bench(1000, false);
    bench.step = Some(0.1);
    bench
}

fn first_painted(bench: &Bench) -> usize {
    painted_letters(bench)[0]
}

fn rank_of(bench: &Bench, column: NodeId) -> usize {
    bench.columns.iter().position(|id| *id == column).unwrap()
}

fn cursor_rank(bench: &Bench) -> usize {
    match bench.cursor() {
        Some(GridCursor::Data(column, _) | GridCursor::Header(column, _)) => rank_of(bench, column),
        other => panic!("no cursor: {other:?}"),
    }
}

fn cursor_row(bench: &Bench) -> usize {
    match bench.cursor() {
        Some(GridCursor::Data(_, row)) => row,
        other => panic!("no cell cursor: {other:?}"),
    }
}

/// The debug text of the viewport commands the last frame asked for.
fn commands(bench: &Bench) -> Vec<String> {
    bench
        .last_frame
        .as_ref()
        .and_then(|frame| frame.viewport_output.get(&bench.viewport))
        .map(|output| output.commands.iter().map(|c| format!("{c:?}")).collect())
        .unwrap_or_default()
}

fn repaint_requested(bench: &Bench) -> bool {
    bench
        .last_frame
        .as_ref()
        .and_then(|frame| frame.viewport_output.get(&bench.viewport))
        .is_some_and(|output| output.repaint_delay.is_zero())
}

/// Cell press, then the pointer past the right edge, hands off: the grid keeps
/// scrolling and the selection keeps growing. Witness: the call to
/// `grid_autoscroll` removed.
#[test]
fn a_cell_drag_past_the_right_edge_scrolls_the_grid_with_the_hand_still() {
    let mut bench = timed_wide_bench();
    let last_visible = *painted_letters(&bench).last().unwrap();
    let from = bench.center_of(&cell_text_of(0)).unwrap();
    let to = egui::pos2(viewport_right(&bench) + 40.0, from.y);
    press_and_drag(&mut bench, from, to);
    hold(&mut bench, 10);
    assert!(first_painted(&bench) > 0, "the grid scrolled");
    assert!(
        cursor_rank(&bench) > last_visible,
        "the selection went past the last column that was visible"
    );
}

/// A bigger push scrolls faster. Witness: a constant speed makes both equal.
#[test]
fn a_bigger_push_scrolls_further() {
    let scrolled = |push: f32| {
        let mut bench = timed_wide_bench();
        let from = bench.center_of(&cell_text_of(0)).unwrap();
        let to = egui::pos2(viewport_right(&bench) + push, from.y);
        press_and_drag(&mut bench, from, to);
        hold(&mut bench, 10);
        first_painted(&bench)
    };
    let (slow, fast) = (scrolled(20.0), scrolled(120.0));
    assert!(slow > 0 && fast > slow, "slow {slow}, fast {fast}");
}

/// Held past the edge the grid asks for repaints while it can move, and stops
/// asking at the end of the sheet. Witness: `request_repaint` removed (the
/// first), `has_room` ignored (the second).
#[test]
fn the_autoscroll_repaints_only_while_an_offset_can_move() {
    let mut bench = timed_wide_bench();
    let from = bench.center_of(&cell_text_of(0)).unwrap();
    let to = egui::pos2(viewport_right(&bench) + 40.0, from.y);
    press_and_drag(&mut bench, from, to);
    hold(&mut bench, 3);
    assert!(repaint_requested(&bench), "scrolling: repaint asked");
    // Left of the first column nothing can move.
    let mut bench = timed_wide_bench();
    let from = bench.center_of(&cell_text_of(2)).unwrap();
    let to = egui::pos2(-40.0, from.y);
    press_and_drag(&mut bench, from, to);
    hold(&mut bench, 3);
    assert_eq!(first_painted(&bench), 0);
    assert!(!repaint_requested(&bench), "nothing to scroll: no repaint");
}

/// Past the bottom: the rectangle grows with the scroll, a far cell is part of
/// it. Witness: the vertical axis dropped.
#[test]
fn a_cell_drag_past_the_bottom_grows_the_rectangle() {
    let mut bench = timed_wide_bench();
    let from = bench.center_of(&cell_text_of(0)).unwrap();
    let to = egui::pos2(from.x, bench.size.y + 40.0);
    press_and_drag(&mut bench, from, to);
    hold(&mut bench, 10);
    assert!(bench.center_of(&cell_text_of(0)).is_none(), "scrolled down");
    let row = cursor_row(&bench);
    assert!(row > 40, "row {row}");
    assert!(bench
        .state
        .is_selected(bench.sheet, bench.columns[0], row - 3));
    assert!(bench.state.is_selected(bench.sheet, bench.columns[0], 0));
}

/// Left and up scroll too. Witness: only the far edges handled.
#[test]
fn all_four_edges_scroll() {
    let mut bench = timed_wide_bench();
    scroll_right_by(&mut bench, 3000.0);
    let first = first_painted(&bench);
    assert!(first > 10);
    let y = bench.center_of(&cell_text_of(first + 3)).unwrap();
    let to = egui::pos2(-40.0, y.y);
    press_and_drag(&mut bench, y, to);
    hold(&mut bench, 5);
    assert!(first_painted(&bench) < first, "scrolled left");
}

/// From a row number: vertical only, whole rows; past the last row nothing is
/// added and no action is pushed. Witness: every zone treated as cells.
#[test]
fn a_row_number_drag_scrolls_vertically_only_and_stops_at_the_last_row() {
    let mut bench = timed_wide_bench();
    let from = bench.center_of("1").unwrap();
    let to = egui::pos2(viewport_right(&bench) + 40.0, from.y);
    press_and_drag(&mut bench, from, to);
    hold(&mut bench, 10);
    assert_eq!(first_painted(&bench), 0, "no horizontal scroll");
    release_at(&mut bench, from);

    let mut bench = timed_wide_bench();
    let from = bench.center_of("1").unwrap();
    let to = egui::pos2(from.x, bench.size.y + 40.0);
    press_and_drag(&mut bench, from, to);
    hold(&mut bench, 10);
    assert!(bench.center_of(&cell_text_of(0)).is_none(), "scrolled down");
    assert!(bench.state.selection(bench.sheet).unwrap().is_full_rows());
    assert!(bench.state.is_row_selected(bench.sheet, 40));
    let seen = bench.seen.len();
    bench.image(vec![egui::Event::PointerMoved(egui::pos2(
        from.x,
        bench.size.y + 400.0,
    ))]);
    hold(&mut bench, 15);
    assert!(
        bench.state.is_row_selected(bench.sheet, 199),
        "to the last row"
    );
    assert!(!bench.state.is_row_selected(bench.sheet, 200));
    assert_eq!(bench.seen.len(), seen, "no action");
}

/// A click and the other drags never scroll: a text drag in an editor, a drag
/// of columns onto a graph, and any pointer move after the release. Witness:
/// the marker never cleared / `grid_drag_in_progress` ignored.
#[test]
fn the_other_gestures_and_the_release_do_not_scroll() {
    // Editor text drag.
    let mut bench = timed_wide_bench();
    let from = bench.center_of(&cell_text_of(0)).unwrap();
    bench.state.begin_edit(bench.columns[0], 0);
    hold(&mut bench, 2);
    let to = egui::pos2(viewport_right(&bench) + 40.0, from.y);
    press_and_drag(&mut bench, from, to);
    hold(&mut bench, 10);
    assert_eq!(
        first_painted(&bench),
        0,
        "an editor text drag never scrolls"
    );

    // A drag of columns onto a graph.
    let mut bench = timed_wide_bench();
    let from = bench.center_of(&cell_text_of(0)).unwrap();
    let to = egui::pos2(from.x + 30.0, from.y);
    press_and_drag(&mut bench, from, to);
    DragPayload::<ColumnDragPayload>::begin(
        &bench.context,
        ColumnDragPayload {
            sheet: bench.sheet,
            columns: vec![bench.columns[0]],
        },
    );
    bench.image(vec![egui::Event::PointerMoved(egui::pos2(
        viewport_right(&bench) + 40.0,
        from.y,
    ))]);
    hold(&mut bench, 10);
    assert_eq!(
        first_painted(&bench),
        0,
        "a drag onto a graph never scrolls"
    );

    // After the release.
    let mut bench = timed_wide_bench();
    let from = bench.center_of(&cell_text_of(0)).unwrap();
    let out = egui::pos2(viewport_right(&bench) + 40.0, from.y);
    let to = out;
    press_and_drag(&mut bench, from, to);
    hold(&mut bench, 3);
    release_at(&mut bench, out);
    let rank = first_painted(&bench);
    hold(&mut bench, 10);
    bench.image(vec![egui::Event::PointerMoved(out + egui::vec2(5.0, 0.0))]);
    hold(&mut bench, 5);
    assert_eq!(first_painted(&bench), rank, "no scroll after the release");
}

/// A detached window scrolls the same way. Witness: the marker keyed on ROOT.
#[test]
fn a_detached_viewport_autoscrolls_too() {
    let mut bench = timed_wide_bench();
    bench.viewport = egui::ViewportId::from_hash_of("detached");
    hold(&mut bench, 4);
    let from = bench.center_of(&cell_text_of(0)).unwrap();
    let to = egui::pos2(viewport_right(&bench) + 40.0, from.y);
    press_and_drag(&mut bench, from, to);
    hold(&mut bench, 10);
    assert!(first_painted(&bench) > 0);
}

/// The pointer goes far past the right edge, even past the window: the grid
/// keeps scrolling. Witness: the pointer clamped to the window.
#[test]
fn a_pointer_outside_the_window_still_scrolls() {
    let mut bench = timed_wide_bench();
    let from = bench.center_of(&cell_text_of(0)).unwrap();
    let to = egui::pos2(bench.size.x + 300.0, from.y);
    press_and_drag(&mut bench, from, to);
    hold(&mut bench, 10);
    assert!(first_painted(&bench) > 0);
}

/// The grid never grabs the cursor nor changes its icon, past the edge or
/// not. Witness: a stray grab or cursor-position command, or an icon
/// set by the autoscroll.
#[test]
fn the_grid_never_holds_or_changes_the_cursor() {
    // Built apart: the cursor-lock guard bans the command names in sources.
    const GRAB: &str = concat!("Cursor", "Grab");
    const POSITION: &str = concat!("Cursor", "Position");
    let mut bench = timed_wide_bench();
    let from = bench.center_of(&cell_text_of(0)).unwrap();
    let mut seen = Vec::new();
    bench.image(vec![egui::Event::PointerMoved(from)]);
    bench.image(vec![press_event(from)]);
    for step in 1..=12 {
        bench.image(vec![
            egui::Event::PointerMoved(from + egui::vec2(160.0 * step as f32, 0.0)),
            egui::Event::MouseMoved(egui::vec2(160.0, 0.0)),
        ]);
        seen.extend(commands(&bench));
    }
    for _ in 0..5 {
        bench.image(Vec::new());
        seen.extend(commands(&bench));
    }
    assert!(first_painted(&bench) > 0, "scrolled all the same");
    assert!(
        seen.iter()
            .all(|c| !c.contains(GRAB) && !c.contains(POSITION) && !c.contains("Icon")),
        "{seen:?}"
    );
    let icon = bench
        .last_frame
        .as_ref()
        .unwrap()
        .platform_output
        .cursor_icon;
    assert_eq!(icon, egui::CursorIcon::Default, "the system cursor stays");
    release_at(&mut bench, from);
    assert!(commands(&bench).iter().all(|c| !c.contains("Cursor")));
}

// --- The pick mode (#630) -----------------------------------------------

/// A bench in the pick mode: the analysis (a correction) of the first column
/// is open and hidden, the second and third columns are acceptable references.
fn picking_bench() -> Bench {
    let mut bench = Bench::new();
    bench.state.dispatch(Action::OpenAnalysis {
        preset: stokesforge_app_state::analysis::Preset::Correct,
        sheet: bench.sheet,
        columns: vec![bench.columns[0]],
    });
    bench.state.dispatch(Action::StartAuxPick);
    assert!(bench.state.picking());
    bench.image(Vec::new());
    bench.image(Vec::new());
    bench
}

fn letter_of(bench: &Bench, letter: &str) -> String {
    bench
        .texts()
        .into_iter()
        .find(|text| text.starts_with(&format!("{letter}(")))
        .unwrap_or_else(|| panic!("no letter {letter} in {:?}", bench.texts()))
}

fn double_click_at(bench: &mut Bench, position: egui::Pos2) {
    bench.image(vec![egui::Event::PointerMoved(position)]);
    for _ in 0..2 {
        for pressed in [true, false] {
            bench.image(vec![egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
    }
    bench.image(Vec::new());
}

/// A click in a column letter or in a cell selects the column for the pick,
/// and only that: no grid selection, no entry (#630).
#[test]
fn while_picking_a_click_selects_the_column_and_nothing_else() {
    let mut bench = picking_bench();
    let second = bench.columns[1];
    let letter = letter_of(&bench, "B");
    bench.click_on(&letter);
    assert!(
        bench.seen.contains(&Action::SelectPickColumn(second)),
        "letter: {:?}",
        bench.seen
    );
    bench.seen.clear();
    // A cell of another column (a second click on the same one right away
    // would be a double click, which picks).
    let third = bench.columns[2];
    bench.click_on("302");
    assert!(
        bench.seen.contains(&Action::SelectPickColumn(third)),
        "cell: {:?}",
        bench.seen
    );
    assert!(
        bench.state.selection(bench.sheet).is_none(),
        "the grid selected nothing"
    );
    assert!(bench.state.editing().is_none());
    assert!(
        bench
            .seen
            .iter()
            .all(|a| matches!(a, Action::SelectPickColumn(_))),
        "{:?}",
        bench.seen
    );
}

/// Picking the references of a linear combination (#644): a plain click
/// selects, a Ctrl+click toggles the column into the selection and goes on,
/// adding nothing to the form before the confirm; the analysed column is
/// refused for both. Witness: the Ctrl+click read as a plain click pushes
/// `SelectPickColumn` and leaves one column painted.
#[test]
fn while_picking_references_a_ctrl_click_toggles_the_column_into_the_selection() {
    let mut bench = Bench::new();
    bench.state.dispatch(Action::OpenAnalysis {
        preset: stokesforge_app_state::analysis::Preset::Combination,
        sheet: bench.sheet,
        columns: vec![bench.columns[0]],
    });
    bench.state.dispatch(Action::StartReferencePick(0));
    assert!(bench.state.picking_references());
    bench.image(Vec::new());
    bench.image(Vec::new());
    let (analysed, b_col, c_col) = (bench.columns[0], bench.columns[1], bench.columns[2]);
    let pick_fill = theme::pick_mode_color().linear_multiply(0.35);
    let pick_letter = theme::pick_mode_color().gamma_multiply(0.42);
    let count_of = |bench: &Bench, color: egui::Color32| {
        bench
            .last_frame
            .as_ref()
            .unwrap()
            .shapes
            .iter()
            .filter(
                |painted| matches!(&painted.shape, egui::Shape::Rect(rect) if rect.fill == color),
            )
            .count()
    };
    let letter = letter_of(&bench, "B");
    bench.click_with(&letter, egui::Modifiers::COMMAND);
    assert!(
        bench.seen.contains(&Action::TogglePickColumn(b_col)),
        "{:?}",
        bench.seen
    );
    apply_seen(&mut bench);
    let one_column = count_of(&bench, pick_fill);
    assert!(one_column > 0);
    let letter = letter_of(&bench, "C");
    bench.click_with(&letter, egui::Modifiers::COMMAND);
    assert!(
        bench.seen.contains(&Action::TogglePickColumn(c_col)),
        "{:?}",
        bench.seen
    );
    apply_seen(&mut bench);
    assert_eq!(picked_columns(&bench), vec![b_col, c_col]);
    assert_eq!(count_of(&bench, pick_fill), 2 * one_column, "both painted");
    assert_eq!(count_of(&bench, pick_letter), 2);
    assert!(bench.state.picking(), "the mode goes on");
    let form = bench.state.analysis_form().unwrap();
    assert_eq!(form.references.len(), 1);
    assert!(form.references[0].is_none(), "nothing added before confirm");
    bench.seen.clear();
    // The analysed column is refused, with or without Ctrl.
    let analysed_letter = letter_of(&bench, "A");
    bench.click_with(&analysed_letter, egui::Modifiers::COMMAND);
    bench.click_on(&analysed_letter);
    assert!(
        bench.seen.iter().all(|a| !matches!(
            a,
            Action::TogglePickColumn(c) | Action::SelectPickColumn(c) if *c == analysed
        )),
        "{:?}",
        bench.seen
    );
}

/// A bench picking the references of a linear combination of the first
/// column: the second and third columns are acceptable, in that order.
fn picking_references_bench() -> Bench {
    let mut bench = Bench::new();
    bench.state.dispatch(Action::OpenAnalysis {
        preset: stokesforge_app_state::analysis::Preset::Combination,
        sheet: bench.sheet,
        columns: vec![bench.columns[0]],
    });
    bench.state.dispatch(Action::StartReferencePick(0));
    assert!(bench.state.picking_references());
    bench.image(Vec::new());
    bench.image(Vec::new());
    bench
}

/// Hands the actions the bench saw to the state, as the application does.
fn apply_seen(bench: &mut Bench) {
    for action in std::mem::take(&mut bench.seen) {
        bench.state.dispatch(action);
    }
    bench.image(Vec::new());
}

fn picked_columns(bench: &Bench) -> Vec<NodeId> {
    bench.state.pick_mode().unwrap().columns().to_vec()
}

/// Case 1 (#644 trial 644-2). Shift+click on a letter, after a plain click on
/// another column, selects the range between them, painted in the pick
/// colour like the single column; the analysed column outside is not.
/// Witness: a Shift+click read as a plain click pushes `SelectPickColumn`
/// and keeps one column; the anchor is the state's (`ExtendPickRange`
/// carries the clicked column only).
#[test]
fn while_picking_references_a_shift_click_on_a_letter_selects_the_range() {
    let mut bench = picking_references_bench();
    let (second, third) = (bench.columns[1], bench.columns[2]);
    let letter = letter_of(&bench, "B");
    bench.click_on(&letter);
    apply_seen(&mut bench);
    let pick_fill = theme::pick_mode_color().linear_multiply(0.35);
    let pick_letter = theme::pick_mode_color().gamma_multiply(0.42);
    let count_of = |bench: &Bench, color: egui::Color32| {
        bench
            .last_frame
            .as_ref()
            .unwrap()
            .shapes
            .iter()
            .filter(
                |painted| matches!(&painted.shape, egui::Shape::Rect(rect) if rect.fill == color),
            )
            .count()
    };
    let one_column = count_of(&bench, pick_fill);
    assert!(one_column > 0);
    let letter = letter_of(&bench, "C");
    bench.click_with(&letter, egui::Modifiers::SHIFT);
    assert!(
        bench.seen.contains(&Action::ExtendPickRange(third)),
        "{:?}",
        bench.seen
    );
    apply_seen(&mut bench);
    assert_eq!(picked_columns(&bench), vec![second, third]);
    assert_eq!(count_of(&bench, pick_fill), 2 * one_column);
    assert_eq!(count_of(&bench, pick_letter), 2, "two letters, not three");
}

/// Case 2. A drag across the letters selects the range dragged over, from
/// the column where the press began. Witness: a drag left to the overlay's
/// plain click handling pushes no `SelectPickRange`.
#[test]
fn while_picking_references_a_drag_across_the_letters_selects_the_range() {
    let mut bench = picking_references_bench();
    let (second, third) = (bench.columns[1], bench.columns[2]);
    let from = bench.center_of(&letter_of(&bench, "B")).unwrap();
    let to = bench.center_of(&letter_of(&bench, "C")).unwrap();
    bench.image(vec![egui::Event::PointerMoved(from)]);
    bench.image(vec![egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }]);
    for step in 1..=6 {
        let t = step as f32 / 6.0;
        bench.image(vec![egui::Event::PointerMoved(from + (to - from) * t)]);
    }
    bench.image(vec![egui::Event::PointerButton {
        pos: to,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    assert!(
        bench.seen.contains(&Action::SelectPickRange {
            from: second,
            to: third
        }),
        "{:?}",
        bench.seen
    );
    apply_seen(&mut bench);
    assert_eq!(picked_columns(&bench), vec![second, third]);
}

/// Case 3. A double click with a range selected keeps its single-column
/// meaning: that column at once, never the range. Witness: a double click
/// confirming the selection fills two rows.
#[test]
fn while_picking_references_a_double_click_with_a_range_picks_one_column() {
    let mut bench = picking_references_bench();
    let (second, third) = (bench.columns[1], bench.columns[2]);
    bench.state.dispatch(Action::SelectPickColumn(second));
    bench.state.dispatch(Action::SelectPickRange {
        from: second,
        to: third,
    });
    bench.image(Vec::new());
    assert_eq!(picked_columns(&bench).len(), 2);
    let at = bench.center_of(&letter_of(&bench, "B")).unwrap();
    double_click_at(&mut bench, at);
    assert!(
        bench.seen.contains(&Action::PickColumnNow(second)),
        "{:?}",
        bench.seen
    );
    apply_seen(&mut bench);
    assert!(!bench.state.picking());
    let form = bench.state.analysis_form().unwrap();
    assert_eq!(form.references.len(), 1, "one row, not the range");
    assert_eq!(form.references[0].as_ref().map(|r| r.y), Some(second));
}

/// A double click on the letter picks at once, and so does one on a cell of
/// the column (trial 630-7: the whole column, not only its letter). Witness:
/// the double click limited to the letter row fails the cell assertion.
#[test]
fn while_picking_a_double_click_anywhere_in_the_column_picks_at_once() {
    let mut bench = picking_bench();
    let second = bench.columns[1];
    let letter = letter_of(&bench, "B");
    let at = bench.center_of(&letter).unwrap();
    double_click_at(&mut bench, at);
    assert!(
        bench.seen.contains(&Action::PickColumnNow(second)),
        "{:?}",
        bench.seen
    );
    bench.seen.clear();
    let cell = bench.center_of("202").unwrap();
    double_click_at(&mut bench, cell);
    assert!(
        bench.seen.contains(&Action::PickColumnNow(second)),
        "{:?}",
        bench.seen
    );
}

/// A double click on a letter picks at once even when it follows two other
/// clicks closely (trial of #630: opening the workbook by a double click in
/// the Project Manager, then straight to the letter), or a first click that
/// selected the same column: egui reads such a second click as the *third*
/// of a series, not as a double click. The frames are 50 ms apart, as under a
/// busy machine. Witness: `Response::double_clicked` alone fails the first
/// two sequences; a slow second click (0.6 s later) selects only.
#[test]
fn while_picking_a_double_click_on_the_letter_picks_after_other_clicks() {
    let button = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let click = |bench: &mut Bench, pos: egui::Pos2| {
        bench.image(vec![button(pos, true)]);
        bench.image(vec![button(pos, false)]);
    };
    // (clicks made before the double click: far away twice, on the letter
    // once, none; frames without event between the two clicks of the pair)
    for (before_far, before_letter, gap, picks) in [
        (2, 0, 0, true),
        (0, 1, 0, true),
        (2, 1, 0, true),
        (0, 0, 0, true),
        (0, 0, 12, false),
    ] {
        let mut bench = picking_bench();
        bench.step = Some(0.05);
        let second = bench.columns[1];
        let at = bench.center_of(&letter_of(&bench, "B")).unwrap();
        let far = egui::pos2(5.0, 300.0);
        bench.image(vec![egui::Event::PointerMoved(far)]);
        for _ in 0..before_far {
            click(&mut bench, far);
        }
        bench.image(vec![egui::Event::PointerMoved(at)]);
        bench.image(Vec::new());
        for _ in 0..before_letter {
            click(&mut bench, at);
        }
        click(&mut bench, at);
        for _ in 0..gap {
            bench.image(Vec::new());
        }
        click(&mut bench, at);
        bench.image(Vec::new());
        assert_eq!(
            bench.seen.contains(&Action::PickColumnNow(second)),
            picks,
            "far {before_far}, letter {before_letter}, gap {gap}: {:?}",
            bench.seen
        );
    }
}

/// A refused column (here the analysed one) does nothing on click and says
/// why on hover; witness: outside the pick mode a click on a letter pushes
/// no pick action and selects the column as usual.
#[test]
fn while_picking_a_refused_column_does_nothing() {
    let mut bench = picking_bench();
    let letter = letter_of(&bench, "A");
    bench.click_on(&letter);
    assert!(bench.seen.is_empty(), "{:?}", bench.seen);
    // Witness.
    let mut normal = Bench::new();
    let letter = letter_of(&normal, "B");
    normal.click_on(&letter);
    assert!(normal
        .seen
        .iter()
        .all(|a| !matches!(a, Action::SelectPickColumn(_))));
    assert!(normal.state.selection(normal.sheet).is_some());
}

/// The column selected by the pick is painted the way a column selected by a
/// click on its letter is (the same cells and letter row, by the same fills),
/// in the pick mode's colour instead of the accent (#630, trial 630-5),
/// whatever the pointer hovers. Witness: the cells painted in the accent
/// (`selection_fill` ignoring the mode) break the colour assertions; an
/// overlay of its own breaks the count.
#[test]
fn while_picking_the_selected_column_is_painted_like_a_selection_in_the_pick_colour() {
    let fills = |bench: &Bench| -> Vec<(egui::Rect, egui::Color32)> {
        bench
            .last_frame
            .as_ref()
            .unwrap()
            .shapes
            .iter()
            .filter_map(|painted| match &painted.shape {
                egui::Shape::Rect(rect) if rect.fill != egui::Color32::TRANSPARENT => {
                    Some((rect.rect, rect.fill))
                }
                _ => None,
            })
            .collect()
    };
    let count_of = |bench: &Bench, color: egui::Color32| {
        fills(bench)
            .iter()
            .filter(|(_, fill)| *fill == color)
            .count()
    };
    let accent_fill = |bench: &Bench| {
        bench
            .context
            .global_style()
            .visuals
            .selection
            .bg_fill
            .linear_multiply(0.35)
    };
    let pick_fill = theme::pick_mode_color().linear_multiply(0.35);
    let pick_letter = theme::pick_mode_color().gamma_multiply(0.42);
    let mut bench = picking_bench();
    let second = bench.columns[1];
    assert_eq!(count_of(&bench, pick_fill), 0, "nothing is selected");
    bench.state.dispatch(Action::SelectPickColumn(second));
    bench.image(Vec::new());
    // The pointer over a refused and over an acceptable column adds nothing.
    for letter in ["A", "C"] {
        let at = bench.center_of(&letter_of(&bench, letter)).unwrap();
        bench.image(vec![egui::Event::PointerMoved(at)]);
        bench.image(Vec::new());
    }
    let picked_cells = count_of(&bench, pick_fill);
    assert!(picked_cells > 0, "the cells of the column are painted");
    assert_eq!(count_of(&bench, accent_fill(&bench)), 0, "no accent");
    assert_eq!(
        count_of(&bench, pick_letter),
        1,
        "its letter row looks selected"
    );
    // The same column selected by a click on its letter: the same shapes, in
    // the accent.
    let mut normal = Bench::new();
    normal.click_on(&letter_of(&normal, "B"));
    normal.image(Vec::new());
    assert_eq!(count_of(&normal, accent_fill(&normal)), picked_cells);
    assert_eq!(
        count_of(&normal, theme::header_letter_row_selected_fill()),
        1
    );
    assert_eq!(
        fills(&bench).len(),
        fills(&normal).len(),
        "no shape of its own"
    );
}

/// A selection made before the pick (the analysed column, selected to open
/// the analysis) keeps the accent while picking: only the column the pick
/// selects takes the pick colour (#644, trial 644-1). Witness: `selection_fill`
/// or `column_gutter_fill` switching on `picking()` instead of `pick_selects`
/// paints the earlier selection in the pick colour.
#[test]
fn while_picking_an_earlier_selection_keeps_the_accent() {
    let mut bench = Bench::new();
    bench.click_on(&letter_of(&bench, "A"));
    bench.image(Vec::new());
    let accent = bench
        .context
        .global_style()
        .visuals
        .selection
        .bg_fill
        .linear_multiply(0.35);
    let count_of = |bench: &Bench, color: egui::Color32| {
        bench
            .last_frame
            .as_ref()
            .unwrap()
            .shapes
            .iter()
            .filter(
                |painted| matches!(&painted.shape, egui::Shape::Rect(rect) if rect.fill == color),
            )
            .count()
    };
    let selected_cells = count_of(&bench, accent);
    assert!(selected_cells > 0, "column A is selected");
    bench.state.dispatch(Action::OpenAnalysis {
        preset: stokesforge_app_state::analysis::Preset::Correct,
        sheet: bench.sheet,
        columns: vec![bench.columns[0]],
    });
    bench.state.dispatch(Action::StartAuxPick);
    assert!(bench.state.picking());
    bench.image(Vec::new());
    bench.image(Vec::new());
    let pick_fill = theme::pick_mode_color().linear_multiply(0.35);
    let pick_letter = theme::pick_mode_color().gamma_multiply(0.42);
    assert_eq!(count_of(&bench, pick_fill), 0, "nothing picked yet");
    assert_eq!(
        count_of(&bench, pick_letter),
        0,
        "no letter in the pick colour"
    );
    assert_eq!(
        count_of(&bench, accent),
        selected_cells,
        "A keeps the accent"
    );
    assert_eq!(
        count_of(&bench, theme::header_letter_row_selected_fill()),
        1
    );
}

/// #722: the first paint of a window while picking only learns the refusal count,
/// it does not flash (a refusal counted before this window existed was not made in it).
/// Witness: flash on first sight (`seen.is_some_and(..)` replaced by "no `seen`, or a
/// different count"): the first paint then has a second stroke.
#[test]
fn the_first_paint_while_picking_learns_the_refusal_count_without_flashing() {
    let mut bench = picking_bench();
    bench.state.dispatch(Action::Undo);
    let context = bench.context.clone();
    let state = &bench.state;
    let output = frame_in_after(
        &context,
        bench.viewport,
        bench.size,
        Vec::new(),
        None,
        |ui| {
            crate::app::pick_mode::paint_frame(ui.ctx(), state);
        },
    );
    let strokes = output
        .shapes
        .iter()
        .filter(|painted| {
            matches!(&painted.shape, egui::Shape::Rect(rect)
                if rect.stroke.width == theme::pick_mode_stroke().width)
        })
        .count();
    assert_eq!(strokes, 1, "the frame alone, no flash");
}

/// The frame of the mode is painted in `pick_mode_stroke` while picking and
/// not otherwise, and flashes when a gesture is refused.
#[test]
fn the_pick_frame_is_painted_only_while_picking_and_flashes_on_a_refusal() {
    let mut bench = picking_bench();
    // The strokes of the frame layer: the violet frame, then, while it
    // flashes, a second one over it.
    let frame_strokes = |bench: &Bench| {
        bench
            .last_frame
            .as_ref()
            .unwrap()
            .shapes
            .iter()
            .filter(|painted| {
                matches!(&painted.shape, egui::Shape::Rect(rect)
                    if rect.stroke.width == theme::pick_mode_stroke().width)
            })
            .count()
    };
    let violet = |bench: &Bench| {
        bench
            .last_frame
            .as_ref()
            .unwrap()
            .shapes
            .iter()
            .any(|painted| {
                matches!(&painted.shape, egui::Shape::Rect(rect)
                if rect.stroke.color == theme::pick_mode_stroke().color)
            })
    };
    let paint = |bench: &mut Bench| {
        let (state, context) = (&bench.state, bench.context.clone());
        let output = frame_in_after(
            &context,
            bench.viewport,
            bench.size,
            Vec::new(),
            None,
            |ui| {
                crate::app::pick_mode::paint_frame(ui.ctx(), state);
            },
        );
        bench.last_frame = Some(output);
    };
    paint(&mut bench);
    assert!(violet(&bench));
    assert_eq!(frame_strokes(&bench), 1, "the frame alone");
    // A refused gesture: the next paints flash dark red over the frame.
    bench.state.dispatch(Action::Undo);
    paint(&mut bench);
    paint(&mut bench);
    assert_eq!(frame_strokes(&bench), 2, "the flash is painted over it");
    // Witness: not picking, no frame.
    bench.state.dispatch(Action::CancelPick);
    paint(&mut bench);
    assert!(!violet(&bench));
    assert_eq!(frame_strokes(&bench), 0);
}
