//! The analysis gestures of `AppState` (#181), driven without a window: open the
//! window on the selection, validate (one history entry), edit,
//! recalculate, detach, delete with confirmation.

use stokesforge_analysis::model::Model;
use stokesforge_analysis::ops::OperationKind;
use stokesforge_app_state::analysis::{Edge, HandleSlot, Preset, RangeSet};
use stokesforge_app_state::i18n::{self, Language};
use stokesforge_app_state::state::{Action, AppState, CalculationDelete};
use stokesforge_core::{Column, ColumnMeta, ColumnRole, NodeId, Project};
use stokesforge_session::Session;

struct Setup {
    _language: i18n::LanguageGuard,
    _session: Session,
    state: AppState,
    sheet: NodeId,
    x: NodeId,
    y: NodeId,
}

/// A sheet `A` (X), `B` (Y): `y = 2x + 1` over 11 points.
fn setup(dir: &std::path::Path) -> Setup {
    setup_points(dir, 11)
}

/// Like [`setup`], with `n` points (peak decomposition wants 16).
fn setup_points(dir: &std::path::Path, n: u32) -> Setup {
    let language = i18n::test_language(Language::English);
    let mut project = Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let sheet = project.tree().children(book).unwrap()[0];
    let xs: Vec<f64> = (0..n).map(f64::from).collect();
    let ys: Vec<f64> = xs.iter().map(|x| 2.0 * x + 1.0).collect();
    let x = project
        .add_column(sheet, None, Some("A"), Column::from_f64(&xs))
        .unwrap();
    let y = project
        .add_column(sheet, None, Some("B"), Column::from_f64(&ys))
        .unwrap();
    project
        .set_column_meta(
            x,
            ColumnMeta {
                role: ColumnRole::X,
                ..ColumnMeta::default()
            },
        )
        .unwrap();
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
    }
}

fn open(s: &mut Setup, preset: Preset) {
    s.state.dispatch(Action::OpenAnalysis {
        preset,
        sheet: s.sheet,
        columns: vec![s.x, s.y],
    });
}

fn columns(s: &Setup) -> usize {
    s.state.tree().children(s.sheet).unwrap().len()
}

fn only_calculation(s: &Setup) -> NodeId {
    *s.state.tree().calculations().keys().next().unwrap()
}

#[test]
fn opening_without_a_y_column_says_why_and_opens_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    s.state.dispatch(Action::OpenAnalysis {
        preset: Preset::Integrate,
        sheet: s.sheet,
        columns: vec![s.x],
    });
    assert!(s.state.analysis_form().is_none());
    assert!(s.state.status().unwrap().is_error());
}

#[test]
fn opening_pairs_each_y_with_its_x_and_validating_is_one_undoable_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    open(&mut s, Preset::Fit(Model::Linear));
    let form = s.state.analysis_form().unwrap();
    assert_eq!(form.series.len(), 1);
    assert_eq!(form.series[0].x, Some(s.x));
    assert_eq!(form.series[0].y, s.y);

    s.state.analysis_form_mut().unwrap().setup.fit.residuals = true;
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(s.state.analysis_form().is_none(), "the window closes");
    assert!(!s.state.status().unwrap().is_error());
    assert_eq!(s.state.tree().calculations().len(), 1);
    // x, y, residuals, fit.
    assert_eq!(columns(&s), 4);

    s.state.dispatch(Action::Undo);
    assert!(s.state.tree().calculations().is_empty());
    assert_eq!(columns(&s), 2);
    s.state.dispatch(Action::Redo);
    assert_eq!(columns(&s), 4);
}

#[test]
fn a_failing_calculation_keeps_the_window_open() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    // A correction without a reference column cannot be validated.
    open(&mut s, Preset::Correct);
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(s.state.analysis_form().is_some());
    // S-M7 (#228): the error goes in the window footer, never in the status
    // bar.
    assert!(s.state.dialog_error().is_some());
    assert!(!s.state.status().is_some_and(|status| status.is_error()));
    assert!(s.state.tree().calculations().is_empty());
    s.state.dispatch(Action::CloseAnalysis);
    assert!(s.state.analysis_form().is_none());
    assert!(
        s.state.dialog_error().is_none(),
        "the error does not outlive its window"
    );
}

#[test]
fn editing_a_calculation_updates_it_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    open(&mut s, Preset::Integrate);
    s.state
        .analysis_form_mut()
        .unwrap()
        .setup
        .integrate
        .cumulative = true;
    s.state.dispatch(Action::ApplyAnalysis);
    let id = only_calculation(&s);
    let before = columns(&s);

    s.state.dispatch(Action::EditCalculation(id));
    let form = s.state.analysis_form().unwrap();
    assert_eq!(form.editing, Some(id));
    assert_eq!(form.kind, OperationKind::Integrate);
    s.state
        .analysis_form_mut()
        .unwrap()
        .setup
        .integrate
        .normalize = true;
    s.state.dispatch(Action::ApplyAnalysis);
    assert_eq!(s.state.tree().calculations().len(), 1);
    assert_eq!(columns(&s), before + 1, "the normalized column is added");
}

#[test]
fn the_low_r2_dialog_setting_goes_from_the_form_to_the_calculation_and_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    open(&mut s, Preset::Integrate);
    assert!(
        s.state.analysis_form().unwrap().low_r2_dialog,
        "on by default"
    );
    s.state.dispatch(Action::ApplyAnalysis);
    let id = only_calculation(&s);
    assert!(s.state.tree().calculation(id).unwrap().low_r2_dialog);

    s.state.dispatch(Action::EditCalculation(id));
    assert!(s.state.analysis_form().unwrap().low_r2_dialog);
    s.state.analysis_form_mut().unwrap().low_r2_dialog = false;
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(!s.state.tree().calculation(id).unwrap().low_r2_dialog);

    s.state.dispatch(Action::EditCalculation(id));
    assert!(
        !s.state.analysis_form().unwrap().low_r2_dialog,
        "the form reads the setting back from the calculation"
    );
    s.state.dispatch(Action::Undo);
    assert!(s.state.tree().calculation(id).unwrap().low_r2_dialog);
}

#[test]
fn detaching_keeps_the_columns_and_deleting_can_remove_them() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    for _ in 0..2 {
        open(&mut s, Preset::Integrate);
        s.state
            .analysis_form_mut()
            .unwrap()
            .setup
            .integrate
            .cumulative = true;
        s.state.dispatch(Action::ApplyAnalysis);
    }
    let ids: Vec<NodeId> = s.state.tree().calculations().keys().copied().collect();
    assert_eq!(ids.len(), 2);
    let total = columns(&s);

    s.state.dispatch(Action::DetachCalculation(ids[0]));
    assert_eq!(s.state.tree().calculations().len(), 1);
    assert_eq!(columns(&s), total, "detached columns become ordinary");

    s.state.dispatch(Action::RequestDeleteCalculation(ids[1]));
    assert_eq!(s.state.pending_calculation_delete(), Some(ids[1]));
    s.state
        .dispatch(Action::ConfirmDeleteCalculation(CalculationDelete::Cancel));
    assert_eq!(s.state.pending_calculation_delete(), None);
    assert_eq!(s.state.tree().calculations().len(), 1);

    s.state.dispatch(Action::RequestDeleteCalculation(ids[1]));
    s.state.dispatch(Action::ConfirmDeleteCalculation(
        CalculationDelete::WithColumns,
    ));
    assert!(s.state.tree().calculations().is_empty());
    assert_eq!(columns(&s), total - 1);
}

#[test]
fn a_manual_calculation_goes_out_of_date_and_recalculates_on_demand() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    open(&mut s, Preset::Integrate);
    {
        let form = s.state.analysis_form_mut().unwrap();
        form.setup.integrate.cumulative = true;
        form.auto_recalc = false;
        form.auto_recalc_chosen = true;
    }
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(s.state.stale_calculations().is_empty());

    s.state.dispatch(Action::CommitCell {
        column: s.y,
        row: 0,
        text: "100".to_string(),
    });
    assert_eq!(s.state.stale_calculations().len(), 1);

    s.state
        .dispatch(Action::RecalculateCalculations(Vec::new()));
    assert!(s.state.stale_calculations().is_empty());
}

#[test]
fn dragging_a_handle_is_one_undoable_step_that_changes_the_data() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    open(&mut s, Preset::Integrate);
    {
        let form = s.state.analysis_form_mut().unwrap();
        form.add_zone(2.0, 4.0);
        form.setup.integrate.cumulative = true;
    }
    s.state.dispatch(Action::ApplyAnalysis);
    let id = only_calculation(&s);
    let range = |s: &Setup| match &s.state.tree().calculation(id).unwrap().operation {
        stokesforge_analysis::ops::Operation::Integrate { spec } => spec.ranges.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(range(&s), vec![(2.0, 4.0)]);

    s.state.dispatch(Action::MoveCalculationHandle {
        calculation: id,
        slot: HandleSlot::Edge(RangeSet::Integrate, 0, Edge::Hi),
        x: 6.0,
        y: 0.0,
    });
    assert!(!s.state.status().unwrap().is_error());
    assert_eq!(range(&s), vec![(2.0, 6.0)]);

    // A single step: undoing brings back the old range.
    s.state.dispatch(Action::Undo);
    assert_eq!(range(&s), vec![(2.0, 4.0)]);

    // A handle that did not move writes nothing to the history.
    s.state.dispatch(Action::MoveCalculationHandle {
        calculation: id,
        slot: HandleSlot::Edge(RangeSet::Integrate, 0, Edge::Hi),
        x: 4.0,
        y: 0.0,
    });
    s.state.dispatch(Action::Redo);
    assert_eq!(range(&s), vec![(2.0, 6.0)], "Redo stayed available");
}

fn graphs_count(s: &Setup) -> usize {
    s.state.graphs().len()
}

fn plotted_columns(s: &Setup) -> Vec<NodeId> {
    let graph = s.state.graphs()[0].0;
    match s.state.tree().node(graph).unwrap().kind() {
        stokesforge_core::NodeKind::Graph { spec, .. } => spec
            .panels
            .iter()
            .flat_map(|p| p.series.iter().map(|series| series.y))
            .collect(),
        _ => unreachable!(),
    }
}

#[test]
fn add_to_graph_plots_the_new_columns_in_the_same_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    // Without a graph showing the curve, no candidate.
    assert!(s.state.graphs_plotting(&[s.y]).is_empty());
    s.state.dispatch(Action::PlotColumns {
        sheet: s.sheet,
        columns: vec![s.x, s.y],
        plot_type: stokesforge_plot::PlotType::Line,
    });
    assert_eq!(graphs_count(&s), 1);
    let graph = s.state.graphs()[0].0;
    assert_eq!(s.state.graphs_plotting(&[s.y]).len(), 1);
    assert_eq!(plotted_columns(&s), vec![s.y]);

    open(&mut s, Preset::Fit(Model::Linear));
    {
        let form = s.state.analysis_form_mut().unwrap();
        form.setup.fit.residuals = true;
        form.add_to_graph = true;
        form.graph = Some(graph);
    }
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(
        !s.state.status().unwrap().is_error(),
        "{:?}",
        s.state.status()
    );
    let plotted = plotted_columns(&s);
    // The source and the fit; the residuals are not plotted.
    assert_eq!(plotted.len(), 2, "{plotted:?}");
    assert_eq!(plotted[0], s.y);
    assert_eq!(columns(&s), 4);

    // A single Ctrl+Z undoes the calculation, its columns and their plot.
    s.state.dispatch(Action::Undo);
    assert!(s.state.tree().calculations().is_empty());
    assert_eq!(columns(&s), 2);
    assert_eq!(plotted_columns(&s), vec![s.y]);
    s.state.dispatch(Action::Redo);
    assert_eq!(plotted_columns(&s).len(), 2);
}

#[test]
fn without_the_box_nothing_is_plotted() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    s.state.dispatch(Action::PlotColumns {
        sheet: s.sheet,
        columns: vec![s.x, s.y],
        plot_type: stokesforge_plot::PlotType::Line,
    });
    open(&mut s, Preset::Fit(Model::Linear));
    s.state.dispatch(Action::ApplyAnalysis);
    assert_eq!(plotted_columns(&s), vec![s.y], "witness: unchecked box");
}

/// #564: OK always keeps the values, one set per series. Witness: putting the
/// "keep" switch back in the core `add_calculation`.
#[test]
fn ok_always_keeps_the_values() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    open(&mut s, Preset::Fit(Model::Linear));
    // No automatic recalculation: the values come from the draft alone.
    s.state.analysis_form_mut().unwrap().auto_recalc = false;
    s.state.dispatch(Action::ApplyAnalysis);
    let tree = s.state.tree().clone();
    let calc = tree.calculations().values().next().expect("a calculation");
    assert_eq!(calc.results.len(), calc.series.len());
    assert!(calc.results.iter().all(|r| !r.values.is_empty()));
    let book = s.state.books()[0].0;
    assert_eq!(s.state.kept_calculations(book, None).len(), 1);
}

/// #564: closing the window keeps nothing: no calculation, no column.
#[test]
fn closing_the_window_keeps_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    let columns_before = columns(&s);
    open(&mut s, Preset::Fit(Model::Linear));
    s.state.dispatch(Action::CloseAnalysis);
    assert!(s.state.tree().calculations().is_empty());
    assert_eq!(columns(&s), columns_before);
}

/// #564 (E3): a baseline is not listed in the Results pane.
#[test]
fn a_baseline_is_not_listed_in_the_results_pane() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    open(&mut s, Preset::BaselineConstant);
    {
        let form = s.state.analysis_form_mut().unwrap();
        form.setup.baseline.constant_point = Some((5.0, 11.0));
    }
    s.state.dispatch(Action::ApplyAnalysis);
    let book = s.state.books()[0].0;
    assert_eq!(
        s.state.tree().calculations().len(),
        1,
        "the baseline exists"
    );
    assert!(s.state.kept_calculations(book, None).is_empty());
}

/// #360: the Y Error column to the right of the Y, unselected, is the sigma of
/// the series (the pairing of the graphs), and ticking the weighting uses it.
#[test]
fn a_fit_takes_the_y_error_column_right_of_the_y_as_its_sigma() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    s.state.dispatch(Action::AddColumn { sheet: s.sheet });
    let error = *s.state.tree().children(s.sheet).unwrap().last().unwrap();
    s.state.dispatch(Action::SetColumnRole {
        column: error,
        role: ColumnRole::YError,
    });
    open(&mut s, Preset::Fit(Model::Linear));
    let form = s.state.analysis_form_mut().unwrap();
    assert_eq!(form.series[0].sigma, Some(error));
    assert!(form.setup.fit.weighted, "ticked by default with an error");
    assert_eq!(form.effective_series()[0].sigma, Some(error));
    form.setup.fit.weighted = false;
    assert_eq!(form.effective_series()[0].sigma, None, "the untick is kept");
}

/// #360: without an error column the box starts unticked.
#[test]
fn a_fit_without_an_error_column_starts_unweighted() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    open(&mut s, Preset::Fit(Model::Linear));
    assert!(!s.state.analysis_form().unwrap().setup.fit.weighted);
}

/// #360: editing an unweighted calculation on a paired series keeps it
/// unweighted (the stored choice wins over the default).
#[test]
fn editing_an_unweighted_fit_on_a_paired_series_stays_unweighted() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    s.state.dispatch(Action::AddColumn { sheet: s.sheet });
    let error = *s.state.tree().children(s.sheet).unwrap().last().unwrap();
    s.state.dispatch(Action::SetColumnRole {
        column: error,
        role: ColumnRole::YError,
    });
    open(&mut s, Preset::Fit(Model::Linear));
    s.state.analysis_form_mut().unwrap().setup.fit.weighted = false;
    s.state.dispatch(Action::ApplyAnalysis);
    let id = only_calculation(&s);
    s.state.dispatch(Action::EditCalculation(id));
    let form = s.state.analysis_form().unwrap();
    assert_eq!(form.series[0].sigma, None);
    assert!(!form.setup.fit.weighted);
}

#[test]
fn analysis_from_a_graph_keeps_x_sigma_styles_layer_group_and_undo() {
    use stokesforge_plot::{LineStyle, PanelSpec, PlotSpec, SeriesSpec};
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    // The series X is deliberately different from the paired X of B.
    s.state.dispatch(Action::AddColumn { sheet: s.sheet });
    let explicit_x = *s.state.tree().children(s.sheet).unwrap().last().unwrap();
    // An implicit abscissa would also give the wrong result: the chosen values
    // really exercise the reading of this other column.
    s._session
        .handle()
        .execute(stokesforge_commands::Command::SetCells {
            column: explicit_x,
            start: 0,
            expected_version: None,
            values: stokesforge_core::ValueBlock::Float(
                (0..11).map(|v| 10.0 + f64::from(v)).collect(),
            ),
        })
        .unwrap();
    s.state.refresh();
    let mut curve = SeriesSpec::new_xy(explicit_x, s.y);
    curve.y_error = Some(s.x);
    curve.group = Some(42);
    curve.line.style = LineStyle::Dash;
    curve.line.width = 3.0;
    let mut panel = PanelSpec::default();
    panel.series.push(curve.clone());
    panel.bottom.auto_range = false;
    panel.bottom.range_min = Some(12.0);
    panel.bottom.range_max = Some(18.0);
    let mut spec = PlotSpec::default().with_panels(vec![PanelSpec::default(), panel]);
    // The test graph is created by the usual command.
    s._session
        .handle()
        .execute(stokesforge_commands::Command::AddGraph {
            parent: s.state.tree().root(),
            name: None,
            spec: spec.clone(),
        })
        .unwrap();
    s.state.refresh();
    let graph = s.state.graphs()[0].0;
    s.state.dispatch(Action::OpenGraphAnalysis {
        preset: Preset::BaselineLine,
        graph,
        series: vec![stokesforge_plot::SeriesRef::new(1, 0)],
        spec: Box::new(spec.clone()),
    });
    let form = s.state.analysis_form().unwrap();
    assert_eq!(
        form.series[0],
        stokesforge_core::SeriesRef {
            x: Some(explicit_x),
            y: s.y,
            sigma: Some(s.x)
        }
    );
    assert!(form.add_to_graph);
    assert_eq!(form.graph, Some(graph));
    assert_eq!(form.graph_source.as_ref().unwrap().0, spec);
    assert_eq!(
        stokesforge_app_state::analysis::series_points(s.state.tree(), &form.series[0]).0[0],
        10.0
    );
    let form = s.state.analysis_form_mut().unwrap();
    form.setup.baseline.points = vec![(10.0, 1.0), (20.0, 21.0)];
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(
        !s.state.status().unwrap().is_error(),
        "{:?}",
        s.state.status()
    );
    spec = match s.state.tree().node(graph).unwrap().kind() {
        stokesforge_core::NodeKind::Graph { spec, .. } => spec.clone(),
        _ => unreachable!(),
    };
    assert!(spec.panels[0].series.is_empty());
    assert!(spec.panels[1].series.len() > 1);
    for result in &spec.panels[1].series[1..] {
        assert_eq!(result.x, Some(explicit_x));
        assert_eq!(result.group, Some(42));
        assert_eq!(result.line, curve.line);
    }
    s.state.dispatch(Action::Undo);
    assert!(s.state.tree().calculations().is_empty());
    assert_eq!(plotted_columns(&s), vec![s.y]);
}

#[test]
fn replacement_keeps_the_column_and_the_successive_plots() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    let before = s.state.tree().clone();
    for constant in [1., 2.] {
        open(&mut s, Preset::BaselineLine);
        let form = s.state.analysis_form_mut().unwrap();
        form.setup.baseline.points = vec![(0., constant), (10., constant)];
        form.replace_original = true;
        s.state.dispatch(Action::ApplyAnalysis);
        assert!(s.state.analysis_form().is_none());
        assert_eq!(columns(&s), 2);
    }
    assert!(s.state.tree().calculations().is_empty());
    assert_eq!(s.state.tree().correction_traces().len(), 2);
    let values = s
        .state
        .tree()
        .get(s.y)
        .unwrap()
        .as_column()
        .unwrap()
        .numeric_view()
        .unwrap();
    assert_eq!(values[0], -2.);
    s.state.dispatch(Action::Undo);
    assert_eq!(s.state.tree().correction_traces().len(), 1);
    s.state.dispatch(Action::Undo);
    assert_eq!(s.state.tree(), &before);
    s.state.dispatch(Action::Redo);
    assert_eq!(s.state.tree().correction_traces().len(), 1);
}

#[test]
fn shared_replacement_waits_for_confirmation_and_cancel_keeps_the_form() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    for _ in 0..2 {
        s.state.dispatch(Action::PlotColumns {
            sheet: s.sheet,
            columns: vec![s.x, s.y],
            plot_type: stokesforge_plot::PlotType::Line,
        });
    }
    open(&mut s, Preset::BaselineLine);
    let form = s.state.analysis_form_mut().unwrap();
    form.setup.baseline.points = vec![(0., 1.), (10., 1.)];
    form.replace_original = true;
    let before = s.state.tree().clone();
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(s.state.pending_analysis_replacement());
    assert_eq!(s.state.tree(), &before);
    s.state.dispatch(Action::ConfirmAnalysisReplacement(false));
    assert!(!s.state.pending_analysis_replacement());
    assert!(s.state.analysis_form().is_some());
    assert_eq!(s.state.tree(), &before);
    s.state.dispatch(Action::ApplyAnalysis);
    s.state.dispatch(Action::ConfirmAnalysisReplacement(true));
    assert!(s.state.analysis_form().is_none());
    assert_eq!(s.state.tree().correction_traces().len(), 1);
    assert_eq!(columns(&s), 2);
}

// ── Recent analyses (#249) ──────────────────────────────────────────────

/// A state whose preferences live in a temporary file: never the real
/// configuration of the machine.
fn with_preferences(s: &mut Setup, dir: &std::path::Path) -> std::path::PathBuf {
    let file = dir.join("preferences.json");
    let preferences =
        stokesforge_app_state::preferences::Preferences::load_from(Some(file.clone()));
    s.state = AppState::new_with_preferences(
        s._session.handle(),
        dir.join("p.stf").display().to_string(),
        preferences,
    )
    .unwrap();
    file
}

fn target(s: &Setup) -> stokesforge_app_state::analysis::RecentTarget {
    stokesforge_app_state::analysis::RecentTarget::Columns {
        sheet: s.sheet,
        columns: vec![s.x, s.y],
    }
}

fn launch_integrate(s: &mut Setup, cumulative: bool) {
    open(s, Preset::Integrate);
    s.state
        .analysis_form_mut()
        .unwrap()
        .setup
        .integrate
        .cumulative = cumulative;
    s.state.dispatch(Action::ApplyAnalysis);
}

#[test]
fn launched_analyses_are_remembered_without_duplicates_and_survive_the_session() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    let file = with_preferences(&mut s, dir.path());
    assert!(s.state.analysis_recent().is_empty());

    launch_integrate(&mut s, false);
    launch_integrate(&mut s, true);
    open(&mut s, Preset::Fit(Model::Polynomial { degree: 3 }));
    s.state.dispatch(Action::ApplyAnalysis);
    assert_eq!(s.state.analysis_recent().len(), 3);
    assert_eq!(
        s.state.analysis_recent()[0].label(),
        "Polynomial Fit (degree 3)"
    );

    // The same analysis takes only one place, moved to the top.
    launch_integrate(&mut s, false);
    assert_eq!(s.state.analysis_recent().len(), 3);
    assert_eq!(s.state.analysis_recent()[0].label(), "Integrate");

    // A fourth pushes out the oldest.
    open(&mut s, Preset::Fit(Model::Gaussian));
    s.state.dispatch(Action::ApplyAnalysis);
    assert_eq!(s.state.analysis_recent().len(), 3);

    // A calculation that fails or is canceled does not count.
    let before = s.state.analysis_recent().to_vec();
    open(&mut s, Preset::Correct);
    s.state.dispatch(Action::ApplyAnalysis);
    s.state.dispatch(Action::CloseAnalysis);
    assert_eq!(s.state.analysis_recent(), before.as_slice());

    // The entries live in the preferences, not in the project.
    let preferences = stokesforge_app_state::preferences::Preferences::load_from(Some(file));
    assert_eq!(preferences.analysis_recent(), before.as_slice());
}

#[test]
fn editing_a_calculation_does_not_change_the_recent_analyses() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    with_preferences(&mut s, dir.path());
    launch_integrate(&mut s, true);
    let before = s.state.analysis_recent().to_vec();
    let id = only_calculation(&s);
    s.state.dispatch(Action::EditCalculation(id));
    s.state
        .analysis_form_mut()
        .unwrap()
        .setup
        .integrate
        .normalize = true;
    s.state.dispatch(Action::ApplyAnalysis);
    assert_eq!(s.state.analysis_recent(), before.as_slice());
}

#[test]
fn a_click_reopens_the_window_with_the_settings_without_the_ranges() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    with_preferences(&mut s, dir.path());
    open(&mut s, Preset::Integrate);
    let form = s.state.analysis_form_mut().unwrap();
    form.setup.integrate.cumulative = true;
    form.setup.integrate.ranges = vec![(2.0, 4.0)];
    s.state.dispatch(Action::ApplyAnalysis);

    let calculations = s.state.tree().calculations().len();
    let target = target(&s);
    s.state.dispatch(Action::OpenRecentAnalysis {
        index: 0,
        run: false,
        target,
    });
    let form = s.state.analysis_form().expect("the window opens");
    assert_eq!(form.kind, OperationKind::Integrate);
    assert!(
        form.setup.integrate.cumulative,
        "the setting is carried over"
    );
    assert!(form.setup.integrate.ranges.is_empty(), "not the range");
    assert_eq!(form.series.len(), 1, "the current selection");
    assert_eq!(
        s.state.tree().calculations().len(),
        calculations,
        "nothing is launched"
    );
}

#[test]
fn ctrl_click_launches_on_the_current_selection_and_undoes_in_one_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    with_preferences(&mut s, dir.path());
    launch_integrate(&mut s, true);
    assert_eq!(s.state.tree().calculations().len(), 1);
    let target = target(&s);
    s.state.dispatch(Action::OpenRecentAnalysis {
        index: 0,
        run: true,
        target,
    });
    assert!(s.state.analysis_form().is_none(), "launched right away");
    assert_eq!(s.state.tree().calculations().len(), 2);
    s.state.dispatch(Action::Undo);
    assert_eq!(s.state.tree().calculations().len(), 1);
}

#[test]
fn ctrl_click_opens_the_window_when_a_reference_column_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    with_preferences(&mut s, dir.path());
    open(&mut s, Preset::Correct);
    // The reference is not a retained setting: it is set in order to launch.
    s.state.analysis_form_mut().unwrap().aux = Some(stokesforge_core::AuxRef { x: None, y: s.x });
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(s.state.analysis_form().is_none());
    let target = target(&s);
    let calculations = s.state.tree().calculations().len();
    s.state.dispatch(Action::OpenRecentAnalysis {
        index: 0,
        run: true,
        target,
    });
    let form = s
        .state
        .analysis_form()
        .expect("the window waits for its column");
    assert!(form.aux.is_none());
    assert_eq!(s.state.tree().calculations().len(), calculations);
}

#[test]
fn ctrl_click_replaces_the_data_directly_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    with_preferences(&mut s, dir.path());
    open(&mut s, Preset::BaselineLine);
    let form = s.state.analysis_form_mut().unwrap();
    form.setup.baseline.points = vec![(0., 1.), (10., 1.)];
    form.replace_original = true;
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(
        s.state.analysis_recent()[0].replace_original,
        "remembered with the settings"
    );
    assert_eq!(s.state.tree().correction_traces().len(), 1);

    let target = target(&s);
    s.state.dispatch(Action::OpenRecentAnalysis {
        index: 0,
        run: true,
        target,
    });
    assert!(s.state.analysis_form().is_none());
    assert_eq!(
        s.state.tree().correction_traces().len(),
        2,
        "replaced a second time"
    );
    let status = s.state.status().unwrap();
    assert!(!status.is_error());
    assert!(status.text.contains("Ctrl+Z"), "{}", status.text);
    s.state.dispatch(Action::Undo);
    assert_eq!(
        s.state.tree().correction_traces().len(),
        1,
        "Ctrl+Z le rattrape"
    );

    // Witness: a plain click applies nothing.
    let target = self::target(&s);
    s.state.dispatch(Action::OpenRecentAnalysis {
        index: 0,
        run: false,
        target,
    });
    assert!(s.state.analysis_form().unwrap().replace_original);
    assert_eq!(s.state.tree().correction_traces().len(), 1);
}

// ── Categories, frozen reference, restoration (#248) ────────────────────

#[test]
fn restoring_the_original_data_overwrites_the_input_and_undoes() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    let original: Vec<f64> = s
        .state
        .tree()
        .get(s.y)
        .unwrap()
        .as_column()
        .unwrap()
        .numeric_view()
        .unwrap()
        .to_vec();
    open(&mut s, Preset::BaselineLine);
    let form = s.state.analysis_form_mut().unwrap();
    form.setup.baseline.points = vec![(0., 1.), (10., 1.)];
    form.replace_original = true;
    s.state.dispatch(Action::ApplyAnalysis);
    let trace = *s.state.tree().correction_traces().keys().next().unwrap();
    let values = |s: &Setup| {
        s.state
            .tree()
            .get(s.y)
            .unwrap()
            .as_column()
            .unwrap()
            .numeric_view()
            .unwrap()
            .to_vec()
    };
    assert_ne!(values(&s), original, "witness: replaced");
    s.state.dispatch(Action::CommitCell {
        column: s.y,
        row: 0,
        text: "999".to_string(),
    });

    s.state.dispatch(Action::RestoreOriginalData(trace));
    assert_eq!(values(&s), original, "the input is overwritten");
    assert!(s.state.tree().correction_traces().is_empty());
    assert!(!s.state.status().is_some_and(|m| m.is_error()));

    s.state.dispatch(Action::Undo);
    assert_eq!(
        values(&s)[0],
        999.0,
        "Ctrl+Z gives back the state before the restoration"
    );
    assert_eq!(s.state.tree().correction_traces().len(), 1);
}

#[test]
fn a_correction_keeps_its_reference_even_if_the_original_column_disappears() {
    let _language = i18n::test_language(Language::English);
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let sheet = project.tree().children(book).unwrap()[0];
    let xs: Vec<f64> = (0..11).map(f64::from).collect();
    let ys: Vec<f64> = xs.iter().map(|x| 2.0 * x + 1.0).collect();
    let mut add = |name: &str, values: &[f64]| {
        project
            .add_column(sheet, None, Some(name), Column::from_f64(values))
            .unwrap()
    };
    let x = add("A", &xs);
    let y = add("B", &ys);
    let reference = add("C", &[2.0; 11]);
    let session = Session::spawn(project, None).unwrap();
    let mut state = AppState::new_with_preferences(
        session.handle(),
        dir.path().join("p.stf").display().to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(Some(
            dir.path().join("prefs.json"),
        )),
    )
    .unwrap();
    state.dispatch(Action::OpenAnalysis {
        preset: Preset::Correct,
        sheet,
        columns: vec![x, y],
    });
    state.analysis_form_mut().unwrap().aux = Some(stokesforge_core::AuxRef {
        x: Some(x),
        y: reference,
    });
    state.dispatch(Action::ApplyAnalysis);
    let id = *state.tree().calculations().keys().next().unwrap();
    let frozen = state.tree().calculation(id).unwrap().aux.clone().unwrap();
    assert_ne!(frozen.y, reference, "the calculation reads a frozen copy");
    assert!(state.tree().is_analysis_copy(frozen.y));
    let corrected = |state: &AppState| {
        let out = state.tree().calculation(id).unwrap().outputs[0]
            .column
            .unwrap();
        state
            .tree()
            .get(out)
            .unwrap()
            .as_column()
            .unwrap()
            .numeric_view()
            .unwrap()
            .to_vec()
    };
    let expected = corrected(&state);

    // The original column is deleted, then the calculation is recalculated by force.
    session
        .handle()
        .execute(stokesforge_commands::Command::RemoveNode { id: reference })
        .unwrap();
    state.dispatch(Action::RecalculateCalculations(vec![id]));
    assert!(state.tree().node(reference).is_none());
    let calc = state.tree().calculation(id).unwrap();
    assert!(calc.stale.is_none(), "nothing is broken: {:?}", calc.stale);
    let bits = |values: Vec<f64>| values.into_iter().map(f64::to_bits).collect::<Vec<_>>();
    assert_eq!(bits(corrected(&state)), bits(expected));

    // The hidden workbook is neither an application workbook nor a row of the
    // Project Manager.
    assert_eq!(state.books().len(), 1);
    assert_eq!(state.project_tree().len(), 1);
    session.shutdown().unwrap();
}

// ---- Low R² warning (#288) --------------------------------------------

use stokesforge_app_state::state::AlertKind;

/// Scrambles the Y column: a linear fit on it has an R² close to 0.
fn scramble(s: &mut Setup) {
    for (row, text) in [
        "0", "100", "0", "100", "0", "100", "0", "100", "0", "100", "0",
    ]
    .into_iter()
    .enumerate()
    {
        s.state.dispatch(Action::CommitCell {
            column: s.y,
            row,
            text: text.to_string(),
        });
    }
}

/// Runs a linear fit with the given settings.
fn fit(s: &mut Setup, dialog: bool) {
    open(s, Preset::Fit(Model::Linear));
    let form = s.state.analysis_form_mut().unwrap();
    form.low_r2_dialog = dialog;
    s.state.dispatch(Action::ApplyAnalysis);
    // A low R² is not a failure: the window closes (unless another alert was
    // already waiting, which `gesture_failed` counts as a failure).
    if !matches!(s.state.alert(), Some(a) if a.kind == AlertKind::SaveFailed) {
        assert!(s.state.analysis_form().is_none(), "the fit was applied");
    }
}

#[test]
fn a_fit_with_a_very_low_r2_opens_the_dialog() {
    {
        let dir = tempfile::tempdir().unwrap();
        let mut s = setup(dir.path());
        scramble(&mut s);
        fit(&mut s, true);
        let alert = s.state.alert().expect("R² < 0.6 opens the dialog");
        assert_eq!(alert.kind, AlertKind::LowRSquared);
        assert!(alert.message.contains("R² < 0.6"), "{}", alert.message);
        assert!(alert.message.contains("1 fit"), "{}", alert.message);
    }
}

#[test]
fn a_good_fit_opens_no_dialog() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    fit(&mut s, true);
    assert!(s.state.alert().is_none());
}

#[test]
fn the_application_preference_turns_the_dialog_off() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    with_preferences(&mut s, dir.path());
    s.state.dispatch(Action::SetAnalysisLowR2Dialog(false));
    assert!(!s.state.analysis_low_r2_dialog());
    scramble(&mut s);
    fit(&mut s, true);
    assert!(s.state.alert().is_none());
    fit(&mut s, true);
    assert!(s.state.alert().is_none());
}

#[test]
fn the_calculation_setting_turns_the_dialog_off() {
    {
        let dir = tempfile::tempdir().unwrap();
        let mut s = setup(dir.path());
        scramble(&mut s);
        fit(&mut s, false);
        assert!(s.state.alert().is_none());
    }
}

#[test]
fn the_live_preview_never_opens_the_dialog() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    scramble(&mut s);
    open(&mut s, Preset::Fit(Model::Linear));
    let form = s.state.analysis_form().unwrap();
    let _ = form.preview(s.state.tree());
    s.state.refresh();
    assert!(s.state.alert().is_none());
}

#[test]
fn every_recalculation_with_a_new_low_r2_reopens_the_dialog() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    fit(&mut s, true);
    assert!(s.state.alert().is_none());
    // Automatic recalculation after a data edit.
    scramble(&mut s);
    assert_eq!(
        s.state.alert().map(|a| a.kind),
        Some(AlertKind::LowRSquared)
    );
    s.state.dispatch(Action::DismissAlert);
    // Nothing changed: no new dialog on every frame.
    s.state.refresh();
    assert!(s.state.alert().is_none());
    // A fresh result, still very low: the dialog comes back.
    s.state.dispatch(Action::CommitCell {
        column: s.y,
        row: 0,
        text: "50".to_string(),
    });
    assert_eq!(
        s.state.alert().map(|a| a.kind),
        Some(AlertKind::LowRSquared)
    );
}

#[test]
fn a_low_r2_never_replaces_an_alert_already_waiting() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    scramble(&mut s);
    s.state.set_path(dir.path().display().to_string()); // a folder: saving fails
    s.state.dispatch(Action::Save);
    assert_eq!(s.state.alert().map(|a| a.kind), Some(AlertKind::SaveFailed));
    fit(&mut s, true);
    assert_eq!(s.state.alert().map(|a| a.kind), Some(AlertKind::SaveFailed));
}

#[test]
fn several_failing_calculations_make_one_dialog_that_counts_them_by_type() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    fit(&mut s, true);
    fit(&mut s, true);
    assert!(s.state.alert().is_none());
    scramble(&mut s);
    // A single recalculation, two calculations at fault: a single dialog.
    let alert = s.state.alert().expect("one dialog");
    assert_eq!(alert.kind, AlertKind::LowRSquared);
    // One counter per type (#290), plus "first line and N others".
    assert!(alert.message.contains("2 fits"), "{}", alert.message);
    assert!(!alert.message.contains("other"), "{}", alert.message);
}

#[test]
fn opening_a_project_with_a_low_r2_is_not_a_recalculation() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    scramble(&mut s);
    fit(&mut s, true);
    s.state.dispatch(Action::DismissAlert);
    let again = AppState::new_with_preferences(
        s._session.handle(),
        dir.path().join("p.stf").display().to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(None),
    )
    .unwrap();
    assert!(again.alert().is_none());
}

// ---- Project low R² badge and grouped dialog (#290) -------------------

use stokesforge_app_state::r_squared::LowRSquaredGroup;

/// Puts Y back on `y = 2x + 1` (good R² for any linear fit).
fn restore(s: &mut Setup) {
    for row in 0..11 {
        s.state.dispatch(Action::CommitCell {
            column: s.y,
            row,
            text: (2 * row + 1).to_string(),
        });
    }
}

fn groups(s: &Setup) -> Vec<(OperationKind, usize)> {
    s.state
        .low_r2_groups()
        .iter()
        .map(|g: &LowRSquaredGroup| (g.kind, g.count))
        .collect()
}

#[test]
fn the_badge_counts_low_r2_even_when_the_dialog_is_off_by_the_calculation_setting() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    scramble(&mut s);
    fit(&mut s, false);
    assert!(s.state.alert().is_none());
    assert_eq!(s.state.low_r2_total(), 1);
    assert_eq!(groups(&s), vec![(OperationKind::Fit, 1)]);
}

#[test]
fn the_badge_counts_low_r2_even_when_the_dialog_is_off_by_the_preference() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    with_preferences(&mut s, dir.path());
    s.state.dispatch(Action::SetAnalysisLowR2Dialog(false));
    scramble(&mut s);
    fit(&mut s, true);
    assert!(s.state.alert().is_none());
    assert_eq!(s.state.low_r2_total(), 1);
}

#[test]
fn the_badge_counts_what_an_alert_already_waiting_kept_the_dialog_from_saying() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    scramble(&mut s);
    s.state.set_path(dir.path().display().to_string());
    s.state.dispatch(Action::Save);
    fit(&mut s, true);
    assert_eq!(s.state.alert().map(|a| a.kind), Some(AlertKind::SaveFailed));
    assert_eq!(s.state.low_r2_total(), 1);
}

#[test]
fn the_badge_stays_when_the_dialog_opens_and_after_it_closes() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    scramble(&mut s);
    fit(&mut s, true);
    assert_eq!(
        s.state.alert().map(|a| a.kind),
        Some(AlertKind::LowRSquared)
    );
    assert_eq!(s.state.low_r2_total(), 1);
    s.state.dispatch(Action::DismissAlert);
    assert_eq!(s.state.low_r2_total(), 1, "a state, not an event");
}

#[test]
fn the_badge_ignores_good_fits() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    fit(&mut s, true);
    assert_eq!(s.state.low_r2_total(), 0);
    assert!(s.state.low_r2_groups().is_empty());
}

#[test]
fn the_badge_goes_when_the_r2_rises_again_or_the_calculation_is_undone() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    scramble(&mut s);
    fit(&mut s, false);
    assert_eq!(s.state.low_r2_total(), 1);
    // The data become good again: the automatic recalculation raises R².
    restore(&mut s);
    assert_eq!(s.state.low_r2_total(), 0);
    // Scramble them again, then undo the calculation.
    scramble(&mut s);
    assert_eq!(s.state.low_r2_total(), 1);
    let id = only_calculation(&s);
    s.state.dispatch(Action::RequestDeleteCalculation(id));
    s.state.dispatch(Action::ConfirmDeleteCalculation(
        CalculationDelete::WithColumns,
    ));
    assert_eq!(s.state.low_r2_total(), 0);
    s.state.dispatch(Action::Undo);
    assert_eq!(s.state.low_r2_total(), 1, "undo brings it back");
}

#[test]
fn the_badge_list_opens_closes_and_never_touches_the_alert() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    s.state.dispatch(Action::OpenLowR2List);
    assert!(!s.state.low_r2_list_open(), "nothing to list");
    scramble(&mut s);
    s.state.set_path(dir.path().display().to_string());
    s.state.dispatch(Action::Save);
    fit(&mut s, true);
    s.state.dispatch(Action::OpenLowR2List);
    assert!(s.state.low_r2_list_open());
    assert_eq!(s.state.alert().map(|a| a.kind), Some(AlertKind::SaveFailed));
    assert!(s.state.low_r2_list_text().contains("1 fit"));
    s.state.dispatch(Action::CloseLowR2List);
    assert!(!s.state.low_r2_list_open());
    // The list closes by itself when nothing is low any more.
    s.state.dispatch(Action::OpenLowR2List);
    restore(&mut s);
    assert!(!s.state.low_r2_list_open());
}

#[test]
fn the_badge_groups_two_types_in_the_fixed_order_of_the_types() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup_points(dir.path(), 40);
    // Steps of five rows at 0 then at 100: noise with a low R² (< 0.6)
    // whose peak decomposition converges. The sawtooth (0, 100, 0, 100...)
    // does not converge in 400 iterations, on any platform (#332).
    for row in 0..40 {
        s.state.dispatch(Action::CommitCell {
            column: s.y,
            row,
            text: if (row / 5) % 2 == 0 { "0" } else { "100" }.to_string(),
        });
    }
    // Peaks first, then the fit: the order of appearance does not matter.
    open(&mut s, Preset::Peaks);
    let form = s.state.analysis_form_mut().unwrap();
    form.low_r2_dialog = false;
    s.state.dispatch(Action::ApplyAnalysis);
    fit(&mut s, false);
    fit(&mut s, false);
    assert_eq!(
        groups(&s),
        vec![(OperationKind::Fit, 2), (OperationKind::Peaks, 1)]
    );
    assert_eq!(s.state.low_r2_total(), 3);
    let text = s.state.low_r2_list_text();
    let (fit_at, peaks_at) = (
        text.find("2 fits").unwrap(),
        text.find("1 peak decomposition"),
    );
    assert!(peaks_at.is_some_and(|at| fit_at < at), "{text}");
}

#[test]
fn a_calculation_with_two_failing_series_counts_two() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    s.state.dispatch(Action::AddColumn { sheet: s.sheet });
    let y2 = *s.state.tree().children(s.sheet).unwrap().last().unwrap();
    for row in 0..11 {
        s.state.dispatch(Action::CommitCell {
            column: y2,
            row,
            text: if row % 2 == 0 { "0" } else { "100" }.to_string(),
        });
    }
    scramble(&mut s);
    s.state.dispatch(Action::OpenAnalysis {
        preset: Preset::Fit(Model::Linear),
        sheet: s.sheet,
        columns: vec![s.x, s.y, y2],
    });
    let form = s.state.analysis_form_mut().unwrap();
    assert_eq!(form.series.len(), 2);
    form.low_r2_dialog = false;
    s.state.dispatch(Action::ApplyAnalysis);
    assert_eq!(s.state.tree().calculations().len(), 1, "one calculation");
    assert_eq!(groups(&s), vec![(OperationKind::Fit, 2)]);
}

// ---- Hardening of the low R² warning (#288) ---------------------------

fn kind_of_alert(s: &Setup) -> Option<AlertKind> {
    s.state.alert().map(|a| a.kind)
}

/// The two switches (application preference, calculation setting) combine
/// as AND: the dialog only opens if neither has turned it off. Full table,
/// for a calculation that keeps its values and for a "Show" calculation.
#[test]
fn the_dialog_requires_the_preference_on_and_the_calculation_setting_on() {
    {
        for (preference, setting) in [(true, true), (true, false), (false, true), (false, false)] {
            let dir = tempfile::tempdir().unwrap();
            let mut s = setup(dir.path());
            with_preferences(&mut s, dir.path());
            s.state.dispatch(Action::SetAnalysisLowR2Dialog(preference));
            assert_eq!(s.state.analysis_low_r2_dialog(), preference);
            scramble(&mut s);
            fit(&mut s, setting);
            let expected = (preference && setting).then_some(AlertKind::LowRSquared);
            assert_eq!(
                kind_of_alert(&s),
                expected,
                "preference = {preference}, calculation = {setting}"
            );
        }
    }
}

#[test]
fn the_dialog_message_is_the_grouped_summary() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    scramble(&mut s);
    fit(&mut s, true);
    let message = s.state.alert().unwrap().message.clone();
    assert_eq!(
        message,
        stokesforge_app_state::r_squared::summary_text(&[LowRSquaredGroup {
            kind: OperationKind::Fit,
            count: 1
        }])
    );
}

/// `DismissAlert` closes the dialog; opening is not a failure of the gesture
/// (the form closed, no error in the footer).
#[test]
fn the_dialog_closes_and_does_not_count_as_a_failure() {
    {
        let dir = tempfile::tempdir().unwrap();
        let mut s = setup(dir.path());
        scramble(&mut s);
        open(&mut s, Preset::Fit(Model::Linear));
        s.state.dispatch(Action::ApplyAnalysis);
        assert_eq!(kind_of_alert(&s), Some(AlertKind::LowRSquared));
        assert!(s.state.analysis_form().is_none(), "the window closed");
        assert!(s.state.dialog_error().is_none(), "the window closed");
        s.state.dispatch(Action::DismissAlert);
        assert!(s.state.alert().is_none());
    }
}

/// No dialog at the first snapshot of an opened project, nor at a later
/// snapshot that changes nothing to the result (seeding of the fingerprint).
#[test]
fn a_project_opened_with_a_low_r2_reopens_nothing_on_later_snapshots() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    scramble(&mut s);
    fit(&mut s, true);
    s.state.dispatch(Action::DismissAlert);
    let mut again = AppState::new_with_preferences(
        s._session.handle(),
        dir.path().join("p.stf").display().to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(None),
    )
    .unwrap();
    assert!(again.alert().is_none());
    assert_eq!(again.low_r2_total(), 1, "the badge, for its part, says it");
    again.dispatch(Action::AddColumn { sheet: s.sheet });
    assert!(again.alert().is_none(), "R² unchanged: seeded at opening");
    again.refresh();
    assert!(again.alert().is_none());
}

/// An unchanged snapshot does not reopen the dialog; but an R² that goes back
/// above the threshold then drops again (same value as before) is a fresh result.
#[test]
fn the_dialog_reopens_when_r2_rises_then_falls_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    // A single edit is enough to make R² drop (outlier in the center: the
    // slope does not move) and a single one to restore it.
    let edit = |s: &mut Setup, text: &str| {
        s.state.dispatch(Action::CommitCell {
            column: s.y,
            row: 5,
            text: text.to_string(),
        });
    };
    fit(&mut s, true);
    assert!(s.state.alert().is_none());
    edit(&mut s, "1000000");
    assert_eq!(kind_of_alert(&s), Some(AlertKind::LowRSquared));
    s.state.dispatch(Action::DismissAlert);
    s.state.refresh();
    s.state.dispatch(Action::AddColumn { sheet: s.sheet });
    assert!(s.state.alert().is_none(), "snapshot unchanged");
    edit(&mut s, "11");
    assert!(s.state.alert().is_none());
    assert_eq!(s.state.low_r2_total(), 0);
    edit(&mut s, "1000000");
    assert_eq!(
        kind_of_alert(&s),
        Some(AlertKind::LowRSquared),
        "same R² as before, but the fingerprint had been purged"
    );
}

/// A deleted calculation is purged from the memory of seen R²: restored by
/// undo, it counts as new; redoing it says nothing.
#[test]
fn a_deleted_calculation_is_purged_from_memory_and_undo_reports_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    scramble(&mut s);
    fit(&mut s, true);
    s.state.dispatch(Action::DismissAlert);
    let id = only_calculation(&s);
    s.state.dispatch(Action::RequestDeleteCalculation(id));
    s.state.dispatch(Action::ConfirmDeleteCalculation(
        CalculationDelete::WithColumns,
    ));
    assert!(s.state.alert().is_none());
    s.state.dispatch(Action::Undo);
    assert_eq!(kind_of_alert(&s), Some(AlertKind::LowRSquared));
    s.state.dispatch(Action::DismissAlert);
    s.state.dispatch(Action::Redo);
    assert!(s.state.alert().is_none());
    assert_eq!(s.state.low_r2_total(), 0);
}

/// Pins the current behavior: an alert already there is not overwritten, and
/// the warning is lost (the fingerprint is updated without a dialog); only the
/// badge keeps it.
#[test]
fn an_existing_alert_is_not_overwritten_and_the_warning_is_lost() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    scramble(&mut s);
    s.state.set_path(dir.path().display().to_string());
    s.state.dispatch(Action::Save);
    assert_eq!(kind_of_alert(&s), Some(AlertKind::SaveFailed));
    fit(&mut s, true);
    assert_eq!(kind_of_alert(&s), Some(AlertKind::SaveFailed));
    s.state.dispatch(Action::DismissAlert);
    s.state.dispatch(Action::AddColumn { sheet: s.sheet });
    s.state.refresh();
    assert!(s.state.alert().is_none(), "lost: no catch-up");
    assert_eq!(s.state.low_r2_total(), 1, "the badge keeps it");
}

/// A good fit that stays good says nothing, even after edits.
#[test]
fn a_good_fit_stays_silent_after_editing() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    fit(&mut s, true);
    s.state.dispatch(Action::CommitCell {
        column: s.y,
        row: 3,
        text: "7.1".to_string(),
    });
    assert!(s.state.alert().is_none());
    assert_eq!(s.state.low_r2_total(), 0);
}

#[test]
fn the_preference_updates_the_state_and_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    let file = with_preferences(&mut s, dir.path());
    assert!(s.state.analysis_low_r2_dialog(), "active by default");
    s.state.dispatch(Action::SetAnalysisLowR2Dialog(false));
    assert!(!s.state.analysis_low_r2_dialog());
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(json["analysis_low_r2_dialog"], serde_json::json!(false));
    s.state.dispatch(Action::SetAnalysisLowR2Dialog(true));
    assert!(s.state.analysis_low_r2_dialog());
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(json["analysis_low_r2_dialog"], serde_json::json!(true));
}

#[test]
fn a_write_error_on_the_preference_is_reported_and_the_state_is_applied() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    // The parent "folder" of the file is a file: writing fails.
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, "x").unwrap();
    s.state = AppState::new_with_preferences(
        s._session.handle(),
        dir.path().join("p.stf").display().to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(Some(
            blocker.join("preferences.json"),
        )),
    )
    .unwrap();
    s.state.dispatch(Action::SetAnalysisLowR2Dialog(false));
    let status = s.state.status().expect("an error message");
    assert!(status.is_error());
    assert!(
        status.text.starts_with("Could not save the preferences:"),
        "{}",
        status.text
    );
    assert!(!s.state.analysis_low_r2_dialog(), "valid for the session");
}

// ---- Hardening of the badge and the grouped dialog (#290) -------------

/// The dialog and the badge list say the same thing, word for word: a
/// single recalculation drops two fits (the two-type case is read in
/// `low_r2_project.rs`, peaks not recalculating by themselves).
#[test]
fn the_dialog_and_the_badge_list_have_the_same_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    fit(&mut s, true);
    fit(&mut s, true);
    scramble(&mut s);
    assert_eq!(groups(&s), vec![(OperationKind::Fit, 2)]);
    let dialog_alert = s.state.alert().expect("a dialog").message.clone();
    assert_eq!(dialog_alert, s.state.low_r2_list_text());
    assert!(dialog_alert.contains("2 fits"), "{dialog_alert}");
}

/// The open list closes by itself when the last low calculation is
/// deleted, and reopens on undo only on request.
#[test]
fn the_list_closes_when_the_last_low_r2_calculation_is_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    scramble(&mut s);
    fit(&mut s, false);
    s.state.dispatch(Action::OpenLowR2List);
    assert!(s.state.low_r2_list_open());
    let id = only_calculation(&s);
    s.state.dispatch(Action::RequestDeleteCalculation(id));
    s.state.dispatch(Action::ConfirmDeleteCalculation(
        CalculationDelete::WithColumns,
    ));
    assert_eq!(s.state.low_r2_total(), 0);
    assert!(!s.state.low_r2_list_open(), "closed with the last count");
    s.state.dispatch(Action::Undo);
    assert_eq!(s.state.low_r2_total(), 1);
    assert!(!s.state.low_r2_list_open(), "not reopened by itself");
    // Open twice, close twice: idempotent.
    s.state.dispatch(Action::OpenLowR2List);
    s.state.dispatch(Action::OpenLowR2List);
    assert!(s.state.low_r2_list_open());
    s.state.dispatch(Action::CloseLowR2List);
    s.state.dispatch(Action::CloseLowR2List);
    assert!(!s.state.low_r2_list_open());
}

/// #438, C2: a stored Fit whose model holds a number beyond the f64 range stays
/// in the project, but a range-handle drag is refused: nothing changes, nothing
/// enters the history, and the status bar says why. No carve-out for a model
/// the drag leaves unchanged.
#[test]
fn dragging_a_handle_of_a_stored_fit_with_an_out_of_range_number_is_refused() {
    use stokesforge_analysis::fit::FitSpec;
    use stokesforge_analysis::ops::Operation;
    use stokesforge_core::{CalculationDraft, SeriesRef};
    for (formula, word) in [("a*x+1e400", "too large"), ("a*x+1e-400", "too small")] {
        let dir = tempfile::tempdir().unwrap();
        let mut s = setup(dir.path());
        let model = Model::Custom {
            formula: formula.to_string(),
        };
        // Hand-stored, as a file written before the check would hold it.
        let mut project = Project::new("P").unwrap();
        let book = project.add_workbook(project.root(), Some("Book")).unwrap();
        let sheet = project.tree().children(book).unwrap()[0];
        let xs: Vec<f64> = (0..11).map(f64::from).collect();
        let x = project
            .add_column(sheet, None, Some("A"), Column::from_f64(&xs))
            .unwrap();
        let y = project
            .add_column(sheet, None, Some("B"), Column::from_f64(&xs))
            .unwrap();
        project
            .add_calculation(CalculationDraft {
                destination: None,
                operation: Operation::Fit {
                    spec: FitSpec {
                        model: model.clone(),
                        params: vec![],
                    },
                    range: Some((2.0, 8.0)),
                    residuals: false,
                },
                series: vec![SeriesRef {
                    x: Some(x),
                    y,
                    sigma: None,
                }],
                aux: None,
                references: Vec::new(),
                outputs: vec![],
                results: vec![],
                auto_recalc: false,
                low_r2_dialog: false,
            })
            .unwrap();
        let session = Session::spawn(project, None).unwrap();
        s.state = AppState::new_with_preferences(
            session.handle(),
            dir.path().join("q.stf").display().to_string(),
            stokesforge_app_state::preferences::Preferences::load_from(None),
        )
        .unwrap();
        s._session = session;
        let id = only_calculation(&s);
        let stored = |s: &Setup| s.state.tree().calculation(id).unwrap().operation.clone();
        let before = stored(&s);
        let revision = s.state.revision();
        assert!(!s.state.can_undo());

        s.state.dispatch(Action::MoveCalculationHandle {
            calculation: id,
            slot: HandleSlot::Edge(RangeSet::Fit, 0, Edge::Hi),
            x: 6.0,
            y: 0.0,
        });
        let status = s.state.status().expect("a sentence in the status bar");
        assert!(status.is_error(), "{formula}");
        assert!(
            status.text.contains(formula.split('+').nth(1).unwrap()) && status.text.contains(word),
            "{}",
            status.text
        );
        assert_eq!(stored(&s), before, "{formula}: the model is untouched");
        assert!(
            !s.state.can_undo(),
            "{formula}: nothing entered the history"
        );
        assert_eq!(s.state.revision(), revision, "{formula}");
    }
}

/// #529, L5: an analysis result plotted on its graph that goes beyond the
/// written ranges widens them in a step of its own, after the analysis macro:
/// one Ctrl+Z restores the ranges and keeps the result, a second one removes it.
#[test]
fn an_analysis_result_beyond_the_ranges_widens_them_in_a_second_step() {
    use stokesforge_commands::{HistoryLabel, PlotEditKind};
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    s.state.dispatch(Action::PlotColumns {
        sheet: s.sheet,
        columns: vec![s.x, s.y],
        plot_type: stokesforge_plot::PlotType::Line,
    });
    let graph = s.state.graphs()[0].0;
    let spec = s.state.plot_spec(graph).unwrap();
    let top_before = spec.panels[0].left.range_max.expect("written at creation");
    s.state.dispatch(Action::OpenGraphAnalysis {
        preset: Preset::BaselineLine,
        graph,
        series: vec![stokesforge_plot::SeriesRef::new(0, 0)],
        spec: Box::new(spec.clone()),
    });
    // The baseline climbs to 1000 while Y = 2x + 1 stays under 21.
    s.state.analysis_form_mut().unwrap().setup.baseline.points = vec![(0.0, 1.0), (10.0, 1000.0)];
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(
        !s.state.status().unwrap().is_error(),
        "{:?}",
        s.state.status()
    );
    let widened = s.state.plot_spec(graph).unwrap();
    assert!(widened.panels[0].series.len() > spec.panels[0].series.len());
    // The corrected curve (Y minus the baseline) dives to about -990: the
    // bottom moves, the top keeps its written value.
    assert!(widened.panels[0].left.range_min.unwrap() < -900.0);
    assert_eq!(widened.panels[0].left.range_max, Some(top_before));
    assert_eq!(
        s.state.snapshot().history.undo_label,
        Some(HistoryLabel::EditPlotSpec(PlotEditKind::WidenRanges)),
        "the widening is its own step, after the analysis entry"
    );
    s.state.dispatch(Action::Undo);
    let back = s.state.plot_spec(graph).unwrap();
    assert_eq!(back.panels[0].left.range_max, Some(top_before));
    assert_eq!(
        back.panels[0].series.len(),
        widened.panels[0].series.len(),
        "the result is still plotted"
    );
    s.state.dispatch(Action::Undo);
    assert_eq!(
        s.state.plot_spec(graph).unwrap().panels[0].series.len(),
        spec.panels[0].series.len(),
        "the second Ctrl+Z removes the result"
    );
}

/// #576: the data of an out-of-date graph are taken after the answer, so a
/// recalculation travels; "without warning" concerns the image only.
#[test]
fn the_data_of_a_copied_figure_are_taken_after_the_answer() {
    use stokesforge_app_state::state::StaleExport;
    use stokesforge_persistence::graph_payload::{decode, extract};
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    // The picture carrier of #576 on every platform: on Windows the copy is the
    // OLE object by default (#579, `tests/copy_object.rs`).
    s.state.set_copy_object_only(false);
    s.state.dispatch(Action::PlotColumns {
        sheet: s.sheet,
        columns: vec![s.x, s.y],
        plot_type: stokesforge_plot::PlotType::Line,
    });
    let graph = s.state.graphs()[0].0;
    open(&mut s, Preset::Fit(Model::Linear));
    {
        let form = s.state.analysis_form_mut().unwrap();
        form.auto_recalc = false;
        form.auto_recalc_chosen = true;
        form.add_to_graph = true;
        form.graph = Some(graph);
    }
    s.state.dispatch(Action::ApplyAnalysis);
    s.state.dispatch(Action::CommitCell {
        column: s.y,
        row: 0,
        text: "50".into(),
    });
    let spec = stokesforge_core::compose::current_plot_spec(s.state.tree(), graph).unwrap();
    for (choice, still_stale) in [
        (StaleExport::WithoutWarning, true),
        (StaleExport::Recalculate, false),
    ] {
        s.state.dispatch(Action::CopyGraphWithData {
            graph,
            spec: Box::new(spec.clone()),
        });
        assert_eq!(s.state.pending_stale_export(), Some(1));
        assert!(s.state.take_figure_clipboard().is_none(), "asked first");
        s.state.dispatch(Action::ConfirmStaleExport(choice));
        let figures = s.state.take_figure_clipboard().expect("copied");
        let payload = extract(&figures[0].bytes).unwrap().expect("data");
        let (carried, _) = decode(&payload).unwrap();
        let tree = carried.tree();
        let stale = tree.calculations().values().any(|c| c.stale.is_some());
        assert_eq!(stale, still_stale, "{choice:?}");
        let warned = tree.walk_all().into_iter().any(|id| {
            matches!(tree.node(id).map(|n| n.kind()),
                Some(stokesforge_core::NodeKind::Graph { spec, .. }) if spec.stale_warning)
        });
        assert!(warned, "the carried graph keeps its warning");
    }
}

#[test]
fn the_output_of_the_calculation_being_edited_cannot_be_its_reference() {
    use stokesforge_app_state::analysis::{aux_pick_verdict, AuxRefusal};
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    launch_integrate(&mut s, true);
    let id = only_calculation(&s);
    let tree = s.state.tree();
    let calc = tree.calculation(id).unwrap();
    let output = calc.outputs.iter().find_map(|o| o.column).unwrap();
    let series = calc.series.clone();
    assert_eq!(
        aux_pick_verdict(tree, &series, Some(id), output).unwrap_err(),
        AuxRefusal::OwnOutput
    );
    assert!(
        aux_pick_verdict(tree, &series, None, output).is_ok(),
        "another calculation may read it"
    );
}

// ---- The pick mode (#630) -------------------------------------------------

/// The `setup` project plus a folder `F` holding a workbook `Ref` with two
/// sheets: a Y column `R` (numbers), a text column `T` on the first, and a second
/// sheet to browse to.
struct Picking {
    s: Setup,
    book: NodeId,
    sheet: NodeId,
    sheet2: NodeId,
    reference: NodeId,
    text: NodeId,
}

fn picking(dir: &std::path::Path) -> Picking {
    let language = i18n::test_language(Language::English);
    let mut project = Project::new("P").unwrap();
    let book0 = project.add_workbook(project.root(), Some("Book")).unwrap();
    let sheet0 = project.tree().children(book0).unwrap()[0];
    let xs: Vec<f64> = (0..11).map(f64::from).collect();
    let ys: Vec<f64> = xs.iter().map(|x| 2.0 * x + 1.0).collect();
    let x = project
        .add_column(sheet0, None, Some("A"), Column::from_f64(&xs))
        .unwrap();
    let y = project
        .add_column(sheet0, None, Some("B"), Column::from_f64(&ys))
        .unwrap();
    project
        .set_column_meta(
            x,
            ColumnMeta {
                role: ColumnRole::X,
                ..ColumnMeta::default()
            },
        )
        .unwrap();
    let folder = project.add_folder(project.root(), "F").unwrap();
    let book = project.add_workbook(folder, Some("Ref")).unwrap();
    let sheet = project.tree().children(book).unwrap()[0];
    let sheet2 = project.add_worksheet(book, Some("Second")).unwrap();
    let reference = project
        .add_column(sheet, None, Some("R"), Column::from_f64(&ys))
        .unwrap();
    let text = project
        .add_column(
            sheet,
            None,
            Some("T"),
            Column::from_text(&[Some("a".to_string()), Some("b".to_string())]),
        )
        .unwrap();
    let session = Session::spawn(project, None).unwrap();
    let state = AppState::new_with_preferences(
        session.handle(),
        dir.join("p.stf").display().to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(None),
    )
    .unwrap();
    let mut picking = Picking {
        s: Setup {
            _language: language,
            _session: session,
            state,
            sheet: sheet0,
            x,
            y,
        },
        book,
        sheet,
        sheet2,
        reference,
        text,
    };
    open(&mut picking.s, Preset::Correct);
    picking
}

fn aux_y(p: &Picking) -> Option<NodeId> {
    p.s.state.analysis_form().unwrap().aux.as_ref().map(|a| a.y)
}

#[test]
fn a_picked_column_of_another_folder_fills_the_field_and_the_form_stays_open() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = picking(dir.path());
    p.s.state.dispatch(Action::StartAuxPick);
    assert!(p.s.state.picking());
    assert!(
        p.s.state.open_dialog().is_none(),
        "the analysis window is hidden, not a dialog that refuses detached windows"
    );
    p.s.state.dispatch(Action::SelectPickColumn(p.reference));
    assert_eq!(p.s.state.pick_mode().unwrap().selected(), Some(p.reference));
    assert_eq!(aux_y(&p), None, "selected is not confirmed");
    p.s.state.dispatch(Action::ConfirmPick);
    assert!(!p.s.state.picking(), "witness: Confirm ends the mode");
    assert_eq!(aux_y(&p), Some(p.reference), "witness: Confirm sets aux");
    assert!(p.s.state.analysis_form().is_some());
    // Create freezes the picked reference into the calculation.
    p.s.state.dispatch(Action::ApplyAnalysis);
    assert!(p.s.state.dialog_error().is_none());
    assert_eq!(p.s.state.tree().calculations().len(), 1);
}

#[test]
fn confirming_without_a_selection_does_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = picking(dir.path());
    p.s.state.dispatch(Action::StartAuxPick);
    p.s.state.dispatch(Action::ConfirmPick);
    assert!(p.s.state.picking());
    assert_eq!(aux_y(&p), None);
}

#[test]
fn a_double_click_on_a_letter_picks_the_column_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = picking(dir.path());
    p.s.state.dispatch(Action::StartAuxPick);
    p.s.state.dispatch(Action::PickColumnNow(p.reference));
    assert_eq!(aux_y(&p), Some(p.reference));
    assert!(!p.s.state.picking());
}

#[test]
fn escape_ends_the_pick_and_the_form_comes_back_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = picking(dir.path());
    p.s.state.dispatch(Action::StartAuxPick);
    p.s.state.dispatch(Action::SelectPickColumn(p.reference));
    p.s.state.dispatch(Action::CancelPick);
    assert!(!p.s.state.picking());
    assert_eq!(aux_y(&p), None, "aux unchanged");
    assert!(
        p.s.state.analysis_form().is_some(),
        "witness: Cancel is not CloseAnalysis"
    );
}

#[test]
fn a_refused_column_is_not_selected_and_a_double_click_on_it_does_nothing() {
    use stokesforge_app_state::analysis::AuxRefusal;
    let dir = tempfile::tempdir().unwrap();
    let mut p = picking(dir.path());
    p.s.state.dispatch(Action::StartAuxPick);
    for (column, why) in [
        (p.text, AuxRefusal::NotNumeric),
        (p.s.y, AuxRefusal::AnalysedSeries),
        (p.s.x, AuxRefusal::NotY),
        (p.sheet, AuxRefusal::NotAColumn),
    ] {
        assert_eq!(p.s.state.pick_verdict(column), Err(why));
        p.s.state.dispatch(Action::SelectPickColumn(column));
        assert_eq!(p.s.state.pick_mode().unwrap().selected(), None, "{why:?}");
        p.s.state.dispatch(Action::PickColumnNow(column));
        assert!(p.s.state.picking(), "{why:?}");
        assert_eq!(aux_y(&p), None);
    }
}

#[test]
fn the_pick_mode_refuses_every_edit_and_counts_the_refusals() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = picking(dir.path());
    p.s.state.dispatch(Action::CommitCell {
        column: p.s.y,
        row: 0,
        text: "7".into(),
    });
    p.s.state.dispatch(Action::StartAuxPick);
    let revision = p.s.state.revision();
    let undo = p.s.state.snapshot().history.undo_label.clone();
    let before = p.s.state.pick_refusal_count();
    p.s.state.dispatch(Action::CommitCell {
        column: p.s.y,
        row: 1,
        text: "9".into(),
    });
    p.s.state.dispatch(Action::Undo);
    p.s.state.dispatch(Action::DeleteObjects(vec![p.reference]));
    p.s.state.dispatch(Action::CloseAnalysis);
    assert_eq!(p.s.state.pick_refusal_count(), before + 4);
    assert_eq!(p.s.state.revision(), revision, "no command ran");
    assert_eq!(p.s.state.snapshot().history.undo_label, undo);
    assert!(p.s.state.tree().node(p.reference).is_some());
    assert!(p.s.state.analysis_form().is_some());
    // Navigation is not refused.
    p.s.state.dispatch(Action::SelectSheet(p.sheet2));
    assert_eq!(p.s.state.pick_refusal_count(), before + 4);
    assert_eq!(p.s.state.selected_sheet_in(p.book), Some(p.sheet2));
}

#[test]
fn the_sheet_each_workbook_shows_stays_as_left_when_the_pick_ends() {
    for end in [
        Action::CancelPick,
        Action::PickColumnNow(NodeId::from_raw(0)),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut p = picking(dir.path());
        assert_eq!(p.s.state.selected_sheet_in(p.book), Some(p.sheet));
        p.s.state.dispatch(Action::StartAuxPick);
        p.s.state.dispatch(Action::SelectSheet(p.sheet2));
        assert_eq!(p.s.state.selected_sheet_in(p.book), Some(p.sheet2));
        let end = match end {
            Action::PickColumnNow(_) => Action::PickColumnNow(p.reference),
            other => other,
        };
        p.s.state.dispatch(end);
        assert!(!p.s.state.picking());
        assert_eq!(
            p.s.state.selected_sheet_in(p.book),
            Some(p.sheet2),
            "witness: a restore at the end brings the first sheet back"
        );
    }
}
