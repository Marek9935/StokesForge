//! The setting caps and the prerequisites of an operation (#260): what the
//! interface, `pyst` and the file read from a single source.

use stokesforge_analysis::baseline::{BaselineMethod, BaselineOp, Interpolation};
use stokesforge_analysis::deconv::{DirectMethod, ReconvBackground, ReconvSpec};
use stokesforge_analysis::expr::{ExprError, ExprErrorKind};
use stokesforge_analysis::fit::{FitSpec, ParamSetting};
use stokesforge_analysis::integrate::{IntegrateSpec, Under};
use stokesforge_analysis::model::Model;
use stokesforge_analysis::ops::{
    run, AutoDetect, Operation, Readiness, SeriesInput, MAX_COMPONENTS, MAX_DEGREE, MAX_ITERATIONS,
    MAX_PEAKS,
};
use stokesforge_analysis::peaks::{PeakBackground, PeakSeed, PeakShape, PeaksSpec};
use stokesforge_analysis::series::Series;
use stokesforge_analysis::AnalysisError;

fn invalid(name: &str) -> Result<(), AnalysisError> {
    Err(AnalysisError::InvalidParameter { name: name.into() })
}

fn fit(model: Model, params: Vec<ParamSetting>) -> Operation {
    Operation::Fit {
        spec: FitSpec { model, params },
        range: None,
        residuals: false,
    }
}

fn custom(formula: &str) -> Model {
    Model::Custom {
        formula: formula.into(),
    }
}

fn baseline(method: BaselineMethod) -> Operation {
    Operation::Baseline {
        method,
        op: BaselineOp::Subtract,
        keep_baseline: false,
    }
}

fn peaks(max_peaks: usize) -> Operation {
    Operation::Peaks {
        spec: PeaksSpec {
            shape: PeakShape::Gaussian,
            background: PeakBackground::Constant,
            seeds: Vec::new(),
            link_widths: false,
            center_window: None,
        },
        auto: Some(AutoDetect {
            min_prominence: 0.05,
            max_peaks,
        }),
        range: None,
        residuals: false,
    }
}

fn reconvolution(components: usize) -> Operation {
    Operation::Reconvolution {
        spec: ReconvSpec {
            components,
            params: Vec::new(),
            shift_initial: 0.0,
            fit_shift: false,
            window: None,
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        },
        residuals: false,
    }
}

// ── Caps ─────────────────────────────────────────────────────────────

/// A degree read as is from the preferences reaches `compile` before
/// `validate`: without a cap, `degree + 1` named parameters would be built
/// (billions). The refusal must come before any allocation.
#[test]
fn compile_refuses_a_degree_beyond_the_cap_without_allocating() {
    for degree in [MAX_DEGREE + 1, u32::MAX] {
        let result = Model::Polynomial { degree }.compile();
        assert_eq!(
            result.err(),
            Some(AnalysisError::InvalidParameter {
                name: "degree".into()
            }),
            "degree {degree}"
        );
    }
    // The cap itself stays compilable.
    let compiled = Model::Polynomial { degree: MAX_DEGREE }
        .compile()
        .expect("the cap is allowed");
    assert_eq!(compiled.param_count(), MAX_DEGREE as usize + 1);
}

#[test]
fn the_caps_are_those_of_the_quantities_table() {
    assert_eq!(MAX_DEGREE, 9);
    assert_eq!(MAX_ITERATIONS, 5000);
    // Decision of 2026-10-15: 100 peaks everywhere (the field held 50).
    assert_eq!(MAX_PEAKS, 100);
    assert_eq!(MAX_COMPONENTS, 4);
}

#[test]
fn validate_accepts_the_cap_and_refuses_beyond() {
    assert_eq!(peaks(MAX_PEAKS).validate(), Ok(()));
    assert_eq!(peaks(MAX_PEAKS + 1).validate(), invalid("max_peaks"));
    assert_eq!(reconvolution(MAX_COMPONENTS).validate(), Ok(()));
    assert_eq!(reconvolution(1).validate(), Ok(()));
    assert_eq!(
        reconvolution(MAX_COMPONENTS + 1).validate(),
        invalid("components")
    );
    assert_eq!(reconvolution(0).validate(), invalid("components"));
    let degree = |degree| fit(Model::Polynomial { degree }, Vec::new());
    assert_eq!(degree(MAX_DEGREE).validate(), Ok(()));
    assert_eq!(degree(MAX_DEGREE + 1).validate(), invalid("degree"));
    let richardson = |iterations| Operation::DirectDeconvolution {
        method: DirectMethod::RichardsonLucy { iterations },
        shift: 0.0,
        subtract_response_floor: false,
        response_rise_limit: None,
    };
    assert_eq!(richardson(MAX_ITERATIONS).validate(), Ok(()));
    assert_eq!(
        richardson(MAX_ITERATIONS + 1).validate(),
        invalid("iterations")
    );
}

#[test]
fn validate_refuses_a_non_finite_zone_bound() {
    let zones = |zones| baseline(BaselineMethod::Zones { zones, degree: 1 });
    assert_eq!(zones(vec![(0.0, 1.0)]).validate(), Ok(()));
    assert_eq!(zones(vec![(f64::NAN, 1.0)]).validate(), invalid("zones"));
    assert_eq!(
        zones(vec![(0.0, 1.0), (2.0, f64::INFINITY)]).validate(),
        invalid("zones")
    );
}

#[test]
fn validate_ignores_a_non_finite_anchor() {
    let anchors = |points| {
        baseline(BaselineMethod::Anchors {
            points,
            interpolation: Interpolation::Segments,
        })
    };
    assert_eq!(anchors(vec![(0.0, 1.0), (2.0, 3.0)]).validate(), Ok(()));
    // #298: an unplaced anchor is ignored, never a validation error.
    assert_eq!(
        anchors(vec![(0.0, 1.0), (f64::NAN, 3.0)]).validate(),
        Ok(())
    );
    assert_eq!(
        anchors(vec![(0.0, 1.0), (2.0, 3.0), (4.0, f64::INFINITY)]).validate(),
        Ok(())
    );
}

#[test]
fn validate_refuses_a_non_finite_line_point() {
    let line = |p1, p2| baseline(BaselineMethod::Line { p1, p2 });
    assert_eq!(line((0.0, 1.0), (4.0, 3.0)).validate(), Ok(()));
    assert_eq!(
        line((f64::NAN, 1.0), (4.0, 3.0)).validate(),
        invalid("points")
    );
    assert_eq!(
        line((0.0, 1.0), (4.0, f64::INFINITY)).validate(),
        invalid("points")
    );
}

#[test]
fn validate_refuses_a_non_finite_initial_shift() {
    let shifted = |shift_initial| Operation::Reconvolution {
        spec: ReconvSpec {
            components: 1,
            params: Vec::new(),
            shift_initial,
            fit_shift: true,
            window: None,
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        },
        residuals: false,
    };
    assert_eq!(shifted(-0.3).validate(), Ok(()));
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(shifted(bad).validate(), invalid("shift_initial"));
    }
}

#[test]
fn validate_refuses_a_non_finite_range() {
    let fit_in = |range| match fit(Model::Linear, Vec::new()) {
        Operation::Fit {
            spec, residuals, ..
        } => Operation::Fit {
            spec,
            range,
            residuals,
        },
        _ => unreachable!(),
    };
    let peaks_in = |range| match peaks(3) {
        Operation::Peaks {
            spec,
            auto,
            residuals,
            ..
        } => Operation::Peaks {
            spec,
            auto,
            range,
            residuals,
        },
        _ => unreachable!(),
    };
    assert_eq!(fit_in(Some((0.0, 1.0))).validate(), Ok(()));
    assert_eq!(peaks_in(Some((0.0, 1.0))).validate(), Ok(()));
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(fit_in(Some((bad, 1.0))).validate(), invalid("range"));
        assert_eq!(fit_in(Some((0.0, bad))).validate(), invalid("range"));
        assert_eq!(peaks_in(Some((0.0, bad))).validate(), invalid("range"));
    }
}

#[test]
fn validate_refuses_a_non_finite_seed_or_prominence() {
    let seeded = |center, height, fwhm| match peaks(3) {
        Operation::Peaks {
            mut spec,
            auto,
            range,
            residuals,
        } => {
            spec.seeds = vec![PeakSeed {
                center,
                height,
                fwhm,
            }];
            Operation::Peaks {
                spec,
                auto: None,
                range,
                residuals: residuals && auto.is_some(),
            }
        }
        _ => unreachable!(),
    };
    assert_eq!(seeded(1.0, Some(2.0), Some(0.5)).validate(), Ok(()));
    assert_eq!(seeded(1.0, None, None).validate(), Ok(()));
    for bad in [f64::NAN, f64::INFINITY] {
        assert_eq!(seeded(bad, None, None).validate(), invalid("seeds"));
        assert_eq!(seeded(1.0, Some(bad), None).validate(), invalid("seeds"));
        assert_eq!(seeded(1.0, None, Some(bad)).validate(), invalid("seeds"));
    }
    // An imposed width that is zero or negative is refused (#285).
    for bad in [0.0, -1.0] {
        assert_eq!(seeded(1.0, None, Some(bad)).validate(), invalid("seeds"));
    }
    let prominent = |min_prominence| Operation::Peaks {
        spec: match peaks(3) {
            Operation::Peaks { spec, .. } => spec,
            _ => unreachable!(),
        },
        auto: Some(AutoDetect {
            min_prominence,
            max_peaks: 3,
        }),
        range: None,
        residuals: false,
    };
    assert_eq!(prominent(0.1).validate(), Ok(()));
    for bad in [f64::NAN, f64::INFINITY] {
        assert_eq!(prominent(bad).validate(), invalid("min_prominence"));
    }
}

#[test]
fn validate_refuses_a_non_finite_shift_or_window() {
    let direct = |shift| Operation::DirectDeconvolution {
        method: DirectMethod::RichardsonLucy { iterations: 5 },
        shift,
        subtract_response_floor: false,
        response_rise_limit: None,
    };
    assert_eq!(direct(0.5).validate(), Ok(()));
    assert_eq!(direct(f64::NAN).validate(), invalid("shift"));
    let windowed = |window| Operation::Reconvolution {
        spec: ReconvSpec {
            components: 1,
            params: Vec::new(),
            shift_initial: 0.0,
            fit_shift: true,
            window,
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        },
        residuals: false,
    };
    assert_eq!(windowed(Some((0.0, 1.0))).validate(), Ok(()));
    assert_eq!(
        windowed(Some((0.0, f64::NAN))).validate(),
        invalid("window")
    );
}

/// Each numeric position or setting field (#278): `(field name, expected
/// error, operation that puts the value in this field)`. The pairs (ranges,
/// window) are set at both ends.
type Field = (&'static str, &'static str, Box<dyn Fn(f64) -> Operation>);

/// Tweak of a peaks operation: spec, automatic detection, range.
type Tweak = Box<dyn Fn(&mut PeaksSpec, &mut Option<AutoDetect>, &mut Option<(f64, f64)>)>;

fn numeric_fields() -> Vec<Field> {
    let fit_range = |range| match fit(Model::Linear, Vec::new()) {
        Operation::Fit {
            spec, residuals, ..
        } => Operation::Fit {
            spec,
            range,
            residuals,
        },
        _ => unreachable!(),
    };
    let peaks_with = |f: Tweak| {
        move |_: ()| match peaks(3) {
            Operation::Peaks {
                mut spec,
                mut auto,
                mut range,
                residuals,
            } => {
                f(&mut spec, &mut auto, &mut range);
                Operation::Peaks {
                    spec,
                    auto,
                    range,
                    residuals,
                }
            }
            _ => unreachable!(),
        }
    };
    let seed = |c: f64, h: Option<f64>, w: Option<f64>| PeakSeed {
        center: c,
        height: h,
        fwhm: w,
    };
    let window = |window, shift_initial| Operation::Reconvolution {
        spec: ReconvSpec {
            components: 1,
            params: Vec::new(),
            shift_initial,
            fit_shift: true,
            window,
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        },
        residuals: false,
    };
    let mut v: Vec<Field> = Vec::new();
    v.push((
        "Fit.range.0",
        "range",
        Box::new(move |x| fit_range(Some((x, 1.0)))),
    ));
    v.push((
        "Fit.range.1",
        "range",
        Box::new(move |x| fit_range(Some((0.0, x)))),
    ));
    for (name, first) in [("Peaks.range.0", true), ("Peaks.range.1", false)] {
        v.push((
            name,
            "range",
            Box::new(move |x| {
                peaks_with(Box::new(move |_, _, r| {
                    *r = Some(if first { (x, 1.0) } else { (0.0, x) });
                }))(())
            }),
        ));
    }
    v.push((
        "seed.center",
        "seeds",
        Box::new(move |x| {
            peaks_with(Box::new(move |s, _, _| s.seeds = vec![seed(x, None, None)]))(())
        }),
    ));
    v.push((
        "seed.height",
        "seeds",
        Box::new(move |x| {
            peaks_with(Box::new(move |s, _, _| {
                s.seeds = vec![seed(1.0, Some(x), None)]
            }))(())
        }),
    ));
    v.push((
        "seed.fwhm",
        "seeds",
        Box::new(move |x| {
            peaks_with(Box::new(move |s, _, _| {
                s.seeds = vec![seed(1.0, None, Some(x))]
            }))(())
        }),
    ));
    v.push((
        "seed.center (second seed)",
        "seeds",
        Box::new(move |x| {
            peaks_with(Box::new(move |s, _, _| {
                s.seeds = vec![seed(1.0, None, None), seed(x, None, None)]
            }))(())
        }),
    ));
    v.push((
        "min_prominence",
        "min_prominence",
        Box::new(move |x| {
            peaks_with(Box::new(move |_, a, _| {
                *a = Some(AutoDetect {
                    min_prominence: x,
                    max_peaks: 3,
                })
            }))(())
        }),
    ));
    v.push((
        "Reconvolution.window.0",
        "window",
        Box::new(move |x| window(Some((x, 1.0)), 0.0)),
    ));
    v.push((
        "Reconvolution.window.1",
        "window",
        Box::new(move |x| window(Some((0.0, x)), 0.0)),
    ));
    v.push((
        "Reconvolution.shift_initial",
        "shift_initial",
        Box::new(move |x| window(None, x)),
    ));
    v.push((
        "DirectDeconvolution.shift",
        "shift",
        Box::new(|x| Operation::DirectDeconvolution {
            method: DirectMethod::RichardsonLucy { iterations: 5 },
            shift: x,
            subtract_response_floor: false,
            response_rise_limit: None,
        }),
    ));
    v
}

/// Field by field: NaN, +inf and -inf are refused under the field name; a
/// finite value (including the positive extremes of `f64`: an imposed width
/// must be positive, #285) passes, and the operation then round-trips exactly
/// through the tree — this is the promise that `validate` keeps for the
/// `.stf` (#278).
#[test]
fn validate_refuses_each_non_finite_field_and_accepts_the_finite_one_that_round_trips() {
    for (field, name, op) in numeric_fields() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(op(bad).validate(), invalid(name), "{field} = {bad}");
        }
        for ok in [0.5, f64::MAX, f64::MIN_POSITIVE] {
            let operation = op(ok);
            assert_eq!(operation.validate(), Ok(()), "{field} = {ok}");
            assert_eq!(
                Operation::from_tree(&operation.to_tree()),
                Ok(operation),
                "{field} = {ok}"
            );
        }
    }
}

#[test]
fn validate_ignores_any_non_finite_anchor_and_accepts_a_finite_one() {
    for interpolation in [Interpolation::Segments, Interpolation::Spline] {
        let anchors = |points| {
            baseline(BaselineMethod::Anchors {
                points,
                interpolation,
            })
        };
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            for p in [(bad, 3.0), (3.0, bad)] {
                assert_eq!(anchors(vec![p, (0.0, 1.0), (5.0, 2.0)]).validate(), Ok(()));
                assert_eq!(anchors(vec![(0.0, 1.0), p, (5.0, 2.0)]).validate(), Ok(()));
                assert_eq!(anchors(vec![(0.0, 1.0), (5.0, 2.0), p]).validate(), Ok(()));
            }
        }
        assert_eq!(
            anchors(vec![(0.0, 1.0), (5.0, 2.0), (3.0, 3.0)]).validate(),
            Ok(())
        );
    }
}

#[test]
fn run_of_anchors_ignores_the_non_finite_and_counts_the_placed_anchors() {
    let input = SeriesInput {
        x: vec![0.0, 1.0, 2.0, 3.0, 4.0],
        y: vec![1.0, 2.0, 3.0, 4.0, 5.0],
        sigma: None,
    };
    let anchors = |points| {
        baseline(BaselineMethod::Anchors {
            points,
            interpolation: Interpolation::Segments,
        })
    };
    let good = anchors(vec![(4.0, 4.0), (0.0, 0.0), (2.0, 2.0)]);
    let out = run(&good, std::slice::from_ref(&input), None, &[]).unwrap();
    let points = out[0]
        .values
        .iter()
        .find(|v| v.key == "baseline.points")
        .unwrap();
    assert_eq!(points.value, 3.0);
    // Baseline y = x: the corrected series is 1 everywhere.
    let corrected = &out[0]
        .columns
        .iter()
        .find(|c| c.key == "corrected")
        .unwrap()
        .data;
    for c in corrected {
        assert!((c - 1.0).abs() < 1e-12);
    }
    // A NaN: ignored by `run`, as by `readiness` (#298); counted as nothing.
    let bad = anchors(vec![(0.0, 0.0), (2.0, 2.0), (f64::NAN, 1.0)]);
    assert_eq!(bad.readiness(), Readiness::Ready);
    let out = run(&bad, std::slice::from_ref(&input), None, &[]).unwrap();
    let used = out[0]
        .values
        .iter()
        .find(|v| v.key == "baseline.points")
        .unwrap();
    assert_eq!(used.value, 2.0);
}

#[test]
fn validate_refuses_a_fit_without_a_free_parameter() {
    // No parameter: the expression contains none.
    assert_eq!(
        fit(custom("2 + 3"), Vec::new()).validate(),
        Err(AnalysisError::NoFreeParameter)
    );
    // All fixed: the solver would refuse the same way, later.
    let fixed = ParamSetting {
        fixed: true,
        ..ParamSetting::default()
    };
    assert_eq!(
        fit(Model::Linear, vec![fixed.clone(), fixed.clone()]).validate(),
        Err(AnalysisError::NoFreeParameter)
    );
    // A single free parameter is enough; missing settings are free.
    assert_eq!(
        fit(Model::Linear, vec![fixed.clone(), ParamSetting::default()]).validate(),
        Ok(())
    );
    assert_eq!(fit(Model::Linear, vec![fixed]).validate(), Ok(()));
    assert_eq!(fit(custom("a*x + b"), Vec::new()).validate(), Ok(()));
    // The refusal comes before any computation.
    let input = SeriesInput {
        x: vec![0.0, 1.0, 2.0],
        y: vec![0.0, 1.0, 2.0],
        sigma: None,
    };
    assert_eq!(
        run(&fit(custom("2 + 3"), Vec::new()), &[input], None, &[]).err(),
        Some(AnalysisError::NoFreeParameter)
    );
}

// ── Prerequisites ──────────────────────────────────────────────────────────

#[test]
fn readiness_says_what_a_baseline_lacks() {
    let nan = (f64::NAN, f64::NAN);
    // Constant point not placed yet.
    assert_eq!(
        baseline(BaselineMethod::Constant { point: nan }).readiness(),
        Readiness::NeedsPoints { needed: 1, have: 0 }
    );
    assert_eq!(
        baseline(BaselineMethod::Constant { point: (1.0, 2.0) }).readiness(),
        Readiness::Ready
    );
    // Constant zone not placed yet.
    assert_eq!(
        baseline(BaselineMethod::ConstantZone { zone: nan }).readiness(),
        Readiness::NeedsZone
    );
    assert_eq!(
        baseline(BaselineMethod::ConstantZone { zone: (0.0, 1.0) }).readiness(),
        Readiness::Ready
    );
    // Line: the number of placed points is reported.
    let line = |p1, p2| baseline(BaselineMethod::Line { p1, p2 }).readiness();
    assert_eq!(
        line(nan, nan),
        Readiness::NeedsPoints { needed: 2, have: 0 }
    );
    assert_eq!(
        line((0.0, 1.0), nan),
        Readiness::NeedsPoints { needed: 2, have: 1 }
    );
    assert_eq!(line((0.0, 1.0), (2.0, 3.0)), Readiness::Ready);
    // Background zones.
    let zones = |zones| baseline(BaselineMethod::Zones { zones, degree: 1 }).readiness();
    assert_eq!(zones(Vec::new()), Readiness::NeedsZone);
    assert_eq!(zones(vec![(0.0, 1.0)]), Readiness::Ready);
    assert_eq!(zones(vec![(0.0, 1.0), (nan.0, 2.0)]), Readiness::NeedsZone);
    // Anchor points.
    let anchors = |points: Vec<(f64, f64)>| {
        baseline(BaselineMethod::Anchors {
            points,
            interpolation: Interpolation::Segments,
        })
        .readiness()
    };
    assert_eq!(
        anchors(Vec::new()),
        Readiness::NeedsPoints { needed: 2, have: 0 }
    );
    assert_eq!(
        anchors(vec![(0.0, 1.0)]),
        Readiness::NeedsPoints { needed: 2, have: 1 }
    );
    assert_eq!(anchors(vec![(0.0, 1.0), (2.0, 3.0)]), Readiness::Ready);
    // An unplaced anchor does not count.
    assert_eq!(
        anchors(vec![(0.0, 1.0), nan]),
        Readiness::NeedsPoints { needed: 2, have: 1 }
    );
    assert_eq!(anchors(vec![(0.0, 1.0), (2.0, 3.0), nan]), Readiness::Ready);
    // Position of the unplaced anchor, coordinate at fault, infinities.
    let inf = (f64::INFINITY, 1.0);
    assert_eq!(
        anchors(vec![nan, (0.0, 1.0)]),
        Readiness::NeedsPoints { needed: 2, have: 1 }
    );
    assert_eq!(
        anchors(vec![(1.0, f64::NEG_INFINITY), (0.0, 1.0), inf]),
        Readiness::NeedsPoints { needed: 2, have: 1 }
    );
    assert_eq!(
        anchors(vec![nan, nan, nan]),
        Readiness::NeedsPoints { needed: 2, have: 0 }
    );
    assert_eq!(anchors(vec![nan, (0.0, 1.0), (2.0, 3.0)]), Readiness::Ready);
}

#[test]
fn readiness_says_what_a_fit_lacks() {
    assert_eq!(fit(Model::Linear, Vec::new()).readiness(), Readiness::Ready);
    assert!(matches!(
        fit(custom("a*"), Vec::new()).readiness(),
        Readiness::BadExpression(ExprError { .. })
    ));
    assert_eq!(
        fit(custom("2 + 3"), Vec::new()).readiness(),
        Readiness::NoParameter
    );
    // A number an f64 cannot hold is refused at entry (#438), before the
    // missing parameter is reported; the operation itself stays valid, so a
    // stored model keeps running.
    for model in ["a*x+1e400", "1e400", "a*x+1e-400"] {
        let operation = fit(custom(model), Vec::new());
        assert!(
            matches!(
                operation.readiness(),
                Readiness::BadExpression(ExprError {
                    kind: ExprErrorKind::NumberOutOfRange { .. },
                    ..
                })
            ),
            "{model}"
        );
    }
    assert!(fit(custom("a*x+1e400"), Vec::new()).validate().is_ok());
    // A degree beyond the cap (read from a file) is a refused setting,
    // without allocation: never the application giving up.
    assert_eq!(
        fit(Model::Polynomial { degree: u32::MAX }, Vec::new()).readiness(),
        Readiness::Invalid(AnalysisError::InvalidParameter {
            name: "degree".into()
        })
    );
}

#[test]
fn the_other_operations_are_always_ready() {
    let integrate = Operation::Integrate {
        spec: IntegrateSpec {
            ranges: Vec::new(),
            under: Under::Zero,
            cumulative: false,
            normalize: false,
        },
    };
    for op in [
        integrate,
        peaks(6),
        reconvolution(1),
        Operation::DirectDeconvolution {
            method: DirectMethod::Wiener { noise: None },
            shift: 0.0,
            subtract_response_floor: false,
            response_rise_limit: None,
        },
    ] {
        assert_eq!(op.readiness(), Readiness::Ready, "{op:?}");
    }
}

// ── Forgetting positions ──────────────────────────────────────────────

fn set() -> ParamSetting {
    ParamSetting {
        initial: Some(3.0),
        fixed: true,
        min: Some(-1.0),
        max: Some(9.0),
        shared: true,
    }
}

#[test]
fn forget_positions_clears_the_ranges_and_the_per_parameter_settings() {
    let mut op = Operation::Fit {
        spec: FitSpec {
            model: Model::Linear,
            params: vec![set(), set()],
        },
        range: Some((0.0, 5.0)),
        residuals: true,
    };
    op.forget_positions();
    // `initial`, `fixed`, `min`, `max` and `shared`: everything goes back to
    // the default, the length and the rest (residuals) are kept.
    assert_eq!(
        op,
        Operation::Fit {
            spec: FitSpec {
                model: Model::Linear,
                params: vec![ParamSetting::default(); 2],
            },
            range: None,
            residuals: true,
        }
    );

    let mut op = Operation::Integrate {
        spec: IntegrateSpec {
            ranges: vec![(0.0, 1.0)],
            under: Under::Zero,
            cumulative: true,
            normalize: true,
        },
    };
    op.forget_positions();
    assert_eq!(
        op,
        Operation::Integrate {
            spec: IntegrateSpec {
                ranges: Vec::new(),
                under: Under::Zero,
                cumulative: true,
                normalize: true,
            },
        }
    );

    let mut op = peaks(6);
    if let Operation::Peaks { spec, range, .. } = &mut op {
        spec.seeds = vec![PeakSeed {
            center: 1.0,
            height: Some(2.0),
            fwhm: None,
        }];
        spec.center_window = Some(0.5);
        spec.link_widths = true;
        *range = Some((0.0, 9.0));
    }
    op.forget_positions();
    let Operation::Peaks {
        spec, auto, range, ..
    } = &op
    else {
        panic!("{op:?}");
    };
    assert!(spec.seeds.is_empty());
    assert_eq!(*range, None);
    // The method settings stay.
    assert_eq!(spec.center_window, Some(0.5));
    assert!(spec.link_widths);
    assert_eq!(auto.map(|a| a.max_peaks), Some(6));

    let mut op = Operation::Reconvolution {
        spec: ReconvSpec {
            components: 2,
            params: vec![set(); 6],
            shift_initial: 0.25,
            fit_shift: true,
            window: Some((1.0, 2.0)),
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        },
        residuals: false,
    };
    op.forget_positions();
    assert_eq!(
        op,
        Operation::Reconvolution {
            spec: ReconvSpec {
                components: 2,
                params: vec![ParamSetting::default(); 6],
                shift_initial: 0.25,
                fit_shift: true,
                window: None,
                background: ReconvBackground::Fitted,
                rise_limit: None,
                subtract_response_floor: false,
                response_rise_limit: None,
            },
            residuals: false,
        }
    );
}

#[test]
fn forget_positions_keeps_the_definition_of_a_baseline() {
    let method = BaselineMethod::Anchors {
        points: vec![(0.0, 1.0), (2.0, 3.0)],
        interpolation: Interpolation::Spline,
    };
    let mut op = baseline(method.clone());
    op.forget_positions();
    assert_eq!(op, baseline(method));
    // Not even a huge degree is compiled: nothing is allocated.
    let mut op = fit(Model::Polynomial { degree: u32::MAX }, vec![set()]);
    op.forget_positions();
    assert_eq!(
        op,
        fit(
            Model::Polynomial { degree: u32::MAX },
            vec![ParamSetting::default()]
        )
    );
}

// ── Automatic estimation ─────────────────────────────────────────────

fn line_series() -> Series {
    let x: Vec<f64> = (0..50).map(f64::from).collect();
    let y = x.iter().map(|x| 300.0 * x + 40.0).collect();
    Series::new(x, y)
}

#[test]
fn auto_initial_follows_the_model_on_the_points_of_the_range() {
    let series = line_series();
    let mut spec = FitSpec {
        model: Model::Linear,
        params: Vec::new(),
    };
    // Without a range: the whole line; the settings are brought to the length
    // of the model.
    spec.auto_initial(&series, None);
    let expected = spec.model.compile().unwrap().guess(&series);
    let initial: Vec<Option<f64>> = spec.params.iter().map(|p| p.initial).collect();
    assert_eq!(
        initial,
        expected.iter().map(|v| Some(*v)).collect::<Vec<_>>()
    );
    assert!((expected[0] - 40.0).abs() < 1e-6 && (expected[1] - 300.0).abs() < 1e-6);

    // A range keeps only its points, bounds included, in any order: on this
    // exact model the start does not change, so it is tested with Y values
    // that break the line outside the range.
    let mut broken = series.clone();
    for (x, y) in broken.x.iter().zip(broken.y.iter_mut()) {
        if *x < 10.0 || *x > 20.0 {
            *y = -5_000.0;
        }
    }
    let mut spec = FitSpec {
        model: Model::Linear,
        params: Vec::new(),
    };
    spec.auto_initial(&broken, Some((20.0, 10.0)));
    let initial: Vec<f64> = spec.params.iter().map(|p| p.initial.unwrap()).collect();
    assert!((initial[0] - 40.0).abs() < 1e-6, "{initial:?}");
    assert!((initial[1] - 300.0).abs() < 1e-6, "{initial:?}");
    // Without a range, the broken points pull the estimate elsewhere (witness).
    let mut spec = FitSpec {
        model: Model::Linear,
        params: Vec::new(),
    };
    spec.auto_initial(&broken, None);
    assert!((spec.params[1].initial.unwrap() - 300.0).abs() > 1.0);
}

#[test]
fn auto_initial_ignores_fixed_parameters_and_unreadable_models() {
    let series = line_series();
    let mut spec = FitSpec {
        model: Model::Linear,
        params: vec![
            ParamSetting {
                initial: Some(7.0),
                fixed: true,
                ..ParamSetting::default()
            },
            ParamSetting::default(),
        ],
    };
    spec.auto_initial(&series, None);
    assert_eq!(spec.params[0].initial, Some(7.0));
    assert!((spec.params[1].initial.unwrap() - 300.0).abs() < 1e-6);

    // A model that does not compile: nothing moves.
    let mut bad = FitSpec {
        model: custom("a*"),
        params: vec![ParamSetting::default()],
    };
    bad.auto_initial(&series, None);
    assert_eq!(bad.params, vec![ParamSetting::default()]);
}

#[test]
fn validate_refuses_any_non_finite_zone_bound_lo_and_hi() {
    let zones = |zones| baseline(BaselineMethod::Zones { zones, degree: 1 });
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for z in [(bad, 1.0), (0.0, bad), (bad, bad)] {
            assert_eq!(zones(vec![z]).validate(), invalid("zones"), "{z:?}");
            // Valid zone next to it: before or after, the refusal holds.
            assert_eq!(zones(vec![(0.0, 1.0), z]).validate(), invalid("zones"));
            assert_eq!(zones(vec![z, (0.0, 1.0)]).validate(), invalid("zones"));
            assert_eq!(zones(vec![z]).readiness(), Readiness::NeedsZone);
            assert_eq!(zones(vec![(0.0, 1.0), z]).readiness(), Readiness::NeedsZone);
            assert_eq!(zones(vec![z, (0.0, 1.0)]).readiness(), Readiness::NeedsZone);
        }
    }
}

#[test]
fn validate_accepts_degenerate_reversed_zone_and_extreme_degrees() {
    let with = |zones: Vec<(f64, f64)>, degree| {
        baseline(BaselineMethod::Zones { zones, degree }).validate()
    };
    assert_eq!(with(vec![(2.0, 2.0)], 1), Ok(()));
    assert_eq!(with(vec![(3.0, 1.0)], 1), Ok(()));
    assert_eq!(with(vec![(0.0, 1.0)], MAX_DEGREE), Ok(()));
    assert_eq!(with(vec![(0.0, 1.0)], MAX_DEGREE + 1), invalid("degree"));
    // Degree 0: the constant, allowed (#298).
    assert_eq!(with(vec![(0.0, 1.0)], 0), Ok(()));
    // A non-finite zone wins over the degree (zone error first).
    assert_eq!(with(vec![(f64::NAN, 1.0)], 0), invalid("zones"));
    assert_eq!(
        with(vec![(f64::NAN, 1.0)], MAX_DEGREE + 1),
        invalid("zones")
    );
    // Valid and reversed zones are ready.
    let ready = |zones| baseline(BaselineMethod::Zones { zones, degree: 1 }).readiness();
    assert_eq!(ready(vec![(2.0, 2.0)]), Readiness::Ready);
    assert_eq!(ready(vec![(3.0, 1.0)]), Readiness::Ready);
}

#[test]
fn run_refuses_a_non_finite_zone_bound_and_computes_otherwise() {
    let input = SeriesInput {
        x: (0..6).map(f64::from).collect(),
        y: vec![1.0, 3.0, 5.0, 7.0, 9.0, 11.0],
        sigma: None,
    };
    let zones = |zones| baseline(BaselineMethod::Zones { zones, degree: 1 });
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for z in [(bad, 3.0), (1.0, bad)] {
            assert_eq!(
                run(
                    &zones(vec![(0.0, 1.0), z]),
                    std::slice::from_ref(&input),
                    None,
                    &[]
                )
                .unwrap_err(),
                AnalysisError::InvalidParameter {
                    name: "zones".into()
                }
            );
        }
    }
    // Path without NaN: y = 2x + 1 is its own baseline, corrected = 0
    // (reversed zone included).
    for z in [(0.0, 2.0), (2.0, 0.0), (2.0, 2.0)] {
        let zs = if z.0 == z.1 {
            vec![(0.0, 1.0), z]
        } else {
            vec![z]
        };
        let out = run(&zones(zs), std::slice::from_ref(&input), None, &[]).unwrap();
        let corrected = out[0]
            .columns
            .iter()
            .find(|c| c.key == "corrected")
            .expect("corrected column");
        assert_eq!(corrected.data.len(), 6);
        assert!(corrected.data.iter().all(|v| v.abs() < 1e-9), "{z:?}");
    }
}

// ── Forced seed width (#285): validate, decompose and run agree ─

fn gaussian_peak() -> SeriesInput {
    let x: Vec<f64> = (0..300).map(|i| f64::from(i) * 0.1).collect();
    let y = x
        .iter()
        .map(|v| 5.0 * libm::exp(-4.0 * std::f64::consts::LN_2 * ((v - 15.0) / 2.0).powi(2)))
        .collect();
    SeriesInput { x, y, sigma: None }
}

fn seeded_peaks(fwhm: Option<f64>) -> Operation {
    Operation::Peaks {
        spec: PeaksSpec {
            shape: PeakShape::Gaussian,
            background: PeakBackground::None,
            seeds: vec![PeakSeed {
                center: 14.0,
                height: None,
                fwhm,
            }],
            link_widths: false,
            center_window: None,
        },
        auto: None,
        range: None,
        residuals: false,
    }
}

#[test]
fn seed_width_validate_decompose_and_run_give_the_same_variant() {
    use stokesforge_analysis::peaks::decompose;
    let input = gaussian_peak();
    let series = Series::new(input.x.clone(), input.y.clone());
    for fwhm in [0.0, -0.0, -1.0, f64::NEG_INFINITY] {
        let op = seeded_peaks(Some(fwhm));
        let Operation::Peaks { spec, .. } = &op else {
            unreachable!()
        };
        assert_eq!(op.validate(), invalid("seeds"), "validate {fwhm:e}");
        assert_eq!(
            decompose(&series, spec),
            Err(AnalysisError::InvalidParameter {
                name: "seeds".into()
            }),
            "decompose {fwhm:e}"
        );
        assert_eq!(
            run(&op, std::slice::from_ref(&input), None, &[]).unwrap_err(),
            AnalysisError::InvalidParameter {
                name: "seeds".into()
            },
            "run {fwhm:e}"
        );
    }
    // NaN and inf: refused by `validate` (hence by `run`) with the same
    // variant, before `decompose` has to care.
    for fwhm in [f64::NAN, f64::INFINITY] {
        let op = seeded_peaks(Some(fwhm));
        assert_eq!(op.validate(), invalid("seeds"));
        assert_eq!(
            run(&op, std::slice::from_ref(&input), None, &[]).unwrap_err(),
            AnalysisError::InvalidParameter {
                name: "seeds".into()
            }
        );
    }
    // A valid or absent width passes all three.
    for fwhm in [None, Some(2.0), Some(f64::MIN_POSITIVE)] {
        assert_eq!(seeded_peaks(fwhm).validate(), Ok(()));
    }
    let ok = run(&seeded_peaks(None), std::slice::from_ref(&input), None, &[]).unwrap();
    assert_eq!(ok.len(), 1);
}

#[test]
fn a_tiny_seed_height_is_accepted_by_run_with_the_not_converged_warning() {
    use stokesforge_analysis::ops::Warning;
    let mut op = seeded_peaks(None);
    if let Operation::Peaks { spec, .. } = &mut op {
        spec.seeds[0].height = Some(1e-9);
    }
    let out = run(&op, &[gaussian_peak()], None, &[]).unwrap();
    assert!(out[0].warnings.contains(&Warning::NotConverged));
}

/// #645: "forget the positions" clears the hand limit of the rise (a position)
/// and keeps the background choice; with the background not fitted, the row of
/// `bkg` goes back to its fixed 0, with *Fitted* it is free.
#[test]
fn forget_positions_keeps_the_background_choice_and_clears_the_rise_limit() {
    let reconv = |background, params| Operation::Reconvolution {
        spec: ReconvSpec {
            components: 1,
            params,
            shift_initial: 0.0,
            fit_shift: true,
            window: Some((1.0, 2.0)),
            background,
            rise_limit: Some(0.7),
            subtract_response_floor: false,
            response_rise_limit: None,
        },
        residuals: false,
    };
    let mut before_rise = reconv(ReconvBackground::BeforeRise, vec![set(); 4]);
    before_rise.forget_positions();
    let Operation::Reconvolution { spec, .. } = &before_rise else {
        panic!("reconvolution");
    };
    assert_eq!(spec.background, ReconvBackground::BeforeRise);
    assert_eq!(spec.rise_limit, None);
    assert_eq!(spec.window, None);
    assert_eq!(spec.params, ReconvSpec::default_params(1));
    let mut fitted = reconv(ReconvBackground::Fitted, vec![set(); 4]);
    fitted.forget_positions();
    let Operation::Reconvolution { spec, .. } = &fitted else {
        panic!("reconvolution");
    };
    assert_eq!(spec.background, ReconvBackground::Fitted);
    assert_eq!(spec.params, vec![ParamSetting::default(); 4]);
}
