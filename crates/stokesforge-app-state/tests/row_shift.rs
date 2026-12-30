//! "Transposed sheet affected" (#773): a deletion of cells at or above a row
//! that a followed transposed sheet reads opens the window of #306 with the
//! sheets and rows concerned (`Close` does nothing, `Undo` undoes the
//! gesture). Nothing else opens it: a row is only known by its number.

use stokesforge_app_state::i18n::{self, Language};
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_commands::{Command, MacroKind};
use stokesforge_core::{
    Column, ColumnFormula, ColumnMeta, ColumnRole, ColumnType, FormulaPart, NodeId, Project,
    ValueBlock,
};
use stokesforge_session::Session;

/// The rows (0-based) the transposed sheet of the setup follows.
const FOLLOWED: [usize; 2] = [1, 2];

struct Setup {
    _language: i18n::LanguageGuard,
    session: Session,
    state: AppState,
    sheet: NodeId,
    /// `X` (X role), then `S0`, `S1`, `S2` (Y), five rows each.
    cols: Vec<NodeId>,
    transposed: NodeId,
}

/// `[Book]Sheet1` with an X column and three Y columns, and its followed
/// transposed sheet of the rows [`FOLLOWED`]. `prepare` changes the project
/// before the session owns it.
fn setup_with(prepare: impl FnOnce(&mut Project, NodeId, &[NodeId], NodeId)) -> Setup {
    let language = i18n::test_language(Language::English);
    let mut project = Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let sheet = project.tree().children(book).unwrap()[0];
    let cols: Vec<NodeId> = ["X", "S0", "S1", "S2"]
        .iter()
        .enumerate()
        .map(|(c, name)| {
            let data: Vec<f64> = (0..5).map(|r| (r * 10 + c) as f64).collect();
            let mut column = Column::from_f64(&data);
            column.set_meta(ColumnMeta {
                role: if c == 0 { ColumnRole::X } else { ColumnRole::Y },
                ..ColumnMeta::default()
            });
            project.add_column(sheet, None, Some(name), column).unwrap()
        })
        .collect();
    let transposed = project.transpose_rows(sheet, &FOLLOWED).unwrap();
    prepare(&mut project, sheet, &cols, transposed);
    let session = Session::spawn(project, None).unwrap();
    let state = AppState::new_with_preferences(
        session.handle(),
        String::new(),
        stokesforge_app_state::preferences::Preferences::load_from(None),
    )
    .unwrap();
    Setup {
        _language: language,
        session,
        state,
        sheet,
        cols,
        transposed,
    }
}

fn setup() -> Setup {
    setup_with(|_, _, _, _| {})
}

/// Gives `column` the formula `=read*2`.
fn set_formula(project: &mut Project, column: NodeId, read: NodeId) {
    let formula = ColumnFormula::from_parts(vec![
        FormulaPart::Column(read),
        FormulaPart::Text("*2".into()),
    ]);
    let meta = project
        .tree()
        .node(column)
        .and_then(|n| n.as_column())
        .unwrap()
        .meta()
        .clone();
    project
        .set_column_meta(
            column,
            ColumnMeta {
                formula: Some(formula),
                ..meta
            },
        )
        .unwrap();
}

/// Deletes (the second Delete) the cells of `column` from `first` to `last`.
fn delete_cells(s: &mut Setup, column: NodeId, first: usize, last: usize) {
    s.state.select_cell(s.sheet, column, first);
    s.state.extend_selection(s.sheet, column, last);
    s.state
        .dispatch(Action::DeleteSelectedCells { sheet: s.sheet });
}

fn delete_row(s: &mut Setup, row: usize) {
    s.state.select_row(s.sheet, row);
    s.state
        .dispatch(Action::DeleteSelectedCells { sheet: s.sheet });
}

/// The values of the "Row N" columns of the transposed sheet.
fn followed_values(s: &Setup) -> Vec<Vec<String>> {
    let tree = s.state.tree();
    tree.children(s.transposed)
        .unwrap()
        .iter()
        .skip(1)
        .map(|&c| (0..3).map(|r| s.state.cell_text(c, r)).collect())
        .collect()
}

fn lines(rows: &str) -> Option<Vec<String>> {
    Some(vec![format!("[Book]Sheet1\u{1D40}: {rows}")])
}

#[test]
fn deleting_a_row_above_or_a_followed_row_names_the_sheet_and_its_rows() {
    for (deleted, expected) in [
        (0, lines("Row 2, Row 3")),
        (1, lines("Row 2, Row 3")),
        (2, lines("Row 3")),
        (3, None),
    ] {
        let mut s = setup();
        delete_row(&mut s, deleted);
        assert_eq!(s.state.column_use_lines(), expected, "row {deleted}");
    }
}

#[test]
fn the_window_says_its_own_title_sentence_and_note_in_red() {
    let mut s = setup();
    delete_row(&mut s, 0);
    assert_eq!(
        s.state.column_use_title().as_deref(),
        Some("Transposed sheet affected")
    );
    assert_eq!(
        s.state.column_use_message().as_deref(),
        Some("This deletion changes the data read by:")
    );
    assert_eq!(
        s.state.column_use_note().as_deref(),
        Some("A transposed sheet follows a row number, not its content.")
    );
    assert!(s.state.column_use_is_alert());
}

#[test]
fn only_a_column_that_feeds_the_rows_counts() {
    let mut s = setup();
    let c = s.cols.clone();
    delete_cells(&mut s, c[2], 0, 0);
    assert_eq!(s.state.column_use_lines(), lines("Row 2, Row 3"));
    drop(s);

    let mut s = setup();
    let c = s.cols.clone();
    delete_cells(&mut s, c[0], 0, 0);
    assert_eq!(s.state.column_use_lines(), None, "nothing reads X");
    drop(s);

    // S2 = X * 2, so X now feeds the rows.
    let mut s = setup_with(|p, _, c, _| set_formula(p, c[3], c[0]));
    let c = s.cols.clone();
    delete_cells(&mut s, c[0], 0, 0);
    assert_eq!(s.state.column_use_lines(), lines("Row 2, Row 3"));
}

#[test]
fn a_row_beyond_the_end_of_the_deleted_column_has_nothing_to_lose() {
    // S1 stops after its first row: no followed row has a cell in it.
    let mut s = setup_with(|p, _, c, _| {
        p.set_length(c[2], 1).unwrap();
    });
    let c = s.cols.clone();
    delete_cells(&mut s, c[2], 0, 0);
    assert_eq!(s.state.column_use_lines(), None);
}

#[test]
fn a_sheet_that_does_not_follow_is_not_listed() {
    let mut unchecked = setup_with(|p, _, _, t| p.set_transpose_auto(t, false).unwrap());
    delete_row(&mut unchecked, 0);
    assert_eq!(unchecked.state.column_use_lines(), None, "box unchecked");
    drop(unchecked);

    let mut edited = setup();
    let row = edited.state.tree().children(edited.transposed).unwrap()[1];
    edited
        .session
        .handle()
        .execute(Command::SetCells {
            column: row,
            start: 0,
            values: ValueBlock::from_texts(ColumnType::Numeric, &["123"]).0,
            expected_version: None,
        })
        .unwrap();
    edited.state.refresh();
    delete_row(&mut edited, 0);
    assert_eq!(edited.state.column_use_lines(), None, "values edited");
}

#[test]
fn clearing_scripts_and_formula_removal_open_nothing() {
    let mut s = setup_with(|p, _, c, _| set_formula(p, c[3], c[0]));
    let c = s.cols.clone();
    // The first Delete, Backspace and Cut clear without moving anything.
    s.state.select_row(s.sheet, 0);
    s.state
        .dispatch(Action::ClearSelectedCells { sheet: s.sheet });
    assert_eq!(s.state.column_use_lines(), None, "clear");
    s.state.select_column(s.sheet, c[3]);
    s.state
        .dispatch(Action::RemoveFormulaKeepData { sheet: s.sheet });
    assert_eq!(s.state.column_use_lines(), None, "remove formula");
    // What a script does: the command, not the gesture of the grid.
    s.state.dispatch(Action::DeleteRows {
        sheet: s.sheet,
        at: 0,
        count: 1,
    });
    assert_eq!(s.state.column_use_lines(), None, "script deletion");
}

#[test]
fn a_refused_deletion_opens_nothing() {
    let mut s = setup();
    // Another client holds a macro open: the actor refuses the command.
    let other = s.session.handle();
    other.begin_macro(MacroKind::Script).unwrap();
    delete_row(&mut s, 0);
    assert!(s.state.status().unwrap().is_error(), "witness: refused");
    assert_eq!(s.state.column_use_lines(), None);
    other.abort_macro().unwrap();
}

#[test]
fn whole_columns_keep_the_window_of_the_columns_read() {
    let mut s = setup_with(|p, _, c, _| set_formula(p, c[3], c[1]));
    let c = s.cols.clone();
    s.state.select_column(s.sheet, c[1]);
    s.state
        .dispatch(Action::DeleteSelectedCells { sheet: s.sheet });
    assert_eq!(s.state.column_use_title().as_deref(), Some("Column in use"));
    assert!(!s.state.column_use_is_alert());
    assert_eq!(s.state.column_use_note(), None);
}

#[test]
fn close_changes_nothing_and_undo_restores_source_and_rows_in_one_step() {
    let mut s = setup();
    let before = followed_values(&s);
    delete_row(&mut s, 0);
    let after = followed_values(&s);
    assert_ne!(after, before, "witness: the sheet followed");
    s.state.dispatch(Action::CloseColumnUse);
    assert_eq!(s.state.column_use_lines(), None);
    assert_eq!(followed_values(&s), after);
    drop(s);

    let mut s = setup();
    delete_row(&mut s, 0);
    s.state.dispatch(Action::UndoColumnUse);
    assert_eq!(s.state.column_use_lines(), None);
    assert_eq!(followed_values(&s), before);
    assert_eq!(s.state.cell_text(s.cols[0], 0), "0");
    assert!(!s.state.can_undo(), "one step");
}

/// The recalculation outlasts the command wait, so the snapshot does not yet
/// hold the label of the deletion when the window opens. Undo must still undo
/// it, whether pressed before or after the recalculation ends. Witness: keep
/// the label read when the window opens.
#[test]
fn undo_still_works_after_a_long_recalculation() {
    for wait_first in [true, false] {
        let mut s = setup_with(|p, sheet, c, _| {
            let big: Vec<f64> = (0..200_000).map(f64::from).collect();
            p.set_values(c[1], 0, ValueBlock::Float(big)).unwrap();
            for index in 0..150 {
                let column = p
                    .add_column(
                        sheet,
                        None,
                        Some(&format!("F{index}")),
                        Column::new(ColumnType::Numeric),
                    )
                    .unwrap();
                set_formula(p, column, c[1]);
            }
        });
        let c = s.cols.clone();
        delete_cells(&mut s, c[1], 0, 0);
        assert!(s.state.recalc_work().is_some(), "witness: still running");
        assert_eq!(s.state.column_use_lines(), lines("Row 2, Row 3"));
        if wait_first {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
            while s.state.recalc_work().is_some() {
                assert!(std::time::Instant::now() < deadline, "too long");
                std::thread::sleep(std::time::Duration::from_millis(5));
                s.state.poll_recalc();
            }
        }
        s.state.dispatch(Action::UndoColumnUse);
        assert!(s.state.snapshot().history.can_redo, "undone");
        assert!(!s.state.can_undo(), "the deletion, nothing else");
    }
}
