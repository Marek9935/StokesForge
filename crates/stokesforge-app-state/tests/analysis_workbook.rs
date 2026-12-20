//! The "New workbook" destination of the analysis window (#631), driven
//! without a window: the outputs and the input copies go into a new workbook,
//! in one undo step, linked to the calculation.

use stokesforge_analysis::model::Model;
use stokesforge_app_state::analysis::Preset;
use stokesforge_app_state::i18n::{self, Language};
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_core::{AuxRef, Column, ColumnMeta, ColumnRole, NodeId, NodeKind, Project, Tree};
use stokesforge_session::Session;

struct Setup {
    _language: i18n::LanguageGuard,
    _session: Session,
    state: AppState,
    sheet: NodeId,
    x: NodeId,
    y: NodeId,
    /// A second Y sharing the X of the first.
    y2: NodeId,
    /// A reference measured on its own X: `rx`, `ry`.
    rx: NodeId,
    ry: NodeId,
}

fn role(project: &mut Project, column: NodeId, role: ColumnRole) {
    project
        .set_column_meta(
            column,
            ColumnMeta {
                role,
                ..ColumnMeta::default()
            },
        )
        .unwrap();
}

/// Sheet `A` (X), `B`, `C` (Y), `D` (X), `E` (Y): `B = 2A + 1`, a reference
/// `E = 2` measured on `D`.
fn setup(dir: &std::path::Path) -> Setup {
    let language = i18n::test_language(Language::English);
    let mut project = Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let sheet = project.tree().children(book).unwrap()[0];
    let xs: Vec<f64> = (0..11).map(f64::from).collect();
    let ys: Vec<f64> = xs.iter().map(|x| 2.0 * x + 1.0).collect();
    let mut add = |name: &str, data: &[f64]| {
        project
            .add_column(sheet, None, Some(name), Column::from_f64(data))
            .unwrap()
    };
    let x = add("A", &xs);
    let y = add("B", &ys);
    let y2 = add("C", &ys.iter().map(|v| v + 1.0).collect::<Vec<_>>());
    let rx = add("D", &xs);
    let ry = add("E", &[2.0; 11]);
    role(&mut project, x, ColumnRole::X);
    role(&mut project, rx, ColumnRole::X);
    let session = Session::spawn(project, None).unwrap();
    let state = AppState::new_with_preferences(
        session.handle(),
        dir.join("p.stf").display().to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(None),
    )
    .unwrap();
    Setup {
        _language: language,
        _session: session,
        state,
        sheet,
        x,
        y,
        y2,
        rx,
        ry,
    }
}

fn open(s: &mut Setup, preset: Preset, pick: fn(&Setup) -> Vec<NodeId>) {
    let columns = pick(s);
    s.state.dispatch(Action::OpenAnalysis {
        preset,
        sheet: s.sheet,
        columns,
    });
}

fn books(tree: &Tree) -> Vec<NodeId> {
    tree.children(tree.root())
        .unwrap()
        .iter()
        .copied()
        .filter(|id| {
            tree.node(*id)
                .is_some_and(|n| matches!(n.kind(), NodeKind::Workbook { .. }))
        })
        .collect()
}

/// The workbook that is not "Book", and its first sheet's columns.
fn new_sheet(s: &Setup) -> Option<(NodeId, Vec<NodeId>)> {
    let tree = s.state.tree();
    let book = *books(tree)
        .iter()
        .find(|b| tree.node(**b).unwrap().name() != "Book")?;
    let sheet = tree.children(book).unwrap()[0];
    Some((sheet, tree.children(sheet).unwrap().to_vec()))
}

fn values(s: &Setup, column: NodeId) -> Vec<f64> {
    s.state
        .tree()
        .node(column)
        .unwrap()
        .as_column()
        .unwrap()
        .numeric_view()
        .unwrap()
        .to_vec()
}

fn meta(s: &Setup, column: NodeId) -> ColumnMeta {
    s.state
        .tree()
        .node(column)
        .unwrap()
        .as_column()
        .unwrap()
        .meta()
        .clone()
}

fn fit_to_workbook(s: &mut Setup, residuals: bool) {
    open(s, Preset::Fit(Model::Linear), |s| vec![s.x, s.y]);
    let form = s.state.analysis_form_mut().unwrap();
    form.setup.fit.residuals = residuals;
    form.new_workbook = true;
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(s.state.analysis_form().is_none(), "the window closes");
}

/// One Ctrl+Z removes the workbook, its columns and the calculation; the label
/// is the group's. Witness: `AddWorkbook` executed outside the group (Ctrl+Z
/// then leaves the empty workbook).
#[test]
fn the_outputs_go_into_a_new_workbook_in_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    fit_to_workbook(&mut s, true);

    let tree = s.state.tree().clone();
    let (sheet, columns) = new_sheet(&s).expect("a new workbook");
    let book = tree.parent(sheet).unwrap().unwrap();
    assert_eq!(tree.node(book).unwrap().name(), "Book – Fit");
    assert_eq!(tree.children(s.sheet).unwrap().len(), 5, "source untouched");
    // The X copy, the fit, the residuals.
    assert_eq!(columns.len(), 3);
    let calc = tree.calculations().values().next().unwrap();
    for out in calc.outputs.iter().filter_map(|o| o.column) {
        assert_eq!(tree.parent(out).unwrap(), Some(sheet));
    }
    assert_eq!(
        s.state.undo_label().as_deref(),
        Some("Undo Analyze into New Workbook")
    );
    // The new workbook opens as a window, once. Witness: no book queued.
    assert_eq!(s.state.take_books_to_open(), vec![book]);
    assert!(s.state.take_books_to_open().is_empty(), "once");

    s.state.dispatch(Action::Undo);
    assert!(s.state.tree().calculations().is_empty());
    assert!(new_sheet(&s).is_none(), "the workbook goes with the undo");
    s.state.dispatch(Action::Redo);
    assert_eq!(new_sheet(&s).unwrap().1.len(), 3);
    assert_eq!(s.state.tree().calculations().len(), 1);
}

/// The X is always copied, as a formula column that follows its source, with
/// its role. Witness: a frozen copy of the numbers.
#[test]
fn the_x_copy_follows_its_source_and_keeps_its_role() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    fit_to_workbook(&mut s, false);
    let (_, columns) = new_sheet(&s).unwrap();
    let x_copy = columns[0];
    assert!(meta(&s, x_copy).formula.is_some(), "a formula, not numbers");
    assert_eq!(meta(&s, x_copy).role, ColumnRole::X);
    assert_eq!(values(&s, x_copy), values(&s, s.x));
    s.state.dispatch(Action::CommitCell {
        column: s.x,
        row: 0,
        text: "50".to_string(),
    });
    assert_eq!(values(&s, x_copy)[0], 50.0, "follows the source");
}

/// A checked input is copied with its role; the reference comes with its own X,
/// placed after the series. Witness: the reference copied without its X.
#[test]
fn input_copies_keep_their_roles_and_the_reference_comes_with_its_x() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    open(&mut s, Preset::Correct, |s| vec![s.x, s.y]);
    {
        let form = s.state.analysis_form_mut().unwrap();
        form.aux = Some(AuxRef {
            x: Some(s.rx),
            y: s.ry,
        });
        form.new_workbook = true;
        assert_eq!(
            form.input_candidates().len(),
            2,
            "the reference and the source Y"
        );
        form.copy_inputs.insert(s.y);
        form.copy_inputs.insert(s.ry);
    }
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(
        s.state.analysis_form().is_none(),
        "{:?}",
        s.state.dialog_error()
    );
    let (_, columns) = new_sheet(&s).unwrap();
    // X, Y, the corrected result, then the reference X and the reference.
    assert_eq!(columns.len(), 5);
    let roles: Vec<ColumnRole> = columns.iter().map(|c| meta(&s, *c).role).collect();
    assert_eq!(roles[0], ColumnRole::X);
    assert_eq!(roles[3], ColumnRole::X);
    assert_eq!(values(&s, columns[0]), values(&s, s.x));
    assert_eq!(values(&s, columns[1]), values(&s, s.y));
    assert_eq!(values(&s, columns[3]), values(&s, s.rx));
    assert_eq!(values(&s, columns[4]), values(&s, s.ry));
    assert!(meta(&s, columns[2]).formula.is_none(), "the result");
    assert!(columns
        .iter()
        .enumerate()
        .all(|(i, c)| (i == 2) != meta(&s, *c).formula.is_some()));
}

/// Two series sharing their X, inputs ticked: the shared X first, then each
/// series with its input copy followed by its result, the reference pair last.
/// Witness: the lot A order (all the results in one block at the end).
#[test]
fn the_new_workbook_groups_the_columns_per_series() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    open(&mut s, Preset::Correct, |s| vec![s.x, s.y, s.y2]);
    {
        let form = s.state.analysis_form_mut().unwrap();
        assert_eq!(form.series.len(), 2);
        form.aux = Some(AuxRef {
            x: Some(s.rx),
            y: s.ry,
        });
        form.new_workbook = true;
        form.copy_inputs.extend([s.y, s.y2, s.ry]);
    }
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(
        s.state.analysis_form().is_none(),
        "{:?}",
        s.state.dialog_error()
    );
    let (_, columns) = new_sheet(&s).unwrap();
    assert_eq!(columns.len(), 7, "X, B, B result, C, C result, DX, DY");
    let is_copy: Vec<bool> = columns
        .iter()
        .map(|c| meta(&s, *c).formula.is_some())
        .collect();
    assert_eq!(is_copy, [true, true, false, true, false, true, true]);
    assert_eq!(values(&s, columns[0]), values(&s, s.x));
    assert_eq!(values(&s, columns[1]), values(&s, s.y));
    assert_eq!(values(&s, columns[3]), values(&s, s.y2));
    assert_eq!(values(&s, columns[5]), values(&s, s.rx));
    assert_eq!(values(&s, columns[6]), values(&s, s.ry));
    // Each result sits right after the copy of its own series.
    assert_ne!(values(&s, columns[2]), values(&s, columns[4]));
}

/// Two series that share their X column get one X copy. Witness: one X per
/// series.
#[test]
fn series_sharing_an_x_get_a_single_x_column() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    open(&mut s, Preset::Fit(Model::Linear), |s| vec![s.x, s.y, s.y2]);
    let form = s.state.analysis_form_mut().unwrap();
    assert_eq!(form.series.len(), 2);
    assert_eq!(form.workbook_copies(), vec![s.x], "the X once");
    form.new_workbook = true;
    s.state.dispatch(Action::ApplyAnalysis);
    let (_, columns) = new_sheet(&s).unwrap();
    // One X, one fit per series.
    assert_eq!(columns.len(), 3);
}

/// The choice is greyed when editing and with "Replace original data", and the
/// ignored choice writes after the source as before. Witness: the editing guard
/// removed.
#[test]
fn new_workbook_is_greyed_when_editing_or_replacing() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    open(&mut s, Preset::SmoothSavitzkyGolay, |s| vec![s.x, s.y]);
    let form = s.state.analysis_form_mut().unwrap();
    assert!(form.new_workbook_disabled().is_none());
    form.replace_original = true;
    assert!(form.new_workbook_disabled().is_some());
    form.new_workbook = true;
    assert!(!form.wants_new_workbook());
    form.replace_original = false;
    s.state.dispatch(Action::ApplyAnalysis);
    let id = *s.state.tree().calculations().keys().next().unwrap();
    s.state.dispatch(Action::EditCalculation(id));
    let form = s.state.analysis_form_mut().unwrap();
    assert!(
        form.new_workbook_disabled().is_some(),
        "greyed when editing"
    );
    form.new_workbook = true;
    assert!(!form.wants_new_workbook());
}

/// An integration that writes no column cannot go to a new workbook.
#[test]
fn an_integration_without_a_column_writes_no_workbook() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    open(&mut s, Preset::Integrate, |s| vec![s.x, s.y]);
    let form = s.state.analysis_form_mut().unwrap();
    form.setup.integrate.cumulative = false;
    form.setup.integrate.normalize = false;
    assert!(form.new_workbook_disabled().is_some());
    form.new_workbook = true;
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(new_sheet(&s).is_none());
    assert_eq!(s.state.tree().calculations().len(), 1);
}

/// A residual ticked later by Edit Calculation lands in the new workbook.
/// Witness: anchor on the source Y.
#[test]
fn a_column_added_by_edit_lands_in_the_new_workbook() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    fit_to_workbook(&mut s, false);
    let id = *s.state.tree().calculations().keys().next().unwrap();
    s.state.dispatch(Action::EditCalculation(id));
    s.state.analysis_form_mut().unwrap().setup.fit.residuals = true;
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(
        s.state.analysis_form().is_none(),
        "{:?}",
        s.state.dialog_error()
    );
    let (_, columns) = new_sheet(&s).unwrap();
    assert_eq!(columns.len(), 3, "X copy, fit, residuals");
    assert_eq!(s.state.tree().children(s.sheet).unwrap().len(), 5);
}

/// "Add to graph" plots each result against the X copied for its own series, not
/// against the last X of the sheet. Witness: the source X, or no explicit X.
#[test]
fn add_to_graph_plots_against_the_new_workbook_x() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    s.state.dispatch(Action::PlotColumns {
        sheet: s.sheet,
        columns: vec![s.x, s.y],
        plot_type: stokesforge_plot::PlotType::Line,
    });
    let graph = s.state.graphs()[0].0;
    // Two series on two different X columns.
    open(&mut s, Preset::Fit(Model::Linear), |s| {
        vec![s.x, s.y, s.rx, s.ry]
    });
    let form = s.state.analysis_form_mut().unwrap();
    assert_eq!(form.series.len(), 2);
    form.new_workbook = true;
    form.add_to_graph = true;
    form.graph = Some(graph);
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(
        s.state.analysis_form().is_none(),
        "{:?}",
        s.state.dialog_error()
    );
    let (sheet, columns) = new_sheet(&s).unwrap();
    // X, X', fit, fit'.
    assert_eq!(columns.len(), 4);
    let tree = s.state.tree().clone();
    let calc = tree.calculations().values().next().unwrap();
    let spec = match tree.node(graph).unwrap().kind() {
        NodeKind::Graph { spec, .. } => spec.clone(),
        _ => unreachable!(),
    };
    for (rank, x_copy) in [(0, columns[0]), (1, columns[1])] {
        let fit = calc
            .outputs
            .iter()
            .find(|o| o.series == rank && o.key == "fit")
            .and_then(|o| o.column)
            .unwrap();
        assert_eq!(tree.parent(fit).unwrap(), Some(sheet));
        let series = spec
            .panels
            .iter()
            .flat_map(|p| p.series.iter())
            .find(|series| series.y == fit)
            .expect("the fit is plotted");
        assert_eq!(series.x, Some(x_copy), "series {rank} against its own X");
    }
    // One undo removes the workbook, the calculation and the plot together.
    s.state.dispatch(Action::Undo);
    assert!(new_sheet(&s).is_none());
    assert!(s.state.tree().calculations().is_empty());
}

/// A calculation refused after the workbook was made (too many series) leaves
/// no workbook behind and the window open. Witness: no `abort_macro`.
#[test]
fn a_failed_calculation_leaves_no_workbook_behind() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    open(&mut s, Preset::Fit(Model::Linear), |s| vec![s.x, s.y]);
    let form = s.state.analysis_form_mut().unwrap();
    let series = form.series[0].clone();
    form.series = vec![series; stokesforge_core::MAX_CALCULATION_SERIES + 1];
    form.new_workbook = true;
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(s.state.analysis_form().is_some(), "the window stays open");
    assert!(s.state.dialog_error().is_some());
    assert!(new_sheet(&s).is_none(), "no workbook left behind");
    assert!(s.state.tree().calculations().is_empty());
}

/// The choice is remembered with the recent analyses and comes back.
#[test]
fn the_choice_is_remembered_in_the_recent_analyses() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    fit_to_workbook(&mut s, false);
    assert!(s.state.analysis_recent()[0].new_workbook);
    let again = s.state.analysis_recent()[0].to_json();
    assert_eq!(again["new_workbook"], true);
}
