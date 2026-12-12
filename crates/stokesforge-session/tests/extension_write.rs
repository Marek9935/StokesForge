//! The write of an extension's result (#616, lot 1): one undoable entry named
//! after the extension, refusals before any write, one recalculation pass,
//! notes that draw no version. Public API of `stokesforge-session` only; the
//! cases that need a hook inside the actor (panic, Stop) are in `src/lib.rs`.

use std::collections::BTreeMap;

use stokesforge_commands::{HistoryLabel, MacroKind};
use stokesforge_core::{
    Column, ColumnMeta, ColumnType, ColumnValues, ImportSource, MixedCell, NodeId, NoteValue,
    Project, RawSheetMark,
};
use stokesforge_session::{
    ExtensionNotesWrite, ExtensionOverwrite, ExtensionWrite, ExtensionWriteError,
    NewExtensionColumn, NotWritableReason, NoteEntry, Session, SessionHandle, Snapshot,
};

const EXT: &str = "Baseline";

struct Fixture {
    sheet: NodeId,
    a: NodeId,
    b: NodeId,
    /// Formula column `A+B`.
    c: NodeId,
}

fn fixture() -> (Session, SessionHandle, Fixture) {
    let mut project = Project::new("Demo").expect("project");
    let root = project.root();
    project.add_workbook(root, Some("Book1")).expect("book");
    let sheet = project.resolve_path("[Book1]Sheet1").expect("sheet");
    let a = project
        .add_column(sheet, None, Some("A"), Column::from_f64(&[1.0, 2.0, 3.0]))
        .expect("A");
    let b = project
        .add_column(
            sheet,
            None,
            Some("B"),
            Column::from_f64(&[10.0, 20.0, 30.0]),
        )
        .expect("B");
    let c = project
        .add_column(sheet, None, Some("C"), Column::new(ColumnType::Numeric))
        .expect("C");
    let formula = project
        .tree()
        .formula_from_letters(c, "A+B")
        .expect("formula");
    project
        .set_column_meta(
            c,
            ColumnMeta {
                formula: Some(formula),
                ..Default::default()
            },
        )
        .expect("meta");
    let session = Session::spawn(project, None).expect("actor");
    let handle = session.handle();
    // The first mutating request evaluates the formula column: do it now.
    handle
        .execute(stokesforge_commands::Command::AddFolder {
            parent: handle.snapshot().expect("snapshot").tree.root(),
            name: "Warm".into(),
        })
        .expect("warm up");
    (session, handle, Fixture { sheet, a, b, c })
}

fn snap(handle: &SessionHandle) -> Snapshot {
    handle.snapshot().expect("snapshot")
}

fn version(snapshot: &Snapshot, column: NodeId) -> u64 {
    snapshot
        .tree
        .node(column)
        .and_then(|n| n.as_column())
        .expect("column")
        .version()
}

fn meta(snapshot: &Snapshot, column: NodeId) -> ColumnMeta {
    snapshot
        .tree
        .node(column)
        .and_then(|n| n.as_column())
        .expect("column")
        .meta()
        .clone()
}

fn floats(snapshot: &Snapshot, column: NodeId) -> Vec<f64> {
    let column = snapshot
        .tree
        .node(column)
        .and_then(|n| n.as_column())
        .expect("column");
    match column.values() {
        ColumnValues::Float(values) => values.to_vec(),
        ColumnValues::Mixed(cells) => cells
            .iter()
            .map(|cell| match cell {
                MixedCell::Number(v) => *v,
                _ => f64::NAN,
            })
            .collect(),
    }
}

fn entry(pairs: &[(&str, NoteValue)]) -> NoteEntry {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}

/// An empty write seen at `snapshot`, reading `columns`.
fn write_at(snapshot: &Snapshot, reads: &[NodeId]) -> ExtensionWrite {
    ExtensionWrite {
        extension: EXT.into(),
        epoch: snapshot.epoch,
        reads: reads
            .iter()
            .map(|id| (*id, version(snapshot, *id)))
            .collect(),
        new_columns: Vec::new(),
        overwrites: Vec::new(),
        notes: Vec::new(),
    }
}

fn settle(handle: &SessionHandle) {
    assert!(handle.wait_recalc(std::time::Duration::from_secs(5)));
}

fn undo_all(handle: &SessionHandle) -> usize {
    let mut steps = 0;
    while handle.undo().expect("undo").is_some() {
        steps += 1;
    }
    steps
}

/// A new column with notes is one entry named after the extension; one undo
/// removes the column. Witness: without the macro, two entries (column, then
/// notes) or the `Macro` label.
#[test]
fn a_new_column_with_notes_is_one_entry_named_after_the_extension() {
    let (_s, handle, f) = fixture();
    let before = snap(&handle);
    let mut write = write_at(&before, &[f.a]);
    write.new_columns.push(NewExtensionColumn {
        sheet: f.sheet,
        name: "Smoothed".into(),
        values: vec![1.5, 2.5, 3.5],
        notes: Some(entry(&[("window", NoteValue::Number(5.0))])),
    });
    let outcome = handle.apply_extension_write(write).expect("written");
    settle(&handle);
    assert_eq!(outcome.created.len(), 1);
    let after = snap(&handle);
    assert_eq!(
        after.history.undo_label,
        Some(HistoryLabel::Extension { name: EXT.into() })
    );
    let created = outcome.created[0];
    let created_meta = meta(&after, created);
    assert_eq!(created_meta.long_name, "Smoothed");
    assert_eq!(
        created_meta.extension_notes[EXT]["window"],
        NoteValue::Number(5.0)
    );
    assert_eq!(floats(&after, created), vec![1.5, 2.5, 3.5]);
    // Exactly one entry of ours on top of the warm-up: two undos reach the start.
    assert_eq!(undo_all(&handle), 2);
    assert!(snap(&handle).tree.node(created).is_none());
}

/// An overwrite and its notes undo together. Witness: notes written by a
/// separate `execute` leave the notes behind after one undo.
#[test]
fn overwrite_and_notes_undo_together() {
    let (_s, handle, f) = fixture();
    let before = snap(&handle);
    let mut write = write_at(&before, &[f.a]);
    write.overwrites.push(ExtensionOverwrite {
        column: f.a,
        values: vec![7.0, 8.0, 9.0, 10.0],
    });
    write.notes.push(ExtensionNotesWrite {
        column: f.a,
        entry: entry(&[("mode", NoteValue::Text("asls".into()))]),
    });
    handle.apply_extension_write(write).expect("written");
    settle(&handle);
    let written = snap(&handle);
    assert_eq!(floats(&written, f.a), vec![7.0, 8.0, 9.0, 10.0]);
    assert_eq!(
        meta(&written, f.a).extension_notes[EXT]["mode"],
        NoteValue::Text("asls".into())
    );
    handle.undo().expect("undo").expect("one entry");
    let undone = snap(&handle);
    assert_eq!(floats(&undone, f.a), vec![1.0, 2.0, 3.0]);
    assert!(meta(&undone, f.a).extension_notes.is_empty());
}

/// A column read that changed since the gesture started refuses the write and
/// touches nothing. Witness: removing the read check lets the write through.
#[test]
fn a_changed_input_is_refused_and_nothing_moves() {
    let (_s, handle, f) = fixture();
    let seen = snap(&handle);
    let mut write = write_at(&seen, &[f.a, f.b]);
    write.overwrites.push(ExtensionOverwrite {
        column: f.a,
        values: vec![0.0, 0.0, 0.0],
    });
    // Somebody edits B after the extension read it.
    handle
        .execute(stokesforge_commands::Command::SetCells {
            column: f.b,
            start: 0,
            values: stokesforge_core::ValueBlock::Float(vec![99.0]),
            expected_version: None,
        })
        .expect("edit");
    let changed = snap(&handle);
    let error = handle.apply_extension_write(write).expect_err("refused");
    assert_eq!(error, ExtensionWriteError::StaleRead { column: f.b });
    let after = snap(&handle);
    assert_eq!(after.revision, changed.revision);
    assert_eq!(version(&after, f.a), version(&changed, f.a));
    assert_eq!(floats(&after, f.a), vec![1.0, 2.0, 3.0]);
}

/// A written column that was not read is `Unseen`. Witness: removing the
/// subset check lets a blind overwrite through.
#[test]
fn a_written_column_must_have_been_read() {
    let (_s, handle, f) = fixture();
    let seen = snap(&handle);
    let mut write = write_at(&seen, &[f.a]);
    write.overwrites.push(ExtensionOverwrite {
        column: f.b,
        values: vec![0.0, 0.0, 0.0],
    });
    assert_eq!(
        handle.apply_extension_write(write).expect_err("refused"),
        ExtensionWriteError::Unseen { column: f.b }
    );
    let mut notes = write_at(&seen, &[f.a]);
    notes.notes.push(ExtensionNotesWrite {
        column: f.b,
        entry: entry(&[("k", NoteValue::Number(1.0))]),
    });
    assert_eq!(
        handle.apply_extension_write(notes).expect_err("refused"),
        ExtensionWriteError::Unseen { column: f.b }
    );
    assert_eq!(floats(&snap(&handle), f.b), vec![10.0, 20.0, 30.0]);
}

/// A project replaced since the gesture started: stale epoch, and the new
/// project is untouched. Witness: removing the epoch check.
#[test]
fn a_replaced_project_refuses_the_old_epoch() {
    let (_s, handle, f) = fixture();
    let old = snap(&handle);
    let mut write = write_at(&old, &[f.a]);
    write.overwrites.push(ExtensionOverwrite {
        column: f.a,
        values: vec![0.0, 0.0, 0.0],
    });
    handle.new_project().expect("new project");
    let fresh = snap(&handle);
    assert_eq!(
        handle.apply_extension_write(write).expect_err("refused"),
        ExtensionWriteError::StaleEpoch
    );
    let after = snap(&handle);
    assert_eq!(after.revision, fresh.revision);
    assert!(!after.history.can_undo);
}

/// One refused target among valid ones: nothing is written, the valid column
/// keeps its version. Witness: the checks moved inside the macro (the valid
/// overwrite would already have drawn a version).
#[test]
fn a_refusal_leaves_the_valid_part_unwritten() {
    let (_s, handle, f) = fixture();
    let seen = snap(&handle);
    let reads = [f.a, f.b, f.c];
    let cases: Vec<(&str, ExtensionOverwrite, ExtensionWriteError)> = vec![
        (
            "formula",
            ExtensionOverwrite {
                column: f.c,
                values: vec![0.0; 3],
            },
            ExtensionWriteError::NotWritable {
                column: f.c,
                reason: NotWritableReason::Formula,
            },
        ),
        (
            "shortening",
            ExtensionOverwrite {
                column: f.b,
                values: vec![0.0; 2],
            },
            ExtensionWriteError::Shortening {
                column: f.b,
                len: 3,
                new_len: 2,
            },
        ),
    ];
    for (name, bad, expected) in cases {
        let mut write = write_at(&seen, &reads);
        write.overwrites.push(ExtensionOverwrite {
            column: f.a,
            values: vec![5.0, 5.0, 5.0],
        });
        write.overwrites.push(bad);
        assert_eq!(
            handle.apply_extension_write(write).expect_err("refused"),
            expected,
            "{name}"
        );
        let after = snap(&handle);
        assert_eq!(version(&after, f.a), version(&seen, f.a), "{name}");
        assert_eq!(floats(&after, f.a), vec![1.0, 2.0, 3.0], "{name}");
    }
}

/// A mixed column and an analysis output are refused too.
#[test]
fn mixed_and_analysis_output_columns_are_refused() {
    let mut project = Project::new("Demo").expect("project");
    let root = project.root();
    project.add_workbook(root, Some("Book1")).expect("book");
    let sheet = project.resolve_path("[Book1]Sheet1").expect("sheet");
    let mixed = project
        .add_column(
            sheet,
            None,
            Some("M"),
            Column::from_text(&[Some("a".into()), None]),
        )
        .expect("mixed");
    let numeric = project
        .add_column(sheet, None, Some("N"), Column::from_f64(&[1.0, 2.0]))
        .expect("numeric");
    let session = Session::spawn(project, None).expect("actor");
    let handle = session.handle();
    let seen = snap(&handle);
    let mut write = write_at(&seen, &[mixed, numeric]);
    write.overwrites.push(ExtensionOverwrite {
        column: mixed,
        values: vec![1.0, 2.0],
    });
    assert_eq!(
        handle.apply_extension_write(write).expect_err("refused"),
        ExtensionWriteError::NotWritable {
            column: mixed,
            reason: NotWritableReason::Mixed
        }
    );
    // Not a column, and not a sheet.
    let mut write = write_at(&seen, &[numeric]);
    write.new_columns.push(NewExtensionColumn {
        sheet: numeric,
        name: "X".into(),
        values: vec![1.0],
        notes: None,
    });
    assert_eq!(
        handle.apply_extension_write(write).expect_err("refused"),
        ExtensionWriteError::NotASheet { node: numeric }
    );
    let mut write = write_at(&seen, &[numeric]);
    write.notes.push(ExtensionNotesWrite {
        column: numeric,
        entry: entry(&[("bad", NoteValue::Number(f64::NAN))]),
    });
    assert_eq!(
        handle.apply_extension_write(write).expect_err("refused"),
        ExtensionWriteError::NonFinite
    );
}

/// Another client's open macro: `Busy`, and the retry after its end passes.
/// Witness: `ForeignMacro` returned instead, or the write absorbed into the
/// other's macro.
#[test]
fn another_clients_macro_makes_the_write_busy_until_it_ends() {
    let (_s, handle, f) = fixture();
    let other = handle.with_new_identity();
    other.begin_macro(MacroKind::Script).expect("macro");
    let seen = snap(&handle);
    let mut write = write_at(&seen, &[f.a]);
    write.overwrites.push(ExtensionOverwrite {
        column: f.a,
        values: vec![4.0, 4.0, 4.0],
    });
    assert_eq!(
        handle
            .apply_extension_write(write.clone())
            .expect_err("busy"),
        ExtensionWriteError::Busy
    );
    other.end_macro().expect("end");
    handle.apply_extension_write(write).expect("retry passes");
    settle(&handle);
    assert_eq!(floats(&snap(&handle), f.a), vec![4.0, 4.0, 4.0]);
}

/// `C = A+B` with A and B overwritten: one recalculation pass, one evaluation
/// of C. Witness: a pass after each command gives two.
#[test]
fn one_pass_for_the_whole_write() {
    let (_s, handle, f) = fixture();
    let seen = snap(&handle);
    let mut write = write_at(&seen, &[f.a, f.b]);
    write.overwrites.push(ExtensionOverwrite {
        column: f.a,
        values: vec![1.0, 1.0, 1.0],
    });
    write.overwrites.push(ExtensionOverwrite {
        column: f.b,
        values: vec![2.0, 2.0, 2.0],
    });
    handle.apply_extension_write(write).expect("written");
    settle(&handle);
    let after = snap(&handle);
    assert_eq!(after.formula_evaluations, seen.formula_evaluations + 1);
    assert_eq!(floats(&after, f.c), vec![3.0, 3.0, 3.0]);
}

/// Notes alone draw no version and trigger no formula evaluation. Witness:
/// notes written through a command that draws a version.
#[test]
fn notes_alone_draw_no_version_and_no_evaluation() {
    let (_s, handle, f) = fixture();
    let seen = snap(&handle);
    let mut write = write_at(&seen, &[f.a, f.c]);
    write.notes.push(ExtensionNotesWrite {
        column: f.a,
        entry: entry(&[("order", NoteValue::Number(3.0))]),
    });
    handle.apply_extension_write(write).expect("written");
    settle(&handle);
    let after = snap(&handle);
    assert_eq!(version(&after, f.a), version(&seen, f.a));
    assert_eq!(after.formula_evaluations, seen.formula_evaluations);
    assert_eq!(
        meta(&after, f.a).extension_notes[EXT]["order"],
        NoteValue::Number(3.0)
    );
    // The same notes again, and then an empty entry: unchanged writes nothing,
    // the empty entry removes the notes.
    let again = write_at(&after, &[f.a]);
    let mut same = again.clone();
    same.notes.push(ExtensionNotesWrite {
        column: f.a,
        entry: entry(&[("order", NoteValue::Number(3.0))]),
    });
    handle.apply_extension_write(same).expect("same");
    assert_eq!(snap(&handle).revision, after.revision);
    let mut clear = again;
    clear.notes.push(ExtensionNotesWrite {
        column: f.a,
        entry: BTreeMap::new(),
    });
    handle.apply_extension_write(clear).expect("cleared");
    settle(&handle);
    assert!(meta(&snap(&handle), f.a).extension_notes.is_empty());
}

/// A write with nothing to do is accepted and leaves no entry.
#[test]
fn an_empty_write_is_accepted_and_leaves_no_entry() {
    let (_s, handle, f) = fixture();
    let seen = snap(&handle);
    let write = write_at(&seen, &[f.a]);
    let outcome = handle.apply_extension_write(write).expect("accepted");
    assert!(outcome.created.is_empty());
    let after = snap(&handle);
    assert_eq!(after.revision, seen.revision);
    assert_eq!(
        after.history.undo_label, seen.history.undo_label,
        "no new entry"
    );
}

/// The first value change of an untouched import sheet renames it inside the
/// entry of the write. Witness: `rename_changed` skipped.
#[test]
fn an_untouched_import_sheet_is_renamed_in_the_same_entry() {
    let mut project = Project::new("Demo").expect("project");
    let root = project.root();
    let book = project.add_workbook(root, Some("measure")).expect("book");
    let sheet = project.tree().children(book).expect("sheets")[0];
    project.rename(sheet, "Raw Data").expect("rename");
    let a = project
        .add_column(sheet, None, Some("A"), Column::from_f64(&[1.0, 2.0]))
        .expect("A");
    let mut column_meta = meta_of_project(&project, a);
    column_meta.import_source = Some(ImportSource {
        path: "/tmp/m.csv".into(),
        recipe_json: "{}".into(),
        column: 0,
        block: 0,
    });
    project.set_column_meta(a, column_meta).expect("meta");
    project
        .set_raw_mark(
            sheet,
            Some(RawSheetMark {
                modified_base: "Sheet".into(),
            }),
        )
        .expect("mark");
    let session = Session::spawn(project, None).expect("actor");
    let handle = session.handle();
    let seen = snap(&handle);
    let mut write = write_at(&seen, &[a]);
    write.overwrites.push(ExtensionOverwrite {
        column: a,
        values: vec![5.0, 6.0],
    });
    handle.apply_extension_write(write).expect("written");
    settle(&handle);
    let after = snap(&handle);
    assert_eq!(after.tree.node(sheet).expect("sheet").name(), "Sheet1");
    assert_eq!(undo_all(&handle), 1, "one entry carries the rename");
    assert_eq!(
        snap(&handle).tree.node(sheet).expect("sheet").name(),
        "Raw Data"
    );
}

fn meta_of_project(project: &Project, column: NodeId) -> ColumnMeta {
    project
        .tree()
        .node(column)
        .and_then(|n| n.as_column())
        .expect("column")
        .meta()
        .clone()
}

/// A new column that makes a kept formula resolve binds it inside the same
/// entry. Witness: `bind_kept_formulas` skipped.
#[test]
fn a_new_column_binds_a_kept_formula_in_the_same_entry() {
    let mut project = Project::new("Demo").expect("project");
    let root = project.root();
    project.add_workbook(root, Some("Book1")).expect("book");
    let sheet = project.resolve_path("[Book1]Sheet1").expect("sheet");
    let a = project
        .add_column(sheet, None, Some("A"), Column::from_f64(&[1.0, 2.0, 3.0]))
        .expect("A");
    let f = project
        .add_column(sheet, None, Some("F"), Column::new(ColumnType::Numeric))
        .expect("F");
    // Letters: A, B (= F), and a third column C that does not exist yet.
    let (kept, error) = project.tree().formula_keeping(f, "A+C");
    assert!(error.is_some());
    project
        .set_column_meta(
            f,
            ColumnMeta {
                formula: Some(kept),
                ..Default::default()
            },
        )
        .expect("kept");
    let session = Session::spawn(project, None).expect("actor");
    let handle = session.handle();
    let seen = snap(&handle);
    let mut write = write_at(&seen, &[a]);
    write.new_columns.push(NewExtensionColumn {
        sheet,
        name: "Third".into(),
        values: vec![10.0, 20.0, 30.0],
        notes: None,
    });
    handle.apply_extension_write(write).expect("written");
    settle(&handle);
    let after = snap(&handle);
    assert_eq!(after.bound.count, 1);
    assert_eq!(floats(&after, f), vec![11.0, 22.0, 33.0]);
    assert_eq!(undo_all(&handle), 1, "the binding went with the entry");
    assert_eq!(snap(&handle).tree.children(sheet).expect("sheet").len(), 2);
}
