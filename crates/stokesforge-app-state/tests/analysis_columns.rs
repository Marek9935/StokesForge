//! The Columns list of the analysis window (#631): which output columns a
//! method writes, driven without a window. The rows are pure data
//! (`output_rows`); the boxes the operation does not hold are read back from
//! the outputs that exist when a calculation is edited.

use stokesforge_analysis::model::Model;
use stokesforge_analysis::ops::OperationKind;
use stokesforge_analysis::peaks::PeakBackground;
use stokesforge_app_state::analysis::{AnalysisForm, OutputRowId, Preset};
use stokesforge_app_state::i18n::{self, Language};
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_core::{AuxRef, Column, ColumnMeta, ColumnRole, NodeId, Project, SeriesRef};
use stokesforge_session::Session;

struct Setup {
    _language: i18n::LanguageGuard,
    _session: Session,
    state: AppState,
    sheet: NodeId,
    x: NodeId,
    y: NodeId,
    irf: NodeId,
}

/// A decay `Σ Aᵢ e^(−t/τᵢ)` seen through a Gaussian response, over 300
/// points, and the response itself, in a sheet `A` (X), `B` (decay), `C` (IRF).
fn setup(dir: &std::path::Path) -> Setup {
    let language = i18n::test_language(Language::English);
    let mut project = Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let sheet = project.tree().children(book).unwrap()[0];
    let step = 0.05;
    let xs: Vec<f64> = (0..300).map(|i| f64::from(i) * step).collect();
    let irf: Vec<f64> = xs
        .iter()
        .map(|t| (-(t - 1.0_f64).powi(2) / (2.0 * 0.1 * 0.1)).exp())
        .collect();
    let total: f64 = irf.iter().sum();
    let h: Vec<f64> = irf.iter().map(|v| v / total).collect();
    let u: Vec<f64> = xs
        .iter()
        .map(|t| 40.0 * (-t / 0.8).exp() + 25.0 * (-t / 3.0).exp())
        .collect();
    let decay: Vec<f64> = (0..xs.len())
        .map(|k| (0..=k).map(|j| h[j] * u[k - j]).sum::<f64>())
        .collect();
    let mut add = |name: &str, data: &[f64]| {
        project
            .add_column(sheet, None, Some(name), Column::from_f64(data))
            .unwrap()
    };
    let x = add("A", &xs);
    let y = add("B", &decay);
    let irf = add("C", &irf);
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
        irf,
    }
}

fn open_reconvolution(s: &mut Setup) {
    s.state.dispatch(Action::OpenAnalysis {
        preset: Preset::Reconvolution,
        sheet: s.sheet,
        columns: vec![s.x, s.y],
    });
    let form = s.state.analysis_form_mut().unwrap();
    form.aux = Some(AuxRef {
        x: Some(s.x),
        y: s.irf,
    });
    form.setup.reconv.spec.components = 2;
    form.setup.reconv.resize_params();
    form.setup.reconv.spec.fit_shift = false;
}

fn columns(s: &Setup) -> usize {
    s.state.tree().children(s.sheet).unwrap().len()
}

fn only_calculation(s: &Setup) -> NodeId {
    *s.state.tree().calculations().keys().next().unwrap()
}

fn keys(s: &Setup) -> Vec<(String, Option<usize>)> {
    let id = only_calculation(s);
    s.state
        .tree()
        .calculation(id)
        .unwrap()
        .outputs
        .iter()
        .map(|o| (o.key.clone(), o.index))
        .collect()
}

fn form_of(kind: OperationKind) -> AnalysisForm {
    let series = vec![SeriesRef {
        x: None,
        y: NodeId::from_raw(1),
        sigma: None,
    }];
    let preset = match kind {
        OperationKind::Baseline => Preset::BaselineLine,
        OperationKind::Correct => Preset::Correct,
        OperationKind::Integrate => Preset::Integrate,
        OperationKind::Fit => Preset::Fit(Model::Linear),
        OperationKind::Peaks => Preset::Peaks,
        OperationKind::Reconvolution => Preset::Reconvolution,
        OperationKind::DirectDeconvolution => Preset::DirectDeconvolution,
        OperationKind::Smooth => Preset::SmoothAdjacent,
        OperationKind::Combination => Preset::Combination,
    };
    AnalysisForm::new(&preset, series)
}

fn rows(kind: OperationKind) -> Vec<(OutputRowId, bool, bool)> {
    form_of(kind)
        .output_rows()
        .iter()
        .map(|r| (r.id, r.checked, r.locked))
        .collect()
}

/// Each family lists its columns once, per family and not per index; the main
/// curve is ticked and locked. Witness: the main row unlocked.
#[test]
fn the_list_has_one_row_per_family_and_locks_the_main_curve() {
    use OutputRowId::*;
    let _language = i18n::test_language(Language::English);
    assert_eq!(
        rows(OperationKind::Fit),
        [(Main, true, true), (Residuals, false, false)]
    );
    assert_eq!(
        rows(OperationKind::Combination),
        [
            (Main, true, true),
            (References, false, false),
            (Residuals, false, false)
        ]
    );
    assert_eq!(
        rows(OperationKind::Reconvolution),
        [
            (Main, true, true),
            (Exponentials, false, false),
            (Background, false, false),
            (Residuals, false, false)
        ]
    );
    assert_eq!(
        rows(OperationKind::Peaks),
        [
            (Peaks, true, false),
            (Background, true, false),
            (PeaksSum, true, false),
            (Residuals, false, false)
        ]
    );
    assert_eq!(
        rows(OperationKind::Baseline),
        [(Main, true, true), (KeepBaseline, false, false)]
    );
    assert_eq!(
        rows(OperationKind::Integrate),
        [(Cumulative, false, false), (Normalized, false, false)]
    );
    for kind in [
        OperationKind::Correct,
        OperationKind::Smooth,
        OperationKind::DirectDeconvolution,
    ] {
        assert_eq!(rows(kind), [(Main, true, true)], "{kind:?}");
    }
}

#[test]
fn ticking_a_row_sets_its_box_and_a_locked_row_never_changes() {
    let _language = i18n::test_language(Language::English);
    let mut form = form_of(OperationKind::Reconvolution);
    form.set_output_row(OutputRowId::Exponentials, true);
    form.set_output_row(OutputRowId::Background, true);
    form.set_output_row(OutputRowId::Main, false);
    assert!(form.setup.reconv.component_columns && form.setup.reconv.background_column);
    assert!(form.output_rows()[0].checked);
    // The background row of the peaks is hidden without a background.
    let mut peaks = form_of(OperationKind::Peaks);
    peaks.setup.peaks.background = PeakBackground::None;
    assert!(!peaks
        .output_rows()
        .iter()
        .any(|r| r.id == OutputRowId::Background));
}

/// A reconvolution applied with the defaults writes its fit only; the boxes of
/// an edit are read from the outputs that exist. Witness: `from_calculation`
/// ignoring the outputs (the boxes would come up ticked or follow a default).
#[test]
fn editing_a_reconvolution_with_the_fit_only_leaves_the_component_boxes_off() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    open_reconvolution(&mut s);
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(
        s.state.analysis_form().is_none(),
        "{:?}",
        s.state.dialog_error()
    );
    assert_eq!(keys(&s), [("fit".to_string(), None)]);
    let id = only_calculation(&s);
    s.state.dispatch(Action::EditCalculation(id));
    let form = s.state.analysis_form().unwrap();
    assert!(!form.setup.reconv.component_columns);
    assert!(!form.setup.reconv.background_column);
}

/// Ticking the exponentials and the background then applying writes one
/// column per exponential plus the background in one undo step; unticking in
/// an edit removes them again.
#[test]
fn the_exponentials_and_the_background_are_written_in_one_step_and_removed_by_an_edit() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    open_reconvolution(&mut s);
    let before = columns(&s);
    {
        let form = s.state.analysis_form_mut().unwrap();
        form.set_output_row(OutputRowId::Exponentials, true);
        form.set_output_row(OutputRowId::Background, true);
    }
    s.state.dispatch(Action::ApplyAnalysis);
    assert!(
        s.state.analysis_form().is_none(),
        "{:?}",
        s.state.dialog_error()
    );
    assert_eq!(columns(&s), before + 4, "two exponentials, background, fit");
    assert_eq!(
        keys(&s),
        [
            ("component".to_string(), Some(1)),
            ("component".to_string(), Some(2)),
            ("background".to_string(), None),
            ("fit".to_string(), None)
        ]
    );
    let names: Vec<String> = s
        .state
        .tree()
        .children(s.sheet)
        .unwrap()
        .iter()
        .filter_map(|c| {
            s.state
                .tree()
                .node(*c)?
                .as_column()
                .map(|c| c.meta().long_name.clone())
        })
        .collect();
    assert!(names.iter().any(|n| n == "Exponential 2 of B"), "{names:?}");
    // One undo step removes everything.
    s.state.dispatch(Action::Undo);
    assert_eq!(columns(&s), before);
    s.state.dispatch(Action::Redo);
    assert_eq!(columns(&s), before + 4);

    let id = only_calculation(&s);
    s.state.dispatch(Action::EditCalculation(id));
    let form = s.state.analysis_form_mut().unwrap();
    assert!(form.setup.reconv.component_columns && form.setup.reconv.background_column);
    form.set_output_row(OutputRowId::Exponentials, false);
    s.state.dispatch(Action::ApplyAnalysis);
    assert_eq!(columns(&s), before + 2, "the exponentials are removed");
    assert_eq!(
        keys(&s),
        [("background".to_string(), None), ("fit".to_string(), None)]
    );
}

/// A recalculation creates no column: an old reconvolution keeps its fit only.
/// Witness: the refresh creating the outputs the operation can write.
#[test]
fn a_recalculation_never_creates_a_component_column() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    open_reconvolution(&mut s);
    s.state.analysis_form_mut().unwrap().auto_recalc = false;
    s.state.dispatch(Action::ApplyAnalysis);
    let before = columns(&s);
    s.state.dispatch(Action::CommitCell {
        column: s.y,
        row: 5,
        text: "30".to_string(),
    });
    let id = only_calculation(&s);
    s.state.dispatch(Action::RecalculateCalculations(vec![id]));
    assert_eq!(columns(&s), before);
    assert_eq!(keys(&s), [("fit".to_string(), None)]);
}

/// #645: with no background there is no Background column to offer. Witness:
/// the row shown whatever the choice.
#[test]
fn the_background_row_of_a_reconvolution_is_hidden_without_a_background() {
    use stokesforge_analysis::deconv::ReconvBackground;
    let _language = i18n::test_language(Language::English);
    let mut form = form_of(OperationKind::Reconvolution);
    let has_row = |form: &AnalysisForm| {
        form.output_rows()
            .iter()
            .any(|r| r.id == OutputRowId::Background)
    };
    for (mode, shown) in [
        (ReconvBackground::BeforeRise, true),
        (ReconvBackground::Fitted, true),
        (ReconvBackground::None, false),
    ] {
        form.setup.reconv.set_background(mode);
        assert_eq!(has_row(&form), shown, "{mode:?}");
    }
}
