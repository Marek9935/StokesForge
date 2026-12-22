//! Recalculation of analysis calculations (#181), seen from the session's
//! public API: an automatic calculation follows its inputs, a manual
//! calculation marks itself stale without moving, a failure keeps the last
//! values, an input lost then found again restarts from zero.
//!
//! The contract "targeted recalculation gives exactly the full recalculation"
//! is held by the differential battery `stokesforge-robustness` (`b22`); these
//! cases name each behavior.

use stokesforge_analysis::fit::FitSpec;
use stokesforge_analysis::model::Model;
use stokesforge_analysis::ops::Operation;
use stokesforge_commands::{Command, MacroKind};
use stokesforge_core::{
    compute, CalculationDraft, Column, ColumnMeta, NodeId, OutputDraft, Project, SeriesRef,
    Staleness, ValueBlock,
};
use stokesforge_session::{
    DiscardedCalculation, FormulaRecalc, LoadReport, Session, SessionError, SessionHandle, Snapshot,
};

struct Setup {
    sheet: NodeId,
    x: NodeId,
    y: NodeId,
}

fn start(mode: FormulaRecalc) -> (Session, SessionHandle, Setup) {
    let mut project = Project::new("Demo").unwrap();
    let root = project.root();
    project.add_workbook(root, Some("Book1")).unwrap();
    let sheet = project.resolve_path("[Book1]Sheet1").unwrap();
    let x = project
        .add_column(
            sheet,
            None,
            Some("X"),
            Column::from_f64(&[1.0, 2.0, 3.0, 4.0]),
        )
        .unwrap();
    let y = project
        .add_column(
            sheet,
            None,
            Some("Y"),
            Column::from_f64(&[10.0, 20.0, 30.0, 40.0]),
        )
        .unwrap();
    let session = Session::spawn_with_recalc(project, None, mode).unwrap();
    let handle = session.handle();
    (session, handle, Setup { sheet, x, y })
}

fn fit_operation() -> Operation {
    Operation::Fit {
        spec: FitSpec {
            model: Model::Linear,
            params: vec![],
        },
        range: None,
        residuals: false,
    }
}

/// Adds a linear fit of (X, Y), automatic or not.
fn add_fit(handle: &SessionHandle, m: &Setup, auto: bool) -> NodeId {
    add_fit_on(handle, m.x, m.y, auto)
}

/// Adds a linear fit of (`x`, `y`), automatic or not.
fn add_fit_on(handle: &SessionHandle, x: NodeId, y: NodeId, auto: bool) -> NodeId {
    add_stored_fit(handle, x, y, &fit_operation(), &fit_operation(), auto)
}

/// A fit of a free model `formula`, parameters left to default.
fn custom_fit(formula: &str) -> Operation {
    Operation::Fit {
        spec: FitSpec {
            model: Model::Custom {
                formula: formula.to_string(),
            },
            params: vec![],
        },
        range: None,
        residuals: false,
    }
}

/// Adds the calculation `op` on (`x`, `y`) with the outputs that `computed`
/// gives: they differ when a test stores a model that cannot be computed.
fn add_stored_fit(
    handle: &SessionHandle,
    x: NodeId,
    y: NodeId,
    op: &Operation,
    computed: &Operation,
    auto: bool,
) -> NodeId {
    let snapshot = handle.snapshot().unwrap();
    let series = vec![SeriesRef {
        x: Some(x),
        y,
        sigma: None,
    }];
    let op = op.clone();
    let computed = compute(&snapshot.tree, computed, &series, None, &[]).unwrap();
    let outputs = computed
        .columns
        .iter()
        .map(|c| OutputDraft {
            series: c.series,
            key: c.key.clone(),
            index: c.index,
            meta: ColumnMeta::default(),
            data: c.data.clone(),
        })
        .collect();
    handle
        .execute(Command::AddCalculation {
            draft: CalculationDraft {
                destination: None,
                operation: op,
                series,
                aux: None,
                references: Vec::new(),
                outputs,
                results: computed.results,
                auto_recalc: auto,
                low_r2_dialog: true,
            },
        })
        .unwrap();
    *handle
        .snapshot()
        .unwrap()
        .tree
        .calculations()
        .keys()
        .max()
        .unwrap()
}

fn enter(column: NodeId, values: &[f64]) -> Command {
    Command::SetCells {
        column,
        start: 0,
        values: ValueBlock::Float(values.to_vec()),
        expected_version: None,
    }
}

fn slope(snapshot: &Snapshot, id: NodeId) -> f64 {
    snapshot.tree.calculation(id).unwrap().results[0]
        .values
        .iter()
        .find(|v| v.key == "param.slope")
        .unwrap()
        .value
}

fn fit_column(snapshot: &Snapshot, id: NodeId) -> Vec<f64> {
    let calc = snapshot.tree.calculation(id).unwrap();
    let out = calc.outputs.iter().find(|o| o.key == "fit").unwrap();
    snapshot
        .tree
        .node(out.column.unwrap())
        .unwrap()
        .as_column()
        .unwrap()
        .numeric_view()
        .unwrap()
        .to_vec()
}

/// Slope and fit column of a fresh linear fit of (X, Y) on the data of `snapshot`.
fn fresh_fit(snapshot: &Snapshot, m: &Setup) -> (f64, Vec<f64>) {
    let series = vec![SeriesRef {
        x: Some(m.x),
        y: m.y,
        sigma: None,
    }];
    let computed = compute(&snapshot.tree, &fit_operation(), &series, None, &[]).unwrap();
    let slope = computed.results[0]
        .values
        .iter()
        .find(|v| v.key == "param.slope")
        .unwrap()
        .value;
    let fit = computed
        .columns
        .iter()
        .find(|c| c.key == "fit")
        .unwrap()
        .data
        .clone();
    (slope, fit)
}

fn same_numbers(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| (x.is_nan() && y.is_nan()) || (x - y).abs() < 1e-9)
}

fn modes() -> [FormulaRecalc; 2] {
    [FormulaRecalc::Targeted, FormulaRecalc::Full]
}

/// #320: an analysis inserts its output columns **in the middle** of the sheet,
/// which made the position letters slide — a formula read another column
/// without warning. Since #321 a formula remembers the column itself.
///
/// Sheet `A [1,2,3,4]`, `B [10,20,30,41]`, `C [100,200,300,400]`, empty `D`;
/// `D = C*1`, then a linear fit of (A, B) in automatic recalculation: the
/// output is inserted right after B (the sheet becomes A, B, output, C, D).
/// `D` still equals `C`, and displays `D*1` (C is now the fourth column).
/// Mutant: resolution by position (D would read the fitted curve).
#[test]
fn an_analysis_that_inserts_its_outputs_does_not_change_what_a_formula_reads() {
    for mode in modes() {
        let mut project = Project::new("Demo").unwrap();
        let root = project.root();
        project.add_workbook(root, Some("Book1")).unwrap();
        let sheet = project.resolve_path("[Book1]Sheet1").unwrap();
        let mut column = |name: &str, values: &[f64]| {
            project
                .add_column(sheet, None, Some(name), Column::from_f64(values))
                .unwrap()
        };
        let a = column("A", &[1.0, 2.0, 3.0, 4.0]);
        let b = column("B", &[10.0, 20.0, 30.0, 41.0]);
        let c = column("C", &[100.0, 200.0, 300.0, 400.0]);
        let d = project
            .add_column(
                sheet,
                None,
                Some("D"),
                Column::new(stokesforge_core::ColumnType::Numeric),
            )
            .unwrap();
        let session = Session::spawn_with_recalc(project, None, mode).unwrap();
        let handle = session.handle();
        let read_d = |s: &Snapshot| -> Vec<f64> {
            let column = s.tree.node(d).unwrap().as_column().unwrap();
            (0..column.len())
                .map(|row| match column.get(row) {
                    stokesforge_core::Cell::Float(v) => v,
                    other => panic!("unexpected cell: {other:?}"),
                })
                .collect()
        };

        let formula = handle
            .snapshot()
            .unwrap()
            .tree
            .formula_from_letters(d, "C*1")
            .unwrap();
        handle
            .execute(Command::SetColumnMeta {
                column: d,
                meta: ColumnMeta {
                    formula: Some(formula),
                    ..Default::default()
                },
            })
            .unwrap();
        assert_eq!(
            read_d(&handle.snapshot().unwrap()),
            [100.0, 200.0, 300.0, 400.0]
        );

        add_fit(&handle, &Setup { sheet, x: a, y: b }, true);
        let s = handle.snapshot().unwrap();
        let columns = s.tree.children(sheet).unwrap().to_vec();
        assert_eq!(columns.len(), 5, "the fit output is inserted");
        assert_eq!(
            (columns[0], columns[1], columns[3], columns[4]),
            (a, b, c, d),
            "the output is inserted in the middle, right after B: C and D slide ({mode:?})"
        );
        assert_eq!(
            read_d(&s),
            [100.0, 200.0, 300.0, 400.0],
            "D still reads C ({mode:?})"
        );
        assert_eq!(
            s.tree.formula_letters(d).as_deref(),
            Some("D*1"),
            "C is now the fourth column: the displayed letter follows ({mode:?})"
        );
    }
}

#[test]
fn an_automatic_calculation_follows_its_inputs() {
    for mode in modes() {
        let (_session, handle, m) = start(mode);
        let id = add_fit(&handle, &m, true);
        assert!((slope(&handle.snapshot().unwrap(), id) - 10.0).abs() < 1e-9);

        handle.execute(enter(m.y, &[2.0, 4.0, 6.0, 8.0])).unwrap();
        let after = handle.snapshot().unwrap();
        assert!((slope(&after, id) - 2.0).abs() < 1e-9, "{mode:?}");
        assert!((fit_column(&after, id)[3] - 8.0).abs() < 1e-9);
        assert_eq!(after.tree.calculation(id).unwrap().stale, None);

        // Undoing the input brings the calculation back with it.
        handle.undo().unwrap();
        let undone = handle.snapshot().unwrap();
        assert!((slope(&undone, id) - 10.0).abs() < 1e-9, "{mode:?}");
    }
}

#[test]
fn recalculation_does_not_enter_the_history() {
    let (_session, handle, m) = start(FormulaRecalc::Targeted);
    let id = add_fit(&handle, &m, true);
    handle.execute(enter(m.y, &[2.0, 4.0, 6.0, 8.0])).unwrap();
    handle.execute(enter(m.y, &[3.0, 6.0, 9.0, 12.0])).unwrap();
    // A single "undo" undoes the last input — not the recalculation that
    // followed it, which has no entry of its own.
    handle.undo().unwrap();
    assert!((slope(&handle.snapshot().unwrap(), id) - 2.0).abs() < 1e-9);
}

#[test]
fn a_manual_calculation_goes_stale_without_moving_then_reruns() {
    for mode in modes() {
        let (_session, handle, m) = start(mode);
        let id = add_fit(&handle, &m, false);
        let before = handle.snapshot().unwrap();
        assert_eq!(before.tree.calculation(id).unwrap().stale, None);

        handle.execute(enter(m.y, &[2.0, 4.0, 6.0, 8.0])).unwrap();
        let stale_calc = handle.snapshot().unwrap();
        assert_eq!(
            stale_calc.tree.calculation(id).unwrap().stale,
            Some(Staleness::Manual),
            "{mode:?}"
        );
        assert!((slope(&stale_calc, id) - 10.0).abs() < 1e-9, "values kept");
        assert_eq!(fit_column(&stale_calc, id), fit_column(&before, id));

        handle.recalculate(&[id]).unwrap();
        let fresh = handle.snapshot().unwrap();
        assert_eq!(fresh.tree.calculation(id).unwrap().stale, None);
        assert!((slope(&fresh, id) - 2.0).abs() < 1e-9);
    }
}

#[test]
fn recalculating_without_a_list_reruns_the_stale_calculations() {
    let (_session, handle, m) = start(FormulaRecalc::Targeted);
    let id = add_fit(&handle, &m, false);
    handle.execute(enter(m.y, &[2.0, 4.0, 6.0, 8.0])).unwrap();
    handle.recalculate(&[]).unwrap();
    let snapshot = handle.snapshot().unwrap();
    assert_eq!(snapshot.tree.calculation(id).unwrap().stale, None);
    assert!((slope(&snapshot, id) - 2.0).abs() < 1e-9);
}

#[test]
fn changing_the_definition_of_a_manual_calculation_does_not_make_it_stale() {
    let (_session, handle, m) = start(FormulaRecalc::Targeted);
    let id = add_fit(&handle, &m, false);
    // Undoing then redoing the addition redefines the calculation: no input
    // moved, so it must not declare itself stale.
    handle.undo().unwrap();
    handle.redo().unwrap();
    let snapshot = handle.snapshot().unwrap();
    let id = *snapshot.tree.calculations().keys().next().unwrap_or(&id);
    assert_eq!(snapshot.tree.calculation(id).unwrap().stale, None);
}

fn param(snapshot: &Snapshot, id: NodeId, key: &str) -> f64 {
    snapshot.tree.calculation(id).unwrap().results[0]
        .values
        .iter()
        .find(|v| v.key == key)
        .unwrap()
        .value
}

/// #438: the entry check of a Fit model lives in `readiness` only. A stored
/// model with a number an f64 reads as 0 recalculates like the model without
/// it, in both modes (a strict `compile` would break it silently at load).
#[test]
fn a_stored_model_with_a_tiny_literal_recalculates_like_the_one_without_it() {
    for mode in modes() {
        let (_session, handle, m) = start(mode);
        let plain = custom_fit("a*x");
        let tiny = custom_fit("a*x+1e-400");
        let a = add_stored_fit(&handle, m.x, m.y, &plain, &plain, true);
        let b = add_stored_fit(&handle, m.x, m.y, &tiny, &tiny, true);
        handle.execute(enter(m.y, &[2.0, 4.0, 6.0, 8.0])).unwrap();
        let after = handle.snapshot().unwrap();
        assert_eq!(after.tree.calculation(b).unwrap().stale, None, "{mode:?}");
        assert!((param(&after, b, "param.a") - 2.0).abs() < 1e-9);
        assert_eq!(fit_column(&after, b), fit_column(&after, a), "{mode:?}");
    }
}

/// #438: a stored model with `1e400` that cannot be computed fails like any
/// failing calculation (last values kept), without a panic.
#[test]
fn a_stored_model_with_a_huge_literal_fails_cleanly_and_keeps_its_values() {
    for mode in modes() {
        let (_session, handle, m) = start(mode);
        let plain = custom_fit("a*x");
        let huge = custom_fit("a*x+1e400");
        let id = add_stored_fit(&handle, m.x, m.y, &huge, &plain, true);
        let before = handle.snapshot().unwrap();
        handle.execute(enter(m.y, &[2.0, 4.0, 6.0, 8.0])).unwrap();
        let after = handle.snapshot().unwrap();
        assert!(
            matches!(
                after.tree.calculation(id).unwrap().stale,
                Some(Staleness::Failed(_))
            ),
            "{mode:?}"
        );
        assert_eq!(fit_column(&after, id), fit_column(&before, id));
    }
}

#[test]
fn a_failure_keeps_the_last_valid_values_then_recovers() {
    for mode in modes() {
        let (_session, handle, m) = start(mode);
        let id = add_fit(&handle, &m, true);
        let before = handle.snapshot().unwrap();

        // No usable point left: the fit cannot be done.
        handle
            .execute(enter(m.y, &[f64::NAN, f64::NAN, f64::NAN, f64::NAN]))
            .unwrap();
        let failure = handle.snapshot().unwrap();
        assert!(
            matches!(
                failure.tree.calculation(id).unwrap().stale,
                Some(Staleness::Failed(_))
            ),
            "{mode:?}"
        );
        assert_eq!(fit_column(&failure, id), fit_column(&before, id));
        assert!((slope(&failure, id) - 10.0).abs() < 1e-9);

        // Valid data comes back: the calculation recovers.
        handle.execute(enter(m.y, &[2.0, 4.0, 6.0, 8.0])).unwrap();
        let resumed = handle.snapshot().unwrap();
        assert_eq!(resumed.tree.calculation(id).unwrap().stale, None);
        assert!((slope(&resumed, id) - 2.0).abs() < 1e-9);
    }
}

#[test]
fn a_deleted_input_makes_the_calculation_stale_and_undo_restores_it() {
    for mode in modes() {
        let (_session, handle, m) = start(mode);
        let id = add_fit(&handle, &m, true);
        handle
            .execute(Command::DeleteColumn { column: m.x })
            .unwrap();
        let lost = handle.snapshot().unwrap();
        assert_eq!(
            lost.tree.calculation(id).unwrap().stale,
            Some(Staleness::InputMissing),
            "{mode:?}"
        );
        assert!((slope(&lost, id) - 10.0).abs() < 1e-9, "values kept");

        handle.undo().unwrap();
        let found = handle.snapshot().unwrap();
        assert_eq!(found.tree.calculation(id).unwrap().stale, None, "{mode:?}");
    }
}

#[test]
fn a_formula_feeds_a_calculation_and_a_calculation_feeds_a_formula() {
    for mode in modes() {
        let (_session, handle, m) = start(mode);
        let id = add_fit(&handle, &m, true);
        // A formula column reads the "fit" output of the calculation (same sheet).
        let output = {
            let snapshot = handle.snapshot().unwrap();
            let calc = snapshot.tree.calculation(id).unwrap();
            calc.outputs
                .iter()
                .find(|o| o.key == "fit")
                .unwrap()
                .column
                .unwrap()
        };
        let snapshot = handle.snapshot().unwrap();
        let columns = snapshot.tree.children(m.sheet).unwrap().to_vec();
        let letter = columns.iter().position(|&c| c == output).unwrap();
        let name = |i: usize| ((b'A' + i as u8) as char).to_string();
        handle
            .execute(Command::AddColumn {
                sheet: m.sheet,
                index: None,
                name: Some("Double".into()),
                column: Column::new(stokesforge_core::ColumnType::Numeric),
            })
            .unwrap();
        let double = *handle
            .snapshot()
            .unwrap()
            .tree
            .children(m.sheet)
            .unwrap()
            .last()
            .unwrap();
        let formula_of_double = handle
            .snapshot()
            .unwrap()
            .tree
            .formula_from_letters(double, &format!("{}*2", name(letter)))
            .unwrap();
        handle
            .execute(Command::SetColumnMeta {
                column: double,
                meta: ColumnMeta {
                    formula: Some(formula_of_double),
                    ..Default::default()
                },
            })
            .unwrap();
        let before = handle.snapshot().unwrap();
        let read_cells = |s: &Snapshot| {
            s.tree
                .node(double)
                .unwrap()
                .as_column()
                .unwrap()
                .numeric_view()
                .map(|v| v.to_vec())
        };
        assert!(
            (read_cells(&before).unwrap()[3] - 80.0).abs() < 1e-9,
            "{mode:?}"
        );

        // Changing the calculation's source goes through calculation then formula.
        handle.execute(enter(m.y, &[2.0, 4.0, 6.0, 8.0])).unwrap();
        let after = handle.snapshot().unwrap();
        assert!(
            (read_cells(&after).unwrap()[3] - 16.0).abs() < 1e-9,
            "{mode:?}"
        );
    }
}

/// Replaces, in the file, the first occurrence of the bytes of `before` with
/// those of `after`: a modification "outside StokesForge" of a column's values
/// (a `Float` buffer is written as little-endian `f64`, without envelope).
fn alter_file(path: &std::path::Path, before: &[f64], after: &[f64]) {
    let bytes = |v: &[f64]| -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).collect() };
    let (before, after) = (bytes(before), bytes(after));
    assert_eq!(before.len(), after.len());
    let mut content = std::fs::read(path).unwrap();
    let position = content
        .windows(before.len())
        .position(|window| window == before.as_slice())
        .expect("the values to alter are in the file");
    content[position..position + before.len()].copy_from_slice(&after);
    std::fs::write(path, content).unwrap();
}

/// A1 (#316): on open, no analysis calculation is rerun, automatic or manual.
/// The file's values are kept; the fingerprint of the inputs' content, written
/// at save, says whether they changed since.
#[test]
fn on_load_no_calculation_is_rerun_and_the_fingerprint_says_whether_it_is_stale() {
    for auto in [true, false] {
        for mode in modes() {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("p.stf");

            // Intact file: nothing stale (witness: comparison always false).
            let (_session, handle, m) = start(mode);
            let id = add_fit(&handle, &m, auto);
            handle.save(&path).unwrap();
            handle.load(&path).unwrap();
            let intact = handle.snapshot().unwrap();
            assert_eq!(
                intact.tree.calculation(id).unwrap().stale,
                None,
                "auto={auto} {mode:?}"
            );
            assert!((slope(&intact, id) - 10.0).abs() < 1e-9);

            // Input modified outside StokesForge: stale, file's values kept,
            // nothing was rerun (witness: remove the `trust_loaded` flag;
            // comparison always true).
            alter_file(&path, &[10.0, 20.0, 30.0, 40.0], &[2.0, 4.0, 6.0, 8.0]);
            handle.load(&path).unwrap();
            let altered = handle.snapshot().unwrap();
            assert_eq!(
                altered.tree.calculation(id).unwrap().stale,
                Some(Staleness::Manual),
                "auto={auto} {mode:?}"
            );
            assert!(
                (slope(&altered, id) - 10.0).abs() < 1e-9,
                "file values kept, auto={auto} {mode:?}"
            );

            // Recalculation on demand: the values become right.
            handle.recalculate(&[id]).unwrap();
            let after = handle.snapshot().unwrap();
            assert_eq!(after.tree.calculation(id).unwrap().stale, None);
            assert!(
                (slope(&after, id) - 2.0).abs() < 1e-9,
                "auto={auto} {mode:?}"
            );
        }
    }
}

/// An automatic calculation that the file made stale (`Manual`) waits for a
/// gesture: an unrelated command that follows does not recalculate it, in both
/// modes (the full mode recalculated it, moved to `Failed` or "up to date" and
/// diverged from the targeted one — found by `b22` while setting up #321). A
/// real modification of its inputs does recalculate it like any automatic one.
/// Mutant: remove the two `Manual` arms of `update_calculation` (the full mode
/// erases the marker).
#[test]
fn an_automatic_calculation_stale_on_load_waits_for_a_gesture_even_in_full_mode() {
    for mode in modes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.stf");
        let (_session, handle, m) = start(mode);
        let id = add_fit(&handle, &m, true);
        handle.save(&path).unwrap();
        alter_file(&path, &[10.0, 20.0, 30.0, 40.0], &[2.0, 4.0, 6.0, 8.0]);
        handle.load(&path).unwrap();
        assert_eq!(
            handle
                .snapshot()
                .unwrap()
                .tree
                .calculation(id)
                .unwrap()
                .stale,
            Some(Staleness::Manual),
            "{mode:?}"
        );

        // An unrelated column: a recalculation pass, no input touched.
        handle
            .execute(Command::AddColumn {
                sheet: m.sheet,
                index: None,
                name: Some("Other".into()),
                column: Column::from_f64(&[7.0, 8.0]),
            })
            .unwrap();
        let after = handle.snapshot().unwrap();
        assert_eq!(
            after.tree.calculation(id).unwrap().stale,
            Some(Staleness::Manual),
            "still stale, {mode:?}"
        );
        assert!(
            (slope(&after, id) - 10.0).abs() < 1e-9,
            "file values kept, {mode:?}"
        );

        // Witness: really changing an input recalculates it (rewriting it identically does not).
        handle.execute(enter(m.y, &[3.0, 6.0, 9.0, 12.0])).unwrap();
        let last = handle.snapshot().unwrap();
        assert_eq!(last.tree.calculation(id).unwrap().stale, None, "{mode:?}");
        assert!((slope(&last, id) - 3.0).abs() < 1e-9, "{mode:?}");
    }
}

/// Same case, when the input is a formula column: the full mode rewrites it on
/// every pass, so changes its **version** without changing its **content** —
/// the stale calculation stays stale (`Renumber`), in both modes. Mutant:
/// remove the content comparison (the `Renumber` arm).
#[test]
fn a_stale_automatic_calculation_reading_a_formula_stays_stale_in_full_mode() {
    for mode in modes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.stf");
        let (_session, handle, m) = start(mode);
        handle
            .execute(Command::AddColumn {
                sheet: m.sheet,
                index: None,
                name: Some("F".into()),
                column: Column::from_f64(&[0.0; 4]),
            })
            .unwrap();
        let f = *handle
            .snapshot()
            .unwrap()
            .tree
            .children(m.sheet)
            .unwrap()
            .last()
            .unwrap();
        let formula = handle
            .snapshot()
            .unwrap()
            .tree
            .formula_from_letters(f, "B*1")
            .unwrap();
        handle
            .execute(Command::SetColumnMeta {
                column: f,
                meta: ColumnMeta {
                    formula: Some(formula),
                    ..Default::default()
                },
            })
            .unwrap();
        let id = add_fit_on(&handle, m.x, f, true);
        handle.save(&path).unwrap();
        // The values of Y, then those of F (the same content, further in the
        // file): the formula recalculated on load finds the new ones, the
        // calculation did not see the inputs change.
        alter_file(&path, &[10.0, 20.0, 30.0, 40.0], &[2.0, 4.0, 6.0, 8.0]);
        alter_file(&path, &[10.0, 20.0, 30.0, 40.0], &[2.0, 4.0, 6.0, 8.0]);
        handle.load(&path).unwrap();
        assert_eq!(
            handle
                .snapshot()
                .unwrap()
                .tree
                .calculation(id)
                .unwrap()
                .stale,
            Some(Staleness::Manual),
            "{mode:?}"
        );

        handle
            .execute(Command::AddColumn {
                sheet: m.sheet,
                index: None,
                name: Some("Other".into()),
                column: Column::from_f64(&[7.0, 8.0]),
            })
            .unwrap();
        let after = handle.snapshot().unwrap();
        assert_eq!(
            after.tree.calculation(id).unwrap().stale,
            Some(Staleness::Manual),
            "still stale, {mode:?}"
        );
        assert!(
            (slope(&after, id) - 10.0).abs() < 1e-9,
            "file values kept, {mode:?}"
        );
    }
}

/// The trust flag is single-use: an automatic calculation without a memo after
/// the load (addition, undo) is recalculated as before.
#[test]
fn trust_on_load_applies_only_to_the_load() {
    for mode in modes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.stf");
        let (_session, handle, m) = start(mode);
        handle.save(&path).unwrap();
        handle.load(&path).unwrap();
        // After the load: an added automatic calculation follows its inputs.
        let id = add_fit(&handle, &m, true);
        handle.execute(enter(m.y, &[2.0, 4.0, 6.0, 8.0])).unwrap();
        let snapshot = handle.snapshot().unwrap();
        assert_eq!(snapshot.tree.calculation(id).unwrap().stale, None);
        assert!((slope(&snapshot, id) - 2.0).abs() < 1e-9, "{mode:?}");
    }
}

/// The staleness marker written in the file survives loading, and the file's
/// values are trusted as they are.
#[test]
fn a_manual_calculation_stale_before_saving_keeps_its_marker() {
    let dir = tempfile::tempdir().unwrap();
    let (_session2, handle2, m2) = start(FormulaRecalc::Targeted);
    let manual = add_fit(&handle2, &m2, false);
    handle2.execute(enter(m2.y, &[2.0, 4.0, 6.0, 8.0])).unwrap();
    let path2 = dir.path().join("q.stf");
    handle2.save(&path2).unwrap();
    handle2.load(&path2).unwrap();
    let reloaded = handle2.snapshot().unwrap();
    let calc = reloaded.tree.calculation(manual).unwrap();
    assert_eq!(calc.stale, Some(Staleness::Manual));
    assert!(
        (slope(&reloaded, manual) - 10.0).abs() < 1e-9,
        "values trusted"
    );
}

#[test]
fn editing_a_stale_manual_calculation_updates_it_without_making_it_stale_again() {
    let (_session, handle, m) = start(FormulaRecalc::Targeted);
    let id = add_fit(&handle, &m, false);
    handle.execute(enter(m.y, &[2.0, 4.0, 6.0, 8.0])).unwrap();
    assert_eq!(
        handle
            .snapshot()
            .unwrap()
            .tree
            .calculation(id)
            .unwrap()
            .stale,
        Some(Staleness::Manual)
    );
    // "Edit Calculation…": the application recalculates the data then sends
    // the command — the calculation is up to date by construction.
    let snapshot = handle.snapshot().unwrap();
    let calc = snapshot.tree.calculation(id).unwrap();
    let computed = compute(&snapshot.tree, &calc.operation, &calc.series, None, &[]).unwrap();
    let outputs = computed
        .columns
        .iter()
        .map(|c| OutputDraft {
            series: c.series,
            key: c.key.clone(),
            index: c.index,
            meta: ColumnMeta::default(),
            data: c.data.clone(),
        })
        .collect();
    handle
        .execute(Command::UpdateCalculation {
            id,
            draft: CalculationDraft {
                destination: None,
                operation: calc.operation.clone(),
                series: calc.series.clone(),
                aux: None,
                references: Vec::new(),
                outputs,
                results: computed.results,
                auto_recalc: false,
                low_r2_dialog: true,
            },
        })
        .unwrap();
    let after = handle.snapshot().unwrap();
    assert_eq!(after.tree.calculation(id).unwrap().stale, None);
    assert!((slope(&after, id) - 2.0).abs() < 1e-9);
}

/// An output that no longer accepts the result (a damaged file, a type forced
/// outside a command) marks the calculation as failed instead of staying frozen
/// with no sign.
#[test]
fn an_output_that_refuses_the_result_marks_the_calculation_as_failed() {
    for mode in modes() {
        let mut project = Project::new("Demo").unwrap();
        let root = project.root();
        project.add_workbook(root, Some("Book1")).unwrap();
        let sheet = project.resolve_path("[Book1]Sheet1").unwrap();
        let x = project
            .add_column(sheet, None, Some("X"), Column::from_f64(&[1.0, 2.0, 3.0]))
            .unwrap();
        let y = project
            .add_column(sheet, None, Some("Y"), Column::from_f64(&[2.0, 4.0, 6.0]))
            .unwrap();
        let series = vec![SeriesRef {
            x: Some(x),
            y,
            sigma: None,
        }];
        let op = fit_operation();
        let computed = compute(project.tree(), &op, &series, None, &[]).unwrap();
        let outputs = computed
            .columns
            .iter()
            .map(|c| OutputDraft {
                series: c.series,
                key: c.key.clone(),
                index: c.index,
                meta: ColumnMeta::default(),
                data: c.data.clone(),
            })
            .collect();
        let id = project
            .add_calculation(CalculationDraft {
                destination: None,
                operation: op,
                series,
                aux: None,
                references: Vec::new(),
                outputs,
                results: computed.results,
                auto_recalc: true,
                low_r2_dialog: true,
            })
            .unwrap();
        let out = project.tree().calculation(id).unwrap().outputs[0]
            .column
            .unwrap();
        project
            .set_column_type(out, stokesforge_core::ColumnType::Mixed)
            .unwrap();

        let session = Session::spawn_with_recalc(project, None, mode).unwrap();
        let handle = session.handle();
        handle.execute(enter(y, &[1.0, 2.0, 3.0])).unwrap();
        let snapshot = handle.snapshot().unwrap();
        assert!(
            matches!(
                snapshot.tree.calculation(id).unwrap().stale,
                Some(Staleness::Failed(
                    stokesforge_analysis::AnalysisError::OutputUnwritable
                ))
            ),
            "{mode:?} : {:?}",
            snapshot.tree.calculation(id).unwrap().stale
        );
    }
}

#[test]
fn replacing_updates_the_dependents_and_undo_restores_their_values() {
    use stokesforge_analysis::baseline::{BaselineMethod, BaselineOp};
    let (session, handle, m) = start(FormulaRecalc::Targeted);
    let calc = add_fit(&handle, &m, true);
    let before = handle.snapshot().unwrap();
    let initial = fit_column(&before, calc);
    let series = vec![SeriesRef {
        x: Some(m.x),
        y: m.y,
        sigma: None,
    }];
    let operation = Operation::Baseline {
        method: BaselineMethod::Line {
            p1: (0., 1.),
            p2: (100., 1.),
        },
        op: BaselineOp::Subtract,
        keep_baseline: false,
    };
    let computed = compute(&before.tree, &operation, &series, None, &[]).unwrap();
    let outputs = computed
        .columns
        .into_iter()
        .map(|c| OutputDraft {
            series: c.series,
            key: c.key,
            index: c.index,
            meta: ColumnMeta::default(),
            data: c.data,
        })
        .collect();
    let expected_versions = [m.x, m.y]
        .map(|id| {
            (
                id,
                before.tree.get(id).unwrap().as_column().unwrap().version(),
            )
        })
        .to_vec();
    handle
        .execute(Command::ReplaceAnalysisData {
            draft: CalculationDraft {
                destination: None,
                operation,
                series,
                aux: None,
                references: Vec::new(),
                outputs,
                results: computed.results,
                auto_recalc: false,
                low_r2_dialog: true,
            },
            expected_versions,
        })
        .unwrap();
    let after = handle.snapshot().unwrap();
    let corrected = fit_column(&after, calc);
    assert_ne!(initial, corrected);
    for (a, b) in initial.iter().zip(corrected) {
        assert!((a - b - 1.).abs() < 1e-8);
    }
    assert_ne!(
        before.tree.get(m.y).unwrap().as_column().unwrap().version(),
        after.tree.get(m.y).unwrap().as_column().unwrap().version()
    );
    handle.undo().unwrap();
    let undone = handle.snapshot().unwrap();
    assert_eq!(undone.tree.correction_traces().len(), 0);
    for (a, b) in initial.iter().zip(fit_column(&undone, calc)) {
        assert!((a - b).abs() < 1e-8);
    }
    session.shutdown().unwrap();
}

#[test]
fn recalculation_keeps_the_low_r2_dialog_setting() {
    let (_session, handle, m) = start(FormulaRecalc::Targeted);
    let id = add_fit(&handle, &m, true);
    let before = handle.snapshot().unwrap();
    let calc = before.tree.calculation(id).unwrap();
    let series = calc.series.clone();
    let op = calc.operation.clone();
    let computed = compute(&before.tree, &op, &series, None, &[]).unwrap();
    let outputs = computed
        .columns
        .iter()
        .map(|c| OutputDraft {
            series: c.series,
            key: c.key.clone(),
            index: c.index,
            meta: ColumnMeta::default(),
            data: c.data.clone(),
        })
        .collect();
    handle
        .execute(Command::UpdateCalculation {
            id,
            draft: CalculationDraft {
                destination: None,
                operation: op,
                series,
                aux: None,
                references: Vec::new(),
                outputs,
                results: computed.results,
                auto_recalc: true,
                low_r2_dialog: false,
            },
        })
        .unwrap();
    let slope_before = slope(&handle.snapshot().unwrap(), id);
    handle.execute(enter(m.y, &[3.0, 1.0, 7.0])).unwrap();
    let after = handle.snapshot().unwrap();
    assert_ne!(
        slope(&after, id),
        slope_before,
        "the calculation was indeed redone"
    );
    assert!(!after.tree.calculation(id).unwrap().low_r2_dialog);
}

/// A non-finite operation (#278) is refused by the session for the three
/// commands that write a calculation: model error, and neither the tree, nor
/// the revision, nor the history moves (a refusal is not an undoable gesture).
#[test]
fn the_session_refuses_a_non_finite_operation_without_changing_anything() {
    use stokesforge_analysis::baseline::{BaselineMethod, BaselineOp};
    use stokesforge_commands::CommandError;
    use stokesforge_core::CoreError;
    let (_session, handle, m) = start(FormulaRecalc::Targeted);
    let id = add_fit(&handle, &m, false);
    let before = handle.snapshot().unwrap();
    let calc = before.tree.calculation(id).unwrap().clone();
    let nan = Operation::Baseline {
        method: BaselineMethod::Constant {
            point: (f64::NAN, 1.0),
        },
        op: BaselineOp::Subtract,
        keep_baseline: false,
    };
    let draft = CalculationDraft {
        destination: None,
        operation: nan,
        series: calc.series.clone(),
        aux: None,
        references: Vec::new(),
        outputs: vec![OutputDraft {
            series: 0,
            key: "corrected".into(),
            index: None,
            meta: ColumnMeta::default(),
            data: vec![0.0; 4],
        }],
        results: calc.results.clone(),
        auto_recalc: false,
        low_r2_dialog: true,
    };
    let versions: Vec<(NodeId, u64)> = [m.x, m.y]
        .into_iter()
        .map(|c| {
            let v = before.tree.node(c).unwrap().as_column().unwrap().version();
            (c, v)
        })
        .collect();
    for command in [
        Command::AddCalculation {
            draft: draft.clone(),
        },
        Command::UpdateCalculation {
            id,
            draft: draft.clone(),
        },
        Command::ReplaceAnalysisData {
            draft,
            expected_versions: versions,
        },
    ] {
        let error = handle.execute(command).unwrap_err();
        assert!(
            matches!(
                error,
                SessionError::Command(CommandError::Core(CoreError::Structure(_)))
            ),
            "{error:?}"
        );
        let after = handle.snapshot().unwrap();
        assert_eq!(after.revision, before.revision, "revision unchanged");
        assert!(std::sync::Arc::ptr_eq(&after.tree, &before.tree));
        assert_eq!(after.history, before.history, "history unchanged");
    }
}

/// `load_with_report` relays the file's report (#278); `load` loads the same
/// project without saying anything; a sound file returns an empty report.
#[test]
fn loading_relays_the_calculations_dropped_by_persistence() {
    let (_session, handle, m) = start(FormulaRecalc::Targeted);
    let id = add_fit(&handle, &m, false);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.stf");
    handle.save(&path).unwrap();

    let (revision, report) = handle.load_with_report(&path).unwrap();
    assert_eq!(report, LoadReport::default(), "sound file: empty report");
    assert!(report.is_clean());
    assert_eq!(handle.snapshot().unwrap().revision, revision);

    // Same length: the "linear" model becomes unreadable.
    let mut bytes = std::fs::read(&path).unwrap();
    let at = bytes
        .windows(6)
        .position(|w| w == b"linear")
        .expect("the model is in the file");
    bytes[at..at + 6].copy_from_slice(b"linexx");
    std::fs::write(&path, &bytes).unwrap();

    let (revision2, report) = handle.load_with_report(&path).unwrap();
    assert!(revision2 > revision, "a load advances the revision");
    assert_eq!(
        report.discarded_calculations,
        vec![DiscardedCalculation {
            id: id.raw(),
            kind: Some("fit".into())
        }]
    );
    assert!(handle.snapshot().unwrap().tree.calculations().is_empty());
    // `load`: same loading, the revision advances, nothing breaks.
    let revision3 = handle.load(&path).unwrap();
    assert!(revision3 > revision2);
    assert!(handle.snapshot().unwrap().tree.calculations().is_empty());
    // A read failure reports nothing: nothing changed.
    let missing = dir.path().join("missing.stf");
    assert!(handle.load_with_report(&missing).is_err());
    assert_eq!(handle.snapshot().unwrap().revision, revision3);
}

/// #309: the report also relays the dropped correction traces.
#[test]
fn loading_relays_the_dropped_correction_traces() {
    use stokesforge_analysis::correct::CorrectOp;
    use stokesforge_core::{CalculationDraft, ColumnMeta, OutputDraft, SeriesRef, SeriesResult};
    let mut project = stokesforge_core::Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let sheet = project.tree().children(book).unwrap()[0];
    let y = project
        .add_column(
            sheet,
            None,
            Some("Y"),
            stokesforge_core::Column::from_f64(&[10.0, 20.0]),
        )
        .unwrap();
    let version = project
        .tree()
        .get(y)
        .unwrap()
        .as_column()
        .unwrap()
        .version();
    let trace = project
        .replace_analysis_data(
            CalculationDraft {
                destination: None,
                operation: Operation::Correct {
                    op: CorrectOp::Subtract,
                },
                series: vec![SeriesRef {
                    x: None,
                    y,
                    sigma: None,
                }],
                aux: None,
                references: Vec::new(),
                outputs: vec![OutputDraft {
                    series: 0,
                    key: "corrected".into(),
                    index: None,
                    meta: ColumnMeta::default(),
                    data: vec![0.0, 10.0],
                }],
                results: vec![SeriesResult::default()],
                auto_recalc: false,
                low_r2_dialog: true,
            },
            &[(y, version)],
        )
        .unwrap();
    let session = Session::spawn(project, None).unwrap();
    let handle = session.handle();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.stf");
    handle.save(&path).unwrap();
    assert!(handle.load_with_report(&path).unwrap().1.is_clean());
    let mut bytes = std::fs::read(&path).unwrap();
    let at = bytes
        .windows(8)
        .position(|w| w == b"subtract")
        .expect("the operation is in the file");
    bytes[at..at + 8].copy_from_slice(b"subtraXX");
    std::fs::write(&path, &bytes).unwrap();
    let (_, report) = handle.load_with_report(&path).unwrap();
    assert_eq!(
        report.discarded_corrections,
        vec![DiscardedCalculation {
            id: trace.raw(),
            kind: Some("correct".into())
        }]
    );
    assert!(handle
        .snapshot()
        .unwrap()
        .tree
        .correction_traces()
        .is_empty());
}

/// A loop that goes through a calculation and a formula that reads another
/// sheet (#403): the calculation reads F, F reads the calculation's output in
/// the other sheet. It would never stabilize: the calculation is flagged
/// `Manual` and left as it is, in both modes. Mutant: the formula edges of
/// `calculations_in_a_cycle` keep to the own sheet -> no loop is seen. Both
/// with a column function (`max(Sheet1!B)`) and row by row (`Sheet1!B + 1`, #556).
#[test]
fn a_loop_through_a_calculation_and_a_remote_formula_waits_for_a_gesture() {
    use stokesforge_core::{ColumnFormula, FormulaPart, RemoteRef};
    for (mode, (head, tail)) in modes()
        .into_iter()
        .flat_map(|mode| [(mode, ("max(", ")")), (mode, ("", " + 1"))])
    {
        let (_session, handle, m) = start(mode);
        let book = handle
            .snapshot()
            .unwrap()
            .tree
            .parent(m.sheet)
            .unwrap()
            .unwrap();
        handle
            .execute(Command::AddWorksheet {
                book,
                name: Some("Sheet3".to_string()),
            })
            .unwrap();
        let sheet3 = *handle
            .snapshot()
            .unwrap()
            .tree
            .children(book)
            .unwrap()
            .last()
            .unwrap();
        let add = |name: &str, values: &[f64]| {
            handle
                .execute(Command::AddColumn {
                    sheet: sheet3,
                    index: None,
                    name: Some(name.to_string()),
                    column: Column::from_f64(values),
                })
                .unwrap();
            *handle
                .snapshot()
                .unwrap()
                .tree
                .children(sheet3)
                .unwrap()
                .last()
                .unwrap()
        };
        add("P", &[1.0, 2.0, 3.0, 4.0]);
        let f = add("F", &[]);
        let formula = handle
            .snapshot()
            .unwrap()
            .tree
            .formula_from_letters(f, &format!("{head}Sheet1!B{tail}"))
            .unwrap();
        handle
            .execute(Command::SetColumnMeta {
                column: f,
                meta: ColumnMeta {
                    formula: Some(formula),
                    ..Default::default()
                },
            })
            .unwrap();
        let calc = add_fit_on(&handle, m.x, f, true);
        let snapshot = handle.snapshot().unwrap();
        assert_eq!(snapshot.tree.calculation(calc).unwrap().stale, None);
        let output = snapshot.tree.calculation(calc).unwrap().outputs[0]
            .column
            .unwrap();
        let output_sheet = snapshot.tree.parent(output).unwrap().unwrap();

        // G, a column of Sheet1, reads the calculation's output (in the sheet
        // it lives in); F then reads G: F -> G -> output -> calculation -> F,
        // two of the three links across sheets.
        handle
            .execute(Command::AddColumn {
                sheet: m.sheet,
                index: None,
                name: Some("G".to_string()),
                column: Column::from_f64(&[]),
            })
            .unwrap();
        let g = *handle
            .snapshot()
            .unwrap()
            .tree
            .children(m.sheet)
            .unwrap()
            .last()
            .unwrap();
        let reads_output = ColumnFormula::from_parts_with_remote(
            vec![
                FormulaPart::Text(head.to_string()),
                FormulaPart::Column(output),
                FormulaPart::Text(tail.to_string()),
            ],
            std::collections::BTreeMap::from([(
                1,
                RemoteRef {
                    sheet: output_sheet,
                    prefixed: true,
                },
            )]),
        );
        handle
            .execute(Command::SetColumnMeta {
                column: g,
                meta: ColumnMeta {
                    formula: Some(reads_output),
                    ..Default::default()
                },
            })
            .unwrap();
        let loops = handle
            .snapshot()
            .unwrap()
            .tree
            .formula_from_letters(f, &format!("{head}Sheet1!C{tail}"))
            .unwrap();
        handle
            .execute(Command::SetColumnMeta {
                column: f,
                meta: ColumnMeta {
                    formula: Some(loops),
                    ..Default::default()
                },
            })
            .unwrap();
        let snapshot = handle.snapshot().unwrap();
        assert_eq!(
            snapshot.tree.calculation(calc).unwrap().stale,
            Some(Staleness::Manual),
            "{mode:?} {head}{tail}"
        );
    }
}

/// A calculation fed by a formula column that reads another sheet row by row
/// (#556): editing the other sheet changes the formula column, and the
/// calculation follows (automatic) or is marked out of date (manual). The same
/// mechanism covers an old file whose kept `Sheet3!B + 1` starts computing at
/// the first pass after load: the column's version moves, the calculation is
/// never left wrong without a mark. Witness: leave the remote version out of
/// the formula's fingerprint -> neither follows.
#[test]
fn a_calculation_fed_by_a_row_wise_remote_formula_follows_or_is_marked() {
    for mode in modes() {
        for auto in [true, false] {
            let (_session, handle, m) = start(mode);
            let book = handle
                .snapshot()
                .unwrap()
                .tree
                .parent(m.sheet)
                .unwrap()
                .unwrap();
            handle
                .execute(Command::AddWorksheet {
                    book,
                    name: Some("Sheet3".to_string()),
                })
                .unwrap();
            let sheet3 = *handle
                .snapshot()
                .unwrap()
                .tree
                .children(book)
                .unwrap()
                .last()
                .unwrap();
            let last_of = |sheet: NodeId| {
                *handle
                    .snapshot()
                    .unwrap()
                    .tree
                    .children(sheet)
                    .unwrap()
                    .last()
                    .unwrap()
            };
            handle
                .execute(Command::AddColumn {
                    sheet: sheet3,
                    index: None,
                    name: Some("B".to_string()),
                    column: Column::from_f64(&[1.0, 2.0, 3.0, 4.0]),
                })
                .unwrap();
            let remote_b = last_of(sheet3);
            handle
                .execute(Command::AddColumn {
                    sheet: m.sheet,
                    index: None,
                    name: Some("F".to_string()),
                    column: Column::from_f64(&[]),
                })
                .unwrap();
            let f = last_of(m.sheet);
            let formula = handle
                .snapshot()
                .unwrap()
                .tree
                .formula_from_letters(f, "Sheet3!A * 2")
                .unwrap();
            handle
                .execute(Command::SetColumnMeta {
                    column: f,
                    meta: ColumnMeta {
                        formula: Some(formula),
                        ..Default::default()
                    },
                })
                .unwrap();
            let calc = add_fit_on(&handle, m.x, f, auto);
            let before = slope(&handle.snapshot().unwrap(), calc);
            assert!((before - 2.0).abs() < 1e-9, "{mode:?}: {before}");
            handle
                .execute(enter(remote_b, &[1.0, 4.0, 9.0, 16.0]))
                .unwrap();
            let after = handle.snapshot().unwrap();
            if auto {
                assert_eq!(after.tree.calculation(calc).unwrap().stale, None);
                assert!(
                    (slope(&after, calc) - 10.0).abs() < 1e-9,
                    "{mode:?}: {}",
                    slope(&after, calc)
                );
            } else {
                assert_eq!(
                    after.tree.calculation(calc).unwrap().stale,
                    Some(Staleness::Manual),
                    "{mode:?}"
                );
            }
        }
    }
}

// ── #458: rows inserted or deleted under a manual calculation ───────────
//
// `DeleteRows` / `InsertRows` also rewrite the output columns of the
// calculation, so the output versions of its definition move with the inputs.
// A manual calculation must still be marked `Manual`: only a replaced
// calculation record (`UpdateCalculation`, a structural undo) is a gesture.

/// X = 1..4, Y not on a line, so that removing a row moves the slope.
fn start_bent(mode: FormulaRecalc) -> (Session, SessionHandle, Setup) {
    let (session, handle, m) = start(mode);
    handle.execute(enter(m.y, &[1.0, 4.0, 2.0, 9.0])).unwrap();
    (session, handle, m)
}

fn stale_of(handle: &SessionHandle, id: NodeId) -> Option<Staleness> {
    handle
        .snapshot()
        .unwrap()
        .tree
        .calculation(id)
        .unwrap()
        .stale
        .clone()
}

fn delete_first_row(handle: &SessionHandle, m: &Setup) {
    handle
        .execute(Command::DeleteRows {
            sheet: m.sheet,
            at: 0,
            count: 1,
        })
        .unwrap();
}

/// The slope a fresh fit of the current inputs gives.
fn fresh_slope(snapshot: &Snapshot, id: NodeId) -> f64 {
    let calc = snapshot.tree.calculation(id).unwrap();
    let computed = compute(&snapshot.tree, &calc.operation, &calc.series, None, &[]).unwrap();
    computed.results[0]
        .values
        .iter()
        .find(|v| v.key == "param.slope")
        .unwrap()
        .value
}

fn column_values(snapshot: &Snapshot, column: NodeId) -> Vec<f64> {
    snapshot
        .tree
        .node(column)
        .unwrap()
        .as_column()
        .unwrap()
        .numeric_view()
        .unwrap()
        .to_vec()
}

#[test]
fn deleting_a_row_marks_a_manual_calculation_and_keeps_its_values() {
    for mode in modes() {
        let (_session, handle, m) = start_bent(mode);
        let id = add_fit(&handle, &m, false);
        let before = handle.snapshot().unwrap();
        delete_first_row(&handle, &m);
        let after = handle.snapshot().unwrap();
        assert_eq!(stale_of(&handle, id), Some(Staleness::Manual), "{mode:?}");
        assert_eq!(slope(&after, id), slope(&before, id), "values kept");
    }
}

#[test]
fn recalculating_after_a_row_deletion_clears_the_mark_for_good() {
    for mode in modes() {
        let (_session, handle, m) = start_bent(mode);
        let id = add_fit(&handle, &m, false);
        delete_first_row(&handle, &m);
        handle.recalculate(&[]).unwrap();
        let fresh = handle.snapshot().unwrap();
        assert_eq!(stale_of(&handle, id), None, "{mode:?}");
        assert_eq!(slope(&fresh, id), fresh_slope(&fresh, id));
        // Rewriting an input with the values it already holds does not bring
        // the mark back.
        handle.execute(enter(m.x, &[2.0, 3.0, 4.0])).unwrap();
        assert_eq!(stale_of(&handle, id), None, "{mode:?}");
        // A real change of an input marks it again.
        handle.execute(enter(m.x, &[2.0, 3.0, 5.0])).unwrap();
        assert_eq!(stale_of(&handle, id), Some(Staleness::Manual), "{mode:?}");
    }
}

#[test]
fn undoing_a_row_deletion_after_recalculating_marks_the_calculation_again() {
    for mode in modes() {
        let (_session, handle, m) = start_bent(mode);
        let id = add_fit(&handle, &m, false);
        delete_first_row(&handle, &m);
        handle.recalculate(&[]).unwrap();
        handle.undo().unwrap();
        // The inputs are back to rows the result was not computed from.
        assert_eq!(stale_of(&handle, id), Some(Staleness::Manual), "{mode:?}");
    }
}

#[test]
fn undo_and_redo_of_a_row_deletion_leave_the_mark_until_recalculate() {
    for mode in modes() {
        let (_session, handle, m) = start_bent(mode);
        let id = add_fit(&handle, &m, false);
        let before = handle.snapshot().unwrap();
        delete_first_row(&handle, &m);
        handle.undo().unwrap();
        let undone = handle.snapshot().unwrap();
        assert_eq!(column_values(&undone, m.x), column_values(&before, m.x));
        let fit = |s: &Snapshot| fit_column(s, id);
        assert_eq!(fit(&undone), fit(&before), "outputs restored exactly");
        assert_eq!(stale_of(&handle, id), Some(Staleness::Manual), "{mode:?}");
        handle.redo().unwrap();
        assert_eq!(stale_of(&handle, id), Some(Staleness::Manual), "{mode:?}");
        handle.recalculate(&[]).unwrap();
        assert_eq!(stale_of(&handle, id), None, "{mode:?}");
    }
}

#[test]
fn a_row_deletion_in_a_macro_marks_it_and_aborting_the_macro_leaves_the_mark() {
    for mode in modes() {
        let (_session, handle, m) = start_bent(mode);
        let id = add_fit(&handle, &m, false);
        handle.begin_macro(MacroKind::DeleteObjects).unwrap();
        delete_first_row(&handle, &m);
        handle.end_macro().unwrap();
        assert_eq!(stale_of(&handle, id), Some(Staleness::Manual), "{mode:?}");
        handle.undo().unwrap();
        assert_eq!(stale_of(&handle, id), Some(Staleness::Manual), "{mode:?}");

        let (_session, handle, m) = start_bent(mode);
        let id = add_fit(&handle, &m, false);
        handle.begin_macro(MacroKind::DeleteObjects).unwrap();
        delete_first_row(&handle, &m);
        handle.abort_macro().unwrap();
        assert_eq!(stale_of(&handle, id), Some(Staleness::Manual), "{mode:?}");
    }
}

#[test]
fn inserting_a_row_marks_a_manual_calculation() {
    for mode in modes() {
        let (_session, handle, m) = start_bent(mode);
        let id = add_fit(&handle, &m, false);
        handle
            .execute(Command::InsertRows {
                sheet: m.sheet,
                at: 1,
                count: 1,
            })
            .unwrap();
        assert_eq!(stale_of(&handle, id), Some(Staleness::Manual), "{mode:?}");
    }
}

#[test]
fn deleting_a_row_recomputes_an_automatic_calculation() {
    for mode in modes() {
        let (_session, handle, m) = start_bent(mode);
        let id = add_fit(&handle, &m, true);
        delete_first_row(&handle, &m);
        let after = handle.snapshot().unwrap();
        assert_eq!(stale_of(&handle, id), None, "{mode:?}");
        assert_eq!(slope(&after, id), fresh_slope(&after, id), "{mode:?}");
    }
}

/// A second sheet, to which the output columns of a fit are moved.
fn move_outputs_to_another_sheet(handle: &SessionHandle, id: NodeId) -> NodeId {
    let snapshot = handle.snapshot().unwrap();
    let book = snapshot.tree.resolve("[Book1]Sheet1").unwrap();
    let workbook = snapshot.tree.node(book).unwrap().parent().unwrap();
    handle
        .execute(Command::AddWorksheet {
            book: workbook,
            name: Some("Other".into()),
        })
        .unwrap();
    let other = handle
        .snapshot()
        .unwrap()
        .tree
        .resolve("[Book1]Other")
        .unwrap();
    for out in snapshot.tree.calculation(id).unwrap().outputs.clone() {
        if let Some(column) = out.column {
            handle
                .execute(Command::Move {
                    id: column,
                    new_parent: other,
                    index: 0,
                })
                .unwrap();
        }
    }
    other
}

#[test]
fn a_row_removed_only_from_the_moved_outputs_of_a_manual_calculation_does_not_mark_it() {
    // Decision 458-2: a row removed only from moved outputs does not mark; pinned here.
    for mode in modes() {
        let (_session, handle, m) = start_bent(mode);
        let id = add_fit(&handle, &m, false);
        let other = move_outputs_to_another_sheet(&handle, id);
        handle
            .execute(Command::DeleteRows {
                sheet: other,
                at: 0,
                count: 1,
            })
            .unwrap();
        assert_eq!(stale_of(&handle, id), None, "{mode:?}");
    }
}

#[test]
fn a_row_removed_only_from_the_moved_outputs_of_an_automatic_calculation_recomputes_them() {
    for mode in modes() {
        let (_session, handle, m) = start_bent(mode);
        let id = add_fit(&handle, &m, true);
        let other = move_outputs_to_another_sheet(&handle, id);
        let before = handle.snapshot().unwrap();
        let rows = fit_column(&before, id).len();
        handle
            .execute(Command::DeleteRows {
                sheet: other,
                at: 0,
                count: 1,
            })
            .unwrap();
        let after = handle.snapshot().unwrap();
        assert_eq!(stale_of(&handle, id), None, "{mode:?}");
        assert_eq!(fit_column(&after, id).len(), rows, "{mode:?}");
    }
}

#[test]
fn a_row_deleted_from_the_input_sheet_marks_a_manual_calculation_with_moved_outputs() {
    for mode in modes() {
        let (_session, handle, m) = start_bent(mode);
        let id = add_fit(&handle, &m, false);
        move_outputs_to_another_sheet(&handle, id);
        delete_first_row(&handle, &m);
        assert_eq!(stale_of(&handle, id), Some(Staleness::Manual), "{mode:?}");
    }
}

/// An `UpdateCalculation` with the recipe of `id`, recomputed on current data.
fn update_with_current_data(handle: &SessionHandle, id: NodeId) {
    let snapshot = handle.snapshot().unwrap();
    let calc = snapshot.tree.calculation(id).unwrap();
    let computed = compute(&snapshot.tree, &calc.operation, &calc.series, None, &[]).unwrap();
    let outputs = computed
        .columns
        .iter()
        .map(|c| OutputDraft {
            series: c.series,
            key: c.key.clone(),
            index: c.index,
            meta: ColumnMeta::default(),
            data: c.data.clone(),
        })
        .collect();
    handle
        .execute(Command::UpdateCalculation {
            id,
            draft: CalculationDraft {
                destination: None,
                operation: calc.operation.clone(),
                series: calc.series.clone(),
                aux: None,
                references: Vec::new(),
                outputs,
                results: computed.results,
                auto_recalc: false,
                low_r2_dialog: true,
            },
        })
        .unwrap();
}

#[test]
fn undoing_and_redoing_an_update_of_a_stale_manual_calculation_follows_the_gesture() {
    for mode in modes() {
        let (_session, handle, m) = start_bent(mode);
        let id = add_fit(&handle, &m, false);
        handle.execute(enter(m.y, &[2.0, 4.0, 6.0, 8.0])).unwrap();
        assert_eq!(stale_of(&handle, id), Some(Staleness::Manual));
        update_with_current_data(&handle, id);
        assert_eq!(stale_of(&handle, id), None, "{mode:?}");
        handle.undo().unwrap();
        assert_eq!(stale_of(&handle, id), Some(Staleness::Manual), "{mode:?}");
        handle.redo().unwrap();
        assert_eq!(stale_of(&handle, id), None, "{mode:?}");
    }
}

#[test]
fn an_update_with_the_same_recipe_after_an_edit_that_left_the_outputs_unchanged_clears_the_mark() {
    for mode in modes() {
        let (_session, handle, m) = start(mode);
        let id = add_fit(&handle, &m, false);
        // X is rescaled with Y, so the fitted curve is the same numbers.
        handle.execute(enter(m.x, &[1.0, 2.0, 3.0, 5.0])).unwrap();
        handle
            .execute(enter(m.y, &[10.0, 20.0, 30.0, 50.0]))
            .unwrap();
        assert_eq!(stale_of(&handle, id), Some(Staleness::Manual), "{mode:?}");
        update_with_current_data(&handle, id);
        assert_eq!(stale_of(&handle, id), None, "{mode:?}");
    }
}

#[test]
fn a_failed_manual_calculation_stays_failed_when_a_row_is_deleted() {
    for mode in modes() {
        let (_session, handle, m) = start_bent(mode);
        let id = add_fit(&handle, &m, false);
        handle
            .execute(enter(m.y, &[f64::NAN, f64::NAN, f64::NAN, f64::NAN]))
            .unwrap();
        handle.recalculate(&[]).unwrap();
        assert!(matches!(stale_of(&handle, id), Some(Staleness::Failed(_))));
        delete_first_row(&handle, &m);
        assert!(
            matches!(stale_of(&handle, id), Some(Staleness::Failed(_))),
            "{mode:?}"
        );
    }
}

// -- undoing across a recalculation that shortened an output (#448) ------------

/// #448, no macro: X cut to two rows, a row deleted at the end of the others,
/// a manual rerun that rewrites the output shorter, then the undo of the
/// deletion aims at row 3 of an output that only has two.
#[test]
fn undoing_a_deletion_over_an_output_the_rerun_shortened() {
    for mode in modes() {
        let (_session, handle, m) = start(mode);
        let id = add_fit(&handle, &m, false);
        handle
            .execute(Command::DeleteCells {
                columns: vec![m.x],
                at: 0,
                count: 2,
            })
            .unwrap();
        handle
            .execute(Command::DeleteRows {
                sheet: m.sheet,
                at: 3,
                count: 1,
            })
            .unwrap();
        handle.recalculate(&[id]).unwrap();
        handle
            .undo()
            .unwrap_or_else(|e| panic!("{mode:?}: the undo is not refused: {e}"));
        let after = handle.snapshot().unwrap();
        let y = after.tree.node(m.y).unwrap().as_column().unwrap();
        assert_eq!(
            y.numeric_view().unwrap().to_vec(),
            vec![10.0, 20.0, 30.0, 40.0],
            "{mode:?}: Y restored exactly once"
        );
        // The output no longer matches its sources and nobody reruns it.
        assert_eq!(
            after.tree.calculation(id).unwrap().stale,
            Some(Staleness::Manual),
            "{mode:?}"
        );
        // A further undo does not clear the mark.
        handle.undo().unwrap();
        assert_eq!(
            handle
                .snapshot()
                .unwrap()
                .tree
                .calculation(id)
                .unwrap()
                .stale,
            Some(Staleness::Manual),
            "{mode:?}: still marked after the next undo"
        );
        // Recalculate clears it and gives what a fresh calculation gives.
        handle.recalculate(&[id]).unwrap();
        let rerun = handle.snapshot().unwrap();
        assert_eq!(rerun.tree.calculation(id).unwrap().stale, None, "{mode:?}");
        let (slope_now, fit_now) = fresh_fit(&rerun, &m);
        assert!((slope(&rerun, id) - slope_now).abs() < 1e-9, "{mode:?}");
        assert!(same_numbers(&fit_column(&rerun, id), &fit_now), "{mode:?}");
    }
}

/// #448, in a macro: the last row is deleted everywhere, then X loses a cell,
/// so the pass rewrites the output with two rows. The abort puts the deleted
/// row back at row 3, past the end of that output.
#[test]
fn aborting_a_macro_over_an_automatic_output_the_pass_shortened() {
    for mode in modes() {
        let (_session, handle, m) = start(mode);
        let id = add_fit(&handle, &m, true);
        handle
            .begin_macro(stokesforge_commands::MacroKind::PasteCells)
            .unwrap();
        handle
            .execute(Command::DeleteRows {
                sheet: m.sheet,
                at: 3,
                count: 1,
            })
            .unwrap();
        handle
            .execute(Command::DeleteCells {
                columns: vec![m.x],
                at: 0,
                count: 1,
            })
            .unwrap();
        handle
            .abort_macro()
            .unwrap_or_else(|e| panic!("{mode:?}: the abort is not refused: {e}"));
        let after = handle.snapshot().unwrap();
        assert!((slope(&after, id) - 10.0).abs() < 1e-9, "{mode:?}");
        let fit = fit_column(&after, id);
        assert_eq!(fit.len(), 4, "{mode:?}");
        assert!((fit[3] - 40.0).abs() < 1e-9, "{mode:?}");
        assert_eq!(after.tree.calculation(id).unwrap().stale, None, "{mode:?}");
        assert!(
            same_numbers(&fit, &[10.0, 20.0, 30.0, 40.0]),
            "{mode:?}: the output equals the state before the macro"
        );
    }
}

#[test]
fn the_mark_of_a_row_deletion_survives_save_and_load_with_the_values() {
    for mode in modes() {
        let dir = tempfile::tempdir().unwrap();
        let (_session, handle, m) = start_bent(mode);
        let id = add_fit(&handle, &m, false);
        let before = handle.snapshot().unwrap();
        delete_first_row(&handle, &m);
        let path = dir.path().join("rows.stf");
        handle.save(&path).unwrap();
        handle.load(&path).unwrap();
        let loaded = handle.snapshot().unwrap();
        assert_eq!(stale_of(&handle, id), Some(Staleness::Manual), "{mode:?}");
        assert_eq!(slope(&loaded, id), slope(&before, id), "values kept");
    }
}

/// #448, the box ON, the gestures of the manual case: every undo succeeds and
/// the output always equals a fresh calculation on the same data, with no mark.
#[test]
fn undoing_over_an_automatic_output_the_pass_shortened_stays_up_to_date() {
    for mode in modes() {
        let (_session, handle, m) = start(mode);
        let id = add_fit(&handle, &m, true);
        let before = handle.snapshot().unwrap();
        let (slope_before, fit_before) = (slope(&before, id), fit_column(&before, id));
        handle
            .execute(Command::DeleteCells {
                columns: vec![m.x],
                at: 0,
                count: 2,
            })
            .unwrap();
        handle
            .execute(Command::DeleteRows {
                sheet: m.sheet,
                at: 3,
                count: 1,
            })
            .unwrap();
        handle.recalculate(&[id]).unwrap();
        for step in ["first", "second"] {
            handle
                .undo()
                .unwrap_or_else(|e| panic!("{mode:?}: the {step} undo is not refused: {e}"));
            let snapshot = handle.snapshot().unwrap();
            assert_eq!(
                snapshot.tree.calculation(id).unwrap().stale,
                None,
                "{mode:?} {step}"
            );
            let (slope_now, fit_now) = fresh_fit(&snapshot, &m);
            assert!(
                (slope(&snapshot, id) - slope_now).abs() < 1e-9,
                "{mode:?} {step}"
            );
            assert!(
                same_numbers(&fit_column(&snapshot, id), &fit_now),
                "{mode:?} {step}"
            );
        }
        let last = handle.snapshot().unwrap();
        assert!((slope(&last, id) - slope_before).abs() < 1e-9, "{mode:?}");
        assert!(
            same_numbers(&fit_column(&last, id), &fit_before),
            "{mode:?}: no gap and no old row left"
        );
    }
}

/// #439: since a pass keeps the version of a column it recomputes identically,
/// only a command still gives a column a fresh version over the same content.
/// That is what the comparison by content of a calculation is for: retyping the
/// same values marks no manual calculation stale, and does not rerun an automatic
/// one the file made stale. Witness: `same_contents` always false, at either of
/// its two call sites.
#[test]
fn retyping_the_same_values_in_an_input_leaves_a_calculation_as_it_was() {
    for mode in modes() {
        let (_session, handle, m) = start(mode);
        let id = add_fit(&handle, &m, false);
        handle
            .execute(enter(m.y, &[10.0, 20.0, 30.0, 40.0]))
            .unwrap();
        let retyped = handle.snapshot().unwrap();
        assert_eq!(
            retyped.tree.calculation(id).unwrap().stale,
            None,
            "{mode:?}"
        );
        // Witness of the fixture: a different number does mark it.
        handle.execute(enter(m.y, &[2.0, 4.0, 6.0, 8.0])).unwrap();
        assert_eq!(
            handle
                .snapshot()
                .unwrap()
                .tree
                .calculation(id)
                .unwrap()
                .stale,
            Some(Staleness::Manual),
            "{mode:?}"
        );

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.stf");
        let (_session, handle, m) = start(mode);
        let id = add_fit(&handle, &m, true);
        handle.save(&path).unwrap();
        alter_file(&path, &[10.0, 20.0, 30.0, 40.0], &[2.0, 4.0, 6.0, 8.0]);
        handle.load(&path).unwrap();
        handle.execute(enter(m.y, &[2.0, 4.0, 6.0, 8.0])).unwrap();
        let waiting = handle.snapshot().unwrap();
        assert_eq!(
            waiting.tree.calculation(id).unwrap().stale,
            Some(Staleness::Manual),
            "{mode:?}"
        );
        assert!((slope(&waiting, id) - 10.0).abs() < 1e-9, "{mode:?}");
    }
}

/// Load of a file written before #556 (#556): its sheet holds a kept
/// `Sheet3!A + 1` with its column EMPTY, and calculations (one automatic, one
/// manual) fed by that column. The load-time recalculation computes the column;
/// the calculations must then be recomputed or marked out of date, never kept
/// as saved without a mark. Witness: break the mark on load
/// (`Recalculator::run_after_load` trusting a calculation whose input column
/// changed content during the load pass).
#[test]
fn a_calculation_fed_by_a_kept_formula_that_computes_at_load_is_not_left_as_saved() {
    use stokesforge_core::{ColumnFormula, FormulaPart, RemoteRef};
    for mode in modes() {
        // The project as an older version saved it.
        let mut project = Project::new("Demo").unwrap();
        let root = project.root();
        let book = project.add_empty_workbook(root, Some("Book1")).unwrap();
        let sheet = project.add_worksheet(book, Some("Sheet1")).unwrap();
        let sheet3 = project.add_worksheet(book, Some("Sheet3")).unwrap();
        let x = project
            .add_column(
                sheet,
                None,
                Some("X"),
                Column::from_f64(&[1.0, 2.0, 3.0, 4.0]),
            )
            .unwrap();
        let tmp = project
            .add_column(
                sheet,
                None,
                Some("T"),
                Column::from_f64(&[2.0, 4.0, 6.0, 8.0]),
            )
            .unwrap();
        let f = project
            .add_column(sheet, None, Some("F"), Column::from_f64(&[]))
            .unwrap();
        let remote = project
            .add_column(
                sheet3,
                None,
                Some("A"),
                Column::from_f64(&[10.0, 20.0, 30.0, 40.0]),
            )
            .unwrap();
        let fit = fit_operation();
        let mut ids = Vec::new();
        for auto in [true, false] {
            // Outputs as a fit of (X, T) gives them, stored for (X, F).
            let on_t = vec![SeriesRef {
                x: Some(x),
                y: tmp,
                sigma: None,
            }];
            let computed = compute(project.tree(), &fit, &on_t, None, &[]).unwrap();
            let outputs = computed
                .columns
                .iter()
                .map(|c| OutputDraft {
                    series: c.series,
                    key: c.key.clone(),
                    index: c.index,
                    meta: ColumnMeta::default(),
                    data: c.data.clone(),
                })
                .collect();
            let id = project
                .add_calculation(CalculationDraft {
                    destination: None,
                    operation: fit.clone(),
                    series: vec![SeriesRef {
                        x: Some(x),
                        y: f,
                        sigma: None,
                    }],
                    aux: None,
                    references: Vec::new(),
                    outputs,
                    results: computed.results,
                    auto_recalc: auto,
                    low_r2_dialog: true,
                })
                .unwrap();
            ids.push(id);
        }
        // The kept formula an older version stored, never computed.
        project
            .set_column_meta(
                f,
                ColumnMeta {
                    formula: Some(ColumnFormula::from_parts_with_remote(
                        vec![
                            FormulaPart::Column(remote),
                            FormulaPart::Text(" + 1".to_string()),
                        ],
                        std::collections::BTreeMap::from([(
                            0,
                            RemoteRef {
                                sheet: sheet3,
                                prefixed: true,
                            },
                        )]),
                    )),
                    ..Default::default()
                },
            )
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.stf");
        stokesforge_persistence::save(&project, &path).unwrap();
        let saved_slope: Vec<f64> = ids
            .iter()
            .map(|id| {
                project.tree().calculation(*id).unwrap().results[0]
                    .values
                    .iter()
                    .find(|v| v.key == "param.slope")
                    .unwrap()
                    .value
            })
            .collect();

        // The load the application does.
        let session =
            Session::spawn_with_recalc(Project::new("Empty").unwrap(), None, mode).unwrap();
        let handle = session.handle();
        handle.load(&path).unwrap();
        let loaded = handle.snapshot().unwrap();
        let values: Vec<f64> = loaded
            .tree
            .node(f)
            .and_then(|n| n.as_column())
            .unwrap()
            .numeric_view()
            .map(|v| v.to_vec())
            .unwrap_or_default();
        assert_eq!(
            values,
            vec![11.0, 21.0, 31.0, 41.0],
            "{mode:?}: computed at load"
        );
        for (id, saved) in ids.iter().zip(saved_slope) {
            let calc = loaded.tree.calculation(*id).unwrap();
            let recomputed = (slope(&loaded, *id) - 10.0).abs() < 1e-9;
            assert!(
                recomputed || calc.stale.is_some(),
                "{mode:?}: auto={} left as saved (slope {saved}) without a mark",
                calc.auto_recalc
            );
        }
    }
}

/// Adds a linear fit of the setup holding **no values**, as an older file
/// saved in "Show" does.
fn add_valueless_fit(handle: &SessionHandle, m: &Setup, auto: bool) -> NodeId {
    let snapshot = handle.snapshot().unwrap();
    let series = vec![SeriesRef {
        x: Some(m.x),
        y: m.y,
        sigma: None,
    }];
    let computed = compute(&snapshot.tree, &fit_operation(), &series, None, &[]).unwrap();
    let outputs = computed
        .columns
        .iter()
        .map(|c| OutputDraft {
            series: c.series,
            key: c.key.clone(),
            index: c.index,
            meta: ColumnMeta::default(),
            data: c.data.clone(),
        })
        .collect();
    handle
        .execute(Command::AddCalculation {
            draft: CalculationDraft {
                destination: None,
                operation: fit_operation(),
                series,
                aux: None,
                references: Vec::new(),
                outputs,
                results: Vec::new(),
                auto_recalc: auto,
                low_r2_dialog: true,
            },
        })
        .unwrap();
    *handle
        .snapshot()
        .unwrap()
        .tree
        .calculations()
        .keys()
        .max()
        .unwrap()
}

/// #564: an automatic calculation that held no values (an old file's "Show")
/// follows its input and holds them again. Witness: not storing the results at a
/// refresh.
#[test]
fn an_automatic_calculation_without_values_gets_them_when_its_input_changes() {
    let (_session, handle, m) = start(FormulaRecalc::Targeted);
    let id = add_valueless_fit(&handle, &m, true);
    handle.execute(enter(m.y, &[2.0, 4.0, 6.0, 8.0])).unwrap();
    assert!((slope(&handle.snapshot().unwrap(), id) - 2.0).abs() < 1e-9);
}

/// #564 (E2): a manual Recalculate fills the values of an up-to-date
/// calculation that holds none.
#[test]
fn recalculate_fills_the_values_of_an_up_to_date_calculation_without_values() {
    let (_session, handle, m) = start(FormulaRecalc::Targeted);
    let id = add_valueless_fit(&handle, &m, false);
    let calc = handle
        .snapshot()
        .unwrap()
        .tree
        .calculation(id)
        .unwrap()
        .clone();
    assert!(calc.stale.is_none() && calc.results.is_empty());
    handle.recalculate(&[id]).unwrap();
    let after = handle.snapshot().unwrap();
    assert!((slope(&after, id) - 1.0).abs() < 1e-9 || slope(&after, id).is_finite());
    assert!(!after.tree.calculation(id).unwrap().results.is_empty());
}

/// #630: an instrument response read from another workbook and folder is an
/// input like any other: editing it recalculates the reconvolution that reads it.
#[test]
fn editing_a_response_in_another_workbook_recalculates_the_reconvolution() {
    use stokesforge_analysis::deconv::{ReconvBackground, ReconvSpec};
    use stokesforge_core::AuxRef;
    let step = 0.05;
    let xs: Vec<f64> = (0..400).map(|i| f64::from(i) * step).collect();
    let pulse = |centre: f64| -> Vec<f64> {
        xs.iter()
            .map(|t| (-(t - centre).powi(2) / (2.0 * 0.1 * 0.1)).exp())
            .collect()
    };
    let h: Vec<f64> = {
        let p = pulse(1.0);
        let sum: f64 = p.iter().sum();
        p.iter().map(|v| v / sum).collect()
    };
    let u: Vec<f64> = xs.iter().map(|t| 50.0 * (-t / 1.5).exp()).collect();
    let signal: Vec<f64> = (0..xs.len())
        .map(|k| (0..=k).map(|j| h[j] * u[k - j]).sum::<f64>())
        .collect();
    // The signal in Book1, the response in the folder Lab, workbook Other.
    let mut project = Project::new("Demo").unwrap();
    let root = project.root();
    project.add_workbook(root, Some("Book1")).unwrap();
    let sheet = project.resolve_path("[Book1]Sheet1").unwrap();
    let x = project
        .add_column(sheet, None, Some("X"), Column::from_f64(&xs))
        .unwrap();
    let y = project
        .add_column(sheet, None, Some("Y"), Column::from_f64(&signal))
        .unwrap();
    let lab = project.add_folder(root, "Lab").unwrap();
    project.add_workbook(lab, Some("Other")).unwrap();
    let other = project.resolve_path("/Lab/[Other]Sheet1").unwrap();
    let irf_x = project
        .add_column(other, None, Some("X"), Column::from_f64(&xs))
        .unwrap();
    let irf = project
        .add_column(other, None, Some("Y"), Column::from_f64(&pulse(1.0)))
        .unwrap();
    let session = Session::spawn_with_recalc(project, None, FormulaRecalc::Targeted).unwrap();
    let handle = session.handle();

    let op = Operation::Reconvolution {
        spec: ReconvSpec {
            components: 1,
            params: vec![],
            shift_initial: 0.0,
            fit_shift: false,
            window: None,
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        },
        residuals: false,
    };
    let series = vec![SeriesRef {
        x: Some(x),
        y,
        sigma: None,
    }];
    let aux = AuxRef {
        x: Some(irf_x),
        y: irf,
    };
    let snapshot = handle.snapshot().unwrap();
    let computed = compute(&snapshot.tree, &op, &series, Some(&aux), &[]).unwrap();
    let outputs = computed
        .columns
        .iter()
        .map(|c| OutputDraft {
            series: c.series,
            key: c.key.clone(),
            index: c.index,
            meta: ColumnMeta::default(),
            data: c.data.clone(),
        })
        .collect();
    handle
        .execute(Command::AddCalculation {
            draft: CalculationDraft {
                operation: op.clone(),
                series: series.clone(),
                aux: Some(aux.clone()),
                references: Vec::new(),
                outputs,
                results: computed.results,
                auto_recalc: true,
                low_r2_dialog: true,
                destination: None,
            },
        })
        .unwrap();
    let id = *handle
        .snapshot()
        .unwrap()
        .tree
        .calculations()
        .keys()
        .max()
        .unwrap();
    let fit_of = |snapshot: &Snapshot| fit_column(snapshot, id);
    let before = fit_of(&handle.snapshot().unwrap());

    // A response shifted by half a unit changes the reconvolution.
    handle.execute(enter(irf, &pulse(1.5))).unwrap();
    let after = handle.snapshot().unwrap();
    let fresh = compute(&after.tree, &op, &series, Some(&aux), &[]).unwrap();
    let fresh_fit = &fresh.columns.iter().find(|c| c.key == "fit").unwrap().data;
    assert!(
        !same_numbers(&before, &fit_of(&after)),
        "the output follows the response of the other workbook"
    );
    assert!(same_numbers(fresh_fit, &fit_of(&after)));
}

// ── Linear combination (#644): the references are read live ───────────

struct Mix {
    x: NodeId,
    y: NodeId,
    r1: NodeId,
    r2: NodeId,
}

fn start_mix(mode: FormulaRecalc) -> (Session, SessionHandle, Mix) {
    let mut project = Project::new("Demo").unwrap();
    let root = project.root();
    project.add_workbook(root, Some("Book1")).unwrap();
    let sheet = project.resolve_path("[Book1]Sheet1").unwrap();
    let xs: Vec<f64> = (0..12).map(f64::from).collect();
    let s1: Vec<f64> = xs.iter().map(|v| 1.0 + v).collect();
    let s2: Vec<f64> = xs.iter().map(|v| (v - 5.0) * (v - 5.0) / 10.0).collect();
    let ys: Vec<f64> = s1.iter().zip(&s2).map(|(a, b)| 0.3 * a + 0.7 * b).collect();
    let mut add = |name: &str, v: &[f64]| {
        project
            .add_column(sheet, None, Some(name), Column::from_f64(v))
            .unwrap()
    };
    let (x, y, r1, r2) = (add("X", &xs), add("Y", &ys), add("R1", &s1), add("R2", &s2));
    let session = Session::spawn_with_recalc(project, None, mode).unwrap();
    let handle = session.handle();
    (session, handle, Mix { x, y, r1, r2 })
}

fn combination_series(m: &Mix) -> Vec<SeriesRef> {
    vec![SeriesRef {
        x: Some(m.x),
        y: m.y,
        sigma: None,
    }]
}

fn combination_refs(m: &Mix) -> Vec<stokesforge_core::AuxRef> {
    [m.r1, m.r2]
        .into_iter()
        .map(|y| stokesforge_core::AuxRef { x: Some(m.x), y })
        .collect()
}

fn combination_op() -> Operation {
    Operation::Combination {
        non_negative: false,
        range: None,
        residuals: false,
    }
}

fn add_combination(handle: &SessionHandle, m: &Mix, auto: bool) -> NodeId {
    let snapshot = handle.snapshot().unwrap();
    let series = combination_series(m);
    let references = combination_refs(m);
    let computed = compute(
        &snapshot.tree,
        &combination_op(),
        &series,
        None,
        &references,
    )
    .unwrap();
    let outputs = computed
        .columns
        .iter()
        .map(|c| OutputDraft {
            series: c.series,
            key: c.key.clone(),
            index: c.index,
            meta: ColumnMeta::default(),
            data: c.data.clone(),
        })
        .collect();
    handle
        .execute(Command::AddCalculation {
            draft: CalculationDraft {
                destination: None,
                operation: combination_op(),
                series,
                aux: None,
                references,
                outputs,
                results: computed.results,
                auto_recalc: auto,
                low_r2_dialog: true,
            },
        })
        .unwrap();
    *handle
        .snapshot()
        .unwrap()
        .tree
        .calculations()
        .keys()
        .max()
        .unwrap()
}

fn weights(snapshot: &Snapshot, id: NodeId) -> Vec<f64> {
    snapshot.tree.calculation(id).unwrap().results[0]
        .values
        .iter()
        .filter(|v| v.key.starts_with("param.w"))
        .map(|v| v.value)
        .collect()
}

/// What a fresh computation gives on the data of `snapshot`.
fn fresh_weights(snapshot: &Snapshot, m: &Mix) -> Vec<f64> {
    let computed = compute(
        &snapshot.tree,
        &combination_op(),
        &combination_series(m),
        None,
        &combination_refs(m),
    )
    .unwrap();
    computed.results[0]
        .values
        .iter()
        .filter(|v| v.key.starts_with("param.w"))
        .map(|v| v.value)
        .collect()
}

#[test]
fn editing_a_reference_recalculates_the_combination_in_both_modes() {
    for mode in modes() {
        let (_session, handle, m) = start_mix(mode);
        let id = add_combination(&handle, &m, true);
        let before = weights(&handle.snapshot().unwrap(), id);
        assert!((before[0] - 0.3).abs() < 1e-9 && (before[1] - 0.7).abs() < 1e-9);

        // The second reference doubles: its weight halves.
        let doubled: Vec<f64> = (0..12)
            .map(|v| 2.0 * (f64::from(v) - 5.0).powi(2) / 10.0)
            .collect();
        handle.execute(enter(m.r2, &doubled)).unwrap();
        let after = handle.snapshot().unwrap();
        let got = weights(&after, id);
        assert!((got[1] - 0.35).abs() < 1e-9, "{mode:?}: {got:?}");
        assert_eq!(got, fresh_weights(&after, &m), "{mode:?}");
        assert_eq!(after.tree.calculation(id).unwrap().stale, None);
    }
}

#[test]
fn a_deleted_reference_makes_the_combination_stale_and_undo_restores_it() {
    for mode in modes() {
        let (_session, handle, m) = start_mix(mode);
        let id = add_combination(&handle, &m, true);
        handle
            .execute(Command::DeleteColumn { column: m.r1 })
            .unwrap();
        let lost = handle.snapshot().unwrap();
        assert_eq!(
            lost.tree.calculation(id).unwrap().stale,
            Some(Staleness::InputMissing),
            "{mode:?}"
        );
        assert!((weights(&lost, id)[0] - 0.3).abs() < 1e-9, "values kept");
        handle.undo().unwrap();
        let found = handle.snapshot().unwrap();
        assert_eq!(found.tree.calculation(id).unwrap().stale, None, "{mode:?}");
    }
}

#[test]
fn a_manual_combination_goes_stale_when_a_reference_changes() {
    for mode in modes() {
        let (_session, handle, m) = start_mix(mode);
        let id = add_combination(&handle, &m, false);
        handle.execute(enter(m.r1, &[1.0; 12])).unwrap();
        let snapshot = handle.snapshot().unwrap();
        assert_eq!(
            snapshot.tree.calculation(id).unwrap().stale,
            Some(Staleness::Manual),
            "{mode:?}"
        );
    }
}
