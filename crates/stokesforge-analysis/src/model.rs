//! The fit models: shapes, parameters, automatic initial
//! values.
//!
//! Each model lists its parameters **by stable name** (`tau`, `xc`, …):
//! these names are the keys of the results, which the interface turns into
//! translated labels. A free model (`Custom`) takes its own from the expression.

use crate::error::AnalysisError;
use crate::expr::Expr;
use crate::linalg::{least_squares, Matrix};
use crate::ops::MAX_DEGREE;
use crate::scale::scaled_down;
use crate::series::Series;
use crate::solver::StepScale;

/// A curve model `y = f(x; p)`.
#[derive(Debug, Clone, PartialEq)]
pub enum Model {
    /// `a + b·x` — parameters `intercept`, `slope`.
    Linear,
    /// `Σ cₖ·xᵏ`, `k = 0..=degree` — parameters `c0`, `c1`, …
    Polynomial { degree: u32 },
    /// `A·exp(−x/τ)` — `A`, `tau`.
    Exponential,
    /// `y0 + A·exp(−x/τ)` — `y0`, `A`, `tau`.
    ExponentialOffset,
    /// `y0 + A₁·exp(−x/τ₁) + A₂·exp(−x/τ₂)` — `y0`, `A1`, `tau1`, `A2`, `tau2`.
    Exponential2,
    /// `a + b·ln(x)` — `a`, `b`.
    Logarithm,
    /// `a·x^b` — `a`, `b`.
    Power,
    /// `y0 + A·exp(−4 ln2·(x−xc)²/w²)` — `y0`, `A`, `xc`, `fwhm`.
    Gaussian,
    /// `y0 + A / (1 + 4(x−xc)²/w²)` — `y0`, `A`, `xc`, `fwhm`.
    Lorentzian,
    /// Typed expression, in `x` and free parameters (see [`crate::expr`]).
    Custom { formula: String },
}

/// A model parameter: its name and its default bounds.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamDef {
    pub name: String,
    pub min: f64,
    pub max: f64,
}

impl ParamDef {
    fn free(name: &str) -> Self {
        Self {
            name: name.to_string(),
            min: f64::NEG_INFINITY,
            max: f64::INFINITY,
        }
    }

    fn positive(name: &str) -> Self {
        Self {
            name: name.to_string(),
            min: 0.0,
            max: f64::INFINITY,
        }
    }
}

/// A model ready to be evaluated: the expression of a free model is compiled
/// once.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledModel {
    model: Model,
    expr: Option<Expr>,
    params: Vec<ParamDef>,
}

impl Model {
    /// Compiles the model. A free model can fail (syntax), and so can a polynomial
    /// beyond [`MAX_DEGREE`]: `degree + 1` named parameters would be
    /// built before `Operation::validate` could refuse it (a degree
    /// read as is from preferences or from a file).
    pub fn compile(&self) -> Result<CompiledModel, AnalysisError> {
        let (expr, params) = match self {
            Model::Linear => (
                None,
                vec![ParamDef::free("intercept"), ParamDef::free("slope")],
            ),
            Model::Polynomial { degree } if *degree > MAX_DEGREE => {
                return Err(AnalysisError::InvalidParameter {
                    name: "degree".into(),
                });
            }
            Model::Polynomial { degree } => (
                None,
                (0..=*degree)
                    .map(|k| ParamDef::free(&format!("c{k}")))
                    .collect(),
            ),
            Model::Exponential => (None, vec![ParamDef::free("A"), ParamDef::positive("tau")]),
            Model::ExponentialOffset => (
                None,
                vec![
                    ParamDef::free("y0"),
                    ParamDef::free("A"),
                    ParamDef::positive("tau"),
                ],
            ),
            Model::Exponential2 => (
                None,
                vec![
                    ParamDef::free("y0"),
                    ParamDef::free("A1"),
                    ParamDef::positive("tau1"),
                    ParamDef::free("A2"),
                    ParamDef::positive("tau2"),
                ],
            ),
            Model::Logarithm => (None, vec![ParamDef::free("a"), ParamDef::free("b")]),
            Model::Power => (None, vec![ParamDef::free("a"), ParamDef::free("b")]),
            Model::Gaussian | Model::Lorentzian => (
                None,
                vec![
                    ParamDef::free("y0"),
                    ParamDef::free("A"),
                    ParamDef::free("xc"),
                    ParamDef::positive("fwhm"),
                ],
            ),
            Model::Custom { formula } => {
                let e = Expr::parse(formula).map_err(AnalysisError::BadExpression)?;
                let params = e.params().iter().map(|n| ParamDef::free(n)).collect();
                (Some(e), params)
            }
        };
        Ok(CompiledModel {
            model: self.clone(),
            expr,
            params,
        })
    }

    /// Entry check of a free model (#438): the first number literal an `f64`
    /// cannot hold (`1e400`, `1e-400`), which [`Model::compile`] reads
    /// leniently so that stored models keep loading and recalculating
    /// (invariant 12). Built-in models have none. Call it after a successful
    /// `compile`: a syntax error is `compile`'s to report.
    pub fn out_of_range_literal(&self) -> Option<crate::expr::ExprError> {
        match self {
            Model::Custom { formula } => Expr::out_of_range_literal(formula),
            _ => None,
        }
    }

    /// The model is linear in its parameters: exact least squares.
    pub fn is_linear_in_params(&self) -> bool {
        matches!(
            self,
            Model::Linear | Model::Polynomial { .. } | Model::Logarithm
        )
    }
}

/// Ratio |mean X| / extent of X beyond which a constrained polynomial
/// (Levenberg-Marquardt, not centerd) is reported (#296). Measured: at an extent of 10,
/// a shift of 1e2 stays accurate, 1e3 and more degrades.
pub const X_SHIFT_WARN_RATIO: f64 = 100.0;

impl CompiledModel {
    pub fn model(&self) -> &Model {
        &self.model
    }

    pub fn params(&self) -> &[ParamDef] {
        &self.params
    }

    pub fn param_count(&self) -> usize {
        self.params.len()
    }

    /// For each parameter, whether it is in the units of Y (amplitudes,
    /// offsets, slopes, polynomial coefficients: they scale with Y) as opposed
    /// to the units of X or none (centres, widths, decay times, exponents).
    /// `None` for a free model: nothing is known about its parameters, so Y
    /// cannot be rescaled around it (#588).
    pub fn y_unit_params(&self) -> Option<Vec<bool>> {
        match &self.model {
            Model::Linear | Model::Logarithm => Some(vec![true, true]),
            Model::Polynomial { .. } => Some(vec![true; self.params.len()]),
            Model::Exponential | Model::Power => Some(vec![true, false]),
            Model::ExponentialOffset => Some(vec![true, true, false]),
            Model::Exponential2 => Some(vec![true, true, false, true, false]),
            Model::Gaussian | Model::Lorentzian => Some(vec![true, true, false, false]),
            Model::Custom { .. } => None,
        }
    }

    /// For each parameter, its units as powers `(x, y)`: the parameter scales
    /// as `X^x · Y^y` (slope `(-1, 1)`, polynomial `c_n` `(-n, 1)`, a centre,
    /// a width or a decay time `(1, 0)`, an amplitude or an offset `(0, 1)`).
    /// What a fit needs to bring a result back after X was divided by a power
    /// of two (#599). `None` when the powers of X are not exact: a power law
    /// `a·x^b` and `a + b·ln x` mix the exponent with the amplitude, and a free
    /// model tells nothing about its parameters.
    pub fn param_units(&self) -> Option<Vec<(i32, i32)>> {
        match &self.model {
            Model::Linear => Some(vec![(0, 1), (-1, 1)]),
            Model::Polynomial { .. } => {
                Some((0..self.params.len()).map(|n| (-(n as i32), 1)).collect())
            }
            Model::Exponential => Some(vec![(0, 1), (1, 0)]),
            Model::ExponentialOffset => Some(vec![(0, 1), (0, 1), (1, 0)]),
            Model::Exponential2 => Some(vec![(0, 1), (0, 1), (1, 0), (0, 1), (1, 0)]),
            Model::Gaussian | Model::Lorentzian => Some(vec![(0, 1), (0, 1), (1, 0), (1, 0)]),
            Model::Logarithm | Model::Power | Model::Custom { .. } => None,
        }
    }

    /// For each parameter, the scale that sets the floor of its difference
    /// step in the solver (#591): Y for what [`Self::y_unit_params`] marks, X
    /// for centres, widths and decay times, otherwise unknown (`Other`: the
    /// exponent of a power law, every parameter of a free model).
    pub fn param_scales(&self) -> Vec<StepScale> {
        use StepScale::{Other, X, Y};
        match &self.model {
            Model::Linear | Model::Logarithm => vec![Y, Y],
            Model::Polynomial { .. } => vec![Y; self.params.len()],
            Model::Exponential => vec![Y, X],
            Model::Power => vec![Y, Other],
            Model::ExponentialOffset => vec![Y, Y, X],
            Model::Exponential2 => vec![Y, Y, X, Y, X],
            Model::Gaussian | Model::Lorentzian => vec![Y, Y, X, X],
            Model::Custom { .. } => vec![Other; self.params.len()],
        }
    }

    /// `f(x; p)`. An invalid domain gives `NaN`.
    pub fn eval(&self, p: &[f64], x: f64) -> f64 {
        match &self.model {
            Model::Linear => p[0] + p[1] * x,
            Model::Polynomial { .. } => p.iter().rev().fold(0.0, |acc, c| acc * x + c),
            Model::Exponential => p[0] * libm::exp(-x / p[1]),
            Model::ExponentialOffset => p[0] + p[1] * libm::exp(-x / p[2]),
            Model::Exponential2 => p[0] + p[1] * libm::exp(-x / p[2]) + p[3] * libm::exp(-x / p[4]),
            Model::Logarithm => p[0] + p[1] * libm::log(x),
            Model::Power => p[0] * libm::pow(x, p[1]),
            Model::Gaussian => {
                let u = (x - p[2]) / p[3];
                p[0] + p[1] * libm::exp(-4.0 * std::f64::consts::LN_2 * u * u)
            }
            Model::Lorentzian => {
                let u = (x - p[2]) / p[3];
                p[0] + p[1] / (1.0 + 4.0 * u * u)
            }
            Model::Custom { .. } => self.expr.as_ref().map_or(f64::NAN, |e| e.eval(x, p)),
        }
    }

    /// Columns of the design matrix of a model linear in its
    /// parameters (`None` otherwise): `A[i][k] = ∂f/∂pₖ (xᵢ)`.
    pub fn design_matrix(&self, x: &[f64]) -> Option<Matrix> {
        let k = self.params.len();
        let mut a = Matrix::zeros(x.len(), k);
        for (i, &xi) in x.iter().enumerate() {
            match &self.model {
                Model::Linear => {
                    a.set(i, 0, 1.0);
                    a.set(i, 1, xi);
                }
                Model::Polynomial { .. } => {
                    let mut v = 1.0;
                    for j in 0..k {
                        a.set(i, j, v);
                        v *= xi;
                    }
                }
                Model::Logarithm => {
                    a.set(i, 0, 1.0);
                    a.set(i, 1, libm::log(xi));
                }
                _ => return None,
            }
        }
        Some(a)
    }

    /// Shift of the X axis for a linear fit (#283): the mean of the
    /// X for a line or a polynomial (a basis of powers of `x - c` stays
    /// well conditioned when X is far from 0), 0 for the other models.
    pub fn x_shift(&self, x: &[f64]) -> f64 {
        if !matches!(self.model, Model::Linear | Model::Polynomial { .. }) {
            return 0.0;
        }
        let finite: Vec<f64> = x.iter().copied().filter(|v| v.is_finite()).collect();
        if finite.is_empty() {
            return 0.0;
        }
        let m = finite.iter().sum::<f64>() / finite.len() as f64;
        if m.is_finite() {
            m
        } else {
            0.0
        }
    }

    /// Exponent `e2` of the power-of-two normalisation of the centred X of a
    /// line or a polynomial (#597): `ilogb(max |x - shift|)`, so that
    /// `xs · 2^-e2` lies in `[1, 2)` whatever the extent of X. Without it the
    /// rank test of the QR compares the pivot of `x` (the extent) with the
    /// largest pivot of the constant column, and an extent under about
    /// `1e-13` is taken for a dependence. A power of two commutes with the
    /// Householder QR, the Horner evaluation and the mean: nothing moves
    /// except where the QR used to give up. 0 for the other models (a
    /// logarithm reads `ln x`, which a scaling would not commute with) and
    /// when the centred X are all 0 or not finite.
    pub(crate) fn centred_exponent(&self, centred: &[f64]) -> i32 {
        if !matches!(self.model, Model::Linear | Model::Polynomial { .. }) {
            return 0;
        }
        let max = centred
            .iter()
            .filter(|v| v.is_finite())
            .fold(0.0_f64, |m, v| m.max(v.abs()));
        if max == 0.0 {
            0
        } else {
            libm::ilogb(max)
        }
    }

    /// The coefficients and the unscaled covariance of a fit made on the
    /// centred X divided by `2^e2` ([`Self::centred_exponent`]) brought back to
    /// the centred X: `c_n · 2^(-n·e2)`, and entry `(i, j)` of the covariance
    /// by `2^(-(i+j)·e2)`, to be taken to the original axis by
    /// [`Self::unshift_matrix`] afterwards.
    pub(crate) fn unscale_centred(
        &self,
        coefficients: &[f64],
        covariance: &Matrix,
        e2: i32,
    ) -> (Vec<f64>, Matrix) {
        if e2 == 0 {
            return (coefficients.to_vec(), covariance.clone());
        }
        let values = self.unscale_centred_coefficients(coefficients, e2);
        let mut cov = covariance.clone();
        for i in 0..cov.rows() {
            for j in 0..cov.cols() {
                cov.set(
                    i,
                    j,
                    libm::scalbn(cov.get(i, j), -(i as i32 + j as i32) * e2),
                );
            }
        }
        (values, cov)
    }

    /// [`Self::unscale_centred`] of the coefficients alone.
    pub(crate) fn unscale_centred_coefficients(&self, coefficients: &[f64], e2: i32) -> Vec<f64> {
        coefficients
            .iter()
            .enumerate()
            .map(|(n, c)| libm::scalbn(*c, -(n as i32) * e2))
            .collect()
    }

    /// Is X so far from 0, relative to its extent, that a basis of
    /// uncenterd powers loses its precision (#296)? True only for
    /// a line or a polynomial (the other models are not centerd) whose
    /// mean X exceeds [`X_SHIFT_WARN_RATIO`] times the extent.
    pub fn x_shift_is_large(&self, x: &[f64]) -> bool {
        let shift = self.x_shift(x);
        if shift == 0.0 {
            return false;
        }
        let finite = x.iter().copied().filter(|v| v.is_finite());
        let (lo, hi) = finite.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        });
        let span = hi - lo;
        span > 0.0 && shift.abs() > X_SHIFT_WARN_RATIO * span
    }

    /// Matrix `T` such that `coefficients in the original axis = T · coefficients
    /// in the axis shifted by s` (`x' = x - s`): binomial expansion of
    /// `Σ cⱼ (x - s)ʲ`. `None` if the model is not a polynomial or if `s = 0`.
    pub fn unshift_matrix(&self, s: f64) -> Option<Matrix> {
        if s == 0.0 || !matches!(self.model, Model::Linear | Model::Polynomial { .. }) {
            return None;
        }
        let k = self.params.len();
        let mut t = Matrix::zeros(k, k);
        for j in 0..k {
            // C(j, i) (-s)^(j-i), built step by step.
            let mut binom = 1.0;
            for i in (0..=j).rev() {
                t.set(i, j, binom * (-s).powi((j - i) as i32));
                binom = binom * i as f64 / (j - i + 1) as f64;
            }
        }
        Some(t)
    }

    /// Automatic initial values from the data (never `NaN`).
    pub fn guess(&self, s: &Series) -> Vec<f64> {
        let n = s.len();
        if n == 0 {
            return vec![1.0; self.params.len()];
        }
        let (x, y) = (&s.x[..], &s.y[..]);
        let span = (x.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
            - x.iter().cloned().fold(f64::INFINITY, f64::min))
        .abs()
        .max(f64::MIN_POSITIVE);
        let first = s.sorted();
        let y_last = first.y[n - 1];
        match &self.model {
            Model::Linear | Model::Polynomial { .. } | Model::Logarithm => {
                // Linear in the parameters: the starting point matters little.
                let shift = self.x_shift(x);
                let centred: Vec<f64> = x.iter().map(|v| v - shift).collect();
                let e2 = self.centred_exponent(&centred);
                let xs = scaled_down(&centred, e2);
                if let Some(a) = self.design_matrix(&xs) {
                    if x.iter().all(|v| self.model != Model::Logarithm || *v > 0.0) {
                        if let Some(ls) = least_squares(&a, y) {
                            let coefficients =
                                self.unscale_centred_coefficients(&ls.coefficients, e2);
                            return match self.unshift_matrix(shift) {
                                Some(t) => t.mul_vec(&coefficients),
                                None => coefficients,
                            };
                        }
                    }
                }
                vec![0.0; self.params.len()]
            }
            Model::Exponential => {
                let (a, tau) = log_linear_decay(&first.x, &first.y, 0.0, span);
                vec![a, tau]
            }
            Model::ExponentialOffset => {
                let y0 = y_last;
                let (a, tau) = log_linear_decay(&first.x, &first.y, y0, span);
                vec![y0, a, tau]
            }
            Model::Exponential2 => {
                let y0 = y_last;
                let (a, tau) = log_linear_decay(&first.x, &first.y, y0, span);
                vec![y0, a / 2.0, tau / 3.0, a / 2.0, tau * 3.0]
            }
            Model::Power => {
                // ln y = ln a + b ln x, on the strictly positive points.
                let (mut lx, mut ly) = (Vec::new(), Vec::new());
                for (&xv, &yv) in x.iter().zip(y) {
                    if xv > 0.0 && yv > 0.0 {
                        lx.push(libm::log(xv));
                        ly.push(libm::log(yv));
                    }
                }
                if lx.len() >= 2 {
                    let mut a = Matrix::zeros(lx.len(), 2);
                    for (i, v) in lx.iter().enumerate() {
                        a.set(i, 0, 1.0);
                        a.set(i, 1, *v);
                    }
                    if let Some(ls) = least_squares(&a, &ly) {
                        return vec![libm::exp(ls.coefficients[0]), ls.coefficients[1]];
                    }
                }
                vec![1.0, 1.0]
            }
            Model::Gaussian | Model::Lorentzian => {
                let g = peak_guess(x, y);
                vec![g.y0, g.height, g.center, g.fwhm]
            }
            Model::Custom { .. } => self.guess_free(x, y),
        }
    }

    /// Start of a free model (#204, "Auto" button): all parameters at 1,
    /// then two passes that test, one parameter at a time, a grid of
    /// values (0 and ±10ᵏ × the scale of 1, of Y, of X, of 1/X) and keep
    /// the one that lowers the sum of squares. Never worse than "all at 1";
    /// on at most 400 evenly spaced points to stay instantaneous.
    fn guess_free(&self, x: &[f64], y: &[f64]) -> Vec<f64> {
        let k = self.params.len();
        let mut p = vec![1.0; k];
        let stride = x.len().div_ceil(400).max(1);
        let pts: Vec<(f64, f64)> = x
            .iter()
            .zip(y)
            .step_by(stride)
            .map(|(&a, &b)| (a, b))
            .collect();
        let sse = |p: &[f64]| -> f64 {
            let v: f64 = pts
                .iter()
                .map(|&(xi, yi)| (yi - self.eval(p, xi)).powi(2))
                .sum();
            if v.is_finite() {
                v
            } else {
                f64::INFINITY
            }
        };
        let magnitude = |it: &mut dyn Iterator<Item = f64>| {
            let m = it.fold(0.0_f64, |a, v| a.max(v.abs()));
            if m.is_finite() && m > 0.0 {
                m
            } else {
                1.0
            }
        };
        let (ys, xs) = (
            magnitude(&mut y.iter().copied()),
            magnitude(&mut x.iter().copied()),
        );
        let mut candidates = vec![0.0];
        for scale in [1.0, ys, xs, 1.0 / xs] {
            for e in -2..=2 {
                let v = scale * 10f64.powi(e);
                candidates.push(v);
                candidates.push(-v);
            }
        }
        let mut best = sse(&p);
        for _ in 0..2 {
            for j in 0..k {
                for &c in &candidates {
                    let old = p[j];
                    p[j] = c;
                    let s = sse(&p);
                    if s < best {
                        best = s;
                    } else {
                        p[j] = old;
                    }
                }
            }
        }
        p
    }
}

/// Estimate `(A, τ)` of `A·exp(−x/τ)` on `y − y0` by regression of `ln|y−y0|`
/// on the points of the dominant sign. Fallback: `A = y₀ − y0`, `τ = extent/3`.
fn log_linear_decay(x: &[f64], y: &[f64], y0: f64, span: f64) -> (f64, f64) {
    let shifted: Vec<f64> = y.iter().map(|v| v - y0).collect();
    let pos: f64 = shifted.iter().filter(|v| **v > 0.0).map(|v| v.abs()).sum();
    let neg: f64 = shifted.iter().filter(|v| **v < 0.0).map(|v| v.abs()).sum();
    let sign = if pos >= neg { 1.0 } else { -1.0 };
    let (mut lx, mut ly) = (Vec::new(), Vec::new());
    for (&xv, &d) in x.iter().zip(&shifted) {
        if sign * d > 0.0 {
            lx.push(xv);
            ly.push(libm::log(sign * d));
        }
    }
    let fallback = (shifted.first().copied().unwrap_or(1.0), span / 3.0);
    if lx.len() < 2 {
        return fallback;
    }
    let mut a = Matrix::zeros(lx.len(), 2);
    for (i, v) in lx.iter().enumerate() {
        a.set(i, 0, 1.0);
        a.set(i, 1, *v);
    }
    match least_squares(&a, &ly) {
        Some(ls) if ls.coefficients[1].abs() > 1e-300 => {
            let tau = -1.0 / ls.coefficients[1];
            let amp = sign * libm::exp(ls.coefficients[0]);
            if amp.is_finite() && tau.is_finite() && tau > 0.0 {
                (amp, tau)
            } else {
                fallback
            }
        }
        _ => fallback,
    }
}

/// Rough estimate of an isolated peak.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PeakGuess {
    pub y0: f64,
    pub height: f64,
    pub center: f64,
    pub fwhm: f64,
}

/// Dominant peak of `(x, y)`: background (10th percentile on the side of the peak), signed height,
/// center, full width at half maximum read by interpolation.
pub fn peak_guess(x: &[f64], y: &[f64]) -> PeakGuess {
    let n = x.len().min(y.len());
    let span = if n > 1 {
        let (lo, hi) = x[..n]
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| {
                (l.min(*v), h.max(*v))
            });
        (hi - lo).abs()
    } else {
        1.0
    };
    if n == 0 {
        return PeakGuess {
            y0: 0.0,
            height: 1.0,
            center: 0.0,
            fwhm: 1.0,
        };
    }
    let mut sorted: Vec<f64> = y[..n].to_vec();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[n / 2];
    let (imax, ymax) =
        y[..n].iter().enumerate().fold(
            (0, f64::NEG_INFINITY),
            |b, (i, v)| if *v > b.1 { (i, *v) } else { b },
        );
    let (imin, ymin) =
        y[..n].iter().enumerate().fold(
            (0, f64::INFINITY),
            |b, (i, v)| if *v < b.1 { (i, *v) } else { b },
        );
    let positive = (ymax - median).abs() >= (ymin - median).abs();
    let (ipeak, ytop) = if positive { (imax, ymax) } else { (imin, ymin) };
    let y0 = if positive {
        sorted[n / 10]
    } else {
        sorted[n - 1 - n / 10]
    };
    let height = ytop - y0;
    let half = y0 + height / 2.0;
    // Crossings of the half-height level on either side of the top.
    let crossing = |dir: i64| -> Option<f64> {
        let mut i = ipeak as i64;
        while i + dir >= 0 && (i + dir) < n as i64 {
            let (a, b) = (i as usize, (i + dir) as usize);
            let above_a = (y[a] - half) * height.signum() >= 0.0;
            let above_b = (y[b] - half) * height.signum() >= 0.0;
            if above_a && !above_b {
                let t = (half - y[a]) / (y[b] - y[a]);
                return Some(x[a] + t * (x[b] - x[a]));
            }
            i += dir;
        }
        None
    };
    let fwhm = match (crossing(-1), crossing(1)) {
        (Some(l), Some(r)) => (r - l).abs(),
        (Some(l), None) => 2.0 * (x[ipeak] - l).abs(),
        (None, Some(r)) => 2.0 * (r - x[ipeak]).abs(),
        (None, None) => span / 4.0,
    };
    PeakGuess {
        y0,
        height,
        center: x[ipeak],
        fwhm: if fwhm > 0.0 { fwhm } else { span / 4.0 }.max(f64::MIN_POSITIVE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series(f: impl Fn(f64) -> f64, from: f64, to: f64, n: usize) -> Series {
        let x: Vec<f64> = (0..n)
            .map(|i| from + (to - from) * i as f64 / (n - 1) as f64)
            .collect();
        let y = x.iter().map(|&v| f(v)).collect();
        Series::new(x, y)
    }

    /// The start of a free model is better than "all at 1" when the
    /// data are far from that scale, and stays finite (#204).
    #[test]
    fn the_start_of_a_free_model_follows_the_scale_of_the_data() {
        let model = Model::Custom {
            formula: "a*exp(-x/b) + c".into(),
        }
        .compile()
        .unwrap();
        let s = series(|x| 500.0 * libm::exp(-x / 40.0) + 30.0, 0.0, 200.0, 120);
        let sse = |p: &[f64]| -> f64 {
            s.x.iter()
                .zip(&s.y)
                .map(|(&x, &y)| (y - model.eval(p, x)).powi(2))
                .sum()
        };
        let guess = model.guess(&s);
        assert!(guess.iter().all(|v| v.is_finite()));
        assert!(
            sse(&guess) < 0.1 * sse(&[1.0, 1.0, 1.0]),
            "start {guess:?}: {} against {}",
            sse(&guess),
            sse(&[1.0, 1.0, 1.0])
        );
    }

    #[test]
    fn the_parameters_of_each_model() {
        let names = |m: Model| -> Vec<String> {
            m.compile()
                .unwrap()
                .params()
                .iter()
                .map(|p| p.name.clone())
                .collect()
        };
        assert_eq!(names(Model::Linear), ["intercept", "slope"]);
        assert_eq!(
            names(Model::Polynomial { degree: 3 }),
            ["c0", "c1", "c2", "c3"]
        );
        assert_eq!(
            names(Model::Exponential2),
            ["y0", "A1", "tau1", "A2", "tau2"]
        );
        assert_eq!(names(Model::Gaussian), ["y0", "A", "xc", "fwhm"]);
        assert_eq!(
            names(Model::Custom {
                formula: "a*exp(-x/b)+c".into()
            }),
            ["a", "b", "c"]
        );
    }

    #[test]
    fn a_malformed_free_model_is_an_error() {
        assert!(matches!(
            Model::Custom {
                formula: "a +".into()
            }
            .compile(),
            Err(AnalysisError::BadExpression(_))
        ));
    }

    #[test]
    fn evaluation_of_the_known_models() {
        let g = Model::Gaussian.compile().unwrap();
        // At the center: y0 + A; at ±fwhm/2: y0 + A/2.
        assert!((g.eval(&[1.0, 4.0, 10.0, 2.0], 10.0) - 5.0).abs() < 1e-12);
        assert!((g.eval(&[1.0, 4.0, 10.0, 2.0], 11.0) - 3.0).abs() < 1e-12);
        let l = Model::Lorentzian.compile().unwrap();
        assert!((l.eval(&[0.0, 4.0, 0.0, 2.0], 1.0) - 2.0).abs() < 1e-12);
        let p = Model::Polynomial { degree: 2 }.compile().unwrap();
        assert!((p.eval(&[1.0, 2.0, 3.0], 2.0) - 17.0).abs() < 1e-12);
        let e = Model::ExponentialOffset.compile().unwrap();
        assert!((e.eval(&[1.0, 2.0, 5.0], 5.0) - (1.0 + 2.0 / std::f64::consts::E)).abs() < 1e-12);
    }

    #[test]
    fn the_exponential_initial_value_is_close() {
        let s = series(|x| 3.0 + 5.0 * libm::exp(-x / 2.0), 0.0, 10.0, 200);
        let m = Model::ExponentialOffset.compile().unwrap();
        let g = m.guess(&s);
        // A starting point within a factor 2 is enough for Levenberg-Marquardt.
        assert!(g[2] > 1.0 && g[2] < 4.0, "tau initial {}", g[2]);
        assert!(g[1] > 2.5 && g[1] < 10.0, "initial A {}", g[1]);
    }

    #[test]
    fn the_initial_value_of_a_negative_peak_is_negative() {
        let s = series(
            |x| 10.0 - 4.0 * libm::exp(-(x - 5.0).powi(2) / 2.0),
            0.0,
            10.0,
            201,
        );
        let g = peak_guess(&s.x, &s.y);
        assert!(g.height < -3.0, "hauteur {}", g.height);
        assert!((g.center - 5.0).abs() < 0.1);
        // fwhm = 2·sqrt(2 ln 2)·σ with σ = 1.
        assert!((g.fwhm - 2.3548).abs() < 0.2, "fwhm {}", g.fwhm);
    }

    #[test]
    fn the_initial_value_of_a_power_comes_from_the_log_log() {
        let s = series(|x| 2.0 * libm::pow(x, 1.5), 1.0, 10.0, 50);
        let g = Model::Power.compile().unwrap().guess(&s);
        assert!((g[0] - 2.0).abs() < 1e-9 && (g[1] - 1.5).abs() < 1e-9);
    }

    // ---- #283: shift of X and re-expression matrix of the coefficients ------

    fn poly(degree: u32) -> CompiledModel {
        Model::Polynomial { degree }.compile().unwrap()
    }

    /// `Σ cⱼ (x - s)ʲ` expanded by successive multiplications (independent
    /// of `unshift_matrix`): coefficients in powers of `x`.
    fn expand_shift(c: &[f64], s: f64) -> Vec<f64> {
        let mut out = vec![0.0; c.len()];
        // pow = (x - s)ʲ, coefficients in x.
        let mut pow = vec![1.0];
        for cj in c {
            for (i, p) in pow.iter().enumerate() {
                out[i] += cj * p;
            }
            let mut next = vec![0.0; pow.len() + 1];
            for (i, p) in pow.iter().enumerate() {
                next[i + 1] += p;
                next[i] -= s * p;
            }
            pow = next;
        }
        out
    }

    #[test]
    fn x_shift_is_the_mean_for_the_line_and_the_polynomial() {
        let x = [1.0, 2.0, 6.0];
        assert_eq!(Model::Linear.compile().unwrap().x_shift(&x), 3.0);
        for d in [0, 1, 2, 5] {
            assert_eq!(poly(d).x_shift(&x), 3.0, "degree {d}");
        }
        // The mean, neither the minimum nor the middle of the range (3.5).
        let x = [10.0, 10.0, 10.0, 13.0];
        assert_eq!(poly(2).x_shift(&x), 10.75);
    }

    #[test]
    fn x_shift_is_zero_for_the_other_models() {
        let x = [1e5, 1e5 + 1.0, 1e5 + 2.0];
        for m in [
            Model::Logarithm,
            Model::Power,
            Model::Exponential,
            Model::ExponentialOffset,
            Model::Exponential2,
            Model::Gaussian,
            Model::Lorentzian,
            Model::Custom {
                formula: "a*x+b".into(),
            },
        ] {
            assert_eq!(m.compile().unwrap().x_shift(&x), 0.0, "{m:?}");
        }
    }

    #[test]
    fn x_shift_ignores_non_finite_x_and_falls_back_to_zero() {
        let p = poly(2);
        assert_eq!(p.x_shift(&[2.0, f64::NAN, 4.0, f64::INFINITY]), 3.0);
        assert_eq!(p.x_shift(&[]), 0.0);
        assert_eq!(p.x_shift(&[f64::NAN, f64::NEG_INFINITY]), 0.0);
        // Sum that overflows: non-finite mean, fallback to 0 (never inf).
        assert_eq!(p.x_shift(&[f64::MAX, f64::MAX]), 0.0);
    }

    #[test]
    fn unshift_matrix_absent_without_shift_or_outside_a_polynomial() {
        assert!(poly(3).unshift_matrix(0.0).is_none());
        assert!(poly(3).unshift_matrix(-0.0).is_none());
        assert!(Model::Linear
            .compile()
            .unwrap()
            .unshift_matrix(0.0)
            .is_none());
        for m in [Model::Logarithm, Model::Gaussian, Model::Exponential] {
            assert!(m.compile().unwrap().unshift_matrix(2.0).is_none(), "{m:?}");
        }
    }

    #[test]
    fn unshift_matrix_degree_0_is_the_1x1_identity() {
        let t = poly(0).unshift_matrix(7.5).unwrap();
        assert_eq!((t.rows(), t.cols()), (1, 1));
        assert_eq!(t.get(0, 0), 1.0);
    }

    #[test]
    fn unshift_matrix_line_and_degree_1_coincide() {
        // y = c0 + c1 (x - s) = (c0 - s c1) + c1 x.
        let want = [[1.0, -3.0], [0.0, 1.0]];
        for m in [Model::Linear, Model::Polynomial { degree: 1 }] {
            let t = m.compile().unwrap().unshift_matrix(3.0).unwrap();
            assert_eq!((t.rows(), t.cols()), (2, 2));
            for (i, row) in want.iter().enumerate() {
                for (j, w) in row.iter().enumerate() {
                    assert_eq!(t.get(i, j), *w, "{m:?} ({i},{j})");
                }
            }
        }
    }

    #[test]
    fn unshift_matrix_degree_2_expands_the_square() {
        // (x-2)² = x² - 4x + 4: column 2 = [4, -4, 1]. Column 1: x-2.
        let t = poly(2).unshift_matrix(2.0).unwrap();
        let want = [[1.0, -2.0, 4.0], [0.0, 1.0, -4.0], [0.0, 0.0, 1.0]];
        for (i, row) in want.iter().enumerate() {
            for (j, w) in row.iter().enumerate() {
                assert_eq!(t.get(i, j), *w, "({i},{j})");
            }
        }
    }

    #[test]
    fn unshift_matrix_degree_3_expands_the_cube() {
        // (x-3)³ = x³ - 9x² + 27x - 27.
        let t = poly(3).unshift_matrix(3.0).unwrap();
        let col3 = [-27.0, 27.0, -9.0, 1.0];
        for (i, w) in col3.iter().enumerate() {
            assert_eq!(t.get(i, 3), *w, "row {i}");
        }
        // (x-3)² = x² - 6x + 9.
        let col2 = [9.0, -6.0, 1.0, 0.0];
        for (i, w) in col2.iter().enumerate() {
            assert_eq!(t.get(i, 2), *w, "row {i}");
        }
    }

    #[test]
    fn unshift_matrix_degree_5_expands_the_power_5() {
        // (x-1)⁵: alternating binomial coefficients.
        let t = poly(5).unshift_matrix(1.0).unwrap();
        let col5 = [-1.0, 5.0, -10.0, 10.0, -5.0, 1.0];
        for (i, w) in col5.iter().enumerate() {
            assert_eq!(t.get(i, 5), *w, "row {i}");
        }
        // (x-2)⁵: 5·(-2)⁴ = 80 in front of x, -32 as the constant.
        let t = poly(5).unshift_matrix(2.0).unwrap();
        let col5 = [-32.0, 80.0, -80.0, 40.0, -10.0, 1.0];
        for (i, w) in col5.iter().enumerate() {
            assert_eq!(t.get(i, 5), *w, "row {i}");
        }
    }

    #[test]
    fn unshift_matrix_is_upper_triangular_with_unit_diagonal() {
        for d in 0..=6u32 {
            let t = poly(d).unshift_matrix(-1.5).unwrap();
            let k = (d + 1) as usize;
            assert_eq!((t.rows(), t.cols()), (k, k));
            for i in 0..k {
                assert_eq!(t.get(i, i), 1.0, "degree {d} diagonal {i}");
                for j in 0..i {
                    assert_eq!(t.get(i, j), 0.0, "degree {d} ({i},{j})");
                }
            }
        }
    }

    #[test]
    fn unshift_matrix_applied_to_a_known_polynomial() {
        // 1 + 2(x-2) + 3(x-2)² = 3x² - 10x + 9.
        let t = poly(2).unshift_matrix(2.0).unwrap();
        assert_eq!(t.mul_vec(&[1.0, 2.0, 3.0]), vec![9.0, -10.0, 3.0]);
        // Against an independent expansion, for all degrees.
        for d in 0..=5u32 {
            let c: Vec<f64> = (0..=d).map(|j| 1.0 + 0.5 * f64::from(j)).collect();
            for s in [2.0, -3.0, 0.25] {
                let t = poly(d).unshift_matrix(s).unwrap();
                let got = t.mul_vec(&c);
                let want = expand_shift(&c, s);
                for (g, w) in got.iter().zip(&want) {
                    assert!((g - w).abs() <= 1e-12 * (1.0 + w.abs()), "d={d} s={s}");
                }
            }
        }
    }

    #[test]
    fn unshift_matrix_preserves_the_value_of_the_polynomial() {
        // eval(T·c, x) == eval(c, x - s): the matrix changes axis, not curve.
        for d in 0..=5u32 {
            let m = poly(d);
            let c: Vec<f64> = (0..=d).map(|j| libm::cos(f64::from(j) * 1.3)).collect();
            let s = 2.5;
            let a = m.unshift_matrix(s).unwrap().mul_vec(&c);
            for x in [-3.0, 0.0, 1.0, 4.5, 10.0] {
                let (g, w) = (m.eval(&a, x), m.eval(&c, x - s));
                assert!((g - w).abs() <= 1e-9 * (1.0 + w.abs()), "d={d} x={x}");
            }
        }
    }

    #[test]
    fn unshift_matrix_round_trip_with_the_opposite_shift() {
        // Shifting by s then by -s brings back the starting coefficients.
        let m = poly(4);
        let c = [1.0, -2.0, 0.5, 3.0, -1.0];
        let a = m.unshift_matrix(1.75).unwrap().mul_vec(&c);
        let back = m.unshift_matrix(-1.75).unwrap().mul_vec(&a);
        for (b, w) in back.iter().zip(c) {
            assert!((b - w).abs() < 1e-12, "{b} vs {w}");
        }
    }

    #[test]
    fn the_covariance_of_the_line_propagates_by_t_cov_tt() {
        // Centerd line: orthogonal columns, cov = diag(1/n, 1/sxx). After
        // the shift s: var(a0) = 1/n + s²/sxx, cov(a0,a1) = -s/sxx,
        // var(a1) = 1/sxx (hand propagation of T·cov·Tᵀ).
        let (n, sxx, s) = (10.0_f64, 82.5_f64, 4.0_f64);
        let mut cov = Matrix::zeros(2, 2);
        cov.set(0, 0, 1.0 / n);
        cov.set(1, 1, 1.0 / sxx);
        let t = Model::Linear.compile().unwrap().unshift_matrix(s).unwrap();
        let p = t.mul(&cov).mul(&t.transpose());
        assert!((p.get(0, 0) - (1.0 / n + s * s / sxx)).abs() < 1e-15);
        assert!((p.get(0, 1) + s / sxx).abs() < 1e-15);
        assert!((p.get(1, 0) + s / sxx).abs() < 1e-15);
        assert!((p.get(1, 1) - 1.0 / sxx).abs() < 1e-15);
    }
}
