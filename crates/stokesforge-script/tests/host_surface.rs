//! The flat `pyst` surface on the out-of-process engine (#639, lot L3a): what is
//! new with a separate process, apart from the contracts of `navigation.rs`,
//! `mutations.rs`, `workbook_editing.rs`, `settings.rs`, `raw_sheet.rs`,
//! `formulas.rs` and `script.rs` (the same tests, run on this engine).
//!
//! - how values cross the channel: `None`, `""`, NaN and `-0.0` stay four
//!   cells, any float comes back bit for bit, a long text is not capped by the
//!   header;
//! - paths are the script's, not the application's;
//! - `Handle` cannot be forged; the signatures are the frozen ones.
//!
//! Needs an interpreter with numpy (see `common`).

use crate::common;
use std::path::PathBuf;
use std::sync::Arc;

use stokesforge_core::{Column, MixedCell, NodeId, Project};
use stokesforge_script::ScriptOutcome;
use stokesforge_session::{Session, SessionHandle};

struct Bench {
    engine: Arc<common::HostEngine>,
    session: SessionHandle,
    _actor: Session,
    mixed: NodeId,
}

fn bench() -> Bench {
    let mut project = Project::new("Surface").unwrap();
    project.add_workbook(project.root(), Some("Book1")).unwrap();
    let sheet = project.resolve_path("[Book1]Sheet1").unwrap();
    project
        .add_column(sheet, None, Some("A"), Column::from_f64(&[1.0, 2.0, 3.0]))
        .unwrap();
    let mixed = project
        .add_column(sheet, None, Some("M"), Column::from_mixed(&[]))
        .unwrap();
    let actor = Session::spawn(project, None).unwrap();
    let session = actor.handle();
    let engine = Arc::new(common::host_engine(session.clone()));
    Bench {
        engine,
        session,
        _actor: actor,
        mixed,
    }
}

fn run(bench: &Bench, source: &str) -> ScriptOutcome {
    let outcome = bench.engine.run(source).unwrap();
    assert!(outcome.error.is_none(), "{:?}", outcome.error);
    outcome
}

fn mixed_cells(bench: &Bench) -> Vec<MixedCell> {
    let snapshot = bench.session.snapshot().unwrap();
    let column = snapshot
        .tree
        .node(bench.mixed)
        .unwrap()
        .as_column()
        .unwrap();
    match column.values() {
        stokesforge_core::ColumnValues::Mixed(cells) => cells.as_ref().clone(),
        other => panic!("not a mixed column: {other:?}"),
    }
}

/// Witness: send NaN as JSON `null` in `_values.enc_float` and the NaN cell
/// becomes an empty one; drop the `-0` tag and the signed zero is lost.
#[test]
fn none_empty_text_nan_and_negative_zero_stay_four_cells() {
    let bench = bench();
    run(
        &bench,
        "m = pyst.resolve('[Book1]Sheet1!M')\n\
         pyst.set_values(m, [None, '', float('nan'), -0.0, 0.0, float('inf'), -float('inf'), '12.5', 7])\n",
    );
    let cells = mixed_cells(&bench);
    assert_eq!(cells.len(), 9);
    assert_eq!(cells[0], MixedCell::Empty);
    assert_eq!(cells[1], MixedCell::Text(String::new()));
    assert!(matches!(cells[2], MixedCell::Number(value) if value.is_nan()));
    assert!(matches!(cells[3], MixedCell::Number(value) if value.to_bits() == (-0.0f64).to_bits()));
    assert!(matches!(cells[4], MixedCell::Number(value) if value.to_bits() == 0.0f64.to_bits()));
    assert_eq!(cells[5], MixedCell::Number(f64::INFINITY));
    assert_eq!(cells[6], MixedCell::Number(f64::NEG_INFINITY));
    assert_eq!(cells[7], MixedCell::Text("12.5".into()));
    assert_eq!(cells[8], MixedCell::Number(7.0));
    // And back: the read answers the same four.
    run(
        &bench,
        "import math\n\
         v = pyst.values(m)\n\
         assert v[0] is None and v[1] == '' and math.isnan(v[2])\n\
         assert math.copysign(1, v[3]) == -1 and math.copysign(1, v[4]) == 1\n\
         assert v[5] == math.inf and v[6] == -math.inf and v[7] == '12.5' and v[8] == 7.0\n",
    );
}

/// Witness: parse the header floats without `float_roundtrip` and 0.1 + 0.2 or
/// 5e-324 comes back one ulp away.
#[test]
fn any_float_cell_comes_back_bit_for_bit() {
    let bench = bench();
    run(
        &bench,
        "import random, struct\n\
         random.seed(7)\n\
         cells = [0.1 + 0.2, 5e-324, 1.7976931348623157e308, 2.2250738585072014e-308]\n\
         cells += [random.uniform(-1, 1) * 10 ** random.randint(-300, 300) for _ in range(2000)]\n\
         m = pyst.resolve('[Book1]Sheet1!M')\n\
         pyst.set_values(m, cells)\n\
         back = pyst.values(m)\n\
         bits = lambda x: struct.pack('<d', x)\n\
         assert [bits(x) for x in back] == [bits(x) for x in cells]\n",
    );
}

/// A text column larger than the 1 MiB header cap crosses, both ways: lists
/// travel in the block.
#[test]
fn a_long_text_column_is_not_capped_by_the_header() {
    let bench = bench();
    run(
        &bench,
        "m = pyst.resolve('[Book1]Sheet1!M')\n\
         texts = ['é' * 100 + str(i) for i in range(30000)]\n\
         pyst.set_values(m, texts)\n\
         assert pyst.values(m) == tuple(texts)\n\
         assert len(pyst.children(pyst.resolve('[Book1]Sheet1'))) == 2\n",
    );
    assert_eq!(mixed_cells(&bench).len(), 30000);
}

/// A relative path is the script's (its working directory), not the application's.
#[test]
fn a_relative_path_is_resolved_where_the_script_runs() {
    let bench = bench();
    let dir = tempfile::tempdir().unwrap();
    run(
        &bench,
        &format!(
            "import os, pathlib\n\
             os.chdir({:?})\n\
             pyst.save_as('here.stf')\n\
             pyst.save_as(pathlib.Path('there.stf'))\n",
            dir.path().to_string_lossy()
        ),
    );
    assert!(dir.path().join("here.stf").is_file());
    assert!(dir.path().join("there.stf").is_file());
}

#[test]
fn a_handle_cannot_be_forged_and_has_a_readable_repr() {
    let bench = bench();
    run(
        &bench,
        r#"
h = pyst.resolve('[Book1]Sheet1!A')
assert repr(h).startswith('Handle(node ') and repr(h).endswith(')')
assert [n for n in dir(pyst.Handle) if not n.startswith('_')] == []
for forge in (lambda: pyst.Handle(), lambda: pyst.Handle(1, 2), lambda: type(h)(0, 1, 2),
              lambda: setattr(h, 'x', 1)):
    try:
        forge()
    except (TypeError, AttributeError):
        pass
    else:
        raise AssertionError('a handle was forged')
try:
    pyst.info('not a handle')
except TypeError as error:
    assert 'Handle' in str(error)
"#,
    );
}

/// The signatures of the stubs are the frozen ones: `inspect.signature` of each
/// function of this lot against the "Frozen API V1" block of the doc. Witness:
/// rename a parameter of a stub.
#[test]
fn the_signatures_are_the_frozen_ones() {
    let doc = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/python-and-scripting.md"),
    )
    .unwrap();
    let block: Vec<&str> = doc
        .split("```pyst-api module pyst\n")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap()
        .lines()
        .filter(|line| line.starts_with("function "))
        .collect();
    let mine = [
        "add_shape",
        "children",
        "column",
        "create_column",
        "create_workbook",
        "create_worksheet",
        "delete_rows",
        "duplicate",
        "export_graph",
        "graph_size",
        "import_file",
        "info",
        "insert_rows",
        "move",
        "redo",
        "remove",
        "remove_shape",
        "rename",
        "resolve",
        "root",
        "save",
        "save_as",
        "set_column",
        "set_column_meta",
        "set_column_type",
        "set_note",
        "set_settings",
        "set_values",
        "settings",
        "undo",
        "values",
    ];
    let mut checks = String::from("import inspect\n");
    for name in mine {
        let line = block
            .iter()
            .find(|line| {
                line.strip_prefix("function ")
                    .is_some_and(|rest| rest.starts_with(&format!("{name}(")))
            })
            .unwrap_or_else(|| panic!("{name} is not in the frozen list"));
        let signature = &line["function ".len() + name.len()..];
        checks.push_str(&format!(
            "assert str(inspect.signature(pyst.{name})) == {signature:?}, (\"{name}\", str(inspect.signature(pyst.{name})))\n"
        ));
    }
    let bench = bench();
    run(&bench, &checks);
}

/// The version in `__init__.py` is the one Rust checks the snapshot against; the
/// cap of a column is the model's.
#[test]
fn the_python_constants_follow_the_rust_ones() {
    let bench = bench();
    run(
        &bench,
        &format!(
            "assert pyst.__api_version__ == {:?}\n\
             from pyst import _values\n\
             assert _values.MAX_COLUMN_ROWS == {}\n",
            stokesforge_script::host::PYST_API_VERSION,
            stokesforge_core::column::MAX_COLUMN_ROWS
        ),
    );
}

/// An argument of the wrong Python type is a `TypeError`, never an
/// `InvalidValueError` (what the PyO3 extraction did). Witness: make `check_str`
/// raise `InvalidValueError`.
#[test]
fn an_argument_of_the_wrong_type_is_a_type_error() {
    let bench = bench();
    run(
        &bench,
        r#"
h = pyst.resolve('[Book1]Sheet1!A')
sheet = pyst.resolve('[Book1]Sheet1')
calls = [
    lambda: pyst.resolve(3),
    lambda: pyst.rename(h, 5),
    lambda: pyst.rename('h', 'x'),
    lambda: pyst.children('h'),
    lambda: pyst.create_workbook(name=1),
    lambda: pyst.create_column(sheet, column_type=2),
    lambda: pyst.insert_rows(sheet, 'a'),
    lambda: pyst.insert_rows(sheet, -1),
    lambda: pyst.set_note(h, 4),
    lambda: pyst.graph_size(h, unit=3),
    lambda: pyst.set_settings(h, [1]),
    lambda: pyst.save_as(3),
    lambda: pyst.set_column(h, [1.0, 2.0, 3.0]) or (_ for _ in ()).throw(TypeError('x')),
]
for call in calls:
    try:
        call()
    except pyst.InvalidValueError as error:
        if 'TypeError: ' not in str(error):
            raise AssertionError('InvalidValueError for a wrong type: %s' % error)
    except (TypeError, OverflowError):
        pass
    else:
        raise AssertionError('accepted')
"#,
    );
}

/// A text that reads like a float stays a text, and a NaN stays a number, both ways.
/// Witness: encode a NaN cell as the bare string "nan".
#[test]
fn the_text_nan_and_the_number_nan_are_not_confused() {
    let bench = bench();
    run(
        &bench,
        r#"
import math
m = pyst.resolve('[Book1]Sheet1!M')
pyst.set_values(m, ["nan", float("nan"), "inf", math.inf, "-inf", -math.inf])
v = pyst.values(m)
assert v[0] == "nan" and type(v[1]) is float and math.isnan(v[1])
assert v[2] == "inf" and v[3] == math.inf and v[4] == "-inf" and v[5] == -math.inf
"#,
    );
    let cells = mixed_cells(&bench);
    assert_eq!(cells[0], MixedCell::Text("nan".into()));
    assert!(matches!(cells[1], MixedCell::Number(value) if value.is_nan()));
    assert_eq!(cells[2], MixedCell::Text("inf".into()));
}
