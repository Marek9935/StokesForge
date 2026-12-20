//! Fit of a curve as a weighted sum of reference spectra (#644).

use stokesforge_analysis::combination::{combine, Combination, CombinationSpec};
use stokesforge_analysis::ops::{AuxInput, SeriesInput, Warning, MAX_REFERENCES};
use stokesforge_analysis::AnalysisError;

fn grid(n: usize) -> Vec<f64> {
    (0..n).map(|i| i as f64).collect()
}

fn s1(x: f64) -> f64 {
    1.0 + x
}

fn s2(x: f64) -> f64 {
    (x - 9.0) * (x - 9.0) / 10.0
}

fn reference(xs: &[f64], f: impl Fn(f64) -> f64) -> AuxInput {
    AuxInput {
        x: xs.to_vec(),
        y: xs.iter().map(|&x| f(x)).collect(),
    }
}

fn data(xs: &[f64], f: impl Fn(f64) -> f64) -> SeriesInput {
    SeriesInput {
        x: xs.to_vec(),
        y: xs.iter().map(|&x| f(x)).collect(),
        sigma: None,
    }
}

fn plain() -> CombinationSpec {
    CombinationSpec::default()
}

fn mix(x: f64) -> f64 {
    0.3 * s1(x) + 0.7 * s2(x)
}

#[test]
fn two_references_on_the_same_grid_give_exact_weights() {
    let xs = grid(20);
    let refs = [reference(&xs, s1), reference(&xs, s2)];
    let r = combine(&data(&xs, mix), &refs, &plain()).unwrap();
    assert!((r.weights[0].value - 0.3).abs() < 1e-12);
    assert!((r.weights[1].value - 0.7).abs() < 1e-12);
    assert!((r.r_squared - 1.0).abs() < 1e-12);
    assert_eq!((r.points, r.dof, r.out_of_reference), (20, 18, 0));
    assert!(r.warnings.is_empty());
    for i in 0..20 {
        assert!((r.fitted[i] - mix(xs[i])).abs() < 1e-10);
        assert!((r.components[0][i] - 0.3 * s1(xs[i])).abs() < 1e-10);
        assert!(r.residuals[i].abs() < 1e-10);
    }
}

#[test]
fn references_on_their_own_coarser_grid_are_interpolated() {
    let xs = grid(21);
    let coarse: Vec<f64> = (0..=4).map(|i| f64::from(i) * 5.0).collect();
    // Two lines: a linear interpolation reproduces them exactly.
    let l1 = |x: f64| 1.0 + x;
    let l2 = |x: f64| 2.0 - 0.1 * x;
    let refs = [reference(&coarse, l1), reference(&coarse, l2)];
    let y = |x: f64| 0.3 * l1(x) + 0.7 * l2(x);
    let r = combine(&data(&xs, y), &refs, &plain()).unwrap();
    assert!((r.weights[0].value - 0.3).abs() < 1e-12, "{:?}", r.weights);
    assert!((r.weights[1].value - 0.7).abs() < 1e-12);
    assert_eq!(r.points, 21);
}

#[test]
fn rows_outside_a_reference_domain_are_left_out_and_counted() {
    let xs = grid(10);
    let inner: Vec<f64> = (2..=7).map(f64::from).collect();
    let refs = [reference(&inner, s1), reference(&xs, s2)];
    let r = combine(&data(&xs, mix), &refs, &plain()).unwrap();
    assert_eq!((r.out_of_reference, r.points), (4, 6));
    for i in [0, 1, 8, 9] {
        assert!(r.fitted[i].is_nan() && r.residuals[i].is_nan());
        assert!(r.components[0][i].is_nan() && r.components[1][i].is_nan());
    }
    assert!(r.fitted[5].is_finite());
    assert!((r.weights[0].value - 0.3).abs() < 1e-12);
}

#[test]
fn a_hole_in_a_reference_is_bridged_and_warned() {
    let xs = grid(10);
    let mut hole = reference(&xs, s1);
    hole.y[4] = f64::NAN;
    let refs = [hole, reference(&xs, s2)];
    let r = combine(&data(&xs, mix), &refs, &plain()).unwrap();
    // s1 is a line: bridging x = 4 is exact; only that row lies in the hole.
    assert_eq!(r.warnings, vec![Warning::BridgedReferenceGap(1)]);
    assert!((r.weights[0].value - 0.3).abs() < 1e-12);
}

/// A noisy curve, deterministic.
fn noisy(x: f64) -> f64 {
    mix(x) + 0.05 * (((x * 7.0) % 5.0) - 2.0)
}

#[test]
fn standard_errors_follow_the_direct_formula() {
    let xs = grid(20);
    let refs = [reference(&xs, s1), reference(&xs, s2)];
    let r = combine(&data(&xs, noisy), &refs, &plain()).unwrap();
    // Normal equations of a 2-parameter problem, by hand.
    let (mut a, mut b, mut d, mut p, mut q) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for &x in &xs {
        let (u, v, y) = (s1(x), s2(x), noisy(x));
        a += u * u;
        b += u * v;
        d += v * v;
        p += u * y;
        q += v * y;
    }
    let det = a * d - b * b;
    let (w1, w2) = ((d * p - b * q) / det, (a * q - b * p) / det);
    let rss: f64 = xs
        .iter()
        .map(|&x| (noisy(x) - w1 * s1(x) - w2 * s2(x)).powi(2))
        .sum();
    let s2v = rss / 18.0;
    let (e1, e2) = ((s2v * d / det).sqrt(), (s2v * a / det).sqrt());
    assert!((r.weights[0].value - w1).abs() < 1e-10);
    assert!((r.weights[1].value - w2).abs() < 1e-10);
    let got1 = r.weights[0].error.unwrap();
    let got2 = r.weights[1].error.unwrap();
    assert!((got1 - e1).abs() < 1e-10 * e1, "{got1} vs {e1}");
    assert!((got2 - e2).abs() < 1e-10 * e2, "{got2} vs {e2}");
}

#[test]
fn a_constant_sigma_changes_neither_weights_nor_errors() {
    let xs = grid(20);
    let refs = [reference(&xs, s1), reference(&xs, s2)];
    let plain_fit = combine(&data(&xs, noisy), &refs, &plain()).unwrap();
    let mut d = data(&xs, noisy);
    d.sigma = Some(vec![0.25; 20]);
    let w = combine(&d, &refs, &plain()).unwrap();
    for j in 0..2 {
        assert!((w.weights[j].value - plain_fit.weights[j].value).abs() < 1e-10);
        let (a, b) = (
            w.weights[j].error.unwrap(),
            plain_fit.weights[j].error.unwrap(),
        );
        assert!((a - b).abs() < 1e-10 * b);
    }
    d.sigma = Some(vec![0.0; 20]);
    assert!(matches!(
        combine(&d, &refs, &plain()),
        Err(AnalysisError::InvalidParameter { .. })
    ));
}

#[test]
fn collinear_references_are_a_singular_system() {
    let xs = grid(20);
    let refs = [reference(&xs, s1), reference(&xs, |x| 2.0 * s1(x))];
    assert_eq!(
        combine(&data(&xs, mix), &refs, &plain()).unwrap_err(),
        AnalysisError::SingularSystem
    );
}

#[test]
fn the_range_restricts_the_fit() {
    let xs = grid(20);
    let refs = [reference(&xs, s1), reference(&xs, s2)];
    // Garbage outside [4, 14]: it must not move the weights.
    let d = data(&xs, |x| {
        if (4.0..=14.0).contains(&x) {
            mix(x)
        } else {
            1e3
        }
    });
    let spec = CombinationSpec {
        non_negative: false,
        range: Some((14.0, 4.0)),
    };
    let r = combine(&d, &refs, &spec).unwrap();
    assert_eq!(r.points, 11);
    assert!((r.weights[0].value - 0.3).abs() < 1e-12);
    assert!(r.fitted[0].is_nan() && r.fitted[19].is_nan());
    let empty = CombinationSpec {
        non_negative: false,
        range: Some((100.0, 200.0)),
    };
    assert_eq!(
        combine(&d, &refs, &empty).unwrap_err(),
        AnalysisError::EmptyRange
    );
}

#[test]
fn validation_of_the_reference_count_and_the_point_count() {
    let xs = grid(20);
    let one = reference(&xs, s1);
    let too_many = vec![one.clone(); MAX_REFERENCES + 1];
    assert!(matches!(
        combine(&data(&xs, mix), &too_many, &plain()),
        Err(AnalysisError::InvalidParameter { .. })
    ));
    assert_eq!(
        combine(&data(&xs, mix), &[], &plain()).unwrap_err(),
        AnalysisError::EmptyReference
    );
    let short = data(&xs[..2], mix);
    let refs = [one, reference(&xs, s2), reference(&xs, |x| x * x)];
    assert_eq!(
        combine(&short, &refs, &plain()).unwrap_err(),
        AnalysisError::NotEnoughPoints {
            found: 2,
            needed: 3
        }
    );
}

/// Y rises with S1 and falls with S2: the free fit gives S2 a negative weight.
fn tilted(x: f64) -> f64 {
    s1(x) - 0.05 * s2(x) + 0.02 * (((x * 7.0) % 5.0) - 2.0)
}

fn nn() -> CombinationSpec {
    CombinationSpec {
        non_negative: true,
        range: None,
    }
}

#[test]
fn non_negative_holds_a_negative_weight_at_zero_and_refits_the_others() {
    let xs = grid(20);
    let refs = [reference(&xs, s1), reference(&xs, s2)];
    let free = combine(&data(&xs, tilted), &refs, &plain()).unwrap();
    assert!(free.weights[1].value < 0.0, "{:?}", free.weights);
    let r = combine(&data(&xs, tilted), &refs, &nn()).unwrap();
    assert_eq!(r.weights[1].value, 0.0);
    assert_eq!(r.weights[1].error, None);
    assert!(r.weights[0].error.is_some());
    assert_eq!(r.dof, 19);
    // The other weight is the one-reference fit of S1 alone.
    let alone = combine(&data(&xs, tilted), &refs[..1], &plain()).unwrap();
    assert_eq!(
        r.weights[0].value.to_bits(),
        alone.weights[0].value.to_bits()
    );
    assert!(r.components[1].iter().all(|v| *v == 0.0));
}

#[test]
fn an_inactive_constraint_gives_the_unconstrained_result_to_the_bit() {
    let xs = grid(20);
    let refs = [reference(&xs, s1), reference(&xs, s2)];
    let free = combine(&data(&xs, noisy), &refs, &plain()).unwrap();
    let r = combine(&data(&xs, noisy), &refs, &nn()).unwrap();
    assert_eq!(r.dof, free.dof);
    for j in 0..2 {
        assert_eq!(
            r.weights[j].value.to_bits(),
            free.weights[j].value.to_bits()
        );
        assert_eq!(
            r.weights[j].error.unwrap().to_bits(),
            free.weights[j].error.unwrap().to_bits()
        );
    }
    assert_eq!(r.r_squared.to_bits(), free.r_squared.to_bits());
}

#[test]
fn non_negative_is_deterministic() {
    let xs = grid(20);
    let refs = [
        reference(&xs, s1),
        reference(&xs, s2),
        reference(&xs, |x| libm::cos(x * 0.7) + 2.0),
    ];
    let a = combine(&data(&xs, tilted), &refs, &nn()).unwrap();
    let b = combine(&data(&xs, tilted), &refs, &nn()).unwrap();
    for j in 0..3 {
        assert_eq!(a.weights[j].value.to_bits(), b.weights[j].value.to_bits());
        assert!(a.weights[j].value >= 0.0);
    }
    assert_eq!(a.fitted.len(), b.fitted.len());
    for (u, v) in a.fitted.iter().zip(&b.fitted) {
        assert_eq!(u.to_bits(), v.to_bits());
    }
}

#[allow(dead_code)]
fn _uses(_: &Combination) {}
