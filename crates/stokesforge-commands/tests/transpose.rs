//! The commands of the linked transposed sheet (#253): one history entry
//! per gesture, undoable and redoable, and the link travels with the tree
//! (the "Analyser des lignes" group undoes sheet and calculation as one block).

use stokesforge_commands::{Command, History, MacroKind};
use stokesforge_core::{Column, ColumnMeta, CoreError, FollowMode, NodeId, Project, ValueBlock};

struct World {
    project: Project,
    history: History,
    sheet: NodeId,
    cols: Vec<NodeId>,
}

fn world() -> World {
    let mut project = Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let sheet = project.tree().children(book).unwrap()[0];
    let mut cols = Vec::new();
    for i in 0..3 {
        let mut column = Column::from_f64(&[1.0 + i as f64, 10.0 + i as f64]);
        column.set_meta(ColumnMeta {
            x_prime: Some(i as f64),
            ..ColumnMeta::default()
        });
        cols.push(
            project
                .add_column(sheet, None, Some(&format!("C{i}")), column)
                .unwrap(),
        );
    }
    World {
        project,
        history: History::new(),
        sheet,
        cols,
    }
}

fn run(w: &mut World, command: Command) {
    w.history.execute(&mut w.project, command).unwrap();
}

#[test]
fn transposing_is_one_undoable_entry_and_the_link_returns_with_redo() {
    let mut w = world();
    let before = w.project.tree().clone();
    let source = w.sheet;
    run(
        &mut w,
        Command::TransposeRows {
            source,
            rows: vec![1],
        },
    );
    let after = w.project.tree().clone();
    assert_eq!(after.transposes().len(), 1);
    assert!(w.history.undo(&mut w.project).unwrap());
    assert_eq!(w.project.tree().as_ref(), before.as_ref());
    assert!(w.project.tree().transposes().is_empty());
    assert!(w.history.redo(&mut w.project).unwrap());
    assert_eq!(w.project.tree().as_ref(), after.as_ref());
}

#[test]
fn a_refused_transposition_changes_nothing_and_leaves_no_entry() {
    let mut w = world();
    w.project
        .add_column(w.sheet, None, Some("Without"), Column::from_f64(&[1.0]))
        .unwrap();
    let before = w.project.tree().clone();
    let source = w.sheet;
    let error = w
        .history
        .execute(
            &mut w.project,
            Command::TransposeRows {
                source,
                rows: vec![0],
            },
        )
        .unwrap_err();
    assert!(matches!(
        error,
        stokesforge_commands::CommandError::Core(CoreError::TransposeNoXPrime { .. })
    ));
    assert_eq!(w.project.tree().as_ref(), before.as_ref());
    assert!(!w.history.undo(&mut w.project).unwrap());
}

#[test]
fn recalculating_is_one_entry_that_restores_edited_values_on_undo() {
    let mut w = world();
    let source = w.sheet;
    run(
        &mut w,
        Command::TransposeRows {
            source,
            rows: vec![0],
        },
    );
    let sheet = *w.project.tree().transposes().keys().next().unwrap();
    let row = w.project.tree().children(sheet).unwrap()[1];
    run(
        &mut w,
        Command::SetCells {
            column: row,
            start: 0,
            values: ValueBlock::Float(vec![-1.0]),
            expected_version: None,
        },
    );
    let edited = w.project.tree().clone();
    run(&mut w, Command::RecalculateTranspose { sheet });
    let values = |p: &Project| {
        p.tree()
            .node(row)
            .unwrap()
            .as_column()
            .unwrap()
            .numeric_view()
            .unwrap()
            .to_vec()
    };
    assert_eq!(values(&w.project), vec![1.0, 2.0, 3.0]);
    assert!(w.history.undo(&mut w.project).unwrap());
    assert_eq!(w.project.tree().as_ref(), edited.as_ref());
    assert_eq!(values(&w.project), vec![-1.0, 2.0, 3.0]);
}

#[test]
fn the_analyze_rows_macro_undoes_sheet_and_link_in_one_step() {
    let mut w = world();
    let before = w.project.tree().clone();
    w.history.begin_macro(MacroKind::AnalyzeRows).unwrap();
    let source = w.sheet;
    run(
        &mut w,
        Command::TransposeRows {
            source,
            rows: vec![0, 1],
        },
    );
    let sheet = *w.project.tree().transposes().keys().next().unwrap();
    run(&mut w, Command::RecalculateTranspose { sheet });
    w.history.end_macro(&mut w.project).unwrap();
    assert!(w.history.undo(&mut w.project).unwrap());
    assert_eq!(w.project.tree().as_ref(), before.as_ref());
    assert!(!w.history.undo(&mut w.project).unwrap(), "a single group");
    let _ = &w.cols;
}

// -- #463: Recalculate automatically -------------------------------------------

fn transposed(w: &mut World) -> NodeId {
    let source = w.sheet;
    run(
        w,
        Command::TransposeRows {
            source,
            rows: vec![0],
        },
    );
    *w.project.tree().transposes().keys().next().unwrap()
}

#[test]
fn the_box_toggle_is_one_entry_that_undo_and_redo_restore() {
    let mut w = world();
    let sheet = transposed(&mut w);
    assert!(w.project.tree().transpose_link(sheet).unwrap().auto_recalc);
    let checked = w.project.tree().clone();
    run(&mut w, Command::SetTransposeAuto { sheet, auto: false });
    assert!(!w.project.tree().transpose_link(sheet).unwrap().auto_recalc);
    let unchecked = w.project.tree().clone();
    assert!(w.history.undo(&mut w.project).unwrap());
    assert_eq!(w.project.tree().as_ref(), checked.as_ref());
    assert!(w.history.redo(&mut w.project).unwrap());
    assert_eq!(w.project.tree().as_ref(), unchecked.as_ref());
}

#[test]
fn rechecking_is_refused_while_the_source_reads_the_sheet_and_leaves_no_entry() {
    let mut w = world();
    let sheet = transposed(&mut w);
    run(&mut w, Command::SetTransposeAuto { sheet, auto: false });
    // A column of the source reads the transposed sheet (allowed while unchecked).
    let reader = w
        .project
        .add_column(w.sheet, None, Some("R"), Column::from_f64(&[0.0, 0.0]))
        .unwrap();
    let name = w.project.tree().node(sheet).unwrap().name().to_string();
    let formula = w
        .project
        .tree()
        .formula_from_letters(reader, &format!("max('{name}'!B)"))
        .unwrap();
    w.project
        .set_column_meta(
            reader,
            ColumnMeta {
                formula: Some(formula),
                ..ColumnMeta::default()
            },
        )
        .unwrap();
    let before = w.project.tree().clone();
    let error = w
        .history
        .execute(
            &mut w.project,
            Command::SetTransposeAuto { sheet, auto: true },
        )
        .unwrap_err();
    assert!(matches!(
        error,
        stokesforge_commands::CommandError::Core(CoreError::TransposeSourceReadsIt { .. })
    ));
    assert_eq!(w.project.tree().as_ref(), before.as_ref());
    // The refused command left no entry: the unchecking is the last one.
    assert!(w.history.undo(&mut w.project).unwrap());
    assert!(w.project.tree().transpose_link(sheet).unwrap().auto_recalc);
}

/// The pass rewrites the linked columns of a followed sheet outside the
/// history, so a macro replayed over them meets a column that no longer fits
/// its delta: a followed link column is derived and is made to fit (#448); the
/// same column of an unchecked sheet holds the user's snapshot and stays exact.
/// Witness: `is_derived` unchanged.
#[test]
fn a_macro_over_a_followed_link_column_finishes_but_not_over_an_unchecked_one() {
    for followed in [true, false] {
        let mut w = world();
        let sheet = transposed(&mut w);
        if !followed {
            run(&mut w, Command::SetTransposeAuto { sheet, auto: false });
        }
        let row = w.project.tree().children(sheet).unwrap()[1];
        w.history.begin_macro(MacroKind::PasteCells).unwrap();
        run(
            &mut w,
            Command::DeleteCells {
                columns: vec![row],
                at: 2,
                count: 1,
            },
        );
        // The pass that follows the source cuts the column short.
        w.project.set_length(row, 1).unwrap();
        let outcome = w.history.abort_macro(&mut w.project);
        assert_eq!(outcome.is_ok(), followed, "followed: {followed}");
    }
}

// -- #484: Recalculate, Relink and Analyze Rows refuse a loop -------------------

/// Adds a column to the source that calculates from the transposed sheet, as a
/// formula entered while the box was unchecked (or kept by the pass). It has an
/// x' so that the text / no x' refusal does not come first.
fn add_reader(w: &mut World, sheet: NodeId) -> NodeId {
    let reader = w
        .project
        .add_column(w.sheet, None, Some("R"), {
            let mut column = Column::from_f64(&[0.0, 0.0]);
            column.set_meta(ColumnMeta {
                x_prime: Some(9.0),
                ..ColumnMeta::default()
            });
            column
        })
        .unwrap();
    let name = w.project.tree().node(sheet).unwrap().name().to_string();
    let formula = w
        .project
        .tree()
        .formula_from_letters(reader, &format!("max('{name}'!B)"))
        .unwrap();
    w.project
        .set_column_meta(
            reader,
            ColumnMeta {
                formula: Some(formula),
                x_prime: Some(9.0),
                ..ColumnMeta::default()
            },
        )
        .unwrap();
    reader
}

fn remove_formula(w: &mut World, reader: NodeId) {
    w.project
        .set_column_meta(
            reader,
            ColumnMeta {
                x_prime: Some(9.0),
                ..ColumnMeta::default()
            },
        )
        .unwrap();
}

fn execute_err(w: &mut World, command: Command) -> stokesforge_commands::CommandError {
    w.history.execute(&mut w.project, command).unwrap_err()
}

#[test]
fn recalculate_is_refused_while_a_checked_sheet_has_a_reader_and_leaves_no_entry() {
    let mut w = world();
    let sheet = transposed(&mut w);
    add_reader(&mut w, sheet);
    assert!(
        w.project
            .tree()
            .transpose_link(sheet)
            .unwrap()
            .state(w.project.tree())
            .stale
    );
    let before = w.project.tree().clone();
    let error = execute_err(&mut w, Command::RecalculateTranspose { sheet });
    match error {
        stokesforge_commands::CommandError::Core(CoreError::TransposeSourceReadsIt {
            letter,
            ..
        }) => assert_eq!(letter, "D"),
        other => panic!("unexpected error: {other:?}"),
    }
    assert_eq!(w.project.tree().as_ref(), before.as_ref());
    // The refused command left no entry: undo takes the transposition.
    assert!(w.history.undo(&mut w.project).unwrap());
    assert!(w.project.tree().transposes().is_empty());
}

#[test]
fn recalculate_of_an_unchecked_sheet_with_a_reader_refreshes_the_link() {
    let mut w = world();
    let sheet = transposed(&mut w);
    run(&mut w, Command::SetTransposeAuto { sheet, auto: false });
    let reader = add_reader(&mut w, sheet);
    run(&mut w, Command::RecalculateTranspose { sheet });
    let link = w.project.tree().transpose_link(sheet).unwrap();
    assert!(link.inputs.iter().any(|i| i.column == reader));
}

#[test]
fn recalculate_works_once_the_box_is_unchecked() {
    let mut w = world();
    let sheet = transposed(&mut w);
    add_reader(&mut w, sheet);
    let error = execute_err(&mut w, Command::RecalculateTranspose { sheet });
    assert!(matches!(
        error,
        stokesforge_commands::CommandError::Core(CoreError::TransposeSourceReadsIt { .. })
    ));
    run(&mut w, Command::SetTransposeAuto { sheet, auto: false });
    run(&mut w, Command::RecalculateTranspose { sheet });
}

#[test]
fn recalculate_works_once_the_formula_is_removed_and_the_sheet_is_then_up_to_date() {
    let mut w = world();
    let sheet = transposed(&mut w);
    let reader = add_reader(&mut w, sheet);
    remove_formula(&mut w, reader);
    let tree = w.project.tree();
    assert!(tree.transpose_link(sheet).unwrap().state(tree).stale);
    run(&mut w, Command::RecalculateTranspose { sheet });
    let tree = w.project.tree();
    assert!(!tree.transpose_link(sheet).unwrap().state(tree).stale);
}

#[test]
fn analyzing_a_row_of_a_stale_checked_sheet_with_a_reader_is_refused_with_no_entry() {
    let mut w = world();
    let sheet = transposed(&mut w);
    add_reader(&mut w, sheet);
    let before = w.project.tree().clone();
    let source = w.sheet;
    let error = execute_err(
        &mut w,
        Command::TransposeRows {
            source,
            rows: vec![0],
        },
    );
    assert!(matches!(
        error,
        stokesforge_commands::CommandError::Core(CoreError::TransposeSourceReadsIt { .. })
    ));
    assert_eq!(w.project.tree().as_ref(), before.as_ref());
    assert!(w.history.undo(&mut w.project).unwrap());
    assert!(w.project.tree().transposes().is_empty());
}

#[test]
fn a_modified_checked_sheet_with_a_reader_gets_no_new_row() {
    let mut w = world();
    let sheet = transposed(&mut w);
    let row = w.project.tree().children(sheet).unwrap()[1];
    run(
        &mut w,
        Command::SetCells {
            column: row,
            start: 0,
            values: ValueBlock::Float(vec![-1.0]),
            expected_version: None,
        },
    );
    add_reader(&mut w, sheet);
    let columns = w.project.tree().children(sheet).unwrap().len();
    let source = w.sheet;
    let error = execute_err(
        &mut w,
        Command::TransposeRows {
            source,
            rows: vec![1],
        },
    );
    assert!(matches!(
        error,
        stokesforge_commands::CommandError::Core(CoreError::TransposeSourceReadsIt { .. })
    ));
    assert_eq!(w.project.tree().children(sheet).unwrap().len(), columns);
}

/// Option A of #484: refused even when nothing would be written (an existing
/// row of a modified sheet). Witness: guarding the call with `refresh` or a
/// new row.
#[test]
fn an_existing_row_of_a_modified_checked_sheet_with_a_reader_is_refused_too() {
    let mut w = world();
    let sheet = transposed(&mut w);
    let row = w.project.tree().children(sheet).unwrap()[1];
    run(
        &mut w,
        Command::SetCells {
            column: row,
            start: 0,
            values: ValueBlock::Float(vec![-1.0]),
            expected_version: None,
        },
    );
    add_reader(&mut w, sheet);
    let before = w.project.tree().clone();
    let source = w.sheet;
    let error = execute_err(
        &mut w,
        Command::TransposeRows {
            source,
            rows: vec![0],
        },
    );
    assert!(matches!(
        error,
        stokesforge_commands::CommandError::Core(CoreError::TransposeSourceReadsIt { .. })
    ));
    assert_eq!(w.project.tree().as_ref(), before.as_ref());
    // No entry: undo takes the typed value, not a TransposeRows.
    assert!(w.history.undo(&mut w.project).unwrap());
    let typed_back = w
        .project
        .tree()
        .node(row)
        .unwrap()
        .as_column()
        .unwrap()
        .numeric_view()
        .unwrap()
        .to_vec();
    assert_ne!(typed_back[0], -1.0);
}

/// (#784) Choosing what a sheet follows is one undoable entry; a refused
/// choice leaves none. Witness: the mode left out of the undone tree.
#[test]
fn choosing_what_a_sheet_follows_is_undone_and_redone() {
    let mut w = world();
    let mut x = Column::from_f64(&[400.0, 450.0]);
    x.set_meta(ColumnMeta {
        role: stokesforge_core::ColumnRole::X,
        ..ColumnMeta::default()
    });
    let project = &mut w.project;
    let book = project.tree().parent(w.sheet).unwrap().unwrap();
    let sheet = project.add_worksheet(book, Some("X")).unwrap();
    project.add_column(sheet, None, Some("W"), x).unwrap();
    let mut y = Column::from_f64(&[1.0, 2.0]);
    y.set_meta(ColumnMeta {
        x_prime: Some(0.0),
        ..ColumnMeta::default()
    });
    project.add_column(sheet, None, Some("S"), y).unwrap();
    run(
        &mut w,
        Command::TransposeRows {
            source: sheet,
            rows: vec![1],
        },
    );
    let transposed = w.project.tree().transposed_from(sheet).unwrap().0;
    let by_value = w.project.tree().clone();
    run(
        &mut w,
        Command::SetTransposeFollow {
            sheet: transposed,
            follow: FollowMode::RowNumber,
        },
    );
    let by_number = w.project.tree().clone();
    assert_ne!(by_value, by_number);
    assert!(w.history.undo(&mut w.project).unwrap());
    assert_eq!(w.project.tree().as_ref(), by_value.as_ref());
    assert!(w.history.redo(&mut w.project).unwrap());
    assert_eq!(w.project.tree().as_ref(), by_number.as_ref());
}
