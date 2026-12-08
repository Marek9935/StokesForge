//! Fit, decomposition into peaks and reconvolution on a huge or a tiny Y
//! (#588): the calculation runs on Y divided by an exact power of two, the
//! Y-unit results are multiplied back. Every "exact" comparison below uses a
//! base curve whose largest `|y|` is in `[1, 2)`, so that the scaled curve is
//! bit-for-bit the base curve.

use stokesforge_analysis::deconv::{ReconvSpec, RESCALE_ABOVE_EXPONENT};
use stokesforge_analysis::fit::{FitSpec, ParamSetting};
use stokesforge_analysis::model::Model;
use stokesforge_analysis::ops::{run, AuxInput, Operation, Outcome, SeriesInput, Warning};
use stokesforge_analysis::peaks::{PeakBackground, PeakSeed, PeakShape, PeaksSpec};
use stokesforge_analysis::AnalysisError;

fn pow2(v: f64, e: i32) -> f64 {
    libm::scalbn(v, e)
}

fn val(o: &Outcome, key: &str) -> f64 {
    o.values
        .iter()
        .find(|v| v.key == key)
        .unwrap_or_else(|| panic!("value '{key}' missing"))
        .value
}

fn err(o: &Outcome, key: &str) -> Option<f64> {
    o.values.iter().find(|v| v.key == key).unwrap().error
}

fn indexed(o: &Outcome, key: &str, i: usize) -> f64 {
    o.values
        .iter()
        .find(|v| v.key == key && v.index == Some(i))
        .unwrap_or_else(|| panic!("value '{key}' #{i} missing"))
        .value
}

fn gauss(x: f64, y0: f64, a: f64, xc: f64, w: f64) -> f64 {
    y0 + a * libm::exp(-4.0 * std::f64::consts::LN_2 * ((x - xc) / w).powi(2))
}

/// A noisy Gaussian on 50 points, its maximum brought into `[1, 2)`.
fn base_gaussian() -> SeriesInput {
    let x: Vec<f64> = (0..50).map(|i| i as f64 * 10.0 / 49.0).collect();
    let mut y: Vec<f64> = x
        .iter()
        .enumerate()
        .map(|(i, &v)| gauss(v, 0.1, 1.2, 5.0, 1.0) + 0.01 * libm::sin(7.0 * i as f64))
        .collect();
    normalize(&mut y);
    SeriesInput { x, y, sigma: None }
}

/// Divides by the power of two that brings the largest `|y|` into `[1, 2)`.
fn normalize(y: &mut [f64]) {
    let max = y.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    let e = libm::ilogb(max);
    for v in y.iter_mut() {
        *v = pow2(*v, -e);
    }
}

fn scaled(inp: &SeriesInput, e: i32) -> SeriesInput {
    SeriesInput {
        x: inp.x.clone(),
        y: inp.y.iter().map(|v| pow2(*v, e)).collect(),
        sigma: inp
            .sigma
            .as_ref()
            .map(|s| s.iter().map(|v| pow2(*v, e)).collect()),
    }
}

fn fit_op(model: Model, params: Vec<ParamSetting>) -> Operation {
    Operation::Fit {
        spec: FitSpec { model, params },
        range: None,
        residuals: false,
    }
}

fn fit_one(op: &Operation, inp: &SeriesInput) -> Result<Outcome, AnalysisError> {
    run(op, std::slice::from_ref(inp), None).map(|mut v| v.remove(0))
}

fn setting(initial: Option<f64>, fixed: bool, min: Option<f64>, max: Option<f64>) -> ParamSetting {
    ParamSetting {
        initial,
        fixed,
        min,
        max,
        shared: false,
    }
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * a.abs().max(b.abs())
}

#[test]
fn a_gaussian_on_a_y_near_1e200_is_fitted_with_the_rescaling_warning() {
    let mut inp = base_gaussian();
    for v in &mut inp.y {
        *v *= 1e200 / 1.3;
    }
    let o = fit_one(&fit_op(Model::Gaussian, vec![]), &inp).unwrap();
    assert!(o.warnings.contains(&Warning::SignalRescaled));
    assert!(
        close(val(&o, "param.A"), 1.2e200 / 1.3, 0.1),
        "{}",
        val(&o, "param.A")
    );
    assert!((val(&o, "param.xc") - 5.0).abs() < 0.05);
    assert!((val(&o, "param.fwhm") - 1.0).abs() < 0.1);
}

#[test]
fn the_rescaled_fit_is_the_unscaled_fit_times_a_power_of_two() {
    let base = base_gaussian();
    // y0 fixed, a maximum on A: the settings in Y units are scaled too.
    let settings = |e: i32| {
        vec![
            setting(Some(pow2(0.1, e)), true, None, None),
            setting(None, false, None, Some(pow2(5.0, e))),
        ]
    };
    let a = fit_one(&fit_op(Model::Gaussian, settings(0)), &base).unwrap();
    for e in [600, 500, -600] {
        let b = fit_one(&fit_op(Model::Gaussian, settings(e)), &scaled(&base, e)).unwrap();
        for key in ["param.y0", "param.A"] {
            assert_eq!(
                val(&b, key).to_bits(),
                pow2(val(&a, key), e).to_bits(),
                "{key} {e}"
            );
            assert_eq!(
                err(&b, key).map(f64::to_bits),
                err(&a, key).map(|v| pow2(v, e).to_bits()),
                "{key} error {e}"
            );
        }
        for key in ["param.xc", "param.fwhm", "stat.r_squared", "stat.dof"] {
            assert_eq!(val(&b, key).to_bits(), val(&a, key).to_bits(), "{key} {e}");
        }
        for key in ["param.xc", "param.fwhm"] {
            assert_eq!(
                err(&b, key).map(f64::to_bits),
                err(&a, key).map(f64::to_bits)
            );
        }
        assert_eq!(b.warnings.contains(&Warning::SignalRescaled), e > 0, "{e}");
    }
    // The reduced χ² of an unweighted fit grows with the square of Y.
    let b = fit_one(&fit_op(Model::Gaussian, settings(500)), &scaled(&base, 500)).unwrap();
    assert_eq!(
        val(&b, "stat.reduced_chi2").to_bits(),
        pow2(val(&a, "stat.reduced_chi2"), 1000).to_bits()
    );
}

#[test]
fn a_constrained_line_on_a_huge_y_converges_to_the_right_values() {
    // A starting slope of 3e160 for a true slope of 1e160: the unscaled
    // residual (1e160)² overflows at the start.
    let x: Vec<f64> = (0..10).map(|i| i as f64).collect();
    let y: Vec<f64> = x
        .iter()
        .map(|v| 1e160 * (1.0 + v) * (1.0 + 1e-3 * libm::sin(3.0 * v)))
        .collect();
    let inp = SeriesInput { x, y, sigma: None };
    let params = vec![
        setting(None, false, None, None),
        setting(Some(3e160), false, Some(0.0), None),
    ];
    let o = fit_one(&fit_op(Model::Linear, params), &inp).unwrap();
    assert!(
        close(val(&o, "param.slope"), 1e160, 1e-2),
        "{}",
        val(&o, "param.slope")
    );
    assert!(
        close(val(&o, "param.intercept"), 1e160, 1e-2),
        "{}",
        val(&o, "param.intercept")
    );
    assert!(o.warnings.contains(&Warning::SignalRescaled));
}

#[test]
fn a_polynomial_on_the_qr_path_scales_its_coefficients_and_errors() {
    let x: Vec<f64> = (0..30).map(|i| i as f64 * 0.1).collect();
    let mut y: Vec<f64> = x
        .iter()
        .enumerate()
        .map(|(i, v)| 1.0 + 0.5 * v + 0.1 * v * v + 0.01 * libm::sin(5.0 * i as f64))
        .collect();
    normalize(&mut y);
    let base = SeriesInput { x, y, sigma: None };
    let op = fit_op(Model::Polynomial { degree: 2 }, vec![]);
    let a = fit_one(&op, &base).unwrap();
    let b = fit_one(&op, &scaled(&base, 600)).unwrap();
    for k in 0..3 {
        let key = format!("param.c{k}");
        assert!(
            close(val(&b, &key), pow2(val(&a, &key), 600), 1e-12),
            "{key}"
        );
        let (ea, eb) = (err(&a, &key).unwrap(), err(&b, &key).unwrap());
        assert!(close(eb, pow2(ea, 600), 1e-12), "{key} error");
    }
    assert!(b.warnings.contains(&Warning::SignalRescaled));
}

fn two_peaks() -> SeriesInput {
    let x: Vec<f64> = (0..120).map(|i| i as f64 * 0.25).collect();
    let mut y: Vec<f64> = x
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            gauss(v, 0.05, 1.0, 10.0, 3.0)
                + gauss(v, 0.0, 0.6, 20.0, 4.0)
                + 0.002 * libm::sin(3.0 * i as f64)
        })
        .collect();
    normalize(&mut y);
    SeriesInput { x, y, sigma: None }
}

fn peaks_op(heights: Option<[f64; 2]>) -> Operation {
    let seed = |c: f64, k: usize| PeakSeed {
        center: c,
        height: heights.map(|h| h[k]),
        fwhm: None,
    };
    Operation::Peaks {
        spec: PeaksSpec {
            shape: PeakShape::Gaussian,
            background: PeakBackground::Constant,
            seeds: vec![seed(10.0, 0), seed(20.0, 1)],
            link_widths: false,
            center_window: None,
        },
        auto: None,
        range: None,
        residuals: false,
    }
}

#[test]
fn peaks_on_a_huge_y_scale_heights_and_areas_only() {
    let base = two_peaks();
    let a = fit_one(&peaks_op(Some([0.9, 0.5])), &base).unwrap();
    let b = fit_one(
        &peaks_op(Some([pow2(0.9, 600), pow2(0.5, 600)])),
        &scaled(&base, 600),
    )
    .unwrap();
    for i in [1, 2] {
        for key in ["peak.height", "peak.area"] {
            assert_eq!(
                indexed(&b, key, i).to_bits(),
                pow2(indexed(&a, key, i), 600).to_bits()
            );
        }
        for key in ["peak.center", "peak.fwhm", "peak.area_percent"] {
            assert_eq!(
                indexed(&b, key, i).to_bits(),
                indexed(&a, key, i).to_bits(),
                "{key}"
            );
        }
    }
    assert_eq!(
        val(&b, "background.y0").to_bits(),
        pow2(val(&a, "background.y0"), 600).to_bits()
    );
    // The curves written to the sheet come from the scaled-back model.
    for key in ["background", "peaks_sum", "peak"] {
        let col = |o: &Outcome| {
            o.columns
                .iter()
                .find(|c| c.key == key)
                .unwrap()
                .data
                .clone()
        };
        let expected: Vec<u64> = col(&a).iter().map(|v| pow2(*v, 600).to_bits()).collect();
        let got: Vec<u64> = col(&b).iter().map(|v| v.to_bits()).collect();
        assert_eq!(got, expected, "{key}");
    }
    assert!(b.warnings.contains(&Warning::SignalRescaled));
    assert!(!a.warnings.contains(&Warning::SignalRescaled));
}

#[test]
fn reconvolution_on_a_huge_y_scales_the_background_and_amplitudes_only() {
    let n = 200;
    let x: Vec<f64> = (0..n).map(|i| i as f64 * 0.05).collect();
    let irf_y: Vec<f64> = x
        .iter()
        .map(|t| libm::exp(-(t - 1.0_f64).powi(2) / (2.0 * 0.1 * 0.1)))
        .collect();
    let aux = AuxInput {
        x: x.clone(),
        y: irf_y.clone(),
    };
    let sum: f64 = irf_y.iter().sum();
    let u: Vec<f64> = x.iter().map(|t| 50.0 * libm::exp(-t / 1.5)).collect();
    let mut y: Vec<f64> = (0..n)
        .map(|k| {
            (0..=k).map(|j| irf_y[j] / sum * u[k - j]).sum::<f64>()
                + 0.5
                + 0.01 * libm::sin(k as f64)
        })
        .collect();
    normalize(&mut y);
    let base = SeriesInput { x, y, sigma: None };
    let op = Operation::Reconvolution {
        spec: ReconvSpec {
            components: 1,
            params: vec![],
            shift_initial: 0.0,
            fit_shift: false,
            window: None,
        },
        residuals: false,
    };
    let a = run(&op, std::slice::from_ref(&base), Some(&aux))
        .unwrap()
        .remove(0);
    let b = run(&op, &[scaled(&base, 600)], Some(&aux))
        .unwrap()
        .remove(0);
    for key in ["param.bkg", "param.A1"] {
        assert_eq!(
            val(&b, key).to_bits(),
            pow2(val(&a, key), 600).to_bits(),
            "{key}"
        );
    }
    for key in ["param.tau1", "param.shift", "stat.r_squared"] {
        assert_eq!(val(&b, key).to_bits(), val(&a, key).to_bits(), "{key}");
    }
    assert!(b.warnings.contains(&Warning::SignalRescaled));
    assert!(!a.warnings.contains(&Warning::SignalRescaled));
}

#[test]
fn a_weighted_fit_keeps_its_reduced_chi2_and_scales_sigma_with_y() {
    let mut base = base_gaussian();
    base.sigma = Some(base.y.iter().map(|y| 0.01 * (1.0 + y)).collect());
    let op = fit_op(Model::Gaussian, vec![]);
    let a = fit_one(&op, &base).unwrap();
    let b = fit_one(&op, &scaled(&base, 600)).unwrap();
    assert!(b.warnings.contains(&Warning::SignalRescaled));
    assert!(!b.warnings.contains(&Warning::ReducedChi2TooLarge));
    assert_eq!(
        val(&b, "stat.reduced_chi2").to_bits(),
        val(&a, "stat.reduced_chi2").to_bits()
    );
    assert_eq!(
        val(&b, "param.A").to_bits(),
        pow2(val(&a, "param.A"), 600).to_bits()
    );
}

#[test]
fn the_rescaling_threshold_of_the_fits_is_two_to_the_400() {
    // An exact line (QR path): its largest |y| is the last point.
    let top = pow2(1.0, RESCALE_ABOVE_EXPONENT);
    let x: Vec<f64> = (0..10).map(|i| i as f64).collect();
    let mut y: Vec<f64> = x.iter().map(|v| top * (0.5 + 0.5 * v / 9.0)).collect();
    y[9] = top;
    let mut inp = SeriesInput { x, y, sigma: None };
    let op = fit_op(Model::Linear, vec![]);
    let at = fit_one(&op, &inp).unwrap();
    assert!(!at.warnings.contains(&Warning::SignalRescaled));
    inp.y[9] = top.next_up();
    let above = fit_one(&op, &inp).unwrap();
    assert!(above.warnings.contains(&Warning::SignalRescaled));
    // Below: the tiny side, silent.
    let low = pow2(1.0, -RESCALE_ABOVE_EXPONENT);
    for v in &mut inp.y {
        *v = *v / top * low;
    }
    inp.y[9] = low;
    assert!(fit_one(&op, &inp).unwrap().warnings.is_empty());
}

#[test]
fn a_tiny_y_is_scaled_up_without_a_warning() {
    let base = base_gaussian();
    let op = fit_op(Model::Gaussian, vec![]);
    let a = fit_one(&op, &base).unwrap();
    let b = fit_one(&op, &scaled(&base, -600)).unwrap();
    assert!(b.warnings.is_empty(), "{:?}", b.warnings);
    assert_eq!(
        val(&b, "param.A").to_bits(),
        pow2(val(&a, "param.A"), -600).to_bits()
    );
    assert_eq!(val(&b, "param.xc").to_bits(), val(&a, "param.xc").to_bits());
}

#[test]
fn a_custom_formula_refuses_a_huge_y_with_its_own_error() {
    let mut inp = base_gaussian();
    for v in &mut inp.y {
        *v *= 1e200;
    }
    let op = fit_op(
        Model::Custom {
            formula: "y0+A*exp(-4*ln(2)*((x-xc)/w)^2)".into(),
        },
        vec![],
    );
    assert_eq!(
        fit_one(&op, &inp).unwrap_err(),
        AnalysisError::CustomModelYTooLarge
    );
    // A tiny Y is left as it is: no refusal of this kind.
    for v in &mut inp.y {
        *v *= 1e-400;
    }
    assert_ne!(
        fit_one(&op, &inp).err(),
        Some(AnalysisError::CustomModelYTooLarge)
    );
}

#[test]
fn an_unweighted_reduced_chi2_that_overflows_is_left_empty_with_a_warning() {
    let base = base_gaussian();
    let op = fit_op(Model::Gaussian, vec![]);
    let o = fit_one(&op, &scaled(&base, 600)).unwrap();
    assert!(val(&o, "stat.reduced_chi2").is_nan());
    assert!(o.warnings.contains(&Warning::ReducedChi2TooLarge));
    assert!(o.warnings.contains(&Warning::SignalRescaled));
    assert!(val(&o, "param.A").is_finite() && val(&o, "param.xc").is_finite());
}

#[test]
fn a_global_fit_uses_one_scale_from_the_largest_curve() {
    let a = base_gaussian();
    let mut b = base_gaussian();
    for v in &mut b.y {
        *v *= 0.5;
    }
    let params = vec![
        setting(None, false, None, None),
        setting(None, false, None, None),
        ParamSetting {
            shared: true,
            ..Default::default()
        },
        ParamSetting {
            shared: true,
            ..Default::default()
        },
    ];
    let op = fit_op(Model::Gaussian, params);
    let out = run(&op, &[scaled(&a, 600), scaled(&b, 590)], None).unwrap();
    assert!(out[0].warnings.contains(&Warning::SignalRescaled));
    let (a1, a2) = (val(&out[0], "param.A"), val(&out[1], "param.A"));
    assert!(close(a1 / a2, 2048.0, 0.1), "{a1} {a2}");
    assert!(a1.is_finite() && a1 > 1e170);
    assert!((val(&out[0], "param.xc") - 5.0).abs() < 0.1);
}
