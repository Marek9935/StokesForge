//! Fit of a curve as a weighted sum of experimental reference spectra (#644):
//! `Y ≈ w1·S1 + … + wN·SN`, by exact linear least squares (no offset term:
//! the baseline is corrected first), optionally with every weight held ≥ 0
//! (Lawson–Hanson active-set NNLS).
//!
//! Each reference lives on its own X grid. It is brought onto the data X by
//! linear interpolation, like the reference of a correction
//! ([`crate::correct`]): a data row outside the domain of **any** reference
//! is left out of the fit, counted, and its output cells are `NaN`; a hole in
//! the middle of a reference (X known, Y not finite) is bridged and the rows
//! that fall in it are counted ([`Warning::BridgedReferenceGap`]).
//!
//! Every column of the design matrix and Y are divided by an exact power of
//! two before the QR (the rank test then no longer depends on the units),
//! and the results are multiplied back. Standard errors are
//! `sqrt(diag((AᵀA)⁻¹) · χ²/dof)`; with a σ column the rows are weighted by
//! `1/σ`, as in a fit (#205). R² is the unweighted one, as in a linear fit.

use crate::correct::bridges_hole;
use crate::error::AnalysisError;
use crate::linalg::{least_squares, Matrix};
use crate::ops::{AuxInput, SeriesInput, Warning, MAX_REFERENCES};
use crate::scale::back;
use crate::series::{interpolate, Series};

/// Settings of the weighted-sum fit.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CombinationSpec {
    /// Constrain every weight to be ≥ 0 (a weight that would be negative is
    /// held at exactly 0 and has no error).
    pub non_negative: bool,
    /// Only the rows whose X is in `[a, b]` (either order) are fitted.
    pub range: Option<(f64, f64)>,
}

/// A fitted coefficient; `error` is `None` when it cannot be computed (no
/// degree of freedom, a non-finite variance, or a weight held at 0 by the
/// non-negativity constraint).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coefficient {
    pub value: f64,
    pub error: Option<f64>,
}

/// Result of [`combine`]. Every per-row vector has one cell per input row;
/// a row that was not fitted (empty cell, outside the range or outside a
/// reference domain) holds `NaN`.
#[derive(Debug, Clone, PartialEq)]
pub struct Combination {
    /// One weight per reference, in the order given.
    pub weights: Vec<Coefficient>,
    pub r_squared: f64,
    /// Rows used by the fit.
    pub points: usize,
    /// Degrees of freedom (`points` minus the free parameters).
    pub dof: usize,
    /// Weighted χ² (`Σ ((y − fit)/σ)²`, σ = 1 without a σ column).
    pub chi2: f64,
    /// The fitted curve (sum of the components).
    pub fitted: Vec<f64>,
    /// `w_i·S_i` on the data X, one vector per reference.
    pub components: Vec<Vec<f64>>,
    /// `y − fitted`.
    pub residuals: Vec<f64>,
    /// Rows with a valid X, Y and range, left out because they fall outside
    /// the domain of at least one reference.
    pub out_of_reference: usize,
    pub warnings: Vec<Warning>,
}

/// One reference ready to interpolate: sorted kept points and its holes.
struct Prepared {
    kept: Series,
    holes: Vec<f64>,
}

fn prepare(r: &AuxInput) -> Result<Prepared, AnalysisError> {
    if r.x.len() != r.y.len() {
        return Err(AnalysisError::LengthMismatch);
    }
    let mut kept = Series::default();
    let mut holes = Vec::new();
    for (&x, &y) in r.x.iter().zip(&r.y) {
        if !x.is_finite() {
            continue;
        }
        if y.is_finite() {
            kept.x.push(x);
            kept.y.push(y);
        } else {
            holes.push(x);
        }
    }
    if kept.is_empty() {
        return Err(AnalysisError::EmptyReference);
    }
    Ok(Prepared {
        kept: kept.sorted(),
        holes,
    })
}

/// Exponent `e` such that `max|v| · 2^-e` is in `[1, 2)`; 0 for an all-zero
/// or non-finite column.
fn exponent_of(v: &[f64]) -> i32 {
    let max = v
        .iter()
        .filter(|t| t.is_finite())
        .fold(0.0_f64, |m, t| m.max(t.abs()));
    if max == 0.0 {
        0
    } else {
        libm::ilogb(max)
    }
}

fn down(v: &[f64], e: i32) -> Vec<f64> {
    v.iter().map(|t| libm::scalbn(*t, -e)).collect()
}

/// A coefficient of the scaled problem brought back by `2^e`.
fn coefficient(
    value: f64,
    variance: Option<f64>,
    scale: f64,
    e: i32,
) -> Result<Coefficient, AnalysisError> {
    let error = variance.and_then(|var| {
        let v = var * scale;
        (v.is_finite() && v >= 0.0).then(|| v.sqrt())
    });
    Ok(Coefficient {
        value: back(value, e)?,
        // An error that leaves the range of `f64` is not worth a refusal.
        error: error
            .map(|s| libm::scalbn(s, e))
            .filter(|s: &f64| s.is_finite()),
    })
}

/// Weights of the scaled problem: value, variance of the free ones, and how
/// many are free.
struct Solved {
    coefficients: Vec<f64>,
    /// `(AᵀA)⁻¹` diagonal of the free weights; `None` for a weight held at 0.
    variance: Vec<Option<f64>>,
    free: usize,
}

fn solve_free(a: &Matrix, y: &[f64]) -> Option<Solved> {
    let ls = least_squares(a, y)?;
    let n = a.cols();
    Some(Solved {
        variance: (0..n)
            .map(|j| Some(ls.unscaled_covariance.get(j, j)))
            .collect(),
        coefficients: ls.coefficients,
        free: n,
    })
}

/// The columns `cols` of `a`, in that order.
fn columns_of(a: &Matrix, cols: &[usize]) -> Matrix {
    let mut sub = Matrix::zeros(a.rows(), cols.len());
    for r in 0..a.rows() {
        for (k, &c) in cols.iter().enumerate() {
            sub.set(r, k, a.get(r, c));
        }
    }
    sub
}

/// Lawson–Hanson active-set NNLS: `min ‖A·c − y‖²` with `c ≥ 0`. Ties are
/// broken by the lowest index and the loops are bounded, so the result is
/// deterministic. The final weights come from one least-squares solve on the
/// passive set, in index order: when the constraint is inactive that is the
/// very same solve as the unconstrained one.
fn solve_non_negative(a: &Matrix, y: &[f64]) -> Option<Solved> {
    let n = a.cols();
    let ynorm = y.iter().map(|v| v * v).sum::<f64>().sqrt();
    let cmax = (0..n)
        .map(|j| {
            (0..a.rows())
                .map(|r| a.get(r, j).powi(2))
                .sum::<f64>()
                .sqrt()
        })
        .fold(0.0_f64, f64::max);
    let tol = 1e-12 * cmax * ynorm;
    let mut passive = vec![false; n];
    let mut x = vec![0.0; n];
    for _ in 0..3 * n + 3 {
        let fitted = a.mul_vec(&x);
        let residual: Vec<f64> = y.iter().zip(&fitted).map(|(t, f)| t - f).collect();
        let w = a.transpose_mul(&residual);
        let mut best: Option<usize> = None;
        for j in (0..n).filter(|&j| !passive[j]) {
            if w[j] > tol && best.is_none_or(|b| w[j] > w[b]) {
                best = Some(j);
            }
        }
        let Some(j) = best else { break };
        passive[j] = true;
        for _ in 0..3 * n + 3 {
            let cols: Vec<usize> = (0..n).filter(|&c| passive[c]).collect();
            if cols.is_empty() {
                x.fill(0.0);
                break;
            }
            let s = least_squares(&columns_of(a, &cols), y)?.coefficients;
            if s.iter().all(|&v| v > 0.0) {
                x.fill(0.0);
                for (&c, &v) in cols.iter().zip(&s) {
                    x[c] = v;
                }
                break;
            }
            let mut alpha = f64::INFINITY;
            for (&c, &v) in cols.iter().zip(&s) {
                if v <= 0.0 {
                    alpha = alpha.min(x[c] / (x[c] - v));
                }
            }
            for (&c, &v) in cols.iter().zip(&s) {
                x[c] += alpha * (v - x[c]);
            }
            // The blocking weights leave the passive set (at least one does).
            let mut dropped = false;
            for (&c, &v) in cols.iter().zip(&s) {
                if v <= 0.0
                    && x[c]
                        <= 1e-12
                            * x.iter()
                                .cloned()
                                .fold(0.0_f64, f64::max)
                                .max(f64::MIN_POSITIVE)
                {
                    passive[c] = false;
                    x[c] = 0.0;
                    dropped = true;
                }
            }
            if !dropped {
                // Rounding kept every blocking weight above the threshold:
                // drop the smallest of them.
                let c = cols
                    .iter()
                    .zip(&s)
                    .filter(|(_, v)| **v <= 0.0)
                    .map(|(&c, _)| c)
                    .min_by(|&p, &q| x[p].total_cmp(&x[q]))?;
                passive[c] = false;
                x[c] = 0.0;
            }
        }
    }
    let cols: Vec<usize> = (0..n).filter(|&c| passive[c] && x[c] > 0.0).collect();
    let mut coefficients = vec![0.0; n];
    let mut variance = vec![None; n];
    if !cols.is_empty() {
        let ls = least_squares(&columns_of(a, &cols), y)?;
        for (k, &c) in cols.iter().enumerate() {
            coefficients[c] = ls.coefficients[k].max(0.0);
            variance[c] = Some(ls.unscaled_covariance.get(k, k));
        }
    }
    Some(Solved {
        coefficients,
        variance,
        free: cols.len(),
    })
}

/// Fits `data` as a weighted sum of `references` (see the module doc).
pub fn combine(
    data: &SeriesInput,
    references: &[AuxInput],
    spec: &CombinationSpec,
) -> Result<Combination, AnalysisError> {
    let n = references.len();
    if n == 0 {
        return Err(AnalysisError::EmptyReference);
    }
    if n > MAX_REFERENCES {
        return Err(AnalysisError::InvalidParameter {
            name: "references".into(),
        });
    }
    if spec
        .range
        .is_some_and(|(a, b)| !a.is_finite() || !b.is_finite())
    {
        return Err(AnalysisError::InvalidParameter {
            name: "range".into(),
        });
    }
    let rows = data.x.len();
    if data.y.len() != rows || data.sigma.as_ref().is_some_and(|s| s.len() != rows) {
        return Err(AnalysisError::LengthMismatch);
    }
    let prepared = references
        .iter()
        .map(prepare)
        .collect::<Result<Vec<_>, _>>()?;
    let (lo, hi) = spec
        .range
        .map_or((f64::NEG_INFINITY, f64::INFINITY), |(a, b)| {
            (a.min(b), a.max(b))
        });

    // Rows to fit, and each reference brought onto them.
    let mut used: Vec<usize> = Vec::new();
    let mut columns: Vec<Vec<f64>> = vec![Vec::new(); n];
    let mut out_of_reference = 0;
    let mut bridged = 0;
    let mut in_range = 0;
    for i in 0..rows {
        let (x, y) = (data.x[i], data.y[i]);
        if !x.is_finite() || !y.is_finite() || x < lo || x > hi {
            continue;
        }
        if let Some(s) = &data.sigma {
            if s[i].is_nan() {
                continue;
            }
            if !(s[i] > 0.0 && s[i].is_finite()) {
                return Err(AnalysisError::InvalidParameter {
                    name: "sigma".into(),
                });
            }
        }
        in_range += 1;
        let values: Vec<Option<f64>> = prepared
            .iter()
            .map(|p| interpolate(&p.kept.x, &p.kept.y, x))
            .collect();
        if values.iter().any(Option::is_none) {
            out_of_reference += 1;
            continue;
        }
        if prepared
            .iter()
            .any(|p| bridges_hole(&p.kept.x, &p.holes, x))
        {
            bridged += 1;
        }
        used.push(i);
        for (c, v) in columns.iter_mut().zip(values) {
            c.push(v.unwrap_or(f64::NAN));
        }
    }
    if in_range == 0 {
        return Err(AnalysisError::EmptyRange);
    }
    let m = used.len();
    if m < n {
        return Err(AnalysisError::NotEnoughPoints {
            found: m,
            needed: n,
        });
    }

    // Scaled design matrix, rows weighted by 1/σ.
    let ys: Vec<f64> = used.iter().map(|&i| data.y[i]).collect();
    let ey = exponent_of(&ys);
    let es: Vec<i32> = columns.iter().map(|c| exponent_of(c)).collect();
    let ys_s = down(&ys, ey);
    let cols_s: Vec<Vec<f64>> = columns.iter().zip(&es).map(|(c, e)| down(c, *e)).collect();
    let row_weight: Vec<f64> = used
        .iter()
        .map(|&i| data.sigma.as_ref().map_or(1.0, |s| 1.0 / s[i]))
        .collect();
    let mut a = Matrix::zeros(m, n);
    let mut y_w = vec![0.0; m];
    for r in 0..m {
        for (j, c) in cols_s.iter().enumerate() {
            a.set(r, j, c[r] * row_weight[r]);
        }
        y_w[r] = ys_s[r] * row_weight[r];
    }
    let solved = if spec.non_negative {
        solve_non_negative(&a, &y_w)
    } else {
        solve_free(&a, &y_w)
    }
    .ok_or(AnalysisError::SingularSystem)?;
    let c = &solved.coefficients;

    // Fit in the scaled units.
    let model_s = |r: usize| -> f64 { (0..n).map(|j| c[j] * cols_s[j][r]).sum() };
    let mean = ys_s.iter().sum::<f64>() / m as f64;
    let ss_tot: f64 = ys_s.iter().map(|v| (v - mean).powi(2)).sum();
    let mut ss_res = 0.0;
    let mut chi2_s = 0.0;
    for r in 0..m {
        let d = ys_s[r] - model_s(r);
        ss_res += d * d;
        chi2_s += (d * row_weight[r]).powi(2);
    }
    let dof = m - solved.free;
    let scale = if dof > 0 {
        chi2_s / dof as f64
    } else {
        f64::NAN
    };

    let weights = (0..n)
        .map(|j| coefficient(c[j], solved.variance[j], scale, ey - es[j]))
        .collect::<Result<Vec<_>, _>>()?;

    let mut fitted = vec![f64::NAN; rows];
    let mut residuals = vec![f64::NAN; rows];
    let mut components = vec![vec![f64::NAN; rows]; n];
    for (r, &i) in used.iter().enumerate() {
        let f = back(model_s(r), ey)?;
        fitted[i] = f;
        residuals[i] = data.y[i] - f;
        for j in 0..n {
            components[j][i] = back(c[j] * cols_s[j][r], ey)?;
        }
    }
    let mut warnings = Vec::new();
    if bridged > 0 {
        warnings.push(Warning::BridgedReferenceGap(bridged));
    }
    Ok(Combination {
        weights,
        r_squared: if ss_tot > 0.0 {
            1.0 - ss_res / ss_tot
        } else {
            f64::NAN
        },
        points: m,
        dof,
        chi2: libm::scalbn(chi2_s, 2 * ey),
        fitted,
        components,
        residuals,
        out_of_reference,
        warnings,
    })
}
