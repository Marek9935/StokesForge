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
    bench_with_x(dir, &[])
}

/// As [`bench`], with the references of these indices given the X role.
fn bench_with_x(dir: &std::path::Path, x_refs: &[usize]) -> Bench {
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
    for i in x_refs {
        role(&mut project, refs[*i], ColumnRole::X);
    }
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
        Some("Choose at least one reference")
    );
}

/// An empty row among filled ones does not block: Create leaves it out (trial
/// 644-2). Witness: `issues` back to "any empty row" refuses the Create.
#[test]
fn an_empty_row_among_filled_ones_is_left_out_at_create() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    open(&mut b);
    fill(&mut b, 2);
    b.state.analysis_form_mut().unwrap().add_reference_row();
    assert_eq!(form(&b).references.len(), 3);
    assert!(!form(&b).issues().contains(&Issue::NeedsReferences));
    assert!(form(&b).preview(b.state.tree()).is_ok());
    b.state.dispatch(Action::ApplyAnalysis);
    let calc = b.state.tree().calculation(only_calculation(&b)).unwrap();
    assert_eq!(calc.references.len(), 2, "the empty row is left out");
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

/// The sheet is A (X), B (the analysed series), then R1..R9 in C..K.
macro_rules! range {
    ($b:expr, $from:expr, $to:expr) => {{
        let (from, to) = ($from, $to);
        $b.state.dispatch(Action::SelectPickRange { from, to });
    }};
}

/// Case 1 (#644 trial): a Shift range D..H over X columns C, E, G, then the
/// confirm: references D, F, H, in column order, the first in the target row.
/// Witness: the confirm using only the last selected column fills one row.
#[test]
fn a_shift_range_adds_the_usable_columns_in_order_and_skips_the_x_columns() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench_with_x(dir.path(), &[0, 2, 4]);
    open(&mut b);
    b.state.dispatch(Action::StartReferencePick(0));
    b.state.dispatch(Action::SelectPickColumn(b.refs[1]));
    assert_eq!(b.state.pick_anchor(), Some(b.refs[1]));
    range!(b, b.refs[1], b.refs[5]);
    let picked = b.state.pick_mode().unwrap().columns().to_vec();
    assert_eq!(picked, vec![b.refs[1], b.refs[3], b.refs[5]]);
    assert!(b.state.pick_selects_many());
    assert!(
        !b.state.pick_selects(b.refs[2]),
        "an X column is not painted"
    );
    assert_eq!(b.state.pick_anchor(), Some(b.refs[1]), "the anchor stays");
    b.state.dispatch(Action::ConfirmPick);
    assert!(!b.state.picking());
    assert_eq!(
        ref_ys(&b),
        vec![Some(b.refs[1]), Some(b.refs[3]), Some(b.refs[5])]
    );
    // A range dragged the other way round comes out in column order too.
    b.state.dispatch(Action::StartReferencePick(2));
    range!(b, b.refs[8], b.refs[6]);
    let picked = b.state.pick_mode().unwrap().columns().to_vec();
    assert_eq!(picked, vec![b.refs[6], b.refs[7], b.refs[8]]);
}

/// Case 2. A range over the analysed series and an already used column leaves
/// both out, silently. Witness: no verdict on the range paints and adds them.
#[test]
fn a_range_skips_the_analysed_series_and_the_used_columns() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    open(&mut b);
    fill(&mut b, 1);
    b.state.analysis_form_mut().unwrap().add_reference_row();
    b.state.dispatch(Action::StartReferencePick(1));
    // B (the analysed series) .. R3, with R1 already reference 1.
    range!(b, b.y, b.refs[2]);
    let picked = b.state.pick_mode().unwrap().columns().to_vec();
    assert_eq!(picked, vec![b.refs[1], b.refs[2]]);
    b.state.dispatch(Action::ConfirmPick);
    assert_eq!(
        ref_ys(&b),
        vec![Some(b.refs[0]), Some(b.refs[1]), Some(b.refs[2])]
    );
}

/// Case 3. Past the cap the extra columns are not added and the refusal is
/// counted; the mode goes on. Witness: without the cap check a ninth row grows.
#[test]
fn a_range_past_the_cap_adds_up_to_eight_rows_and_counts_a_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    open(&mut b);
    fill(&mut b, 5);
    b.state.analysis_form_mut().unwrap().add_reference_row();
    b.state.dispatch(Action::StartReferencePick(5));
    // R6..R9: four columns, three rows left.
    range!(b, b.refs[5], b.refs[8]);
    let refused = b.state.pick_refusal_count();
    b.state.dispatch(Action::ConfirmPick);
    assert_eq!(form(&b).references.len(), MAX_REFERENCES);
    assert_eq!(
        ref_ys(&b)[5..],
        [Some(b.refs[5]), Some(b.refs[6]), Some(b.refs[7])]
    );
    assert_eq!(b.state.pick_refusal_count(), refused + 1);
    assert!(b.state.picking(), "the mode goes on to show the refusal");
}

/// Case 4. For the auxiliary column a range stays a single column: the last.
/// Witness: a range kept for any purpose selects three columns.
#[test]
fn a_range_for_an_auxiliary_column_is_the_last_column_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bench(dir.path());
    b.state.dispatch(Action::OpenAnalysis {
        preset: Preset::Correct,
        sheet: b.sheet,
        columns: vec![b.y],
    });
    b.state.dispatch(Action::StartAuxPick);
    assert!(b.state.picking());
    range!(b, b.refs[0], b.refs[3]);
    assert_eq!(
        b.state.pick_mode().unwrap().columns().to_vec(),
        vec![b.refs[3]]
    );
    assert!(!b.state.pick_selects_many());
    b.state.dispatch(Action::ConfirmPick);
    assert_eq!(form(&b).aux.as_ref().map(|aux| aux.y), Some(b.refs[3]));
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
