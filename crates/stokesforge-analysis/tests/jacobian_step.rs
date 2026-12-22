//! #591: the difference step of a parameter must not depend on the size of
//! the other parameters. A Gaussian of amplitude 1e15 is the same problem as
//! one of amplitude 1, Y multiplied by 1e15: the center, the width and their
//! uncertainties must not move.

use stokesforge_analysis::fit::{fit, FitInput, FitSpec, FittedSeries, ParamSetting};
use stokesforge_analysis::model::Model;
use stokesforge_analysis::series::Series;

/// Gaussian y0 = 0, xc = 5, fwhm = 1 on X in [0, 10], height `a`, with a
/// deterministic noise of 1 % of `a`, started from `start` (y0, A, xc, fwhm).
fn gaussian(a: f64, start: Option<[f64; 4]>) -> FittedSeries {
    let x: Vec<f64> = (0..201).map(|i| f64::from(i) / 20.0).collect();
    let y: Vec<f64> = x
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let u = x - 5.0;
            a * (libm::exp(-4.0 * std::f64::consts::LN_2 * u * u)
                + 0.01 * libm::sin(i as f64 * 1.7))
        })
        .collect();
    let params = start.map_or_else(Vec::new, |s| {
        s.iter()
            .map(|v| ParamSetting {
                initial: Some(*v),
                fixed: false,
                min: None,
                max: None,
                shared: false,
            })
            .collect()
    });
    let spec = FitSpec {
        model: Model::Gaussian,
        params,
    };
    let input = FitInput {
        series: Series::new(x, y),
        sigma: None,
    };
    fit(&[input], &spec).unwrap().series.remove(0)
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * a.abs().max(b.abs())
}

/// Same fit at amplitude 1 and 1e15: xc and fwhm (and their errors) equal,
/// y0 and A (and their errors) multiplied by 1e15.
fn check_same(start: impl Fn(f64) -> Option<[f64; 4]>) {
    const BIG: f64 = 1e15;
    let (one, big) = (gaussian(1.0, start(1.0)), gaussian(BIG, start(BIG)));
    let ctx = format!("A = 1: {one:?}\nA = 1e15: {big:?}");
    assert!(!big.plateau && big.undetermined == 0, "{ctx}");
    for j in 0..4 {
        let factor = if j < 2 { BIG } else { 1.0 };
        let (v1, vb) = (one.values[j] * factor, big.values[j]);
        // y0 is near 0: compare it to the height.
        let tol = if j == 0 { 1e-6 * BIG } else { 1e-6 * v1.abs() };
        assert!((v1 - vb).abs() <= tol, "value {j}: {v1} vs {vb}\n{ctx}");
        let (e1, eb) = (one.errors[j].unwrap() * factor, big.errors[j].unwrap());
        assert!(close(e1, eb, 1e-3), "error {j}: {e1} vs {eb}\n{ctx}");
    }
}

#[test]
fn a_huge_gaussian_from_the_automatic_start_has_the_unit_center_and_errors() {
    check_same(|_| None);
}

#[test]
fn a_huge_gaussian_started_off_center_has_the_unit_center_and_errors() {
    check_same(|a| Some([0.0, 0.8 * a, 5.3, 1.4]));
}

// ---- Other slots of the lot of C1 and the cases of the whole lot ----

use stokesforge_analysis::ops::{run, Operation, Outcome, SeriesInput};
use stokesforge_analysis::peaks::{PeakBackground, PeakSeed, PeakShape, PeaksSpec};

fn setting(initial: Option<f64>) -> ParamSetting {
    ParamSetting {
        initial,
        ..Default::default()
    }
}

/// Noisy Gaussian y0 = 0, xc, fwhm = 1, height `a`, on `n` points of step `dx`
/// from `x0`.
fn gaussian_curve(a: f64, xc: f64, x0: f64, dx: f64, n: usize) -> FitInput {
    let x: Vec<f64> = (0..n).map(|i| x0 + dx * i as f64).collect();
    let y: Vec<f64> = x
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let u = x - xc;
            a * (libm::exp(-4.0 * std::f64::consts::LN_2 * u * u)
                + 0.01 * libm::sin(i as f64 * 1.7))
        })
        .collect();
    FitInput {
        series: Series::new(x, y),
        sigma: None,
    }
}

fn fit_model(input: FitInput, model: Model, params: Vec<ParamSetting>) -> FittedSeries {
    fit(&[input], &FitSpec { model, params })
        .unwrap()
        .series
        .remove(0)
}

fn assert_unit(one: &FittedSeries, big: &FittedSeries, j: usize, what: &str) {
    let ctx = format!("{what}\nA = 1: {one:?}\nA = 1e15: {big:?}");
    assert!(close(one.values[j], big.values[j], 1e-6), "value {ctx}");
    let (e1, eb) = (one.errors[j].unwrap(), big.errors[j].unwrap());
    assert!(close(e1, eb, 1e-3), "error {ctx}");
}

#[test]
fn a_center_exactly_at_zero_keeps_its_unit_value_and_error() {
    let run = |a: f64| {
        let input = gaussian_curve(a, 0.0, -5.0, 0.05, 201);
        fit_model(input, Model::Gaussian, vec![])
    };
    let (one, big) = (run(1.0), run(1e15));
    assert!(!big.plateau && big.undetermined == 0, "{big:?}");
    assert!(one.values[2].abs() < 0.01, "{one:?}");
    // xc is near 0: compare to the width.
    assert!(
        (one.values[2] - big.values[2]).abs() < 1e-6,
        "{one:?} {big:?}"
    );
    assert!(close(one.errors[2].unwrap(), big.errors[2].unwrap(), 1e-3));
    assert_unit(&one, &big, 3, "fwhm");
}

#[test]
fn a_huge_exponential_has_the_unit_decay_time_and_error() {
    let run = |a: f64| {
        let x: Vec<f64> = (0..100).map(|i| f64::from(i) * 0.1).collect();
        let y: Vec<f64> = x
            .iter()
            .enumerate()
            .map(|(i, x)| a * (libm::exp(-x / 2.0) + 0.01 * libm::sin(i as f64 * 1.7)))
            .collect();
        let input = FitInput {
            series: Series::new(x, y),
            sigma: None,
        };
        fit_model(
            input,
            Model::Exponential,
            vec![setting(None), setting(Some(1.0))],
        )
    };
    let (one, big) = (run(1.0), run(1e30));
    assert!(!big.plateau, "{big:?}");
    assert_unit(&one, &big, 1, "tau");
}

#[test]
fn a_global_fit_of_a_small_and_a_huge_curve_finds_both_centers() {
    let small = gaussian_curve(1.0, 4.0, 0.0, 0.05, 201);
    let huge = gaussian_curve(1e15, 6.0, 0.0, 0.05, 201);
    let params = vec![
        setting(None),
        setting(None),
        setting(None),
        ParamSetting {
            shared: true,
            ..Default::default()
        },
    ];
    let r = fit(
        &[small, huge],
        &FitSpec {
            model: Model::Gaussian,
            params,
        },
    )
    .unwrap();
    assert!((r.series[0].values[2] - 4.0).abs() < 0.01, "{r:?}");
    assert!((r.series[1].values[2] - 6.0).abs() < 0.01, "{r:?}");
}

fn out_value(o: &Outcome, key: &str, index: Option<usize>) -> (f64, Option<f64>) {
    let v = o
        .values
        .iter()
        .find(|v| v.key == key && v.index == index)
        .unwrap_or_else(|| panic!("value '{key}' missing"));
    (v.value, v.error)
}

fn two_peaks(a: f64) -> SeriesInput {
    let x: Vec<f64> = (0..120).map(|i| i as f64 * 0.25).collect();
    let y = x
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let g = |xc: f64, h: f64, w: f64| {
                h * libm::exp(-4.0 * std::f64::consts::LN_2 * ((v - xc) / w).powi(2))
            };
            a * (g(10.0, 1.0, 3.0) + g(20.0, 0.6, 4.0) + 0.002 * libm::sin(3.0 * i as f64))
        })
        .collect();
    SeriesInput { x, y, sigma: None }
}

#[test]
fn peaks_on_a_huge_y_find_the_unit_centers_widths_and_errors() {
    let op = Operation::Peaks {
        spec: PeaksSpec {
            shape: PeakShape::Gaussian,
            background: PeakBackground::Constant,
            seeds: [10.0, 20.0]
                .iter()
                .map(|&c| PeakSeed {
                    center: c,
                    height: None,
                    fwhm: None,
                })
                .collect(),
            link_widths: false,
            center_window: None,
        },
        auto: None,
        range: None,
        residuals: false,
    };
    let go = |a: f64| run(&op, &[two_peaks(a)], None, &[]).unwrap().remove(0);
    let (one, big) = (go(1.0), go(1e30));
    for i in [1, 2] {
        for key in ["peak.center", "peak.fwhm"] {
            let (v1, e1) = out_value(&one, key, Some(i));
            let (vb, eb) = out_value(&big, key, Some(i));
            assert!(close(v1, vb, 1e-6), "{key} {i}: {v1} {vb}");
            assert!(
                close(e1.unwrap(), eb.unwrap(), 1e-3),
                "{key} {i}: {e1:?} {eb:?}"
            );
        }
    }
}

#[test]
fn a_reconvolution_on_a_huge_y_finds_the_unit_decay_time() {
    use stokesforge_analysis::deconv::{ReconvBackground, ReconvSpec};
    use stokesforge_analysis::ops::AuxInput;
    let n = 200;
    let x: Vec<f64> = (0..n).map(|i| i as f64 * 0.05).collect();
    let irf: Vec<f64> = x
        .iter()
        .map(|t| libm::exp(-(t - 1.0_f64).powi(2) / (2.0 * 0.1 * 0.1)))
        .collect();
    let sum: f64 = irf.iter().sum();
    let u: Vec<f64> = x.iter().map(|t| 50.0 * libm::exp(-t / 1.5)).collect();
    let y: Vec<f64> = (0..n)
        .map(|k| {
            (0..=k).map(|j| irf[j] / sum * u[k - j]).sum::<f64>() + 0.5 + 0.01 * libm::sin(k as f64)
        })
        .collect();
    let aux = AuxInput {
        x: x.clone(),
        y: irf,
    };
    let op = Operation::Reconvolution {
        spec: ReconvSpec {
            components: 1,
            params: vec![],
            shift_initial: 0.0,
            fit_shift: false,
            window: None,
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        },
        residuals: false,
    };
    let go = |a: f64| {
        let input = SeriesInput {
            x: x.clone(),
            y: y.iter().map(|v| v * a).collect(),
            sigma: None,
        };
        run(&op, &[input], Some(&aux), &[]).unwrap().remove(0)
    };
    let (one, big) = (go(1.0), go(1e30));
    let (v1, e1) = out_value(&one, "param.tau1", None);
    let (vb, eb) = out_value(&big, "param.tau1", None);
    assert!(close(v1, vb, 1e-6), "{v1} {vb}");
    assert!(close(e1.unwrap(), eb.unwrap(), 1e-3), "{e1:?} {eb:?}");
}

#[test]
fn a_tiny_gaussian_has_the_unit_center_width_and_errors() {
    let run = |a: f64| {
        fit_model(
            gaussian_curve(a, 5.0, 0.0, 0.05, 201),
            Model::Gaussian,
            vec![],
        )
    };
    let (one, tiny) = (run(1.0), run(1e-12));
    assert!(!tiny.plateau && tiny.undetermined == 0, "{tiny:?}");
    for j in [2, 3] {
        assert_unit(&one, &tiny, j, "tiny");
    }
}

const FREE_GAUSSIAN: &str = "y0 + a*exp(-4*ln(2)*(x-c)^2/w^2)";

#[test]
fn a_free_gaussian_of_height_1e15_has_the_unit_center_width_and_errors() {
    let model = Model::Custom {
        formula: FREE_GAUSSIAN.into(),
    };
    let names: Vec<String> = model
        .compile()
        .unwrap()
        .params()
        .iter()
        .map(|p| p.name.clone())
        .collect();
    assert_eq!(names, ["y0", "a", "c", "w"]);
    let run = |a: f64| {
        let params = [0.0, 0.8 * a, 5.3, 1.4].map(|v| setting(Some(v))).to_vec();
        fit_model(
            gaussian_curve(a, 5.0, 0.0, 0.05, 201),
            model.clone(),
            params,
        )
    };
    let (one, big) = (run(1.0), run(1e15));
    assert!(!big.plateau && big.undetermined == 0, "{big:?}");
    for j in [2, 3] {
        assert_unit(&one, &big, j, "free gaussian");
    }
}

#[test]
fn a_free_fit_started_with_a_parameter_at_zero_converges() {
    let model = Model::Custom {
        formula: "a + b*x".into(),
    };
    let x: Vec<f64> = (0..50).map(|i| f64::from(i) * 0.1).collect();
    let y: Vec<f64> = x
        .iter()
        .enumerate()
        .map(|(i, x)| 2.0 + 3.0 * x + 0.01 * libm::sin(i as f64))
        .collect();
    let input = FitInput {
        series: Series::new(x, y),
        sigma: None,
    };
    let r = fit_model(input, model, vec![setting(Some(0.0)), setting(Some(0.0))]);
    assert!(!r.plateau, "{r:?}");
    assert!(
        (r.values[0] - 2.0).abs() < 0.02 && (r.values[1] - 3.0).abs() < 0.01,
        "{r:?}"
    );
}
