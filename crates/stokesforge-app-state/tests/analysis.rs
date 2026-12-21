//! The analysis window model (#181), without interface: defaults per
//! operation, what is missing to validate, the described operation, the preview
//! and the saved batch (long names M6, requested columns, metadata kept on
//! edit).

use stokesforge_analysis::baseline::{BaselineMethod, BaselineOp};
use stokesforge_analysis::deconv::{DirectMethod, ReconvBackground, ReconvSpec};
use stokesforge_analysis::fit::ParamSetting;
use stokesforge_analysis::model::Model;
use stokesforge_analysis::ops::{Operation, OperationKind, HEAVY_BATCH};
use stokesforge_app_state::analysis::{
    model_formula_source, preset_of, value_unit, with_unit, AnalysisForm, BaselineShape, Issue,
    Preset, DEFAULT_AVERAGE,
};
use stokesforge_app_state::analysis::{Edge, HandleSlot, RangeSet};
use stokesforge_app_state::i18n::{self, Language};
use stokesforge_core::{Column, ColumnMeta, NodeId, Project, SeriesRef};

struct Fixture {
    _language: i18n::LanguageGuard,
    project: Project,
    x: NodeId,
    y: NodeId,
}

/// A line `y = 2x + 1` laid on 21 points, Y column "Intensity".
fn fixture() -> Fixture {
    let language = i18n::test_language(Language::English);
    let mut project = Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let sheet = project.tree().children(book).unwrap()[0];
    let xs: Vec<f64> = (0..21).map(f64::from).collect();
    let ys: Vec<f64> = xs.iter().map(|x| 2.0 * x + 1.0).collect();
    let x = project
        .add_column(sheet, None, Some("A"), Column::from_f64(&xs))
        .unwrap();
    let y = project
        .add_column(sheet, None, Some("B"), Column::from_f64(&ys))
        .unwrap();
    let meta = ColumnMeta {
        long_name: "Intensity".to_string(),
        unit: "counts".to_string(),
        ..ColumnMeta::default()
    };
    project.set_column_meta(y, meta).unwrap();
    Fixture {
        _language: language,
        project,
        x,
        y,
    }
}

fn series(f: &Fixture) -> Vec<SeriesRef> {
    vec![SeriesRef {
        x: Some(f.x),
        y: f.y,
        sigma: None,
    }]
}

#[test]
fn a_new_form_starts_on_the_chosen_family_and_method() {
    let f = fixture();
    let form = AnalysisForm::new(&Preset::BaselineLine, series(&f));
    assert_eq!(form.kind, OperationKind::Baseline);
    assert_eq!(form.setup.baseline.shape, BaselineShape::TwoPoints);

    let form = AnalysisForm::new(&Preset::BaselinePolynomial, series(&f));
    assert_eq!(form.setup.baseline.shape, BaselineShape::Zones);
    assert_eq!(form.setup.baseline.degree, 3);

    let form = AnalysisForm::new(&Preset::Fit(Model::Gaussian), series(&f));
    assert_eq!(form.kind, OperationKind::Fit);
    assert_eq!(form.setup.fit.model, Model::Gaussian);
    assert_eq!(form.setup.fit.params.len(), form.setup.fit.param_count());
    assert!(form.setup.fit.param_count() >= 3);
    assert_eq!(form.average, DEFAULT_AVERAGE);
}

#[test]
fn recalculating_automatically_follows_the_operation_until_the_user_chooses() {
    let f = fixture();
    let mut form = AnalysisForm::new(&Preset::Correct, series(&f));
    assert!(form.auto_recalc);
    form.set_kind(OperationKind::Reconvolution);
    assert!(!form.auto_recalc, "reconvolution defaults to manual");
    form.set_kind(OperationKind::Fit);
    assert!(form.auto_recalc, "back to automatic while untouched");

    form.auto_recalc = false;
    form.auto_recalc_chosen = true;
    form.set_kind(OperationKind::Integrate);
    assert!(!form.auto_recalc, "a choice made by the user is kept");

    let many: Vec<SeriesRef> = (0..=HEAVY_BATCH).flat_map(|_| series(&f)).collect();
    let form = AnalysisForm::new(&Preset::Fit(Model::Linear), many);
    assert!(!form.auto_recalc, "a heavy batch defaults to manual");
}

#[test]
fn what_is_missing_is_named_before_any_computation() {
    let f = fixture();
    let form = AnalysisForm::new(&Preset::Correct, series(&f));
    assert_eq!(form.issues(), vec![Issue::NeedsReference]);
    let form = AnalysisForm::new(&Preset::Reconvolution, series(&f));
    assert_eq!(form.issues(), vec![Issue::NeedsResponse]);
    let form = AnalysisForm::new(&Preset::Integrate, Vec::new());
    assert_eq!(form.issues(), vec![Issue::NoSeries]);

    let mut form = AnalysisForm::new(&Preset::BaselineLine, series(&f));
    assert_eq!(
        form.issues(),
        vec![Issue::NeedsPoints { needed: 2, have: 0 }]
    );
    assert_eq!(form.operation(), None);
    form.setup.baseline.points = vec![(0.0, 1.0)];
    assert_eq!(
        form.issues(),
        vec![Issue::NeedsPoints { needed: 2, have: 1 }]
    );
    form.setup.baseline.points.push((20.0, 41.0));
    assert!(form.issues().is_empty());

    let mut form = AnalysisForm::new(&Preset::BaselinePolynomial, series(&f));
    assert_eq!(form.issues(), vec![Issue::NeedsZone]);
    form.setup.baseline.zones.push((0.0, 5.0));
    assert!(form.issues().is_empty());

    let mut form = AnalysisForm::new(&Preset::Fit(Model::Linear), series(&f));
    form.setup.fit.set_model(Model::Custom {
        formula: "a*".to_string(),
    });
    assert!(matches!(form.issues().as_slice(), [Issue::BadModel(_)]));
}

/// #438: a number an f64 cannot hold is refused at entry like a syntax error,
/// while the parameter table keeps reading the model (it stays lenient).
#[test]
fn a_model_with_an_out_of_range_number_is_refused_with_the_number_sentence() {
    let f = fixture();
    let mut form = AnalysisForm::new(&Preset::Fit(Model::Linear), series(&f));
    form.setup.fit.set_model(Model::Custom {
        formula: "a*x+1e-400".to_string(),
    });
    let issues = form.issues();
    assert!(matches!(issues.as_slice(), [Issue::BadModel(Some(_))]));
    let sentence = stokesforge_app_state::analysis::issue_message(&issues[0]);
    assert!(sentence.contains("1e-400"), "{sentence}");
    assert!(sentence.contains("too small"), "{sentence}");
    assert!(form.draft(f.project.tree()).is_err());
    assert_eq!(form.setup.fit.param_count(), 1);
}

/// #260: the draft is described as an `Operation` and `Operation::readiness`
/// says what is missing, including for the single point or zone.
#[test]
fn a_constant_baseline_names_its_missing_point_or_zone() {
    let f = fixture();
    let mut form = AnalysisForm::new(&Preset::BaselineConstant, series(&f));
    assert_eq!(
        form.issues(),
        vec![Issue::NeedsPoints { needed: 1, have: 0 }]
    );
    form.add_point(3.0, 7.0);
    assert!(form.issues().is_empty());
    form.setup.baseline.shape = BaselineShape::ConstantZone;
    assert_eq!(form.issues(), vec![Issue::NeedsZone]);
    form.add_zone(1.0, 5.0);
    assert!(form.issues().is_empty());
}

/// #260: a degree above the cap (read from a file) is a refused prerequisite,
/// not an allocation of billions of parameters.
#[test]
fn a_huge_polynomial_degree_is_an_issue_not_an_allocation() {
    let f = fixture();
    let mut form = AnalysisForm::new(&Preset::Fit(Model::Linear), series(&f));
    form.setup.fit.model = Model::Polynomial { degree: u32::MAX };
    assert!(matches!(
        form.issues().as_slice(),
        [Issue::Failed(
            stokesforge_analysis::AnalysisError::InvalidParameter { .. }
        )]
    ));
    assert_eq!(form.setup.fit.param_count(), 0);
    assert_eq!(form.operation(), None);
}

/// The "Auto" button only looks at the fitted range.
#[test]
fn auto_reads_only_the_fitted_range() {
    let f = fixture();
    let mut form = AnalysisForm::new(&Preset::Fit(Model::Linear), series(&f));
    let xs: Vec<f64> = (0..50).map(f64::from).collect();
    let ys: Vec<f64> = xs
        .iter()
        .map(|x| {
            if (10.0..=20.0).contains(x) {
                3.0 * x + 1.0
            } else {
                -9000.0
            }
        })
        .collect();
    form.setup.fit.range = Some((20.0, 10.0));
    form.setup.fit.auto_initial(&xs, &ys);
    let initial: Vec<f64> = form
        .setup
        .fit
        .params
        .iter()
        .map(|p| p.initial.expect("a starting value"))
        .collect();
    assert!((initial[0] - 1.0).abs() < 1e-6 && (initial[1] - 3.0).abs() < 1e-6);
    form.setup.fit.range = None;
    form.setup.fit.auto_initial(&xs, &ys);
    assert!((form.setup.fit.params[1].initial.unwrap() - 3.0).abs() > 1.0);
}

#[test]
fn the_operation_reads_only_the_active_family() {
    let f = fixture();
    let mut form = AnalysisForm::new(&Preset::BaselineLine, series(&f));
    form.setup.baseline.points = vec![(0.0, 1.0), (20.0, 41.0)];
    form.setup.baseline.op = BaselineOp::Divide;
    form.setup.baseline.baseline_column = true;
    assert_eq!(
        form.operation(),
        Some(Operation::Baseline {
            method: BaselineMethod::Line {
                p1: (0.0, 1.0),
                p2: (20.0, 41.0)
            },
            op: BaselineOp::Divide,
            keep_baseline: true,
        })
    );
    // Changing family loses nothing of the baseline.
    form.set_kind(OperationKind::Integrate);
    assert!(matches!(
        form.operation(),
        Some(Operation::Integrate { .. })
    ));
    form.set_kind(OperationKind::Baseline);
    assert_eq!(form.setup.baseline.points.len(), 2);
}

#[test]
fn a_form_rebuilt_from_its_operation_describes_the_same_operation() {
    let mut f = fixture();
    let mut form = AnalysisForm::new(&Preset::Fit(Model::Linear), series(&f));
    form.setup.fit.residuals = true;
    form.setup.fit.range = Some((2.0, 18.0));
    let op = form.operation().unwrap();
    assert_eq!(preset_of(&op), Preset::Fit(Model::Linear));

    let draft = form.draft(f.project.tree()).unwrap();
    assert_eq!(draft.operation, op);
    let id = f.project.add_calculation(draft).unwrap();
    let calc = f.project.tree().calculation(id).unwrap().clone();
    let again = AnalysisForm::from_calculation(id, &calc);
    assert_eq!(again.operation(), Some(op));
    assert_eq!(again.editing, Some(id));
    assert!(again.setup.fit.residuals);
}

#[test]
fn the_saved_batch_names_columns_after_their_source() {
    let f = fixture();
    let mut form = AnalysisForm::new(&Preset::BaselineLine, series(&f));
    form.setup.baseline.points = vec![(0.0, 1.0), (20.0, 41.0)];
    form.setup.baseline.baseline_column = true;
    let draft = form.draft(f.project.tree()).unwrap();
    let names: Vec<(&str, &str)> = draft
        .outputs
        .iter()
        .map(|o| (o.key.as_str(), o.meta.long_name.as_str()))
        .collect();
    assert_eq!(
        names,
        vec![
            ("corrected", "Intensity (B-corr)"),
            ("baseline", "Baseline of B")
        ]
    );
    assert!(draft.outputs.iter().all(|o| o.meta.unit == "counts"));
    assert!(draft.outputs.iter().all(|o| o.meta.comment == "Correction"));
    // The laid line is exactly the curve: the correction is zero.
    assert!(draft.outputs[0].data.iter().all(|v| v.abs() < 1e-9));
    assert_eq!(draft.results.len(), 1, "the values are always kept (#564)");

    form.setup.baseline.baseline_column = false;
    let draft = form.draft(f.project.tree()).unwrap();
    assert_eq!(draft.outputs.len(), 1, "the baseline column is not asked");
}

#[test]
fn the_preview_computes_the_help_columns_even_when_they_are_not_written() {
    let f = fixture();
    let mut form = AnalysisForm::new(&Preset::BaselineLine, series(&f));
    form.setup.baseline.points = vec![(0.0, 1.0), (20.0, 41.0)];
    let preview = form.preview(f.project.tree()).unwrap();
    assert!(preview.columns.iter().any(|c| c.key == "baseline"));
    let draft = form.draft(f.project.tree()).unwrap();
    assert!(draft.outputs.iter().all(|o| o.key != "baseline"));
}

#[test]
fn a_missing_input_column_is_an_issue_not_a_panic() {
    let f = fixture();
    let mut form = AnalysisForm::new(&Preset::Integrate, series(&f));
    form.series[0].y = NodeId::from_raw(999_999);
    assert_eq!(form.preview(f.project.tree()), Err(Issue::MissingColumn));
}

#[test]
fn editing_keeps_the_metadata_the_user_gave_to_an_output() {
    let f = fixture();
    let series = series(&f);
    let mut project = f.project;
    let mut form = AnalysisForm::new(&Preset::BaselineLine, series);
    form.setup.baseline.points = vec![(0.0, 1.0), (20.0, 41.0)];
    let id = project
        .add_calculation(form.draft(project.tree()).unwrap())
        .unwrap();
    let calc = project.tree().calculation(id).unwrap().clone();
    let out = calc.outputs[0].column.unwrap();
    let mut meta = project
        .tree()
        .node(out)
        .unwrap()
        .as_column()
        .unwrap()
        .meta()
        .clone();
    meta.long_name = "My own name".to_string();
    project.set_column_meta(out, meta).unwrap();

    let mut edit = AnalysisForm::from_calculation(id, project.tree().calculation(id).unwrap());
    edit.setup.baseline.op = BaselineOp::Divide;
    let draft = edit.draft(project.tree()).unwrap();
    assert_eq!(draft.outputs[0].meta.long_name, "My own name");
}

#[test]
fn preview_gestures_write_into_the_active_family() {
    let f = fixture();
    // Line through two points: the third replaces the oldest.
    let mut form = AnalysisForm::new(&Preset::BaselineLine, series(&f));
    for p in [(1.0, 1.0), (2.0, 2.0), (3.0, 3.0)] {
        form.add_point(p.0, p.1);
    }
    assert_eq!(form.setup.baseline.points, vec![(2.0, 2.0), (3.0, 3.0)]);
    // Anchors: sorted by X.
    let mut form = AnalysisForm::new(&Preset::BaselineAnchors, series(&f));
    form.add_point(5.0, 1.0);
    form.add_point(1.0, 2.0);
    assert_eq!(form.setup.baseline.points, vec![(1.0, 2.0), (5.0, 1.0)]);
    assert!(form.remove_near(5.2, 0.5));
    assert!(!form.remove_near(9.0, 0.5), "too far");
    assert_eq!(form.setup.baseline.points, vec![(1.0, 2.0)]);
    // Zones: bounds put back in order, an empty zone is ignored.
    let mut form = AnalysisForm::new(&Preset::BaselinePolynomial, series(&f));
    form.add_zone(8.0, 2.0);
    form.add_zone(4.0, 4.0);
    assert_eq!(form.setup.baseline.zones, vec![(2.0, 8.0)]);
    assert!(
        form.remove_near(5.0, 0.0),
        "a zone is removed by a point inside it"
    );
    // Fit range: only one.
    let mut form = AnalysisForm::new(&Preset::Fit(Model::Linear), series(&f));
    form.add_zone(1.0, 3.0);
    form.add_zone(5.0, 9.0);
    assert_eq!(form.setup.fit.range, Some((5.0, 9.0)));
    // Peaks: sorted positions.
    let mut form = AnalysisForm::new(&Preset::Peaks, series(&f));
    form.add_point(7.0, 1.0);
    form.add_point(3.0, 1.0);
    let centers: Vec<f64> = form.setup.peaks.seeds.iter().map(|s| s.center).collect();
    assert_eq!(centers, vec![3.0, 7.0]);
}

#[test]
fn the_natural_tool_follows_the_family() {
    use stokesforge_app_state::analysis::PreviewTool;
    let f = fixture();
    let tool = |preset: Preset| AnalysisForm::new(&preset, series(&f)).tool;
    assert_eq!(tool(Preset::BaselineAnchors), PreviewTool::Points);
    assert_eq!(tool(Preset::BaselinePolynomial), PreviewTool::Zone);
    assert_eq!(tool(Preset::Integrate), PreviewTool::Zone);
    assert_eq!(tool(Preset::Peaks), PreviewTool::Points);
}

/// #270, #299: only peak detection offers the choice between a click (the
/// position of a peak) and a drag (its range); the other analyses have no
/// gesture to choose, theirs is `natural_tool`.
#[test]
fn only_peaks_offer_a_choice_of_gesture() {
    use stokesforge_app_state::analysis::PreviewTool;
    let f = fixture();
    let choices = |preset: Preset| AnalysisForm::new(&preset, series(&f)).tool_choices();
    assert_eq!(
        choices(Preset::Peaks),
        &[PreviewTool::Points, PreviewTool::Zone]
    );
    for preset in [
        Preset::BaselineAnchors,
        Preset::BaselinePolynomial,
        Preset::BaselineConstant,
        Preset::Integrate,
        Preset::Fit(Model::Linear),
    ] {
        assert!(choices(preset.clone()).is_empty(), "{preset:?}");
    }
    let mut form = AnalysisForm::new(&Preset::Peaks, series(&f));
    assert!(form.tool_choices().contains(&form.natural_tool()));
    form.set_kind(stokesforge_analysis::ops::OperationKind::Integrate);
    assert!(
        form.tool_choices().is_empty(),
        "the choice follows the family"
    );
}

#[test]
fn reference_candidates_exclude_the_processed_series_and_pair_their_x() {
    use stokesforge_app_state::analysis::{aux_candidates, aux_for, series_points};
    let mut f = fixture();
    let sheet = f.project.tree().node(f.y).unwrap().parent().unwrap();
    let other = f
        .project
        .add_column(sheet, None, Some("C"), Column::from_f64(&[1.0, 1.0, 1.0]))
        .unwrap();
    f.project
        .set_column_meta(
            f.x,
            ColumnMeta {
                role: stokesforge_core::ColumnRole::X,
                ..ColumnMeta::default()
            },
        )
        .unwrap();
    let tree = f.project.tree();
    let candidates = aux_candidates(tree, &series(&f), None);
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].0, other);
    assert!(candidates[0].1.contains('C'), "{}", candidates[0].1);
    assert_eq!(aux_for(tree, other).x, Some(f.x));
    let (xs, ys) = series_points(tree, &series(&f)[0]);
    assert_eq!((xs.len(), ys.len()), (21, 21));
}

#[test]
fn value_labels_name_known_keys_and_keep_unknown_ones() {
    use stokesforge_app_state::analysis::value_label;
    let _language = i18n::test_language(Language::English);
    assert_eq!(value_label("param.tau", None), "tau");
    assert_eq!(value_label("stat.r_squared", None), "R²");
    assert_eq!(value_label("peak.center", Some(2)), "Peak 2: center");
    assert_eq!(value_label("something.new", None), "something.new");
}

#[test]
fn editing_a_weighted_fit_keeps_its_weighting() {
    let mut f = fixture();
    let sheet = f.project.tree().parent(f.y).unwrap().unwrap();
    let sigma = f
        .project
        .add_column(sheet, None, Some("C"), Column::from_f64(&[0.1; 21]))
        .unwrap();
    let with_sigma = vec![SeriesRef {
        x: Some(f.x),
        y: f.y,
        sigma: Some(sigma),
    }];
    let mut form = AnalysisForm::new(&Preset::Fit(Model::Linear), with_sigma);
    form.setup.fit.weighted = true;
    let id = f
        .project
        .add_calculation(form.draft(f.project.tree()).unwrap())
        .unwrap();
    let calc = f.project.tree().calculation(id).unwrap().clone();
    let again = AnalysisForm::from_calculation(id, &calc);
    assert!(again.setup.fit.weighted, "weighting survives Edit");
    assert_eq!(again.effective_series(), form.effective_series());
}

#[test]
fn changing_the_components_keeps_the_shift_settings_at_the_end() {
    let f = fixture();
    let mut form = AnalysisForm::new(&Preset::Reconvolution, series(&f));
    let last = form.setup.reconv.spec.params.len() - 1;
    form.setup.reconv.spec.params[last].fixed = true;
    form.setup.reconv.spec.params[last].initial = Some(0.25);
    let marked = form.setup.reconv.spec.params[last].clone();
    for components in [2, 3, 1] {
        form.setup.reconv.spec.components = components;
        form.setup.reconv.resize_params();
        let params = &form.setup.reconv.spec.params;
        assert_eq!(params.len(), 2 + 2 * components);
        assert_eq!(params.last().unwrap(), &marked, "{components} components");
        assert_ne!(params[params.len() - 2], marked);
    }
}

#[test]
fn the_preview_is_not_recomputed_for_the_tool_or_the_average() {
    use stokesforge_app_state::analysis::PreviewTool;
    let f = fixture();
    let form = AnalysisForm::new(&Preset::BaselineLine, series(&f));
    let mut other = form.clone();
    other.tool = PreviewTool::Zone;
    other.average = form.average + 3;
    assert!(
        form.same_preview(&other),
        "tool and average do not change the preview"
    );
    other.setup.baseline.points.push((1.0, 1.0));
    assert!(!form.same_preview(&other), "a placed point changes it");
}

#[test]
fn the_three_exponentials_are_three_distinct_fit_models() {
    let models = Preset::fit_models();
    for wanted in [
        Model::Exponential,
        Model::ExponentialOffset,
        Model::Exponential2,
    ] {
        assert!(
            models.contains(&wanted),
            "{wanted:?} missing from the Fit menu"
        );
    }
    // Each variant has its own number of parameters: choosing one in the
    // window does not run another one (#204).
    let counts: Vec<usize> = [
        Model::Exponential,
        Model::ExponentialOffset,
        Model::Exponential2,
    ]
    .iter()
    .map(|m| {
        AnalysisForm::new(&Preset::Fit(m.clone()), Vec::new())
            .setup
            .fit
            .param_count()
    })
    .collect();
    assert_eq!(counts, [2, 3, 5]);
}

#[test]
fn the_center_window_of_the_peaks_reaches_the_operation_and_comes_back() {
    let f = fixture();
    let mut form = AnalysisForm::new(&Preset::Peaks, series(&f));
    form.setup.peaks.center_window = Some(0.75);
    let Some(Operation::Peaks { spec, .. }) = form.operation() else {
        panic!("a peaks operation is expected");
    };
    assert_eq!(spec.center_window, Some(0.75));
    let op = form.operation().unwrap();
    let mut reopened = AnalysisForm::new(&preset_of(&op), series(&f));
    reopened.setup.load(&op);
    assert_eq!(reopened.setup.peaks.center_window, Some(0.75));
    // Witness: without a window, the positions stay free.
    form.setup.peaks.center_window = None;
    let Some(Operation::Peaks { spec, .. }) = form.operation() else {
        panic!("a peaks operation is expected");
    };
    assert_eq!(spec.center_window, None);
}

#[test]
fn the_area_unit_is_the_product_of_the_units_and_only_when_both_exist() {
    let mut f = fixture();
    let x_unit = |project: &mut Project, x: NodeId, unit: &str| {
        let meta = ColumnMeta {
            unit: unit.to_string(),
            ..ColumnMeta::default()
        };
        project.set_column_meta(x, meta).unwrap();
    };
    let s = series(&f).remove(0);
    assert_eq!(
        value_unit(f.project.tree(), &s, "area"),
        "",
        "X without a unit"
    );
    x_unit(&mut f.project, f.x, "nm");
    assert_eq!(value_unit(f.project.tree(), &s, "area"), "nm·counts");
    assert_eq!(value_unit(f.project.tree(), &s, "area.total"), "nm·counts");
    assert_eq!(value_unit(f.project.tree(), &s, "peak.area"), "nm·counts");
    assert_eq!(
        value_unit(f.project.tree(), &s, "param.tau"),
        "",
        "not an area"
    );
    assert_eq!(with_unit("12".into(), "nm·counts"), "12 nm·counts");
    assert_eq!(with_unit("12".into(), ""), "12");
}

#[test]
fn auto_fills_the_starting_values_of_a_free_model_from_the_data() {
    let f = fixture();
    let mut form = AnalysisForm::new(
        &Preset::Fit(Model::Custom {
            formula: "a*x + b".into(),
        }),
        series(&f),
    );
    let xs: Vec<f64> = (0..50).map(f64::from).collect();
    let ys: Vec<f64> = xs.iter().map(|x| 300.0 * x + 40.0).collect();
    assert!(form.setup.fit.params.iter().all(|p| p.initial.is_none()));
    form.setup.fit.auto_initial(&xs, &ys);
    let initial: Vec<f64> = form
        .setup
        .fit
        .params
        .iter()
        .map(|p| p.initial.expect("a starting value"))
        .collect();
    assert_eq!(initial.len(), 2);
    assert!(initial.iter().all(|v| v.is_finite()));
    assert!(
        initial.iter().any(|v| v.abs() > 10.0),
        "the start follows the data scale, not 'all at 1': {initial:?}"
    );
    // A fixed parameter keeps its value.
    form.setup.fit.params[0].fixed = true;
    form.setup.fit.params[0].initial = Some(7.0);
    form.setup.fit.auto_initial(&xs, &ys);
    assert_eq!(form.setup.fit.params[0].initial, Some(7.0));
}

#[test]
fn every_builtin_model_formula_compiles_in_typst() {
    use stokesforge_render::formula;
    let fonts = formula::resolve_fonts(&stokesforge_render::FontChoice::default()).expect("fonts");
    for model in Preset::fit_models() {
        match model_formula_source(&model) {
            Some(source) => {
                let (sans, math) = fonts.clone();
                formula::compile(source, 14.0, [0, 0, 0, 255], sans, math)
                    .unwrap_or_else(|error| panic!("{model:?}: {source:?}: {error}"));
            }
            None => assert!(
                matches!(model, Model::Custom { .. }),
                "only the free model has no fixed formula: {model:?}"
            ),
        }
    }
}

#[test]
fn handles_expose_points_edges_and_seeds_and_move_them() {
    let f = fixture();
    // Anchors: X and Y move, the points stay sorted.
    let mut form = AnalysisForm::new(&Preset::BaselineAnchors, series(&f));
    form.add_point(1.0, 2.0);
    form.add_point(5.0, 1.0);
    let handles = form.handles();
    assert_eq!(handles.len(), 2);
    assert_eq!(handles[1].y, Some(1.0));
    assert!(form.move_handle(HandleSlot::Point(0), 7.0, 3.0));
    assert_eq!(form.setup.baseline.points, vec![(5.0, 1.0), (7.0, 3.0)]);
    assert!(!form.move_handle(HandleSlot::Point(9), 1.0, 1.0), "gone");
    assert!(!form.move_handle(HandleSlot::Point(0), f64::NAN, 1.0));

    // Zones: two bounds per zone, never crossed nor reduced to a point.
    let mut form = AnalysisForm::new(&Preset::BaselinePolynomial, series(&f));
    form.add_zone(2.0, 8.0);
    let edge = |e| HandleSlot::Edge(RangeSet::BaselineZones, 0, e);
    assert_eq!(form.handles().len(), 2);
    assert!(form.move_handle(edge(Edge::Lo), 4.0, 0.0));
    assert_eq!(form.setup.baseline.zones, vec![(4.0, 8.0)]);
    assert!(form.move_handle(edge(Edge::Lo), 10.0, 0.0));
    assert_eq!(
        form.setup.baseline.zones,
        vec![(8.0, 10.0)],
        "order restored"
    );
    assert!(
        !form.move_handle(edge(Edge::Hi), 8.0, 0.0),
        "zero-width range"
    );

    // Integral, fit, peaks: ranges and positions.
    let mut form = AnalysisForm::new(&Preset::Integrate, series(&f));
    form.add_zone(1.0, 3.0);
    assert!(form.move_handle(HandleSlot::Edge(RangeSet::Integrate, 0, Edge::Hi), 6.0, 0.0));
    assert_eq!(form.setup.integrate.ranges, vec![(1.0, 6.0)]);
    let mut form = AnalysisForm::new(&Preset::Fit(Model::Linear), series(&f));
    assert!(form.handles().is_empty(), "no range, no handle");
    form.add_zone(1.0, 3.0);
    assert!(form.move_handle(HandleSlot::Edge(RangeSet::Fit, 0, Edge::Lo), 0.5, 0.0));
    assert_eq!(form.setup.fit.range, Some((0.5, 3.0)));
    let mut form = AnalysisForm::new(&Preset::Peaks, series(&f));
    form.add_point(3.0, 1.0);
    form.add_point(7.0, 1.0);
    assert!(form.move_handle(HandleSlot::Seed(0), 9.0, 0.0));
    let centers: Vec<f64> = form.setup.peaks.seeds.iter().map(|s| s.center).collect();
    assert_eq!(centers, vec![7.0, 9.0]);
}

#[test]
fn constant_single_point_or_zone_and_exact_reopening() {
    let f = fixture();
    let mut form = AnalysisForm::new(&Preset::BaselineConstant, series(&f));
    assert!(form.operation_for(false).is_none());
    form.add_point(3.0, 7.0);
    form.add_point(8.0, 17.0);
    assert_eq!(form.setup.baseline.constant_point, Some((8.0, 17.0)));
    assert_eq!(form.handles().len(), 1);
    assert!(form.move_handle(HandleSlot::Point(0), 10.0, 3.0));
    let operation = form.operation_for(false).unwrap();
    assert!(matches!(
        operation,
        Operation::Baseline {
            method: BaselineMethod::Constant { point: (10.0, 3.0) },
            ..
        }
    ));
    let mut restored = AnalysisForm::new(&preset_of(&operation), series(&f));
    restored.setup.load(&operation);
    assert_eq!(restored.operation_for(false), Some(operation));
    form.setup.baseline.shape = BaselineShape::ConstantZone;
    assert!(form.operation_for(false).is_none());
    form.add_zone(1.0, 5.0);
    form.add_zone(9.0, 3.0);
    assert_eq!(form.setup.baseline.constant_zone, Some((3.0, 9.0)));
    assert_eq!(form.handles().len(), 2);
    let operation = form.operation_for(false).unwrap();
    restored.setup.load(&operation);
    assert_eq!(restored.operation_for(false), Some(operation));
    assert!(form.remove_near(4.0, 0.1));
    assert!(form.operation_for(false).is_none());
}

#[test]
fn changing_the_constant_shape_keeps_the_anchors_and_the_zones() {
    let f = fixture();
    let mut form = AnalysisForm::new(&Preset::BaselineAnchors, series(&f));
    for (x, y) in [(1.0, 3.0), (2.0, 5.0), (3.0, 7.0)] {
        form.add_point(x, y);
    }
    let anchors = form.operation_for(false).unwrap();
    form.setup.baseline.shape = BaselineShape::Constant;
    assert!(
        form.operation_for(false).is_none(),
        "the constant has its own point"
    );
    form.add_point(4.0, 9.0);
    assert!(form.move_handle(HandleSlot::Point(0), 5.0, 11.0));
    let constant = form.operation_for(false).unwrap();
    form.setup.baseline.shape = BaselineShape::Anchors;
    assert_eq!(form.operation_for(false), Some(anchors));
    form.setup.baseline.shape = BaselineShape::Zones;
    form.add_zone(1.0, 3.0);
    form.add_zone(7.0, 9.0);
    let zones = form.operation_for(false).unwrap();
    form.setup.baseline.shape = BaselineShape::ConstantZone;
    assert!(
        form.operation_for(false).is_none(),
        "the constant has its own zone"
    );
    form.add_zone(4.0, 6.0);
    assert!(form.move_handle(
        HandleSlot::Edge(RangeSet::BaselineZones, 0, Edge::Hi),
        8.0,
        0.0
    ));
    let constant_zone = form.operation_for(false).unwrap();
    form.setup.baseline.shape = BaselineShape::Zones;
    assert_eq!(form.operation_for(false), Some(zones.clone()));
    form.setup.baseline.shape = BaselineShape::Constant;
    assert_eq!(form.operation_for(false), Some(constant));
    assert!(form.remove_near(5.0, 0.01));
    form.setup.baseline.shape = BaselineShape::ConstantZone;
    assert_eq!(form.operation_for(false), Some(constant_zone));
    assert!(form.remove_near(5.0, 0.01));
    form.setup.baseline.shape = BaselineShape::Zones;
    assert_eq!(form.operation_for(false), Some(zones));
    // The line still uses the first two kept anchors.
    form.setup.baseline.shape = BaselineShape::TwoPoints;
    assert!(matches!(
        form.operation_for(false),
        Some(Operation::Baseline {
            method: BaselineMethod::Line {
                p1: (1.0, 3.0),
                p2: (2.0, 5.0)
            },
            ..
        })
    ));
}

/// #324: smoothing is in the "Data Manipulation" category, its window in
/// points is always odd, its draft describes the operation of the settings
/// and reopens on the same method.
#[test]
fn a_smoothing_form_keeps_an_odd_window_and_round_trips() {
    use stokesforge_analysis::smooth::{SmoothMethod, SmoothWindow};
    use stokesforge_app_state::analysis::{Category, SmoothUnit};
    let mut f = fixture();
    assert_eq!(
        Category::of(OperationKind::Smooth),
        Category::DataManipulation
    );
    assert!(Category::DataManipulation
        .kinds()
        .contains(&OperationKind::Smooth));

    let mut form = AnalysisForm::new(&Preset::SmoothSavitzkyGolay, series(&f));
    assert_eq!(form.kind, OperationKind::Smooth);
    form.setup.smooth.set_points(10);
    assert_eq!(form.setup.smooth.points, 11, "an even window is raised");
    form.setup.smooth.set_points(2);
    assert_eq!(form.setup.smooth.points, 3, "clamped to the minimum");
    form.setup.smooth.set_points(10_000);
    assert_eq!(form.setup.smooth.points, 1001, "clamped to the cap");
    form.setup.smooth.set_points(9);

    let op = form.operation().unwrap();
    let Operation::Smooth { spec } = &op else {
        panic!("{op:?}");
    };
    assert_eq!(spec.method, SmoothMethod::SavitzkyGolay { order: 2 });
    assert_eq!(spec.window, SmoothWindow::Points(9));
    assert_eq!(preset_of(&op), Preset::SmoothSavitzkyGolay);

    // In X units, the window is the one of the width field.
    form.setup.smooth.unit = SmoothUnit::XUnits;
    form.setup.smooth.x_width = 4.0;
    let Some(Operation::Smooth { spec }) = form.operation() else {
        panic!("lissage attendu");
    };
    assert_eq!(spec.window, SmoothWindow::XUnits(4.0));
    form.setup.smooth.unit = SmoothUnit::Points;

    // The batch writes the smoothed column, named after its source, with the
    // unit of the latter; a line smoothed by SG stays the line.
    let draft = form.draft(f.project.tree()).unwrap();
    assert_eq!(draft.outputs.len(), 1);
    assert_eq!(draft.outputs[0].key, "smoothed");
    assert_eq!(draft.outputs[0].meta.long_name, "Intensity (smoothed)");
    assert_eq!(draft.outputs[0].meta.unit, "counts");
    assert_eq!(draft.outputs[0].meta.comment, "Smoothing");
    let ys: Vec<f64> = (0..21).map(|x| 2.0 * f64::from(x) + 1.0).collect();
    for (row, y) in ys.iter().enumerate().take(17).skip(4) {
        assert!((draft.outputs[0].data[row] - y).abs() < 1e-9, "row {row}");
    }

    let id = f.project.add_calculation(draft).unwrap();
    let calc = f.project.tree().calculation(id).unwrap().clone();
    let again = AnalysisForm::from_calculation(id, &calc);
    assert_eq!(again.operation(), Some(op));
    assert_eq!(again.setup.smooth.points, 9);

    // Smoothing can replace the data, like a correction.
    let fresh = AnalysisForm::new(&Preset::SmoothMedian, series(&f));
    assert_eq!(fresh.replacement_disabled(f.project.tree()), None);
}

/// #438: the Custom model field of the Fit form is framed with the reason when
/// the typed model is refused, whatever the reason; empty or valid gets nothing.
#[test]
fn the_custom_model_field_has_a_reason_exactly_when_the_model_is_refused() {
    let f = fixture();
    let field_issue = |model: Model| {
        let mut form = AnalysisForm::new(&Preset::Fit(Model::Linear), series(&f));
        form.setup.fit.set_model(model);
        form.model_field_issue()
    };
    let custom = |formula: &str| Model::Custom {
        formula: formula.to_string(),
    };
    let too_large = field_issue(custom("a*x+1e400")).expect("out of range");
    assert!(
        too_large.contains("1e400") && too_large.contains("too large"),
        "{too_large}"
    );
    let too_small = field_issue(custom("a*x+1e-400")).expect("out of range");
    assert!(too_small.contains("too small"), "{too_small}");
    for refused in ["a*", "foo(x)", "1+2"] {
        assert!(field_issue(custom(refused)).is_some(), "{refused}");
    }
    // Nothing typed yet: no red on arrival.
    assert_eq!(field_issue(custom("")), None);
    assert_eq!(field_issue(custom("   ")), None);
    assert_eq!(field_issue(custom("a*x+1")), None);
    assert_eq!(field_issue(custom("0.0e5*x+a")), None);
    assert_eq!(field_issue(custom("a*x+1e-310")), None);
    assert_eq!(field_issue(Model::Gaussian), None);
    assert_eq!(field_issue(Model::Linear), None);
}

/// #438, C2: a stored calculation holding such a number reopens with the
/// issue (Update stays greyed), the draft errs, and nothing is carved out for
/// an unchanged text.
#[test]
fn a_stored_fit_with_an_out_of_range_number_reopens_refused() {
    use stokesforge_analysis::fit::FitSpec;
    use stokesforge_core::CalculationDraft;
    for formula in ["a*x+1e400", "a*x+1e-400"] {
        let f = fixture();
        let mut project = f.project;
        project
            .add_calculation(CalculationDraft {
                destination: None,
                operation: Operation::Fit {
                    spec: FitSpec {
                        model: Model::Custom {
                            formula: formula.to_string(),
                        },
                        params: vec![],
                    },
                    range: Some((2.0, 8.0)),
                    residuals: false,
                },
                series: vec![SeriesRef {
                    x: Some(f.x),
                    y: f.y,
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
        let (id, calc) = project
            .tree()
            .calculations()
            .iter()
            .next()
            .map(|(id, c)| (*id, c.clone()))
            .unwrap();
        let form = AnalysisForm::from_calculation(id, &calc);
        assert!(
            matches!(form.issues().as_slice(), [Issue::BadModel(Some(_))]),
            "{formula}"
        );
        assert!(form.model_field_issue().is_some(), "{formula}");
        assert!(form.draft(project.tree()).is_err(), "{formula}");
    }
}

/// A project with the analysed series in `Book/Sheet1` (root folder) and, in the
/// folder `Lab`, a workbook `Other` whose sheet holds an X `A` then a Y `B`.
struct Wide {
    f: Fixture,
    other_x: NodeId,
    other_y: NodeId,
}

fn wide() -> Wide {
    let mut f = fixture();
    let lab = f.project.add_folder(f.project.root(), "Lab").unwrap();
    let book = f.project.add_workbook(lab, Some("Other")).unwrap();
    let sheet = f.project.tree().children(book).unwrap()[0];
    let other_x = f
        .project
        .add_column(sheet, None, Some("A"), Column::from_f64(&[0.0, 1.0, 2.0]))
        .unwrap();
    let other_y = f
        .project
        .add_column(sheet, None, Some("B"), Column::from_f64(&[5.0, 6.0, 7.0]))
        .unwrap();
    let role = |project: &mut Project, id, role| {
        project
            .set_column_meta(
                id,
                ColumnMeta {
                    role,
                    ..ColumnMeta::default()
                },
            )
            .unwrap();
    };
    role(&mut f.project, other_x, stokesforge_core::ColumnRole::X);
    role(&mut f.project, f.x, stokesforge_core::ColumnRole::X);
    Wide {
        f,
        other_x,
        other_y,
    }
}

#[test]
fn a_y_column_of_another_workbook_and_folder_is_accepted_with_its_own_x() {
    use stokesforge_app_state::analysis::aux_pick_verdict;
    let w = wide();
    let tree = w.f.project.tree();
    let aux = aux_pick_verdict(tree, &series(&w.f), None, w.other_y).unwrap();
    assert_eq!(aux.y, w.other_y);
    assert_eq!(aux.x, Some(w.other_x), "the X of its own sheet");
}

#[test]
fn an_unfit_column_is_refused_with_its_own_reason() {
    use stokesforge_app_state::analysis::{aux_pick_verdict, AuxRefusal};
    use stokesforge_core::MixedCell;
    let mut w = wide();
    let sheet =
        w.f.project
            .tree()
            .node(w.other_y)
            .unwrap()
            .parent()
            .unwrap();
    let text =
        w.f.project
            .add_column(
                sheet,
                None,
                Some("T"),
                Column::from_mixed(&[MixedCell::Text("a".into()), MixedCell::Text("b".into())]),
            )
            .unwrap();
    let empty =
        w.f.project
            .add_column(sheet, None, Some("E"), Column::from_f64(&[f64::NAN; 3]))
            .unwrap();
    let tree = w.f.project.tree();
    let verdict = |id| aux_pick_verdict(tree, &series(&w.f), None, id).unwrap_err();
    assert_eq!(verdict(w.other_x), AuxRefusal::NotY);
    assert_eq!(verdict(w.f.y), AuxRefusal::AnalysedSeries);
    assert_eq!(verdict(text), AuxRefusal::NotNumeric);
    assert_eq!(verdict(empty), AuxRefusal::Empty);
    assert_eq!(verdict(sheet), AuxRefusal::NotAColumn);
}

#[test]
fn a_typed_path_picks_a_column_of_any_workbook_or_says_why_not() {
    use stokesforge_app_state::analysis::{aux_by_path, AuxRefusal};
    let w = wide();
    let tree = w.f.project.tree();
    let by = |text: &str| aux_by_path(tree, &series(&w.f), None, text);
    assert_eq!(by("/Lab/[Other]Sheet1!B").unwrap().y, w.other_y);
    assert_eq!(by("[Other]Sheet1!B").unwrap().y, w.other_y);
    assert_eq!(by("[Other]Sheet1!A").unwrap_err(), AuxRefusal::NotY);
    assert_eq!(by("[Nowhere]Sheet1!B").unwrap_err(), AuxRefusal::NotFound);
}

#[test]
fn the_label_of_a_reference_in_another_workbook_carries_its_book_and_sheet() {
    use stokesforge_app_state::analysis::{aux_for, reference_label};
    let mut w = wide();
    let tree = w.f.project.tree();
    let other = reference_label(tree, &aux_for(tree, w.other_y), &series(&w.f));
    assert_eq!(
        other, "/Lab/[Other]Sheet1!B",
        "the folder differs: it is said"
    );
    // In the series' own workbook, the label stays the short one.
    let sheet = tree.node(w.f.y).unwrap().parent().unwrap();
    let same =
        w.f.project
            .add_column(sheet, None, Some("C"), Column::from_f64(&[1.0, 2.0]))
            .unwrap();
    let tree = w.f.project.tree();
    assert_eq!(
        reference_label(tree, &aux_for(tree, same), &series(&w.f)),
        "C"
    );
    // Same folder, other workbook: no folder prefix.
    let book2 =
        w.f.project
            .add_workbook(w.f.project.root(), Some("Book2"))
            .unwrap();
    let sheet2 = w.f.project.tree().children(book2).unwrap()[0];
    let c2 =
        w.f.project
            .add_column(sheet2, None, Some("B"), Column::from_f64(&[1.0]))
            .unwrap();
    let tree = w.f.project.tree();
    assert_eq!(
        reference_label(tree, &aux_for(tree, c2), &series(&w.f)),
        "[Book2]Sheet1!B"
    );
}

#[test]
fn the_drop_down_lists_the_series_workbook_only_and_without_unfit_columns() {
    use stokesforge_app_state::analysis::aux_candidates;
    let w = wide();
    let tree = w.f.project.tree();
    assert!(
        aux_candidates(tree, &series(&w.f), None).is_empty(),
        "the only Y column of the book is the series, the other workbook is not listed"
    );
}

/// #645: a new Reconvolution starts with the background fixed at 0, keeps it
/// across component changes, and keeps it free once the user freed it.
#[test]
fn a_new_reconvolution_fixes_the_background_at_zero() {
    let f = fixture();
    let mut form = AnalysisForm::new(&Preset::Reconvolution, series(&f));
    let fixed_at_zero = |form: &AnalysisForm| {
        let p = &form.setup.reconv.spec.params[0];
        p.fixed && p.initial == Some(0.0)
    };
    assert!(fixed_at_zero(&form));
    for components in [3, 1] {
        form.setup.reconv.spec.components = components;
        form.setup.reconv.resize_params();
        assert!(fixed_at_zero(&form), "{components} components");
    }
    form.setup.reconv.spec.params[0].fixed = false;
    for components in [2, 1] {
        form.setup.reconv.spec.components = components;
        form.setup.reconv.resize_params();
        assert!(
            !form.setup.reconv.spec.params[0].fixed,
            "{components} components"
        );
    }
}

/// #645: a new Reconvolution reads the signal before the rise; the window and
/// the choice stay as the user left them. Witness: the default changed.
#[test]
fn a_new_reconvolution_starts_with_the_background_before_the_rise() {
    let f = fixture();
    let form = AnalysisForm::new(&Preset::Reconvolution, series(&f));
    assert_eq!(
        form.setup.reconv.spec.background,
        ReconvBackground::BeforeRise
    );
    assert_eq!(form.setup.reconv.spec.rise_limit, None);
    assert!(form.setup.reconv.background_row_locked());
}

/// Fitted from the untouched default frees `bkg` with an automatic start; what
/// the user typed in the row survives the trip out of and back into Fitted.
/// Witness: `set_background` that does not free the row; one that resets it.
#[test]
fn switching_to_fitted_frees_the_untouched_background_and_keeps_an_edited_row() {
    let f = fixture();
    let mut form = AnalysisForm::new(&Preset::Reconvolution, series(&f));
    let r = &mut form.setup.reconv;
    r.set_background(ReconvBackground::Fitted);
    assert_eq!(r.spec.params[0], ParamSetting::default());
    assert!(!r.background_row_locked());
    r.spec.params[0].initial = Some(7.0);
    r.set_background(ReconvBackground::None);
    r.set_background(ReconvBackground::Fitted);
    assert_eq!(r.spec.params[0].initial, Some(7.0));
    assert!(!r.spec.params[0].fixed);
}

/// Editing loads the mode and the hand limit of the calculation.
#[test]
fn editing_a_reconvolution_loads_its_background_choice_and_limit() {
    let f = fixture();
    let mut form = AnalysisForm::new(&Preset::Reconvolution, series(&f));
    let op = Operation::Reconvolution {
        spec: ReconvSpec {
            components: 1,
            params: vec![ParamSetting::default(); 4],
            shift_initial: 0.0,
            fit_shift: true,
            window: None,
            background: ReconvBackground::None,
            rise_limit: Some(1.5),
            subtract_response_floor: false,
            response_rise_limit: None,
        },
        residuals: false,
    };
    form.setup.load(&op);
    assert_eq!(form.setup.reconv.spec.background, ReconvBackground::None);
    assert_eq!(form.setup.reconv.spec.rise_limit, Some(1.5));
}

/// #658: a new calculation leaves the response floor unticked, both methods;
/// editing a saved one loads its box and its typed limit; the operation built
/// from the form carries them. Witness: a default ticked; `load` or the
/// builder resetting them.
#[test]
fn the_response_floor_starts_unticked_and_a_loaded_calculation_keeps_its_setting() {
    let f = fixture();
    let mut reconv = AnalysisForm::new(&Preset::Reconvolution, series(&f));
    assert!(!reconv.setup.reconv.spec.subtract_response_floor);
    assert_eq!(reconv.setup.reconv.spec.response_rise_limit, None);
    let mut direct = AnalysisForm::new(&Preset::DirectDeconvolution, series(&f));
    assert!(!direct.setup.direct.subtract_response_floor);
    assert_eq!(direct.setup.direct.response_rise_limit, None);
    for subtract in [false, true] {
        let mut spec = reconv.setup.reconv.spec.clone();
        spec.subtract_response_floor = subtract;
        spec.response_rise_limit = Some(0.75);
        reconv.setup.load(&Operation::Reconvolution {
            spec,
            residuals: false,
        });
        assert_eq!(reconv.setup.reconv.spec.subtract_response_floor, subtract);
        assert_eq!(reconv.setup.reconv.spec.response_rise_limit, Some(0.75));
        let Some(Operation::Reconvolution { spec, .. }) = reconv.operation() else {
            panic!("a reconvolution");
        };
        assert_eq!(spec.subtract_response_floor, subtract);
        assert_eq!(spec.response_rise_limit, Some(0.75));
        direct.setup.load(&Operation::DirectDeconvolution {
            method: DirectMethod::Wiener { noise: None },
            shift: 0.0,
            subtract_response_floor: subtract,
            response_rise_limit: Some(0.75),
        });
        assert_eq!(direct.setup.direct.subtract_response_floor, subtract);
        let Some(Operation::DirectDeconvolution {
            subtract_response_floor,
            response_rise_limit,
            ..
        }) = direct.operation()
        else {
            panic!("a direct deconvolution");
        };
        assert_eq!(subtract_response_floor, subtract);
        assert_eq!(response_rise_limit, Some(0.75));
    }
}
