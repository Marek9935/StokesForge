//! The Linear Combination Fit in the analysis window (#644), driven without a
//! window: category, readiness, reference rows, the pick mode, outputs, New
//! workbook copies, Edit Calculation and the Results.

use stokesforge_analysis::ops::{OperationKind, MAX_REFERENCES};
use stokesforge_app_state::analysis::{
    aux_for, AnalysisForm, AuxRefusal, Category, Issue, OutputRowId, Preset,
};
use stokesforge_app_state::i18n::{self, Language};
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_core::{Column, ColumnMeta, ColumnRole, NodeId, Project, Tree};
use stokesforge_session::Session;

struct Bench {
    _language: i18n::LanguageGuard,
    _session: Session,
    state: AppState,
    sheet: NodeId,
    x: NodeId,
    /// The analysed series: `y = 2 r1 + 3 r2`.
    y: NodeId,
    /// Nine references, `R1` to `R9` (one more than the cap).
    refs: Vec<NodeId>,
}

const POINTS: usize = 40;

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

fn bench(dir: &std::path::Path) -> Bench {
    let language = i18n::test_language(Language::English);
    let mut project = Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let sheet = project.tree().children(book).unwrap()[0];
    let xs: Vec<f64> = (0..POINTS).map(|i| i as f64).collect();
    // Nine independent shapes: a different frequency each.
    let shapes: Vec<Vec<f64>> = (1..=9)
        .map(|k| {
            xs.iter()
                .map(|x| 1.5 + (x * 0.11 * f64::from(k)).sin())
                .collect()
        })
        .collect();
    let ys: Vec<f64> = (0..POINTS)
        .map(|i| 2.0 * shapes[0][i] + 3.0 * shapes[1][i])
        .collect();
    let x = project
        .add_column(sheet, None, Some("A"), Column::from_f64(&xs))
        .unwrap();
    let y = project
        .add_column(sheet, None, Some("B"), Column::from_f64(&ys))
        .unwrap();
    let refs: Vec<NodeId> = shapes
        .iter()
        .enumerate()
        .map(|(i, data)| {
            project
                .add_column(
                    sheet,
                    None,
                    Some(&format!("R{}", i + 1)),
                    Column::from_f64(data),
                )
                .unwrap()
        })
        .collect();
    role(&mut project, x, ColumnRole::X);
    let session = Session::spawn(project, None).unwrap();
    let state = AppState::new_with_preferences(
        session.handle(),
        dir.join("p.stf").display().to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(None),
    )
    .unwrap();
    Bench {
        _language: language,
        _session: session,
        state,
        sheet,
        x,
        y,
        refs,
    }
}

fn open(b: &mut Bench) {
    b.state.dispatch(Action::OpenAnalysis {
        preset: Preset::Combination,
        sheet: b.sheet,
        columns: vec![b.x, b.y],
    });
}

fn form(b: &Bench) -> &AnalysisForm {
    b.state.analysis_form().expect("the window is open")
}

fn fill(b: &mut Bench, rows: usize) {
    let tree = b.state.tree().clone();
    let refs = b.refs.clone();
    let form = b.state.analysis_form_mut().unwrap();
    form.references.clear();
    for r in refs.iter().take(rows) {
        form.references.push(Some(aux_for(&tree, *r)));
    }
}

fn ref_ys(b: &Bench) -> Vec<Option<NodeId>> {
    form(b)
        .references
        .iter()
        .map(|r| r.as_ref().map(|r| r.y))
        .collect()
}

fn only_calculation(b: &Bench) -> NodeId {
    *b.state.tree().calculations().keys().next().unwrap()
}

#[test]
fn the_method_is_in_peaks_and_deconvolution_and_nowhere_else() {
    assert_eq!(
        Category::of(OperationKind::Combination),
        Category::PeaksAndDeconvolution
    );
    assert_eq!(
        Preset::Combination.category(),
        Category::PeaksAndDeconvolution
    );
    assert!(Category::PeaksAndDeconvolution
        .kinds()
        .contains(&OperationKind::Combination));
    assert!(!Category::Fitting
        .kinds()
        .contains(&OperationKind::Combination));
    // A stored calculation reopens on its own method.
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    open(&mut b);
    fill(&mut b, 2);
    b.state.dispatch(Action::ApplyAnalysis);
    let calc = b.state.tree().calculation(only_calculation(&b)).unwrap();
    assert_eq!(
        stokesforge_app_state::analysis::preset_of(&calc.operation),
        Preset::Combination
    );
}

#[test]
fn the_window_starts_with_one_empty_row_and_waits_for_the_references() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    open(&mut b);
    assert_eq!(form(&b).kind, OperationKind::Combination);
    assert_eq!(ref_ys(&b), vec![None]);
    assert!(form(&b).issues().contains(&Issue::NeedsReferences));
    // Applying with an empty row writes nothing and says why.
    b.state.dispatch(Action::ApplyAnalysis);
    assert!(b.state.tree().calculations().is_empty());
    assert_eq!(
        b.state.dialog_error(),
        Some("Fill every reference, or remove the empty ones")
    );
}

#[test]
fn one_empty_row_among_filled_ones_is_still_missing_a_reference() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    open(&mut b);
    fill(&mut b, 2);
    assert!(!form(&b).issues().contains(&Issue::NeedsReferences));
    b.state.analysis_form_mut().unwrap().add_reference_row();
    assert!(form(&b).issues().contains(&Issue::NeedsReferences));
    // The preview refuses too: nothing is computed with a hole.
    assert!(form(&b).preview(b.state.tree()).is_err());
    // An empty row removed: ready again.
    let last = form(&b).references.len() - 1;
    assert!(b
        .state
        .analysis_form_mut()
        .unwrap()
        .remove_reference_row(last));
    assert!(!form(&b).issues().contains(&Issue::NeedsReferences));
    assert!(form(&b).preview(b.state.tree()).is_ok());
}

#[test]
fn rows_are_added_and_removed_and_the_cap_is_eight_with_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    open(&mut b);
    let form = b.state.analysis_form_mut().unwrap();
    assert!(form.add_reference_disabled().is_none());
    while form.references.len() < MAX_REFERENCES {
        assert!(form.add_reference_row().is_some());
    }
    assert_eq!(form.references.len(), 8);
    assert_eq!(form.add_reference_row(), None, "the ninth is refused");
    assert_eq!(
        form.add_reference_disabled().as_deref(),
        Some("A linear combination takes at most 8 references")
    );
    assert!(form.remove_reference_row(3));
    assert_eq!(form.references.len(), 7);
    assert!(form.add_reference_disabled().is_none());
    // The last row is never removed.
    while form.references.len() > 1 {
        assert!(form.remove_reference_row(0));
    }
    assert!(!form.remove_reference_row(0));
    assert_eq!(form.references.len(), 1);
}

#[test]
fn the_other_families_have_no_reference_rows_to_fill() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    b.state.dispatch(Action::OpenAnalysis {
        preset: Preset::Peaks,
        sheet: b.sheet,
        columns: vec![b.x, b.y],
    });
    assert!(form(&b).reference_refs().is_empty());
    assert!(!form(&b).issues().contains(&Issue::NeedsReferences));
    b.state.dispatch(Action::StartReferencePick(0));
    assert!(!b.state.picking(), "no reference rows, no pick");
}

#[test]
fn a_plain_pick_fills_the_target_row_and_ends() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    open(&mut b);
    b.state.analysis_form_mut().unwrap().add_reference_row();
    b.state.dispatch(Action::StartReferencePick(1));
    assert!(b.state.picking());
    assert_eq!(b.state.pick_reference_row(), Some(1));
    // Select, then confirm: the existing pick gestures.
    b.state.dispatch(Action::SelectPickColumn(b.refs[2]));
    b.state.dispatch(Action::ConfirmPick);
    assert!(!b.state.picking());
    assert_eq!(ref_ys(&b), vec![None, Some(b.refs[2])]);
    // A double click picks at once, in the row it was started for.
    b.state.dispatch(Action::StartReferencePick(0));
    b.state.dispatch(Action::PickColumnNow(b.refs[0]));
    assert!(!b.state.picking());
    assert_eq!(ref_ys(&b), vec![Some(b.refs[0]), Some(b.refs[2])]);
}

#[test]
fn ctrl_click_adds_one_row_per_column_and_keeps_picking() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    open(&mut b);
    b.state.dispatch(Action::StartReferencePick(0));
    // The empty target row takes the first column, the next ones add rows.
    b.state.dispatch(Action::PickColumnAdd(b.refs[0]));
    assert!(b.state.picking(), "the mode goes on");
    assert_eq!(ref_ys(&b), vec![Some(b.refs[0])]);
    b.state.dispatch(Action::PickColumnAdd(b.refs[1]));
    b.state.dispatch(Action::PickColumnAdd(b.refs[2]));
    assert!(b.state.picking());
    assert_eq!(
        ref_ys(&b),
        vec![Some(b.refs[0]), Some(b.refs[1]), Some(b.refs[2])]
    );
    // Esc ends it and gives nothing back.
    b.state.dispatch(Action::CancelPick);
    assert!(!b.state.picking());
    assert_eq!(form(&b).references.len(), 3);
}

#[test]
fn a_used_column_and_the_analysed_series_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    open(&mut b);
    fill(&mut b, 2);
    b.state.analysis_form_mut().unwrap().add_reference_row();
    b.state.dispatch(Action::StartReferencePick(2));
    // Already reference 1, picked twice.
    assert_eq!(
        b.state.pick_verdict(b.refs[0]),
        Err(AuxRefusal::ReferenceUsed)
    );
    b.state.dispatch(Action::PickColumnNow(b.refs[0]));
    assert!(b.state.picking(), "refused: nothing happens");
    assert_eq!(ref_ys(&b)[2], None);
    b.state.dispatch(Action::PickColumnAdd(b.refs[1]));
    assert_eq!(form(&b).references.len(), 3, "refused by Ctrl+click too");
    // The analysed series.
    assert_eq!(b.state.pick_verdict(b.y), Err(AuxRefusal::AnalysedSeries));
    assert_eq!(
        b.state.pick_add_verdict(b.y),
        Err(AuxRefusal::AnalysedSeries)
    );
    b.state.dispatch(Action::PickColumnAdd(b.y));
    assert_eq!(ref_ys(&b)[2], None);
    // The row's own column is not "used": picking it again is allowed.
    b.state.dispatch(Action::CancelPick);
    b.state.dispatch(Action::StartReferencePick(0));
    assert_eq!(b.state.pick_verdict(b.refs[0]), Ok(()));
}

#[test]
fn the_ninth_reference_is_refused_with_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    open(&mut b);
    fill(&mut b, MAX_REFERENCES);
    b.state
        .dispatch(Action::StartReferencePick(MAX_REFERENCES - 1));
    assert_eq!(
        b.state.pick_add_verdict(b.refs[8]),
        Err(AuxRefusal::ReferenceLimit)
    );
    b.state.dispatch(Action::PickColumnAdd(b.refs[8]));
    assert_eq!(form(&b).references.len(), MAX_REFERENCES);
    // A plain pick still replaces the target row.
    assert_eq!(b.state.pick_verdict(b.refs[8]), Ok(()));
    b.state.dispatch(Action::PickColumnNow(b.refs[8]));
    assert_eq!(ref_ys(&b)[MAX_REFERENCES - 1], Some(b.refs[8]));
    assert!(
        stokesforge_app_state::analysis::aux_refusal_text(AuxRefusal::ReferenceLimit).contains('8')
    );
}

#[test]
fn the_columns_list_writes_the_fit_and_leaves_the_rest_unticked() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    open(&mut b);
    fill(&mut b, 2);
    let rows = form(&b).output_rows();
    let id = |wanted| rows.iter().find(|r| r.id == wanted).unwrap();
    assert!(id(OutputRowId::Main).locked && id(OutputRowId::Main).checked);
    assert!(!id(OutputRowId::Residuals).checked);
    assert!(!id(OutputRowId::References).checked);
    assert_eq!(rows.len(), 3);
    b.state.dispatch(Action::ApplyAnalysis);
    let calc = b.state.tree().calculation(only_calculation(&b)).unwrap();
    let keys: Vec<&str> = calc.outputs.iter().map(|o| o.key.as_str()).collect();
    assert_eq!(keys, vec!["fit"], "only the fitted curve by default");
    // The two boxes add their columns: residuals and one per reference.
    // (One bench at a time: the language guard is a lock.)
    drop(b);
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    open(&mut b);
    fill(&mut b, 2);
    let form_mut = b.state.analysis_form_mut().unwrap();
    form_mut.set_output_row(OutputRowId::Residuals, true);
    form_mut.set_output_row(OutputRowId::References, true);
    b.state.dispatch(Action::ApplyAnalysis);
    let calc = b.state.tree().calculation(only_calculation(&b)).unwrap();
    let count = |key: &str| calc.outputs.iter().filter(|o| o.key == key).count();
    assert_eq!(
        (count("fit"), count("residuals"), count("reference")),
        (1, 1, 2)
    );
}

#[test]
fn the_results_say_which_column_each_weight_belongs_to() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    open(&mut b);
    fill(&mut b, 2);
    b.state.dispatch(Action::ApplyAnalysis);
    let calc = b.state.tree().calculation(only_calculation(&b)).unwrap();
    let fit = calc.outputs[0].column.unwrap();
    let blocks = b.state.column_result_blocks(fit);
    let table = blocks[0].table.as_ref().expect("the values");
    let names: Vec<String> = table
        .tsv()
        .lines()
        .map(|line| line.split('\t').next().unwrap_or_default().to_string())
        .collect();
    assert!(names.iter().any(|n| n.starts_with("w1 — ")), "{names:?}");
    assert!(names.iter().any(|n| n.starts_with("w2 — ")), "{names:?}");
    assert!(
        names
            .iter()
            .any(|n| n.starts_with("w2 — ") && n.contains("R2")),
        "{names:?}"
    );
    // The weights are the ones that built the data.
    let weights: Vec<f64> = calc.results[0]
        .values
        .iter()
        .filter(|v| v.key.starts_with("param.w"))
        .map(|v| v.value)
        .collect();
    assert!((weights[0] - 2.0).abs() < 1e-6 && (weights[1] - 3.0).abs() < 1e-6);
    // The inputs lines name the references too.
    assert!(blocks[0]
        .inputs
        .iter()
        .any(|l| l.starts_with("Reference 2:")));
}

#[test]
fn edit_calculation_reloads_the_references_and_the_settings() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    open(&mut b);
    fill(&mut b, 3);
    let form_mut = b.state.analysis_form_mut().unwrap();
    form_mut.setup.combination.non_negative = true;
    form_mut.setup.combination.range = Some((2.0, 30.0));
    form_mut.set_output_row(OutputRowId::References, true);
    b.state.dispatch(Action::ApplyAnalysis);
    let id = only_calculation(&b);
    b.state.dispatch(Action::EditCalculation(id));
    let reloaded = form(&b);
    assert_eq!(reloaded.editing, Some(id));
    assert_eq!(
        ref_ys(&b),
        vec![Some(b.refs[0]), Some(b.refs[1]), Some(b.refs[2])]
    );
    assert!(reloaded.setup.combination.non_negative);
    assert_eq!(reloaded.setup.combination.range, Some((2.0, 30.0)));
    assert!(reloaded.setup.combination.reference_columns);
    assert!(reloaded.issues().is_empty());
    // Changing a row and validating updates the calculation's references.
    b.state.analysis_form_mut().unwrap().references[2] =
        Some(aux_for(&b.state.tree().clone(), b.refs[3]));
    b.state.dispatch(Action::ApplyAnalysis);
    let calc = b.state.tree().calculation(id).unwrap();
    assert_eq!(calc.references.len(), 3);
    assert_eq!(calc.references[2].y, b.refs[3]);
}

#[test]
fn the_new_workbook_copies_the_references_with_the_result() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    open(&mut b);
    fill(&mut b, 2);
    let (r1, r2) = (b.refs[0], b.refs[1]);
    {
        let form_mut = b.state.analysis_form_mut().unwrap();
        form_mut.new_workbook = true;
        let candidates = form_mut.input_candidates();
        for r in [r1, r2] {
            assert!(
                candidates.iter().any(|(id, _)| *id == r),
                "the reference is a candidate"
            );
        }
        form_mut.copy_inputs.insert(r1);
        form_mut.copy_inputs.insert(r2);
        assert!(form_mut.workbook_copies().contains(&r1));
        assert!(form_mut.workbook_copies().contains(&r2));
    }
    b.state.dispatch(Action::ApplyAnalysis);
    assert!(
        b.state.analysis_form().is_none(),
        "{:?}",
        b.state.dialog_error()
    );
    let tree: &Tree = b.state.tree();
    let book = tree
        .children(tree.root())
        .unwrap()
        .iter()
        .copied()
        .find(|n| tree.node(*n).is_some_and(|n| n.name() != "Book"))
        .expect("a new workbook");
    let sheet = tree.children(book).unwrap()[0];
    let columns = tree.children(sheet).unwrap();
    // X, the fit, then the two reference copies (they share the X).
    assert_eq!(columns.len(), 4, "X, fit and two reference copies");
}

#[test]
fn an_unweighted_form_reads_the_error_column_only_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    open(&mut b);
    assert!(!form(&b).setup.combination.weighted, "no error column here");
    assert!(form(&b)
        .effective_series()
        .iter()
        .all(|s| s.sigma.is_none()));
}
