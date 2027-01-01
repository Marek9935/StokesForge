//! `pyst.transpose_rows` (#777): rows into the linked sheet "Sourceᵀ", through
//! the command the interface uses.
use crate::common;
use std::sync::Arc;

use stokesforge_core::{Column, ColumnMeta, ColumnRole, Project};
use stokesforge_script::ScriptOutcome;
use stokesforge_session::{Session, SessionHandle};

struct Bench {
    engine: Arc<common::HostEngine>,
    session: SessionHandle,
    _actor: Session,
}

fn column(data: &[f64], role: ColumnRole, x_prime: Option<f64>) -> Column {
    let mut column = Column::from_f64(data);
    column.set_meta(ColumnMeta {
        role,
        x_prime,
        ..ColumnMeta::default()
    });
    column
}

/// `[Book1]Sheet1`: X `T` = 100, 200, 300, then the Y columns `A` and `B` with
/// the x' given.
fn bench(times: [f64; 3], x_primes: [Option<f64>; 2]) -> Bench {
    let mut project = Project::new("Rows").unwrap();
    project.add_workbook(project.root(), Some("Book1")).unwrap();
    let sheet = project.resolve_path("[Book1]Sheet1").unwrap();
    let columns = [
        ("T", column(&times, ColumnRole::X, None)),
        ("A", column(&[1.0, 2.0, 3.0], ColumnRole::Y, x_primes[0])),
        ("B", column(&[4.0, 5.0, 6.0], ColumnRole::Y, x_primes[1])),
    ];
    for (name, column) in columns {
        project.add_column(sheet, None, Some(name), column).unwrap();
    }
    let actor = Session::spawn(project, None).unwrap();
    let session = actor.handle();
    let engine = Arc::new(common::host_engine(session.clone()));
    Bench {
        engine,
        session,
        _actor: actor,
    }
}

fn usual() -> Bench {
    bench([100.0, 200.0, 300.0], [Some(10.0), Some(20.0)])
}

fn run(bench: &Bench, body: &str) -> ScriptOutcome {
    let source = format!("sheet = pyst.resolve('[Book1]Sheet1')\n{body}");
    let outcome = bench.engine.run(&source).unwrap();
    assert!(outcome.error.is_none(), "{:?}", outcome.error);
    outcome
}

/// The script must raise `InvalidValueError`; returns the message.
fn refused(bench: &Bench, call: &str) -> String {
    let body = format!(
        "try:\n    {call}\nexcept pyst.InvalidValueError as error:\n    print(error)\nelse:\n    raise AssertionError('not refused')\n"
    );
    run(bench, &body).stdout.trim().to_owned()
}

fn node_count(bench: &Bench) -> usize {
    let tree = bench.session.snapshot().unwrap().tree;
    let book = tree.children(tree.root()).unwrap()[0];
    tree.children(book).unwrap().len()
}

/// Witness: the columns returned in the sheet's order instead of the order
/// asked for, or a second command (two undo steps).
#[test]
fn returns_the_columns_in_the_order_asked_and_one_undo_removes_the_sheet() {
    let b = usual();
    run(
        &b,
        "made = pyst.transpose_rows(sheet, [2, 0])\n\
         assert pyst.values(made['x']) == (10.0, 20.0)\n\
         got = [pyst.values(c) for c in made['columns']]\n\
         assert got == [(3.0, 6.0), (1.0, 4.0)], got\n\
         assert pyst.info(made['sheet'])['name'] == 'Sheet1\u{1d40}'\n",
    );
    assert_eq!(node_count(&b), 2);
    assert!(b.session.undo().unwrap().is_some());
    assert_eq!(node_count(&b), 1);
}

#[test]
fn completes_the_existing_sheet_and_reuses_a_row_already_there() {
    let b = usual();
    run(&b, "pyst.transpose_rows(sheet, [1])\n");
    run(
        &b,
        "made = pyst.transpose_rows(sheet, [1, 2])\n\
         assert len(pyst.children(made['sheet'])) == 3\n\
         assert [pyst.values(c) for c in made['columns']] == [(2.0, 5.0), (3.0, 6.0)]\n",
    );
    assert_eq!(node_count(&b), 2);
}

/// Witness: the check against the row count removed (a column of missing
/// values), or the shared x' check removed (a point lost without a word).
#[test]
fn refuses_and_writes_nothing() {
    let b = usual();
    let message = refused(&b, "pyst.transpose_rows(sheet, [3])");
    assert!(message.contains("row 3 is outside"), "{message}");
    let message = refused(&b, "pyst.transpose_rows(sheet, [])");
    assert!(message.contains("no row"), "{message}");
    let message = refused(
        &b,
        "pyst.transpose_rows(pyst.resolve('[Book1]Sheet1!A'), [0])",
    );
    assert!(message.contains("not a worksheet"), "{message}");
    run(
        &b,
        "pyst.set_column_meta(pyst.resolve('[Book1]Sheet1!B'), role='none')\n",
    );
    let message = refused(&b, "pyst.transpose_rows(sheet, [0])");
    assert!(
        message.contains("column C (B) has an x' value but not the role Y"),
        "{message}"
    );
    assert_eq!(node_count(&b), 1);
}

/// The refusals of the command reach the script as `InvalidValueError`.
#[test]
fn refuses_a_partial_x_prime_and_an_ambiguous_x_value() {
    let b = bench([100.0, 200.0, 300.0], [Some(10.0), None]);
    let message = refused(&b, "pyst.transpose_rows(sheet, [0])");
    assert!(message.contains("has no x' value"), "{message}");
    assert_eq!(node_count(&b), 1);

    let b = bench([100.0, 100.0, 300.0], [Some(10.0), Some(20.0)]);
    let message = refused(&b, "pyst.transpose_rows(sheet, [0])");
    assert!(message.contains("on several rows"), "{message}");
    assert_eq!(node_count(&b), 1);
}

/// Witness: the warning removed, a script would read 1, 2 as its X values.
#[test]
fn warns_when_x_holds_column_numbers() {
    let b = bench([100.0, 200.0, 300.0], [None, None]);
    run(
        &b,
        "import warnings\n\
         with warnings.catch_warnings(record=True) as caught:\n    \
             warnings.simplefilter('always')\n    \
             made = pyst.transpose_rows(sheet, [0])\n\
         assert pyst.values(made['x']) == (1.0, 2.0)\n\
         assert len(caught) == 1 and 'column numbers' in str(caught[0].message), caught\n",
    );
}
