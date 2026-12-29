//! The write of an extension's result (#616, lot 1): one undoable entry named
//! after the extension, refusals before any write, one recalculation pass,
//! notes that draw no version. Public API of `stokesforge-session` only; the
//! cases that need a hook inside the actor (panic, Stop) are in `src/lib.rs`.

use std::collections::BTreeMap;

use stokesforge_commands::{HistoryLabel, MacroKind};
use stokesforge_core::{
    read_row, Column, ColumnMeta, ColumnType, ColumnValues, MixedCell, NodeId, NoteValue, Project,
    RawSheetMark,
};
use stokesforge_session::{
    ExtensionNotesWrite, ExtensionOverwrite, ExtensionRow, ExtensionWrite, ExtensionWriteError,
    FollowUp, NewColumnSheet, NewExtensionColumn, NotWritableReason, NoteEntry, Session,
    SessionHandle, Snapshot,
};

const EXT: &str = "Baseline";

struct Fixture {
    sheet: NodeId,
    a: NodeId,
    b: NodeId,
    /// Formula column `A+B`.
    c: NodeId,
    /// An empty graph at the root.
    graph: NodeId,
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
    let graph = project
        .add_graph(root, Some("Fig1"), stokesforge_plot::PlotSpec::default())
        .expect("graph");
    let session = Session::spawn(project, None).expect("actor");
    let handle = session.handle();
    // The first mutating request evaluates the formula column: do it now.
    handle
        .execute(stokesforge_commands::Command::AddFolder {
            parent: handle.snapshot().expect("snapshot").tree.root(),
            name: "Warm".into(),
        })
        .expect("warm up");
    (
        session,
        handle,
        Fixture {
            sheet,
            a,
            b,
            c,
            graph,
        },
    )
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
        rows: Vec::new(),
        new_columns: Vec::new(),
        overwrites: Vec::new(),
        notes: Vec::new(),
        follow_up: None,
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
        sheet: NewColumnSheet::Sheet(f.sheet),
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
        sheet: NewColumnSheet::Sheet(numeric),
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
    column_meta.imported = true;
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
        sheet: NewColumnSheet::Sheet(sheet),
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

// ---- Follow-up (#617) ----

fn left_range(snapshot: &Snapshot, graph: NodeId) -> (bool, Option<f64>) {
    let stokesforge_core::NodeKind::Graph { spec, .. } =
        snapshot.tree.node(graph).expect("graph").kind()
    else {
        panic!("a graph");
    };
    (
        spec.panels[0].left.auto_range,
        spec.panels[0].left.range_min,
    )
}

/// A follow-up that freezes the left axis of `graph` (stands for the plot, hide
/// and rescale steps app-state builds).
fn freeze_left(graph: NodeId) -> FollowUp {
    FollowUp::new(move |tree, _created| {
        let stokesforge_core::NodeKind::Graph { spec, .. } =
            tree.node(graph).expect("graph").kind()
        else {
            panic!("a graph");
        };
        let mut panel = spec.panels[0].clone();
        panel.left.auto_range = false;
        panel.left.range_min = Some(4.0);
        let spec = spec.clone().with_panels(panel);
        vec![stokesforge_commands::Command::SetPlotSpec { graph, spec }]
    })
}

fn write_with_new_column(
    snapshot: &Snapshot,
    f: &Fixture,
    follow_up: Option<FollowUp>,
) -> ExtensionWrite {
    let mut write = write_at(snapshot, &[f.a]);
    write.new_columns.push(NewExtensionColumn {
        sheet: NewColumnSheet::Sheet(f.sheet),
        name: "Out".into(),
        values: vec![1.0, 2.0, 3.0],
        notes: None,
    });
    write.follow_up = follow_up;
    write
}

/// Data and graph land in one entry: one undo restores both. Witness: running
/// the follow-up after `end_macro` makes two entries (one undo leaves the
/// column or the axis behind).
#[test]
fn a_follow_up_lands_in_the_same_entry_as_the_data() {
    let (_s, handle, f) = fixture();
    let before = snap(&handle);
    assert!(left_range(&before, f.graph).0);
    let write = write_with_new_column(&before, &f, Some(freeze_left(f.graph)));
    let outcome = handle.apply_extension_write(write).expect("written");
    settle(&handle);
    let after = snap(&handle);
    assert_eq!(left_range(&after, f.graph), (false, Some(4.0)));
    let created = outcome.created[0];
    assert!(after.tree.node(created).is_some());
    handle.undo().expect("undo").expect("one entry");
    let undone = snap(&handle);
    assert_eq!(left_range(&undone, f.graph), (true, None));
    assert!(undone.tree.node(created).is_none());
    // The entry below is the warm-up: nothing of ours is left.
    assert_eq!(undo_all(&handle), 1);
}

/// A follow-up that only changes the graph (the data identical) still records.
#[test]
fn a_follow_up_alone_makes_the_entry() {
    let (_s, handle, f) = fixture();
    let before = snap(&handle);
    let mut write = write_at(&before, &[f.a]);
    write.overwrites.push(ExtensionOverwrite {
        column: f.a,
        values: vec![1.0, 2.0, 3.0],
    });
    write.follow_up = Some(freeze_left(f.graph));
    handle.apply_extension_write(write).expect("written");
    settle(&handle);
    assert_eq!(left_range(&snap(&handle), f.graph), (false, Some(4.0)));
    handle.undo().expect("undo").expect("one entry");
    assert_eq!(left_range(&snap(&handle), f.graph), (true, None));
}

/// Only plot-spec commands are accepted: anything else refuses the whole write
/// and changes nothing. Witness: with the filter removed the column is added
/// twice and the write goes through.
#[test]
fn a_follow_up_that_builds_another_command_is_refused_and_nothing_moves() {
    let (_s, handle, f) = fixture();
    let before = snap(&handle);
    let sheet = f.sheet;
    let follow_up = FollowUp::new(move |_tree, _created| {
        vec![stokesforge_commands::Command::AddColumn {
            sheet,
            index: None,
            name: None,
            column: Column::from_f64(&[1.0]),
        }]
    });
    let write = write_with_new_column(&before, &f, Some(follow_up));
    let error = handle.apply_extension_write(write).expect_err("refused");
    assert_eq!(
        error,
        ExtensionWriteError::FollowUpRefused {
            command: "AddColumn".into()
        }
    );
    let after = snap(&handle);
    assert_eq!(version(&after, f.a), version(&before, f.a));
    assert_eq!(
        after.tree.children(f.sheet).expect("sheet").len(),
        before.tree.children(f.sheet).expect("sheet").len()
    );
    assert_eq!(after.history.undo_label, before.history.undo_label);
    assert!(!handle.snapshot().expect("snapshot").history.can_redo);
}

/// A command that fails in the follow-up aborts everything: no column, no
/// entry. Witness: without the abort the column stays (or the macro stays open
/// and the next write is `Busy`).
#[test]
fn a_failing_follow_up_command_aborts_the_whole_write() {
    let (_s, handle, f) = fixture();
    let before = snap(&handle);
    let a = f.a;
    // `SetPlotSpec` on a column: refused by the model.
    let follow_up = FollowUp::new(move |_tree, _created| {
        vec![stokesforge_commands::Command::SetPlotSpec {
            graph: a,
            spec: stokesforge_plot::PlotSpec::default(),
        }]
    });
    let write = write_with_new_column(&before, &f, Some(follow_up));
    assert!(matches!(
        handle.apply_extension_write(write).expect_err("failed"),
        ExtensionWriteError::Session(_)
    ));
    let after = snap(&handle);
    assert_eq!(
        after.tree.children(f.sheet).expect("sheet").len(),
        before.tree.children(f.sheet).expect("sheet").len()
    );
    assert_eq!(after.history.undo_label, before.history.undo_label);
    // The macro is closed: the next write is not Busy.
    let next = write_with_new_column(&after, &f, None);
    handle.apply_extension_write(next).expect("free again");
}

/// The closure sees the tree after the columns were created and their
/// identifiers. Witness: calling it before the creations gives an empty
/// `created` and a tree without the column.
#[test]
fn the_follow_up_sees_the_created_columns() {
    use std::sync::{Arc, Mutex};
    let (_s, handle, f) = fixture();
    let before = snap(&handle);
    type Seen = Vec<(Vec<NodeId>, bool)>;
    let seen: Arc<Mutex<Seen>> = Arc::default();
    let record = Arc::clone(&seen);
    let follow_up = FollowUp::new(move |tree, created| {
        record.lock().expect("lock").push((
            created.to_vec(),
            created.iter().all(|id| tree.node(*id).is_some()),
        ));
        Vec::new()
    });
    let write = write_with_new_column(&before, &f, Some(follow_up));
    let outcome = handle.apply_extension_write(write).expect("written");
    let seen = seen.lock().expect("lock");
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0], (outcome.created.clone(), true));
}

/// A panic in the closure is `Panicked`, nothing is kept and the actor lives.
#[test]
fn a_panicking_follow_up_keeps_nothing() {
    let (_s, handle, f) = fixture();
    let before = snap(&handle);
    let follow_up = FollowUp::new(|_tree, _created| panic!("on purpose"));
    let write = write_with_new_column(&before, &f, Some(follow_up));
    assert_eq!(
        handle.apply_extension_write(write).expect_err("panicked"),
        ExtensionWriteError::Panicked
    );
    let after = snap(&handle);
    assert_eq!(
        after.tree.children(f.sheet).expect("sheet").len(),
        before.tree.children(f.sheet).expect("sheet").len()
    );
}

#[test]
fn two_follow_ups_are_equal_only_when_they_are_the_same_closure() {
    let one = freeze_left(NodeId::from_raw(1));
    assert_eq!(one, one.clone());
    assert_ne!(one, freeze_left(NodeId::from_raw(1)));
}

/// The command that types `value` in row `row` of `column`, then waits.
fn type_in(handle: &SessionHandle, column: NodeId, row: usize, value: f64) {
    handle
        .execute(stokesforge_commands::Command::SetCells {
            column,
            start: row,
            values: stokesforge_core::ValueBlock::Float(vec![value]),
            expected_version: None,
        })
        .expect("edit");
    settle(handle);
}

/// An x' on each column of the sheet, so that its rows can be transposed.
fn set_x_primes(handle: &SessionHandle, f: &Fixture) {
    for (column, x_prime) in [(f.a, 10.0), (f.b, 20.0), (f.c, 30.0)] {
        let mut new = meta(&snap(handle), column);
        new.x_prime = Some(x_prime);
        handle
            .execute(stokesforge_commands::Command::SetColumnMeta { column, meta: new })
            .expect("x'");
    }
    settle(handle);
}

/// A write on row 3, read at `snapshot`: notes on the row, a result in the
/// sheet of the rows, the left axis of the graph frozen.
fn write_on_row_3(snapshot: &Snapshot, f: &Fixture) -> ExtensionWrite {
    let read = read_row(&snapshot.tree, f.sheet, 2).expect("row 3");
    let mut write = write_at(snapshot, &[]);
    write.rows.push(ExtensionRow {
        sheet: f.sheet,
        row: 2,
        values: read.y.clone(),
        notes: Some(entry(&[("gain", NoteValue::Number(2.0))])),
    });
    write.new_columns.push(NewExtensionColumn {
        sheet: NewColumnSheet::RowsOf(f.sheet),
        name: "Out".into(),
        values: read.y.iter().map(|v| v * 2.0).collect(),
        notes: None,
    });
    write.follow_up = Some(freeze_left(f.graph));
    write
}

/// The columns of the transposed sheet of the fixture, by name.
fn transposed(snapshot: &Snapshot, f: &Fixture) -> Vec<(String, NodeId)> {
    let (sheet, _) = snapshot
        .tree
        .transposed_from(f.sheet)
        .expect("linked sheet");
    snapshot
        .tree
        .children(sheet)
        .expect("columns")
        .iter()
        .map(|id| {
            let node = snapshot.tree.node(*id).expect("column");
            (node.name().to_string(), *id)
        })
        .collect()
}

fn names(columns: &[(String, NodeId)]) -> Vec<&str> {
    columns.iter().map(|(name, _)| name.as_str()).collect()
}

/// #767: the first write on a row creates the sheet, the result, the notes and
/// the graph edit in one entry; one undo takes them all back, one redo brings
/// them back. Witness: run `TransposeRows` outside the macro.
#[test]
fn a_first_write_on_a_row_is_one_entry_with_its_sheet() {
    let (_s, handle, f) = fixture();
    set_x_primes(&handle, &f);
    let before = snap(&handle);
    let outcome = handle
        .apply_extension_write(write_on_row_3(&before, &f))
        .expect("written");
    settle(&handle);
    let after = snap(&handle);
    let columns = transposed(&after, &f);
    assert_eq!(names(&columns), ["x'", "Row 3", "C"]);
    assert_eq!(outcome.created, [columns[2].1]);
    assert_eq!(floats(&after, columns[1].1), [3.0, 30.0, 33.0]);
    assert_eq!(floats(&after, columns[2].1), [6.0, 60.0, 66.0]);
    assert_eq!(
        meta(&after, columns[1].1).extension_notes[EXT]["gain"],
        NoteValue::Number(2.0)
    );
    assert_eq!(left_range(&after, f.graph), (false, Some(4.0)));

    handle.undo().expect("undo").expect("one entry");
    let undone = snap(&handle);
    assert_eq!(undone.history.undo_label, before.history.undo_label);
    assert!(undone.tree.transposes().is_empty());
    assert!(columns
        .iter()
        .all(|(_, id)| undone.tree.node(*id).is_none()));
    assert_eq!(left_range(&undone, f.graph), (true, None));

    handle.redo().expect("redo").expect("one entry");
    let redone = snap(&handle);
    assert_eq!(transposed(&redone, &f), columns);
    assert_eq!(floats(&redone, columns[2].1), [6.0, 60.0, 66.0]);
    assert_eq!(left_range(&redone, f.graph), (false, Some(4.0)));
}

/// #767: the row is checked by its values: another row may change, the row read
/// may not, and then nothing is written. Witness: drop the check of the rows.
#[test]
fn a_row_changed_since_it_was_read_is_refused_and_nothing_moves() {
    let (_s, handle, f) = fixture();
    set_x_primes(&handle, &f);
    let seen = snap(&handle);
    let edit = |row: usize, value: f64| {
        handle
            .execute(stokesforge_commands::Command::SetCells {
                column: f.b,
                start: row,
                values: stokesforge_core::ValueBlock::Float(vec![value]),
                expected_version: None,
            })
            .expect("edit");
        settle(&handle);
    };
    edit(2, 99.0);
    let changed = snap(&handle);
    assert_eq!(
        handle.apply_extension_write(write_on_row_3(&seen, &f)),
        Err(ExtensionWriteError::StaleRead { column: f.sheet })
    );
    let after = snap(&handle);
    assert!(after.tree.transposes().is_empty());
    assert_eq!(after.history.undo_label, changed.history.undo_label);
    assert_eq!(left_range(&after, f.graph), (true, None));

    let read = snap(&handle);
    edit(0, 7.0);
    handle
        .apply_extension_write(write_on_row_3(&read, &f))
        .expect("row 1 changed, not row 3");
}

/// #767: the sheet and the "Row 3" column an analysis already made are reused.
/// Witness: a new sheet, or a second column, per write.
#[test]
fn a_write_on_a_row_reuses_its_linked_sheet_and_column() {
    let (_s, handle, f) = fixture();
    set_x_primes(&handle, &f);
    handle
        .execute(stokesforge_commands::Command::TransposeRows {
            source: f.sheet,
            rows: vec![2],
        })
        .expect("analysis");
    settle(&handle);
    let before = snap(&handle);
    let existing = transposed(&before, &f);
    handle
        .apply_extension_write(write_on_row_3(&before, &f))
        .expect("written");
    settle(&handle);
    let after = snap(&handle);
    let columns = transposed(&after, &f);
    assert_eq!(after.tree.transposes().len(), 1);
    assert_eq!(columns[..2], existing[..]);
    assert_eq!(names(&columns), ["x'", "Row 3", "C"]);
    assert_eq!(
        meta(&after, columns[1].1).extension_notes[EXT]["gain"],
        NoteValue::Number(2.0)
    );
}

/// #767: a "Row 3" column edited by hand is kept by the transposition, so a
/// result computed from the source row is refused rather than put beside other
/// numbers. Witness: do not check the column after `TransposeRows`.
#[test]
fn a_write_is_refused_when_the_linked_row_was_edited_by_hand() {
    let (_s, handle, f) = fixture();
    set_x_primes(&handle, &f);
    handle
        .execute(stokesforge_commands::Command::TransposeRows {
            source: f.sheet,
            rows: vec![2],
        })
        .expect("transpose");
    settle(&handle);
    let row = transposed(&snap(&handle), &f)[1].1;
    type_in(&handle, row, 0, 500.0);
    let before = snap(&handle);
    assert_eq!(
        handle.apply_extension_write(write_on_row_3(&before, &f)),
        Err(ExtensionWriteError::StaleRead { column: f.sheet })
    );
    let after = snap(&handle);
    assert_eq!(names(&transposed(&after, &f)), ["x'", "Row 3"]);
    assert!(meta(&after, row).extension_notes.is_empty());
    assert_eq!(after.history.undo_label, before.history.undo_label);
    assert_eq!(left_range(&after, f.graph), (true, None));
}

/// A follow-up refused once the rows are transposed and the result added.
fn refused_follow_up() -> FollowUp {
    FollowUp::new(|tree, _| {
        vec![stokesforge_commands::Command::AddFolder {
            parent: tree.root(),
            name: "No".into(),
        }]
    })
}

/// A linked sheet for row 3 that no longer follows its source, then row 3 of
/// `A` changed: the sheet is out of date, not edited.
fn stale_sheet(handle: &SessionHandle, f: &Fixture) -> Vec<(String, NodeId)> {
    handle
        .execute(stokesforge_commands::Command::TransposeRows {
            source: f.sheet,
            rows: vec![2],
        })
        .expect("transpose");
    settle(handle);
    let sheet = snap(handle)
        .tree
        .transposed_from(f.sheet)
        .expect("linked sheet")
        .0;
    handle
        .execute(stokesforge_commands::Command::SetTransposeAuto { sheet, auto: false })
        .expect("unchecked");
    settle(handle);
    type_in(handle, f.a, 2, 9.0);
    transposed(&snap(handle), f)
}

/// #767: a write that fails after its sheet and result were made leaves
/// nothing: no sheet, or the existing one as it was before its refresh.
/// Witness: do not abort the macro.
#[test]
fn a_row_write_that_fails_halfway_leaves_nothing() {
    for existing in [false, true] {
        let (_s, handle, f) = fixture();
        set_x_primes(&handle, &f);
        let columns = if existing {
            stale_sheet(&handle, &f)
        } else {
            Vec::new()
        };
        let before = snap(&handle);
        let mut write = write_on_row_3(&before, &f);
        write.follow_up = Some(refused_follow_up());
        let error = handle.apply_extension_write(write).expect_err("refused");
        assert!(
            matches!(error, ExtensionWriteError::FollowUpRefused { .. }),
            "{error:?}"
        );
        let after = snap(&handle);
        assert_eq!(after.history.undo_label, before.history.undo_label);
        assert_eq!(left_range(&after, f.graph), (true, None));
        if existing {
            assert_eq!(transposed(&after, &f), columns);
            let row = columns[1].1;
            assert_eq!(floats(&after, row), floats(&before, row));
            assert!(meta(&after, row).extension_notes.is_empty());
            assert_eq!(after.tree.transposes(), before.tree.transposes());
        } else {
            assert!(after.tree.transposes().is_empty());
            let book = after.tree.parent(f.sheet).expect("sheet").expect("book");
            assert_eq!(after.tree.children(book).expect("sheets"), [f.sheet]);
        }
    }
}

/// #767: an out of date, unedited sheet is refreshed by the write, in its
/// entry. Witness: transpose outside the macro.
#[test]
fn a_write_on_a_row_refreshes_a_stale_sheet_in_the_same_entry() {
    let (_s, handle, f) = fixture();
    set_x_primes(&handle, &f);
    let row = stale_sheet(&handle, &f)[1].1;
    let before = snap(&handle);
    let old = floats(&before, row);
    assert_eq!(old, [3.0, 30.0, 33.0]);
    handle
        .apply_extension_write(write_on_row_3(&before, &f))
        .expect("written");
    settle(&handle);
    let after = snap(&handle);
    assert_eq!(floats(&after, row), [9.0, 30.0, 39.0]);
    assert_eq!(
        floats(&after, transposed(&after, &f)[2].1),
        [18.0, 60.0, 78.0]
    );
    handle.undo().expect("undo").expect("one entry");
    let undone = snap(&handle);
    assert_eq!(floats(&undone, row), old);
    assert_eq!(names(&transposed(&undone, &f)), ["x'", "Row 3"]);
}

/// #767: a row that can no longer be read says why; it is not "changed, read
/// it again". Witness: answer `StaleRead` to a refused read.
#[test]
fn a_row_that_can_no_longer_be_transposed_passes_its_refusal() {
    let (_s, handle, f) = fixture();
    set_x_primes(&handle, &f);
    let seen = snap(&handle);
    let mut without = meta(&seen, f.b);
    without.x_prime = None;
    handle
        .execute(stokesforge_commands::Command::SetColumnMeta {
            column: f.b,
            meta: without,
        })
        .expect("x' removed");
    settle(&handle);
    let error = handle
        .apply_extension_write(write_on_row_3(&seen, &f))
        .expect_err("refused");
    assert!(
        matches!(&error, ExtensionWriteError::Session(session) if session.to_string().contains("x'")),
        "{error:?}"
    );
    assert!(snap(&handle).tree.transposes().is_empty());
}
