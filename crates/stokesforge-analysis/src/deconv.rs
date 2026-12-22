//! Deconvolution by a measured instrument response, the IRF (#190):
//! **reconvolution** (fitting a multi-exponential decay convolved with the IRF) and
//! **direct deconvolution** (Richardson-Lucy by default, Wiener as an option).
//!
//! Time convention, common to both: the signal and the IRF share
//! the origin of the X axis (same instrument, same scale); the signal is the
//! response of a system excited at time 0 by the IRF *shifted by `shift`*.
//! Concretely `d(tₖ) = Σⱼ hⱼ·u(tₖ − tⱼ)`, where `h` is the IRF **normalized to a
//! sum of 1** resampled on the signal grid (M15 a A) and `u` the
//! impulse response sought. A signal and an IRF whose steps
//! differ by more than 1 % trigger a warning, not a refusal.

use crate::error::AnalysisError;
use crate::fit::ParamSetting;
use crate::scale::{
    back, back_square, rescale_back, rescale_back_opt, rescale_down, rescale_exponent, scaled_down,
    x_rescale_exponent_of,
};
use crate::series::{interpolate, Series};
use crate::solver::{solve_problem, Options, Slot, StepScale, Term};

/// Relative step gap beyond which a warning is given (M15 a A).
pub const STEP_TOLERANCE: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DeconvWarnings {
    /// The signal step is not constant (gap > 1 %): the mean step is
    /// used.
    pub non_uniform_signal: bool,
    /// The IRF step differs from that of the signal by more than 1 %.
    pub irf_step_mismatch: bool,
    /// Negative Y points brought to 0 (Richardson-Lucy assumes Y ≥ 0).
    pub negative_clipped: usize,
    /// The IRF is cut above [`IRF_TRUNCATION_FRACTION`] of its peak at the
    /// chosen shift (C2, #313): the missing tail is 0 then the kernel is
    /// renormalized, which distorts the lifetimes without anything saying so.
    pub irf_truncated: bool,
    /// Y was divided by an exact power of two before the calculation (and
    /// the values multiplied back after): its largest finite magnitude
    /// exceeded `2^`[`RESCALE_ABOVE_EXPONENT`] (#575). A tiny Y (below
    /// `2^-`[`RESCALE_ABOVE_EXPONENT`]) is scaled up the same way, without
    /// this warning.
    pub signal_rescaled: bool,
    /// Reconvolution: the unweighted reduced χ² overflowed once scaled
    /// back (it grows with the square of Y): left empty (`NaN`) (#588).
    pub reduced_chi2_too_large: bool,
    /// Reconvolution with the background read before the rise: no signal point
    /// lies before the rise, the background is 0 (#645).
    pub no_point_before_rise: bool,
    /// The response floor is to be subtracted but no response point lies
    /// before its own rise (or the response is flat): nothing was subtracted
    /// (#658).
    pub no_response_point_before_rise: bool,
}

/// Y whose largest finite magnitude is above `2^RESCALE_ABOVE_EXPONENT` or
/// below `2^-RESCALE_ABOVE_EXPONENT` is scaled by a power of two before the
/// calculation: the FFT sums and the squared spectrum would overflow to
/// infinity, then `NaN` (or underflow into the fixed floors) (#575).
pub const RESCALE_ABOVE_EXPONENT: i32 = 400;

/// Share of the IRF peak above which a cut (end of the IRF, or
/// points outside the signal window) is reported: 1 %.
pub const IRF_TRUNCATION_FRACTION: f64 = 0.01;

// ── FFT ────────────────────────────────────────────────────────────────

fn fft(re: &mut [f64], im: &mut [f64], inverse: bool) {
    let n = re.len();
    debug_assert!(n.is_power_of_two());
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = 2.0 * std::f64::consts::PI / len as f64 * if inverse { 1.0 } else { -1.0 };
        let (wr, wi) = (libm::cos(ang), libm::sin(ang));
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0, 0.0);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let nr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = nr;
            }
        }
        len <<= 1;
    }
    if inverse {
        for v in re.iter_mut().chain(im.iter_mut()) {
            *v /= n as f64;
        }
    }
}

fn padded_len(n: usize) -> usize {
    (2 * n).next_power_of_two()
}

fn spectrum(a: &[f64], size: usize) -> (Vec<f64>, Vec<f64>) {
    let mut re = vec![0.0; size];
    re[..a.len()].copy_from_slice(a);
    let mut im = vec![0.0; size];
    fft(&mut re, &mut im, false);
    (re, im)
}

/// `(h ⊛ u)ₖ = Σⱼ hⱼ·u(k−j)` for `k < n`, causal.
pub fn convolve(h: &[f64], u: &[f64]) -> Vec<f64> {
    let n = u.len();
    let size = padded_len(n.max(h.len()));
    let (hr, hi) = spectrum(h, size);
    let (mut ur, mut ui) = spectrum(u, size);
    for k in 0..size {
        let (r, i) = (hr[k] * ur[k] - hi[k] * ui[k], hr[k] * ui[k] + hi[k] * ur[k]);
        ur[k] = r;
        ui[k] = i;
    }
    fft(&mut ur, &mut ui, true);
    ur.truncate(n);
    ur
}

/// Adjoint: `(h ⋆ r)ₖ = Σⱼ hⱼ·r(k+j)`.
fn correlate(h: &[f64], r: &[f64]) -> Vec<f64> {
    let n = r.len();
    let size = padded_len(n.max(h.len()));
    let (hr, hi) = spectrum(h, size);
    let (mut rr, mut ri) = spectrum(r, size);
    for k in 0..size {
        // conj(H)·R
        let (a, b) = (hr[k] * rr[k] + hi[k] * ri[k], hr[k] * ri[k] - hi[k] * rr[k]);
        rr[k] = a;
        ri[k] = b;
    }
    fft(&mut rr, &mut ri, true);
    rr.truncate(n);
    rr
}

// ── IRF on the signal grid ─────────────────────────────────────────────

/// Uniform grid of the calculation. A regularly stepped signal carries it as is
/// (`identity`); a signal with holes (dropped row, variable step) is resampled
/// by linear interpolation at the median step: convolution counts in indices,
/// and an index is a time only on a uniform grid.
#[derive(Clone, Copy)]
struct Grid {
    start: f64,
    step: f64,
    n: usize,
    identity: bool,
}

/// Cap on the resampled grid (nodes).
const MAX_GRID: usize = 1 << 22;

fn grid_of(x: &[f64], w: &mut DeconvWarnings) -> Result<Grid, AnalysisError> {
    let n = x.len();
    if n < 3 {
        return Err(AnalysisError::NotEnoughPoints {
            found: n,
            needed: 3,
        });
    }
    let mean = (x[n - 1] - x[0]) / (n - 1) as f64;
    if !(mean > 0.0) || x.windows(2).any(|p| p[1] <= p[0]) {
        return Err(AnalysisError::DuplicateX);
    }
    // Finite X whose extent overflows give `mean` = inf: the uniformity test
    // below would pass (`|step - inf| <= tol * inf` is `inf <= inf`) with a
    // grid of step inf.
    if !mean.is_finite() {
        return Err(AnalysisError::InvalidParameter {
            name: "signal".into(),
        });
    }
    if x.windows(2)
        .all(|p| ((p[1] - p[0]) - mean).abs() <= STEP_TOLERANCE * mean)
    {
        return checked_last_node(Grid {
            start: x[0],
            step: mean,
            n,
            identity: true,
        });
    }
    w.non_uniform_signal = true;
    let mut steps: Vec<f64> = x.windows(2).map(|p| p[1] - p[0]).collect();
    steps.sort_by(f64::total_cmp);
    let step = steps[steps.len() / 2];
    // The grid must cover the last X: round up (up to the floating-point
    // error, so that a last node that falls exactly does not gain one more
    // node), otherwise reading back outside the grid would give NaN.
    //
    // The cap is checked on `ratio` itself, before any conversion: `f64::max`
    // swallows a NaN (`inf - inf` would become 0 and give one node), and the
    // ratio is infinite when the median step is subnormal; `as usize` would
    // saturate and `+ 1` overflow.
    let ratio = (x[n - 1] - x[0]) / step;
    if !(ratio.is_finite() && ratio <= (MAX_GRID - 1) as f64) {
        return Err(AnalysisError::InvalidParameter {
            name: "signal".into(),
        });
    }
    let nodes = (ratio - 1e-9 * ratio.max(1.0)).ceil().max(0.0) as usize + 1;
    if nodes > MAX_GRID {
        return Err(AnalysisError::InvalidParameter {
            name: "signal".into(),
        });
    }
    checked_last_node(Grid {
        start: x[0],
        step,
        n: nodes,
        identity: false,
    })
}

/// Refuses a grid whose last node overflows. The readers (`read_back`,
/// `kernel`, `irf_truncated`) compute the nodes as `start + j * step`, so the
/// check uses the same expression: a rounding can push even a uniform grid
/// whose last X is near `f64::MAX` to infinity. It runs last, after every
/// other refusal, so the order of errors is unchanged.
fn checked_last_node(g: Grid) -> Result<Grid, AnalysisError> {
    if !(g.start + (g.n - 1) as f64 * g.step).is_finite() {
        return Err(AnalysisError::InvalidParameter {
            name: "signal".into(),
        });
    }
    Ok(g)
}

impl Grid {
    /// Y of the signal on the grid.
    fn sample(&self, x: &[f64], y: &[f64]) -> Vec<f64> {
        if self.identity {
            return y.to_vec();
        }
        (0..self.n)
            .map(|j| {
                interpolate(
                    x,
                    y,
                    (self.start + j as f64 * self.step).min(x[x.len() - 1]),
                )
                .unwrap_or(f64::NAN)
            })
            .collect()
    }

    /// Grid values read back at the X of the signal.
    fn read_back(&self, x: &[f64], on_grid: &[f64]) -> Vec<f64> {
        if self.identity {
            return on_grid.to_vec();
        }
        let gx: Vec<f64> = (0..self.n)
            .map(|j| self.start + j as f64 * self.step)
            .collect();
        x.iter()
            .map(|&v| interpolate(&gx, on_grid, v).unwrap_or(f64::NAN))
            .collect()
    }
}

/// The normalized IRF (sum 1) at the times `start + j·step − shift`. `clip`
/// brings what goes below 0 to 0 before the sum; it is off only after the
/// response floor was subtracted, for the methods that accept a negative
/// kernel (Reconvolution, Wiener), so a noisy floor does not leave a positive
/// bias (#658).
fn kernel(
    irf: &Series,
    grid: &Grid,
    n: usize,
    shift: f64,
    clip: bool,
) -> Result<Vec<f64>, AnalysisError> {
    // A huge IRF would overflow the sum below: the kernel is normalized to
    // sum 1, so an exact power-of-two scaling changes nothing (#575).
    let scaled: Option<Vec<f64>> = rescale_exponent(&irf.y)
        .filter(|e| *e > 0)
        .map(|e| irf.y.iter().map(|v| libm::scalbn(*v, -e)).collect());
    let irf_y = scaled.as_deref().unwrap_or(&irf.y);
    let mut h: Vec<f64> = (0..n)
        .map(|j| {
            let t = grid.start + j as f64 * grid.step - shift;
            let v = interpolate(&irf.x, irf_y, t).unwrap_or(0.0);
            if clip {
                v.max(0.0)
            } else {
                v
            }
        })
        .collect();
    let sum: f64 = h.iter().sum();
    if !(sum > 0.0) || !sum.is_finite() {
        return Err(AnalysisError::EmptyResponse);
    }
    for v in &mut h {
        *v /= sum;
    }
    Ok(h)
}

/// Is the IRF cut at shift `shift`? Yes if one of its points outside
/// the kernel window `[start − shift, start + (n−1)·step − shift]` exceeds
/// 1 % of the peak, or if one of its edges (first or last point) does: beyond
/// the edge, interpolation reads 0 (C2, #313). The renormalized kernel remains.
fn irf_truncated(irf: &Series, grid: &Grid, shift: f64) -> bool {
    let peak = irf.y.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !(peak > 0.0) || irf.is_empty() {
        return false;
    }
    let limit = IRF_TRUNCATION_FRACTION * peak;
    let first = grid.start - shift;
    let last = grid.start + (grid.n.saturating_sub(1)) as f64 * grid.step - shift;
    let outside = irf
        .x
        .iter()
        .zip(&irf.y)
        .any(|(&x, &y)| (x < first || x > last) && y > limit);
    outside || irf.y[0] > limit || irf.y[irf.len() - 1] > limit
}

/// X where the response starts to rise (#645, #658), read from the peak back
/// to the left so that a noisy floor does not fool it. The response is sorted;
/// the baseline is the median of the points strictly before the (first) peak,
/// the height is peak minus baseline, and the threshold is the baseline plus
/// [`IRF_TRUNCATION_FRACTION`] of the height. Walking back from the peak, the
/// rise is the point after the last one at or below the threshold, plus
/// `shift` (the starting shift, even when it is fitted). When no such point
/// exists, or the peak is the first point, the rise is the first X (nothing
/// lies before it). A typed `limit` replaces it. `None`: no usable response
/// (empty, or flat).
pub fn rise_x(irf: &Series, shift: f64, limit: Option<f64>) -> Option<f64> {
    if let Some(l) = limit {
        return Some(l);
    }
    let irf = irf.sorted();
    let min = irf.y.iter().copied().fold(f64::INFINITY, f64::min);
    let peak = irf.y.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !(peak > min) || !(peak - min).is_finite() {
        return None;
    }
    let ip = irf.y.iter().position(|y| *y == peak)?;
    if ip == 0 {
        return Some(irf.x[0] + shift);
    }
    let mut before: Vec<f64> = irf.y[..ip]
        .iter()
        .copied()
        .filter(|y| y.is_finite())
        .collect();
    if before.is_empty() {
        return Some(irf.x[0] + shift);
    }
    before.sort_by(f64::total_cmp);
    let m = before.len();
    let baseline = if m % 2 == 1 {
        before[m / 2]
    } else {
        before[m / 2 - 1] / 2.0 + before[m / 2] / 2.0
    };
    let height = peak - baseline;
    if !(height > 0.0) || !height.is_finite() {
        return None;
    }
    let threshold = baseline + IRF_TRUNCATION_FRACTION * height;
    let rise = (0..ip)
        .rev()
        .find(|&j| irf.y[j] <= threshold)
        .map_or(irf.x[0], |j| irf.x[j + 1]);
    Some(rise + shift)
}

/// Mean of the signal before the rise and the number of points read, over the
/// whole curve (#645). `None` when no point lies strictly before the rise.
pub fn background_before_rise(signal: &Series, rise: Option<f64>) -> Option<(f64, usize)> {
    let rise = rise?;
    let (sum, n) = signal
        .x
        .iter()
        .zip(&signal.y)
        .filter(|(x, y)| **x < rise && y.is_finite())
        .fold((0.0, 0usize), |(s, n), (_, &y)| (s + y, n + 1));
    (n > 0).then(|| (sum / n as f64, n))
}

/// The constant floor of the instrument response and the number of its points
/// read (#658): the mean of the response points strictly before its own rise
/// ([`rise_x`] without shift, or the typed `rise_limit`, in the response's X).
/// `None` when no point lies before the rise, or the response is flat or empty:
/// nothing to subtract. The mean is summed on Y scaled by the power of two that
/// [`kernel`] would apply, so a huge response does not overflow (#575); the
/// level comes back in the response's own units. Negative levels are kept.
pub fn response_floor(irf: &Series, rise_limit: Option<f64>) -> Option<(f64, usize)> {
    let irf = irf.sorted();
    // A flat response has no rise, even with a typed limit.
    rise_x(&irf, 0.0, None)?;
    let rise = rise_x(&irf, 0.0, rise_limit)?;
    let e = rescale_exponent(&irf.y).filter(|e| *e > 0).unwrap_or(0);
    let (sum, n) = irf
        .x
        .iter()
        .zip(&irf.y)
        .filter(|(x, y)| **x < rise && y.is_finite())
        .fold((0.0, 0usize), |(s, n), (_, &y)| {
            (s + libm::scalbn(y, -e), n + 1)
        });
    (n > 0).then(|| (libm::scalbn(sum / n as f64, e), n))
}

/// The response with its floor subtracted (#658), in its own units, with the
/// floor and the points read. Unchanged, `None`, when there is nothing to
/// subtract. The result of `kernel` clips what goes below 0 and normalizes.
fn subtract_response_floor(irf: &Series, rise_limit: Option<f64>) -> Option<(Series, f64, usize)> {
    let (level, points) = response_floor(irf, rise_limit)?;
    let y = irf.y.iter().map(|v| v - level).collect();
    Some((Series::new(irf.x.clone(), y), level, points))
}

/// Setting of the response floor of a direct deconvolution (#658).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ResponseFloor {
    /// Subtract the floor of the response before using it.
    pub subtract: bool,
    /// Hand limit of the response's rise, in its X (`None`: automatic).
    pub rise_limit: Option<f64>,
}

fn irf_step_mismatch(irf: &Series, grid: &Grid) -> bool {
    if irf.len() < 2 {
        return false;
    }
    let m = (irf.len() - 1) as f64;
    let mut step = (irf.x[irf.len() - 1] - irf.x[0]) / m;
    if !step.is_finite() {
        // The extent overflows although the steps may be finite: divide first.
        step = irf.x[irf.len() - 1] / m - irf.x[0] / m;
    }
    (step - grid.step).abs() > STEP_TOLERANCE * grid.step
}

// ── Direct deconvolution ───────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DirectMethod {
    RichardsonLucy {
        iterations: usize,
    },
    /// `noise`: noise/signal ratio `K` of the filter `H*/(|H|²+K)`. `None`:
    /// estimated from the spectrum of the signal.
    Wiener {
        noise: Option<f64>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Deconvolved {
    /// Estimated impulse response, one point per point of the signal.
    pub values: Vec<f64>,
    pub warnings: DeconvWarnings,
    /// Wiener: the `K` used (given or estimated).
    pub noise_ratio: Option<f64>,
    /// Floor subtracted from the response (#658); 0 when nothing was.
    pub response_floor: f64,
    /// Response points read to measure that floor (#658); 0 when none.
    pub response_floor_points: usize,
}

/// Direct deconvolution with the response as given (no floor subtracted).
pub fn deconvolve(
    signal: &Series,
    irf: &Series,
    shift: f64,
    method: DirectMethod,
) -> Result<Deconvolved, AnalysisError> {
    deconvolve_with_floor(signal, irf, shift, method, ResponseFloor::default())
}

/// Direct deconvolution; `floor` may subtract the constant floor of the
/// response before it is resampled and normalized (#658).
pub fn deconvolve_with_floor(
    signal: &Series,
    irf: &Series,
    shift: f64,
    method: DirectMethod,
    floor: ResponseFloor,
) -> Result<Deconvolved, AnalysisError> {
    if irf.is_empty() {
        return Err(AnalysisError::EmptyResponse);
    }
    let mut sig = signal.sorted();
    let mut irf = irf.sorted();
    let mut warnings = DeconvWarnings::default();
    let (mut response_floor, mut response_floor_points) = (0.0, 0);
    if floor.subtract {
        match subtract_response_floor(&irf, floor.rise_limit) {
            Some((corrected, level, points)) => {
                irf = corrected;
                (response_floor, response_floor_points) = (level, points);
            }
            None => warnings.no_response_point_before_rise = true,
        }
    }
    let grid = grid_of(&sig.x, &mut warnings)?;
    warnings.irf_step_mismatch = irf_step_mismatch(&irf, &grid);
    warnings.irf_truncated = irf_truncated(&irf, &grid, shift);
    let n = grid.n;
    // Richardson-Lucy needs a non-negative kernel: it always clips.
    let clip = response_floor_points == 0 || matches!(method, DirectMethod::RichardsonLucy { .. });
    let h = kernel(&irf, &grid, n, shift, clip)?;
    // Exact power-of-two scaling, before `sample` (its interpolation can
    // overflow too); `noise_ratio` is a ratio of powers, never scaled.
    let rescale = rescale_exponent(&sig.y);
    if let Some(e) = rescale {
        warnings.signal_rescaled = e > 0;
        for v in &mut sig.y {
            *v = libm::scalbn(*v, -e);
        }
    }
    let input_is_finite = sig.y.iter().all(|v| v.is_finite());
    // A result that overflows once scaled back is refused as a whole (the
    // same refusal as a huge X), never returned with infinities.
    let scale_back = |mut values: Vec<f64>| {
        if let Some(e) = rescale {
            for v in &mut values {
                *v = libm::scalbn(*v, e);
            }
            if input_is_finite && values.iter().any(|v| v.is_infinite()) {
                return Err(AnalysisError::InvalidParameter {
                    name: "signal".into(),
                });
            }
        }
        Ok(values)
    };
    let gy = grid.sample(&sig.x, &sig.y);
    match method {
        DirectMethod::RichardsonLucy { iterations } => {
            let d: Vec<f64> = gy
                .iter()
                .map(|v| {
                    if *v < 0.0 {
                        warnings.negative_clipped += 1;
                        0.0
                    } else {
                        *v
                    }
                })
                .collect();
            let mean = d.iter().sum::<f64>() / n as f64;
            if !(mean > 0.0) {
                return Err(AnalysisError::InvalidParameter {
                    name: "signal".into(),
                });
            }
            let mut u = vec![mean; n];
            for _ in 0..iterations.max(1) {
                let est = convolve(&h, &u);
                let ratio: Vec<f64> = d
                    .iter()
                    .zip(&est)
                    .map(|(d, e)| if *e > 1e-12 * mean { d / e } else { 0.0 })
                    .collect();
                let corr = correlate(&h, &ratio);
                for (ui, c) in u.iter_mut().zip(&corr) {
                    *ui *= c;
                }
            }
            Ok(Deconvolved {
                values: scale_back(grid.read_back(&sig.x, &u))?,
                warnings,
                noise_ratio: None,
                response_floor,
                response_floor_points,
            })
        }
        DirectMethod::Wiener { noise } => {
            let size = padded_len(n);
            let (dr, di) = spectrum(&gy, size);
            let (hr, hi) = spectrum(&h, size);
            let k = noise.unwrap_or_else(|| estimate_noise_ratio(&dr, &di));
            let mut ur = vec![0.0; size];
            let mut ui = vec![0.0; size];
            for f in 0..size {
                let den = hr[f] * hr[f] + hi[f] * hi[f] + k;
                // D·conj(H)/den
                ur[f] = (dr[f] * hr[f] + di[f] * hi[f]) / den;
                ui[f] = (di[f] * hr[f] - dr[f] * hi[f]) / den;
            }
            fft(&mut ur, &mut ui, true);
            ur.truncate(n);
            Ok(Deconvolved {
                values: scale_back(grid.read_back(&sig.x, &ur))?,
                warnings,
                noise_ratio: Some(k),
                response_floor,
                response_floor_points,
            })
        }
    }
}

/// `K = P_noise / P_signal`: mean power of the upper quarter of the spectrum
/// (assumed to be noise) over that of the lower tenth, noise subtracted.
fn estimate_noise_ratio(re: &[f64], im: &[f64]) -> f64 {
    let size = re.len();
    let half = size / 2;
    let power = |k: usize| re[k] * re[k] + im[k] * im[k];
    let lo_end = (half / 10).max(2);
    let hi_start = half * 3 / 4;
    let p_noise = (hi_start..half).map(power).sum::<f64>() / (half - hi_start).max(1) as f64;
    let p_low = (1..lo_end).map(power).sum::<f64>() / (lo_end - 1).max(1) as f64;
    let p_signal = (p_low - p_noise).max(p_noise * 1e-3).max(f64::MIN_POSITIVE);
    (p_noise / p_signal).clamp(1e-8, 1e2)
}

// ── Reconvolution ──────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct ReconvSpec {
    /// Number of exponentials (1 to 4).
    pub components: usize,
    /// Settings in the order `bkg, A1, tau1, A2, tau2, …, shift`.
    pub params: Vec<ParamSetting>,
    /// Initial value of the IRF shift.
    pub shift_initial: f64,
    /// Fit the shift (otherwise it stays fixed at `shift_initial`).
    pub fit_shift: bool,
    /// X range on which the fit is done (the model is computed on the whole
    /// curve, because the convolution reads the history).
    pub window: Option<(f64, f64)>,
    /// How the background `bkg` is obtained (#645).
    pub background: ReconvBackground,
    /// Hand limit of the rise, in X (`None`: found from the response). Read
    /// only by [`ReconvBackground::BeforeRise`].
    pub rise_limit: Option<f64>,
    /// Subtract the constant floor of the response before using it (#658).
    pub subtract_response_floor: bool,
    /// Hand limit of the response's own rise, in its X (`None`: found from the
    /// response). Read only when the floor is subtracted (#658).
    pub response_rise_limit: Option<f64>,
}

/// How the constant background of a reconvolution is obtained (#645). The file
/// reader falls back on `Fitted` (what a calculation saved before the choice
/// did); a new calculation starts at [`ReconvBackground::NEW_DEFAULT`]. There is
/// deliberately no `Default`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconvBackground {
    /// No background: `bkg` is fixed at 0.
    None,
    /// `bkg` is fixed at the mean of the signal before the rise of the response.
    BeforeRise,
    /// `bkg` is fitted (or set by its row of the parameter table).
    Fitted,
}

impl ReconvBackground {
    /// The choice of a new calculation (window, script).
    pub const NEW_DEFAULT: Self = Self::BeforeRise;
}

impl ReconvSpec {
    /// Default settings of a new Reconvolution with `components` exponentials, in
    /// the order `bkg, A1, tau1, …, shift` (length `2 * components + 2`). The
    /// background starts fixed at 0: a lifetime decay normally has none (#645);
    /// it stays freeable in the parameter table. Only a *new* calculation uses
    /// this: a saved one with a shorter or all-default list keeps a free
    /// background (invariant 12).
    pub fn default_params(components: usize) -> Vec<ParamSetting> {
        let mut params = vec![ParamSetting::default(); 2 * components + 2];
        params[0] = ParamSetting {
            initial: Some(0.0),
            fixed: true,
            ..ParamSetting::default()
        };
        params
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reconvolution {
    pub names: Vec<String>,
    pub values: Vec<f64>,
    pub errors: Vec<Option<f64>>,
    /// Fitted curve (model ⊛ IRF), one point per point of the sorted signal.
    pub fitted: Vec<f64>,
    /// One curve per exponential, `Aᵢ e^(−t/τᵢ)` convolved with the shifted
    /// IRF, aligned with `fitted` (#631). `background` plus their sum is `fitted`.
    pub components: Vec<Vec<f64>>,
    /// The constant background, aligned with `fitted` (#631).
    pub background: Vec<f64>,
    /// The signal sorted by increasing X on which `fitted` is aligned.
    pub x: Vec<f64>,
    pub points: usize,
    /// Points read to fix the background before the rise (#645); 0 otherwise.
    pub background_points: usize,
    /// Floor subtracted from the response (#658); 0 when nothing was.
    pub response_floor: f64,
    /// Response points read to measure that floor (#658); 0 when none.
    pub response_floor_points: usize,
    pub r_squared: f64,
    pub reduced_chi2: f64,
    pub dof: usize,
    /// Number of free parameters that the data do not determine (#203).
    pub undetermined: usize,
    /// Stop on a plateau (#281) or solver stalled without an accepted step (C1, #313):
    /// not on a minimum.
    pub plateau: bool,
    /// Mean lifetime weighted by the amplitudes `ΣAτ/ΣA`.
    pub tau_amplitude_weighted: f64,
    /// Mean lifetime weighted by the intensity `ΣAτ²/ΣAτ`.
    pub tau_intensity_weighted: f64,
    pub warnings: DeconvWarnings,
}

/// Sum of the squared residuals of `terms` at `values` (unweighted, as the
/// reconvolution term is).
fn chi2_at(terms: &[Term<'_>], values: &[f64]) -> f64 {
    terms
        .iter()
        .map(|t| {
            let mut out = vec![0.0; t.x.len()];
            (t.eval)(values, &mut out);
            t.y.iter()
                .zip(&out)
                .map(|(y, f)| (y - f) * (y - f))
                .sum::<f64>()
        })
        .sum()
}

/// A stall of the solver that is in fact a minimum on a corner of the shift
/// (#645). The shifted response is read by linear interpolation, so the model
/// has a kink in `shift` at each node of the grid, and the best shift often
/// lies exactly there: no step lowers χ², yet the one-sided slope stays steep
/// and the solver reports a stall (C1, #313), a false "did not converge". It
/// is a minimum when χ² rises on both sides of the shift and the other
/// parameters, refitted with the shift held, lower χ² by less than a hundredth
/// of the reduced χ² (they already sit within a tenth of their uncertainty of
/// their best values). The values are left untouched: only the flag changes.
fn is_shift_corner_minimum(
    slots: &[Slot],
    terms: &[Term<'_>],
    sol: &crate::solver::Solution,
    shift: usize,
    step: f64,
) -> bool {
    if slots[shift].fixed {
        return false;
    }
    let h = step * 1e-4;
    let side = |d: f64| {
        let mut v = sol.values.clone();
        v[shift] += d;
        chi2_at(terms, &v)
    };
    if !(side(h) >= sol.chi2 && side(-h) >= sol.chi2) {
        return false;
    }
    if !slots
        .iter()
        .enumerate()
        .any(|(j, s)| j != shift && !s.fixed)
    {
        return true;
    }
    let held: Vec<Slot> = slots
        .iter()
        .zip(&sol.values)
        .enumerate()
        .map(|(j, (s, &v))| Slot {
            initial: v,
            fixed: s.fixed || j == shift,
            ..s.clone()
        })
        .collect();
    solve_problem(&held, terms, Options::default())
        .is_ok_and(|r| !r.stalled && !r.plateau && sol.chi2 - r.chi2 <= 1e-2 * sol.reduced_chi2)
}

/// `num / den`, `NaN` if the denominator is zero (never ±∞, C5, #313): amplitudes
/// with a zero sum do not define a mean lifetime.
fn ratio_or_nan(num: f64, den: f64) -> f64 {
    if den == 0.0 {
        f64::NAN
    } else {
        num / den
    }
}

pub fn reconvolve(
    signal: &Series,
    irf: &Series,
    spec: &ReconvSpec,
) -> Result<Reconvolution, AnalysisError> {
    if !(1..=crate::ops::MAX_COMPONENTS).contains(&spec.components) {
        return Err(AnalysisError::InvalidParameter {
            name: "components".into(),
        });
    }
    if irf.is_empty() {
        return Err(AnalysisError::EmptyResponse);
    }
    let mut sig = signal.sorted();
    let mut irf = irf.sorted();
    let mut warnings = DeconvWarnings::default();
    // The rise of the response, in the user's X (#645), before any rescaling,
    // read on the response as given: its floor does not move it (#658).
    let rise = (spec.background == ReconvBackground::BeforeRise)
        .then(|| rise_x(&irf, spec.shift_initial, spec.rise_limit))
        .flatten();
    // The floor of the response, measured once, in the raw X and Y (the typed
    // limit is in the user's X); it does not depend on the shift (#658).
    let (mut floor_level, mut floor_points) = (0.0, 0);
    if spec.subtract_response_floor {
        match subtract_response_floor(&irf, spec.response_rise_limit) {
            Some((corrected, level, points)) => {
                irf = corrected;
                (floor_level, floor_points) = (level, points);
            }
            None => warnings.no_response_point_before_rise = true,
        }
    }
    // Exact power-of-two scaling of X before anything reads it, ONE exponent
    // for the signal and the IRF (they share the time axis): the grid, the
    // kernel, the window and the starting values read the scaled X, and every
    // parameter in X units (`tau`, `shift`) and the means of tau are brought
    // back at the end (#599). `Reconvolution::x` stays the raw sorted X.
    let raw_x = sig.x.clone();
    let rescale_x = x_rescale_exponent_of([sig.x.as_slice(), irf.x.as_slice()]);
    let ex = rescale_x.unwrap_or(0);
    if rescale_x.is_some() {
        sig.x = scaled_down(&sig.x, ex);
        irf.x = scaled_down(&irf.x, ex);
    }
    let grid = grid_of(&sig.x, &mut warnings)?;
    warnings.irf_step_mismatch = irf_step_mismatch(&irf, &grid);
    let n = sig.len();
    let nc = spec.components;
    // Exact power-of-two scaling of Y before anything reads it (the starting
    // background, the `1e-12` floor, the sums of squares); the Y-unit values
    // (`bkg`, the `A_i`) are multiplied back at the end (#588).
    let rescale = rescale_exponent(&sig.y);
    let ey = rescale.unwrap_or(0);
    if let Some(e) = rescale {
        warnings.signal_rescaled = e > 0;
        sig.y = scaled_down(&sig.y, e);
    }
    // The background before the rise: the mean of the scaled Y of the points
    // before the rise (read in the raw X), over the whole curve (#645).
    let (fixed_level, background_points) = match spec.background {
        ReconvBackground::Fitted => (None, 0),
        ReconvBackground::None => (Some(0.0), 0),
        ReconvBackground::BeforeRise => {
            match background_before_rise(&Series::new(raw_x.clone(), sig.y.clone()), rise) {
                Some((level, points)) => (Some(level), points),
                None => {
                    warnings.no_point_before_rise = true;
                    (Some(0.0), 0)
                }
            }
        }
    };
    // Powers `(x, y)` of each setting: `bkg` and the `A_i` are in Y, the
    // `tau_i` and the shift in X.
    let units = |j: usize| -> (i32, i32) {
        if j == 0 || (j <= 2 * nc && j % 2 == 1) {
            (0, 1)
        } else {
            (1, 0)
        }
    };
    let scale_setting = |j: usize, v: Option<f64>| {
        let (kx, ky) = units(j);
        v.map(|v| rescale_down(v, kx, ex, ky, ey))
    };

    // Indices of the points of the fit window.
    let (wlo, whi) = spec
        .window
        .map_or((f64::NEG_INFINITY, f64::INFINITY), |(a, b)| {
            (libm::scalbn(a.min(b), -ex), libm::scalbn(a.max(b), -ex))
        });
    let win: Vec<usize> = (0..n)
        .filter(|&i| sig.x[i] >= wlo && sig.x[i] <= whi)
        .collect();
    let wx: Vec<f64> = win.iter().map(|&i| sig.x[i]).collect();
    let wy: Vec<f64> = win.iter().map(|&i| sig.y[i]).collect();

    // Initial values from the decay after the maximum.
    let (imax, ymax) =
        sig.y.iter().enumerate().fold(
            (0, f64::NEG_INFINITY),
            |b, (i, v)| if *v > b.1 { (i, *v) } else { b },
        );
    let tail = (n / 20).max(1);
    let bkg0 = sig.y[n - tail..].iter().sum::<f64>() / tail as f64;
    let after = Series::new(sig.x[imax..].to_vec(), sig.y[imax..].to_vec());
    let tau_guess = {
        let m = crate::model::Model::ExponentialOffset.compile()?;
        let g = m.guess(&after);
        if g[2].is_finite() && g[2] > 0.0 {
            g[2]
        } else {
            (sig.x[n - 1] - sig.x[imax]).abs() / 3.0
        }
    };
    let mut names = vec!["bkg".to_string()];
    let mut init = vec![bkg0.max(0.0)];
    for i in 0..nc {
        names.push(format!("A{}", i + 1));
        init.push((ymax - bkg0).max(1e-12) / nc as f64);
        names.push(format!("tau{}", i + 1));
        init.push(tau_guess * (0.4 + 1.2 * i as f64));
    }
    names.push("shift".to_string());
    init.push(libm::scalbn(spec.shift_initial, -ex));

    let span = (sig.x[n - 1] - sig.x[0]).abs();
    let slots: Vec<Slot> = names
        .iter()
        .enumerate()
        .map(|(j, name)| {
            let mut s = spec.params.get(j).cloned().unwrap_or_default();
            s.initial = scale_setting(j, s.initial);
            s.min = scale_setting(j, s.min);
            s.max = scale_setting(j, s.max);
            let is_tau = name.starts_with("tau");
            let is_shift = name == "shift";
            if let (0, Some(level)) = (j, fixed_level) {
                // The mode wins over the row of the table (#645).
                s.initial = Some(level);
                s.fixed = true;
            }
            Slot {
                name: name.clone(),
                initial: s.initial.unwrap_or(init[j]),
                fixed: s.fixed || (is_shift && !spec.fit_shift),
                min: s.min.unwrap_or(if is_tau {
                    span * 1e-6
                } else {
                    f64::NEG_INFINITY
                }),
                max: s.max.unwrap_or(f64::INFINITY),
                step: if is_tau || is_shift {
                    StepScale::X
                } else {
                    StepScale::Y
                },
            }
        })
        .collect();

    let step = grid.step;
    let gn = grid.n;
    // The curve of each exponential on the grid (`Aᵢ e^(−t/τᵢ)` ⊛ IRF); the
    // model is the background plus their sum, in this order (#631).
    let curves = |v: &[f64]| -> Result<Vec<Vec<f64>>, AnalysisError> {
        let h = kernel(&irf, &grid, gn, v[1 + 2 * nc], floor_points == 0)?;
        Ok((0..nc)
            .map(|i| {
                let (a, tau) = (v[1 + 2 * i], v[2 + 2 * i]);
                let decay = libm::exp(-step / tau);
                let mut c = 0.0;
                h.iter()
                    .map(|hk| {
                        c = decay * c + hk;
                        a * c
                    })
                    .collect()
            })
            .collect())
    };
    let model = |v: &[f64]| -> Result<Vec<f64>, AnalysisError> {
        let mut out = vec![v[0]; gn];
        for curve in curves(v)? {
            for (o, c) in out.iter_mut().zip(&curve) {
                *o += c;
            }
        }
        Ok(out)
    };
    let term = Term {
        x: &wx,
        y: &wy,
        sigma: None,
        eval: Box::new(|v, out| match model(v) {
            Ok(on_grid) => {
                let full = grid.read_back(&sig.x, &on_grid);
                for (o, &i) in out.iter_mut().zip(&win) {
                    *o = full[i];
                }
            }
            Err(_) => out.iter_mut().for_each(|o| *o = f64::NAN),
        }),
    };
    let terms = [term];
    let sol = solve_problem(&slots, &terms, Options::default())?;
    let stalled = sol.stalled && !is_shift_corner_minimum(&slots, &terms, &sol, 1 + 2 * nc, step);
    let fitted = grid.read_back(&sig.x, &model(&sol.values)?);
    let components: Vec<Vec<f64>> = curves(&sol.values)?
        .iter()
        .map(|c| grid.read_back(&sig.x, c))
        .collect();
    let background = grid.read_back(&sig.x, &vec![sol.values[0]; gn]);

    warnings.irf_truncated = irf_truncated(&irf, &grid, sol.values[1 + 2 * nc]);
    let (mut sa, mut sat, mut sat2) = (0.0, 0.0, 0.0);
    for i in 0..nc {
        let (a, t) = (sol.values[1 + 2 * i], sol.values[2 + 2 * i]);
        sa += a;
        sat += a * t;
        sat2 += a * t * t;
    }
    // The means of tau are ratios of sums in the scaled units: they are in X.
    let mut tau_amplitude = ratio_or_nan(sat, sa);
    let mut tau_intensity = ratio_or_nan(sat2, sat);
    // Back to the user's units: a result that no longer fits refuses the
    // whole calculation, an unweighted reduced χ² (degree 2 in Y) is left
    // empty.
    let (mut values, mut errors, mut fitted) = (sol.values, sol.errors, fitted);
    let (mut components, mut background) = (components, background);
    let mut reduced_chi2 = sol.reduced_chi2;
    if rescale.is_some() || rescale_x.is_some() {
        for j in 0..values.len() {
            let (kx, ky) = units(j);
            values[j] = rescale_back(values[j], kx, ex, ky, ey)?;
            errors[j] = rescale_back_opt(errors[j], kx, ex, ky, ey)?;
        }
        tau_amplitude = rescale_back(tau_amplitude, 1, ex, 0, 0)?;
        tau_intensity = rescale_back(tau_intensity, 1, ex, 0, 0)?;
        for f in components
            .iter_mut()
            .flatten()
            .chain(&mut background)
            .chain(&mut fitted)
        {
            *f = back(*f, ey)?;
        }
    }
    if rescale.is_some() {
        (reduced_chi2, warnings.reduced_chi2_too_large) = back_square(reduced_chi2, ey);
    }
    Ok(Reconvolution {
        names,
        values,
        errors,
        fitted,
        components,
        background,
        x: raw_x,
        points: sol.terms[0].points,
        background_points,
        response_floor: floor_level,
        response_floor_points: floor_points,
        r_squared: sol.terms[0].r_squared,
        reduced_chi2,
        dof: sol.dof,
        undetermined: sol.undetermined.iter().filter(|u| **u).count(),
        plateau: sol.plateau || stalled,
        tau_amplitude_weighted: tau_amplitude,
        tau_intensity_weighted: tau_intensity,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fit::ParamSetting;

    fn grid(n: usize, step: f64) -> Vec<f64> {
        (0..n).map(|i| i as f64 * step).collect()
    }

    /// Gaussian IRF centerd at `c`, width σ.
    fn irf_series(n: usize, step: f64, c: f64, sigma: f64) -> Series {
        let x = grid(n, step);
        let y = x
            .iter()
            .map(|t| libm::exp(-(t - c).powi(2) / (2.0 * sigma * sigma)))
            .collect();
        Series::new(x, y)
    }

    /// Signal = (normalized IRF) ⊛ Σ Aᵢ·exp(−t/τᵢ) + background.
    fn synth(irf: &Series, step: f64, a: &[(f64, f64)], bkg: f64) -> Series {
        let n = irf.len();
        let sum: f64 = irf.y.iter().sum();
        let h: Vec<f64> = irf.y.iter().map(|v| v / sum).collect();
        let u: Vec<f64> = (0..n)
            .map(|i| {
                a.iter()
                    .map(|(am, tau)| am * libm::exp(-(i as f64) * step / tau))
                    .sum()
            })
            .collect();
        let d = convolve(&h, &u);
        Series::new(grid(n, step), d.iter().map(|v| v + bkg).collect())
    }

    #[test]
    fn fft_round_trip_and_direct_convolution() {
        let h = [0.5, 0.3, 0.2];
        let u = [1.0, 2.0, 3.0, 4.0, 5.0];
        let c = convolve(&h, &u);
        let mut want = vec![0.0; 5];
        for k in 0..5 {
            for j in 0..=k.min(2) {
                want[k] += h[j] * u[k - j];
            }
        }
        for (a, b) in c.iter().zip(&want) {
            assert!((a - b).abs() < 1e-12, "{a} vs {b}");
        }
        // The adjoint satisfies ⟨h⊛u, r⟩ = ⟨u, h⋆r⟩.
        let r = [0.3, -1.0, 2.0, 0.5, 1.5];
        let lhs: f64 = c.iter().zip(&r).map(|(a, b)| a * b).sum();
        let hr = correlate(&h, &r);
        let rhs: f64 = u.iter().zip(&hr).map(|(a, b)| a * b).sum();
        assert!((lhs - rhs).abs() < 1e-12);
    }

    #[test]
    fn reconvolution_recovers_a_biexponential_decay() {
        let step = 0.05;
        let irf = irf_series(800, step, 2.0, 0.15);
        let signal = synth(&irf, step, &[(100.0, 1.2), (50.0, 4.0)], 3.0);
        let spec = ReconvSpec {
            components: 2,
            params: vec![],
            shift_initial: 0.0,
            fit_shift: false,
            window: None,
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        };
        let r = reconvolve(&signal, &irf, &spec).unwrap();
        let get = |name: &str| r.values[r.names.iter().position(|n| n == name).unwrap()];
        let mut taus = [get("tau1"), get("tau2")];
        taus.sort_by(f64::total_cmp);
        assert!((taus[0] - 1.2).abs() < 1e-3, "tau {taus:?}");
        assert!((taus[1] - 4.0).abs() < 1e-3);
        assert!((get("bkg") - 3.0).abs() < 1e-3);
        assert!(r.r_squared > 1.0 - 1e-9);
        assert!(!r.warnings.irf_step_mismatch && !r.warnings.non_uniform_signal);
        assert!(!r.warnings.irf_truncated);
        // Mean weighted by the amplitudes: (100·1.2 + 50·4)/150.
        assert!((r.tau_amplitude_weighted - 320.0 / 150.0).abs() < 1e-2);
    }

    #[test]
    fn the_shift_is_fitted_when_the_checkbox_is_ticked() {
        let step = 0.05;
        let irf = irf_series(600, step, 2.0, 0.15);
        // Signal built with an IRF shifted by +0.3.
        let shifted = irf_series(600, step, 2.3, 0.15);
        let signal = synth(&shifted, step, &[(80.0, 2.0)], 1.0);
        let mk = |fit_shift: bool| ReconvSpec {
            components: 1,
            params: vec![],
            shift_initial: 0.0,
            fit_shift,
            window: None,
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        };
        let fixed = reconvolve(&signal, &irf, &mk(false)).unwrap();
        let free = reconvolve(&signal, &irf, &mk(true)).unwrap();
        let shift = |r: &Reconvolution| *r.values.last().unwrap();
        assert_eq!(shift(&fixed), 0.0);
        assert!((shift(&free) - 0.3).abs() < 5e-3, "shift {}", shift(&free));
        // Witness: shift wrongly fixed = worse fit.
        assert!(free.r_squared > fixed.r_squared);
        assert!(fixed.errors.last().unwrap().is_none());
    }

    #[test]
    fn the_window_does_not_drop_the_history_of_the_convolution() {
        let step = 0.05;
        let irf = irf_series(600, step, 2.0, 0.15);
        let signal = synth(&irf, step, &[(60.0, 2.5)], 0.0);
        let spec = ReconvSpec {
            components: 1,
            params: vec![],
            shift_initial: 0.0,
            fit_shift: false,
            window: Some((4.0, 25.0)),
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        };
        let r = reconvolve(&signal, &irf, &spec).unwrap();
        assert!((r.values[2] - 2.5).abs() < 1e-3, "tau {}", r.values[2]);
        // Window [4, 25] at step 0.05: 421 points fitted out of 600.
        assert!((420..=422).contains(&r.points), "{} points", r.points);
        assert_eq!(r.fitted.len(), signal.len());
    }

    fn two_components() -> ReconvSpec {
        ReconvSpec {
            components: 2,
            params: vec![],
            shift_initial: 0.0,
            fit_shift: false,
            window: None,
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        }
    }

    /// Background plus the exponentials is the fit, bit for bit on a uniform
    /// grid (the model is built in this very order, #631).
    #[test]
    fn the_background_and_the_components_add_up_to_the_fit_bit_for_bit() {
        let step = 0.05;
        let irf = irf_series(800, step, 2.0, 0.15);
        let signal = synth(&irf, step, &[(100.0, 1.2), (50.0, 4.0)], 3.0);
        let r = reconvolve(&signal, &irf, &two_components()).unwrap();
        assert_eq!(r.components.len(), 2);
        for k in 0..r.fitted.len() {
            let sum = r.background[k] + r.components[0][k] + r.components[1][k];
            assert_eq!(sum.to_bits(), r.fitted[k].to_bits(), "row {k}");
        }
        assert!(r.background.iter().all(|b| *b == r.background[0]));
    }

    /// On a non-uniform X the curves are read back separately: the sum is the
    /// fit to rounding only.
    #[test]
    fn the_components_add_up_to_the_fit_on_a_non_uniform_x() {
        let step = 0.05;
        let irf = irf_series(800, step, 2.0, 0.15);
        let uniform = synth(&irf, step, &[(100.0, 1.2), (50.0, 4.0)], 3.0);
        let x: Vec<f64> = uniform
            .x
            .iter()
            .enumerate()
            .map(|(i, v)| v + if i % 2 == 0 { 0.004 } else { -0.003 })
            .collect();
        let signal = Series::new(x, uniform.y.clone());
        let r = reconvolve(&signal, &irf, &two_components()).unwrap();
        for k in 0..r.fitted.len() {
            let sum = r.background[k] + r.components[0][k] + r.components[1][k];
            assert!(
                (sum - r.fitted[k]).abs() <= 1e-12 * (1.0 + r.fitted[k].abs()),
                "row {k}: {sum} vs {}",
                r.fitted[k]
            );
        }
    }

    #[test]
    fn warning_when_the_steps_differ() {
        let step = 0.05;
        let irf = irf_series(400, step * 1.5, 2.0, 0.2);
        let signal = synth(&irf_series(400, step, 2.0, 0.15), step, &[(10.0, 2.0)], 0.0);
        let spec = ReconvSpec {
            components: 1,
            params: vec![],
            shift_initial: 0.0,
            fit_shift: false,
            window: None,
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        };
        let r = reconvolve(&signal, &irf, &spec).unwrap();
        assert!(r.warnings.irf_step_mismatch);
    }

    #[test]
    fn richardson_lucy_tightens_the_decay() {
        let step = 0.05;
        let irf = irf_series(512, step, 1.0, 0.3);
        let signal = synth(&irf, step, &[(100.0, 2.0)], 0.0);
        let r = deconvolve(
            &signal,
            &irf,
            0.0,
            DirectMethod::RichardsonLucy { iterations: 200 },
        )
        .unwrap();
        // The estimate follows exp(−t/2): ratio at t=2 vs t=0 close to e⁻¹.
        let u = &r.values;
        let (i0, i1) = (0, (2.0 / step) as usize);
        let ratio = u[i1] / u[i0];
        assert!((ratio - libm::exp(-1.0_f64)).abs() < 0.08, "ratio {ratio}");
        assert!(u.iter().all(|v| *v >= 0.0), "Richardson-Lucy positivity");
        assert!(r.noise_ratio.is_none());
    }

    #[test]
    fn more_iterations_get_closer_to_the_truth() {
        let step = 0.05;
        let irf = irf_series(512, step, 1.0, 0.3);
        let signal = synth(&irf, step, &[(100.0, 2.0)], 0.0);
        let err = |it: usize| {
            let r = deconvolve(
                &signal,
                &irf,
                0.0,
                DirectMethod::RichardsonLucy { iterations: it },
            )
            .unwrap();
            (0..200)
                .map(|i| (r.values[i] - 100.0 * libm::exp(-(i as f64) * step / 2.0)).powi(2))
                .sum::<f64>()
        };
        assert!(err(200) < err(5), "{} vs {}", err(200), err(5));
    }

    #[test]
    fn wiener_estimates_its_noise_level_and_accepts_the_users() {
        let step = 0.05;
        let irf = irf_series(512, step, 1.0, 0.3);
        let signal = synth(&irf, step, &[(100.0, 2.0)], 0.0);
        let auto = deconvolve(&signal, &irf, 0.0, DirectMethod::Wiener { noise: None }).unwrap();
        let k = auto.noise_ratio.unwrap();
        assert!(k > 0.0 && k <= 1e2);
        let fixed = deconvolve(
            &signal,
            &irf,
            0.0,
            DirectMethod::Wiener { noise: Some(1e-4) },
        )
        .unwrap();
        assert_eq!(fixed.noise_ratio, Some(1e-4));
        // With little noise, Wiener decays like the true decay (the rising
        // edge at t = 0 is smoothed: we compare two points after it).
        let u = &fixed.values;
        let (i0, i1) = ((1.0 / step) as usize, (3.0 / step) as usize);
        assert!(
            (u[i1] / u[i0] - libm::exp(-1.0_f64)).abs() < 0.1,
            "{}",
            u[i1] / u[i0]
        );
    }

    #[test]
    fn zero_irf_or_negative_signal() {
        let step = 0.05;
        let signal = Series::new(grid(100, step), vec![1.0; 100]);
        let zero = Series::new(grid(100, step), vec![0.0; 100]);
        assert_eq!(
            deconvolve(&signal, &zero, 0.0, DirectMethod::Wiener { noise: None }).unwrap_err(),
            AnalysisError::EmptyResponse
        );
        assert_eq!(
            deconvolve(
                &signal,
                &Series::default(),
                0.0,
                DirectMethod::Wiener { noise: None }
            )
            .unwrap_err(),
            AnalysisError::EmptyResponse
        );
        let irf = irf_series(100, step, 1.0, 0.2);
        let neg = Series::new(grid(100, step), vec![-1.0; 100]);
        assert!(matches!(
            deconvolve(
                &neg,
                &irf,
                0.0,
                DirectMethod::RichardsonLucy { iterations: 5 }
            ),
            Err(AnalysisError::InvalidParameter { .. })
        ));
    }

    #[test]
    fn components_outside_1_to_4() {
        let irf = irf_series(100, 0.05, 1.0, 0.2);
        let s = synth(&irf, 0.05, &[(10.0, 1.0)], 0.0);
        let spec = ReconvSpec {
            components: 5,
            params: vec![],
            shift_initial: 0.0,
            fit_shift: false,
            window: None,
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        };
        assert!(matches!(
            reconvolve(&s, &irf, &spec),
            Err(AnalysisError::InvalidParameter { .. })
        ));
    }

    #[test]
    fn non_uniform_grid_covers_the_last_x() {
        // Last X (4.4) between two nodes of the median step: the last point
        // must be neither NaN (direct) nor NonFiniteModel (reconvolution).
        let irf = irf_series(40, 0.1, 1.0, 0.3);
        let x = vec![0.0, 1.0, 2.0, 3.0, 4.4];
        let signal = Series::new(x.clone(), vec![1.0, 2.0, 3.0, 2.0, 1.0]);
        for method in [
            DirectMethod::RichardsonLucy { iterations: 20 },
            DirectMethod::Wiener { noise: Some(0.01) },
        ] {
            let d = deconvolve(&signal, &irf, 0.0, method).unwrap();
            assert!(d.warnings.non_uniform_signal);
            assert!(
                d.values.iter().all(|v| v.is_finite()),
                "{method:?}: {:?}",
                d.values
            );
        }
        let signal = Series::new(vec![0.0, 1.0, 2.0, 3.0, 4.2], vec![1.0, 2.0, 3.0, 2.0, 1.0]);
        let spec = ReconvSpec {
            components: 1,
            params: vec![],
            shift_initial: 0.0,
            fit_shift: false,
            window: None,
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        };
        let r = reconvolve(&signal, &irf, &spec);
        assert!(
            !matches!(r, Err(AnalysisError::NonFiniteModel)),
            "{:?}",
            r.err()
        );
    }

    // ── #284: the non-uniform grid covers the last X ───────────────────

    fn warns() -> DeconvWarnings {
        DeconvWarnings::default()
    }

    /// Number of nodes of the grid of a non-uniform signal `x`.
    fn node_count(x: &[f64]) -> usize {
        grid_of(x, &mut warns()).unwrap().n
    }

    /// `[0, 1, 2, 3, 4 + f]`: median step 1, last step `1 + f`.
    fn x_fraction(f: f64) -> Vec<f64> {
        vec![0.0, 1.0, 2.0, 3.0, 4.0 + f]
    }

    /// Step of 0.1 on [0, `end`] with a hole (point 5 is dropped): median step 0.1.
    fn tenth_step_with_hole(end: f64) -> Vec<f64> {
        let mut x: Vec<f64> = (0..40)
            .filter(|&i| i != 5)
            .map(|i| i as f64 * 0.1)
            .collect();
        x.push(end);
        x
    }

    #[test]
    fn extended_grid_exactly_on_the_integer_does_not_gain_a_node() {
        // 4.0 / 0.1 = 40 steps: 41 nodes, not 42, despite floating-point error.
        let x = tenth_step_with_hole(4.0);
        let mut w = warns();
        let g = grid_of(&x, &mut w).unwrap();
        assert!(w.non_uniform_signal && !g.identity);
        assert!((g.step - 0.1).abs() < 1e-12, "{}", g.step);
        assert_eq!(g.n, 41);
        // Step of 1 and integer last X.
        assert_eq!(node_count(&[0.0, 1.0, 2.0, 4.0, 6.0, 7.0, 8.0]), 9);
    }

    #[test]
    fn grid_relative_tolerance_around_the_exact_value() {
        // Just above, under the tolerance 1e-9: still 41 nodes.
        assert_eq!(node_count(&tenth_step_with_hole(4.0 * (1.0 + 1e-12))), 41);
        // Just above, beyond the tolerance: the last X is no longer covered by 41.
        assert_eq!(node_count(&tenth_step_with_hole(4.0 * (1.0 + 1e-6))), 42);
        // Just below: 41 (the last node 4.0 covers 4.0·(1 − 1e-6)).
        assert_eq!(node_count(&tenth_step_with_hole(4.0 * (1.0 - 1e-6))), 41);
        assert_eq!(node_count(&tenth_step_with_hole(4.0 * (1.0 - 1e-12))), 41);
        // A tolerance that is too wide (1e-3) would give 41 here: the step above decides.
        assert_eq!(node_count(&tenth_step_with_hole(4.0 * (1.0 + 1e-4))), 42);
    }

    fn invalid_signal() -> AnalysisError {
        AnalysisError::InvalidParameter {
            name: "signal".into(),
        }
    }

    #[test]
    fn grid_refuses_a_finite_huge_extent() {
        let x = [0.0, 1.0, 2.0, 3.0, 1e300];
        assert_eq!(grid_of(&x, &mut warns()).err().unwrap(), invalid_signal());
    }

    #[test]
    fn grid_refuses_an_infinite_ratio_from_a_subnormal_step() {
        let x = [0.0, 5e-324, 1e-323, 1.5e-323, 1.0];
        assert_eq!(grid_of(&x, &mut warns()).err().unwrap(), invalid_signal());
    }

    #[test]
    fn grid_refuses_an_overflowing_extent() {
        let x = [-1.7e308, 0.0, 1.0, 2.0, 3.0, 1.7e308];
        assert_eq!(grid_of(&x, &mut warns()).err().unwrap(), invalid_signal());
    }

    #[test]
    fn grid_accepts_an_extent_of_exactly_f64_max() {
        let h = f64::MAX / 2.0;
        let mut w = warns();
        let g = grid_of(&[-h, 0.0, h], &mut w).unwrap();
        assert!(g.identity);
        assert_eq!((g.step, g.n), (h, 3));
        assert!(!w.non_uniform_signal);
    }

    #[test]
    fn grid_refuses_uniform_steps_whose_extent_overflows() {
        let h = f64::MAX / 2.0;
        for x in [
            vec![-h, 0.0, h * (1.0 + 1e-7)],
            vec![-1.7e308, -8.5e307, 0.0, 8.5e307, 1.7e308],
        ] {
            assert_eq!(grid_of(&x, &mut warns()).err().unwrap(), invalid_signal());
        }
    }

    #[test]
    fn grid_overflow_guard_keeps_the_order_of_errors() {
        for x in [
            vec![1.7e308, 0.0, -1.7e308],
            vec![-1.7e308, 0.0, 0.0, 1.7e308],
            vec![-1.7e308, 2.0, 1.0, 1.7e308],
            vec![f64::NAN, 0.0, 1.0],
            vec![0.0, 1e308, 1e308, 1.7e308],
        ] {
            assert_eq!(
                grid_of(&x, &mut warns()).err().unwrap(),
                AnalysisError::DuplicateX,
                "{x:?}"
            );
        }
    }

    #[test]
    fn grid_refuses_a_last_node_that_overflows() {
        // Median step 1e308, 3 nodes: `0 + 2 * 1e308` is infinite.
        assert_eq!(
            grid_of(&[0.0, 1e308, 1.7e308], &mut warns()).err().unwrap(),
            invalid_signal()
        );
        // The true last node (1e308) is finite, but `start + 2 * step` is not.
        assert_eq!(
            grid_of(&[-1e308, 0.0, 0.5e308], &mut warns())
                .err()
                .unwrap(),
            invalid_signal()
        );
    }

    #[test]
    fn grid_accepts_a_huge_last_node_that_stays_finite() {
        let x = [0.0, 0.5e308, 1e308, 1.2e308];
        let g = grid_of(&x, &mut warns()).unwrap();
        assert_eq!(g.n, 4);
        assert!((g.start + (g.n - 1) as f64 * g.step).is_finite());
        let back = g.read_back(&x, &[1.0, 2.0, 3.0, 4.0]);
        assert!(back[3].is_finite());
    }

    #[test]
    fn grid_refuses_a_uniform_grid_whose_last_node_rounds_to_infinity() {
        // Uniform, extent exactly f64::MAX, but `0 + 3 * (MAX / 3)` rounds to
        // infinity in the identity branch.
        let x = [0.0, f64::MAX / 3.0, f64::MAX / 3.0 * 2.0, f64::MAX];
        let mean = (x[3] - x[0]) / 3.0;
        assert!(!(x[0] + 3.0 * mean).is_finite());
        assert_eq!(grid_of(&x, &mut warns()).err().unwrap(), invalid_signal());
    }

    #[test]
    fn irf_step_mismatch_survives_an_overflowing_irf_extent() {
        let h = 0.8e308;
        let mut w = warns();
        let g = grid_of(&[-h, 0.0, h], &mut w).unwrap();
        let ok = Series::new(vec![-h, 0.0, h, 2.0 * h], vec![0.0, 1.0, 0.5, 0.0]);
        assert!(!irf_step_mismatch(&ok, &g));
        let bad = Series::new(
            vec![-h, 0.0, h, 1.0 * h + 0.5 * h],
            vec![0.0, 1.0, 0.5, 0.0],
        );
        assert!(irf_step_mismatch(&bad, &g));
    }

    #[test]
    fn grid_cap_boundary() {
        let at_cap = [0.0, 1.0, 2.0, 3.0, (MAX_GRID - 1) as f64];
        assert_eq!(node_count(&at_cap), MAX_GRID);
        let over = [0.0, 1.0, 2.0, 3.0, MAX_GRID as f64];
        assert_eq!(
            grid_of(&over, &mut warns()).err().unwrap(),
            invalid_signal()
        );
    }

    #[test]
    fn huge_extent_signals_are_refused_end_to_end() {
        let irf = irf_series(40, 0.1, 1.0, 0.3);
        let spec = ReconvSpec {
            components: 1,
            params: vec![],
            shift_initial: 0.0,
            fit_shift: false,
            window: None,
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        };
        for x in [
            vec![0.0, 1.0, 2.0, 3.0, 1e300],
            vec![-1.7e308, 0.0, 1.0, 2.0, 3.0, 1.7e308],
            vec![0.0, 5e-324, 1e-323, 1.5e-323, 1.0],
            vec![0.0, 1e308, 1.7e308],
        ] {
            let y = vec![1.0; x.len()];
            let signal = Series::new(x, y);
            assert_eq!(
                deconvolve(&signal, &irf, 1e300, DirectMethod::Wiener { noise: None })
                    .err()
                    .unwrap(),
                invalid_signal()
            );
            // X beyond 2^32 is scaled by a power of two (#599): a signal whose
            // last grid node only overflowed in the raw X (the last vector)
            // is fitted on the scaled X.
            let fits_when_scaled = signal.x == [0.0, 1e308, 1.7e308];
            match reconvolve(&signal, &irf, &spec) {
                Ok(r) => assert!(fits_when_scaled && r.values.iter().all(|v| v.is_finite())),
                Err(e) => assert!(!fits_when_scaled && e == invalid_signal()),
            }
        }
    }

    #[test]
    fn grid_fraction_below_and_above_one_half() {
        // The last node is always the first ≥ last X: 6 nodes (0…5).
        for f in [0.1, 0.4, 0.5, 0.6, 0.999] {
            assert_eq!(node_count(&x_fraction(f)), 6, "fraction {f}");
        }
        // Exact integer (last X = 5): 6 nodes, not 7.
        assert_eq!(node_count(&x_fraction(1.0)), 6);
        // Last step shorter than the median step: also rounded up.
        for (last, n) in [(3.4, 5), (3.5, 5), (3.6, 5), (3.01, 5)] {
            assert_eq!(node_count(&[0.0, 1.0, 2.0, 3.0, last]), n, "last X {last}");
        }
        // The last node ≥ last X and < last X + 1 step, over the whole range.
        for k in 1..=99 {
            let x = x_fraction(k as f64 / 100.0);
            let g = grid_of(&x, &mut warns()).unwrap();
            let last_node = g.start + (g.n - 1) as f64 * g.step;
            assert!(last_node >= x[4] - 1e-12, "fraction {k}%");
            assert!(last_node < x[4] + g.step, "fraction {k}%");
        }
    }

    #[test]
    fn grid_of_three_non_uniform_points() {
        // Steps 1 and 1.5: the median is the larger (index 1 of 2); 2.5 / 1.5 → 2 steps.
        let g = grid_of(&[0.0, 1.0, 2.5], &mut warns()).unwrap();
        assert!(!g.identity);
        assert_eq!((g.step, g.n), (1.5, 3));
        // Two points: refusal.
        assert_eq!(
            grid_of(&[0.0, 1.0], &mut warns()).err().unwrap(),
            AnalysisError::NotEnoughPoints {
                found: 2,
                needed: 3
            }
        );
        // Signals of three points deconvolve without NaN.
        let irf = irf_series(40, 0.1, 1.0, 0.3);
        let signal = Series::new(vec![0.0, 1.0, 2.5], vec![1.0, 3.0, 1.0]);
        for method in [
            DirectMethod::RichardsonLucy { iterations: 5 },
            DirectMethod::Wiener { noise: Some(0.01) },
        ] {
            let d = deconvolve(&signal, &irf, 0.0, method).unwrap();
            assert_eq!(d.values.len(), 3);
            assert!(d.values.iter().all(|v| v.is_finite()), "{:?}", d.values);
        }
    }

    #[test]
    fn grid_first_and_last_x_read_back_without_nan() {
        // read_back of an affine function of the nodes returns exactly the affine at the X,
        // last X (4.4) included; the first X is node 0.
        let x = x_fraction(0.4);
        let g = grid_of(&x, &mut warns()).unwrap();
        let on_grid: Vec<f64> = (0..g.n)
            .map(|j| 2.0 * (g.start + j as f64 * g.step) + 1.0)
            .collect();
        let back = g.read_back(&x, &on_grid);
        for (b, v) in back.iter().zip(&x) {
            assert!((b - (2.0 * v + 1.0)).abs() < 1e-12, "x={v} : {b}");
        }
        assert_eq!(back[0], 1.0);
        assert!((back[4] - 9.8).abs() < 1e-12);
    }

    #[test]
    fn grid_sample_caps_at_the_last_x() {
        // Nodes 0…5, last X 4.4: node 5 is read at 4.4 (no extrapolation, no NaN).
        let x = x_fraction(0.4);
        let y: Vec<f64> = x.iter().map(|v| 3.0 * v + 2.0).collect();
        let g = grid_of(&x, &mut warns()).unwrap();
        let s = g.sample(&x, &y);
        assert_eq!(s.len(), 6);
        for (j, v) in s.iter().enumerate().take(5) {
            assert!((v - (3.0 * j as f64 + 2.0)).abs() < 1e-12, "node {j}");
        }
        assert!((s[5] - (3.0 * 4.4 + 2.0)).abs() < 1e-12, "{}", s[5]);
        // Regular (identity): copy as is.
        let xr = grid(6, 0.5);
        let yr = vec![1.0, 2.0, 4.0, 8.0, 16.0, 32.0];
        let gr = grid_of(&xr, &mut warns()).unwrap();
        assert!(gr.identity);
        assert_eq!(gr.sample(&xr, &yr), yr);
        assert_eq!(gr.read_back(&xr, &yr), yr);
    }

    #[test]
    fn deconvolution_at_the_last_x_equals_the_equivalent_regular_grid() {
        // Non-uniform signal [0,1,2,3,4,4] → last X 4.4; its regular equivalent
        // carries the signal resampled on nodes 0…5 (node 5 capped
        // at 4.4). The values read back must be its linear interpolation.
        let irf = irf_series(40, 0.1, 1.0, 0.3);
        let x = x_fraction(0.4);
        let y = vec![1.0, 2.0, 3.0, 2.0, 1.0];
        let signal = Series::new(x.clone(), y.clone());
        let interp = |t: f64| interpolate(&x, &y, t.min(4.4)).unwrap();
        let reg_y: Vec<f64> = (0..6).map(|j| interp(j as f64)).collect();
        let regular = Series::new((0..6).map(|j| j as f64).collect(), reg_y);
        for method in [
            DirectMethod::RichardsonLucy { iterations: 30 },
            DirectMethod::Wiener { noise: Some(0.01) },
        ] {
            let d = deconvolve(&signal, &irf, 0.0, method).unwrap();
            let r = deconvolve(&regular, &irf, 0.0, method).unwrap();
            assert!(!r.warnings.non_uniform_signal);
            let u = &r.values;
            let expected = [u[0], u[1], u[2], u[3], u[4] + 0.4 * (u[5] - u[4])];
            for (i, (a, e)) in d.values.iter().zip(&expected).enumerate() {
                assert!(a.is_finite(), "{method:?} point {i}");
                assert!(
                    (a - e).abs() <= 1e-9 * e.abs().max(1.0),
                    "{method:?} point {i}: {a} against {e}"
                );
            }
        }
    }

    #[test]
    fn non_uniform_reconvolution_reads_back_the_last_x() {
        // Exponential signal, last X between two nodes: the model read at the X of the
        // signal is finite everywhere, last point included.
        let irf = irf_series(40, 0.1, 1.0, 0.3);
        let mut x: Vec<f64> = (0..=40)
            .filter(|i| i % 7 != 3)
            .map(|i| i as f64 * 0.1)
            .collect();
        x.push(4.04);
        let y: Vec<f64> = x.iter().map(|t| 0.2 + 3.0 * libm::exp(-t / 1.2)).collect();
        let signal = Series::new(x.clone(), y);
        let spec = ReconvSpec {
            components: 1,
            params: vec![],
            shift_initial: 0.0,
            fit_shift: false,
            window: None,
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        };
        let r = reconvolve(&signal, &irf, &spec).unwrap();
        assert!(r.warnings.non_uniform_signal);
        assert_eq!(r.fitted.len(), x.len());
        assert!(r.fitted.iter().all(|v| v.is_finite()), "{:?}", r.fitted);
        // Regular: no warning.
        let reg = synth(&irf_series(400, 0.05, 2.0, 0.15), 0.05, &[(10.0, 2.0)], 0.0);
        let r = reconvolve(&reg, &irf, &spec).unwrap();
        assert!(!r.warnings.non_uniform_signal);
    }

    #[test]
    fn regular_grid_identity_is_unchanged() {
        // A regular step (to within 1 %) resamples nothing: same values bit for
        // bit as an exactly regular signal with the same ends.
        let irf = irf_series(40, 0.1, 1.0, 0.3);
        let n = 30;
        let exact: Vec<f64> = (0..n).map(|i| i as f64 * 0.1).collect();
        let mut jitter = exact.clone();
        for (i, v) in jitter.iter_mut().enumerate().take(n - 1).skip(1) {
            *v += if i % 2 == 0 { 0.004 } else { -0.004 } * 0.1;
        }
        let y: Vec<f64> = (0..n).map(|i| 1.0 + ((i * 7) % 5) as f64).collect();
        let a = Series::new(exact.clone(), y.clone());
        let b = Series::new(jitter.clone(), y);
        let g = grid_of(&jitter, &mut warns()).unwrap();
        assert!(g.identity);
        assert_eq!(g.n, n);
        for method in [
            DirectMethod::RichardsonLucy { iterations: 15 },
            DirectMethod::Wiener { noise: None },
        ] {
            let da = deconvolve(&a, &irf, 0.0, method).unwrap();
            let db = deconvolve(&b, &irf, 0.0, method).unwrap();
            assert!(!da.warnings.non_uniform_signal && !db.warnings.non_uniform_signal);
            assert_eq!(da.values, db.values, "{method:?}");
            assert_eq!(da.noise_ratio, db.noise_ratio);
        }
    }

    #[test]
    fn uniform_step_warning_only_when_non_uniform() {
        let irf = irf_series(40, 0.1, 1.0, 0.3);
        let m = DirectMethod::Wiener { noise: Some(0.01) };
        let y = vec![1.0, 2.0, 3.0, 2.0, 1.0];
        let nu = deconvolve(&Series::new(x_fraction(0.4), y.clone()), &irf, 0.0, m).unwrap();
        assert!(nu.warnings.non_uniform_signal);
        let reg = deconvolve(&Series::new(grid(5, 1.0), y), &irf, 0.0, m).unwrap();
        assert!(!reg.warnings.non_uniform_signal);
    }

    #[test]
    fn irf_step_larger_than_the_signal_extent() {
        // IRF at step 10 over 20 units, signal over 4.4: clean refusal or finite values,
        // never NaN; the step gap is reported.
        let irf = Series::new(vec![0.0, 10.0, 20.0], vec![1.0, 0.5, 0.1]);
        let signal = Series::new(x_fraction(0.4), vec![1.0, 2.0, 3.0, 2.0, 1.0]);
        for method in [
            DirectMethod::RichardsonLucy { iterations: 10 },
            DirectMethod::Wiener { noise: Some(0.01) },
        ] {
            let d = deconvolve(&signal, &irf, 0.0, method).unwrap();
            assert!(d.warnings.irf_step_mismatch && d.warnings.non_uniform_signal);
            assert!(d.values.iter().all(|v| v.is_finite()), "{:?}", d.values);
        }
    }

    #[test]
    fn random_non_uniform_grids_all_finite() {
        // Frozen linear congruential generator: same grids on each run.
        let mut state: u64 = 0x2545_F491_4F6C_DD1D;
        let mut random = move || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        let irf = irf_series(40, 0.1, 1.0, 0.3);
        let mut non_uniform_count = 0;
        for case in 0..25 {
            let n = 4 + (random() * 30.0) as usize;
            let mut t = 0.0;
            let mut x = vec![t];
            for _ in 1..n {
                t += 0.03 + 0.17 * random();
                x.push(t);
            }
            let y: Vec<f64> = x
                .iter()
                .map(|t| 0.5 + libm::exp(-t / 1.5) + 0.1 * random())
                .collect();
            let signal = Series::new(x.clone(), y);
            let g = grid_of(&x, &mut warns()).unwrap();
            let last_node = g.start + (g.n - 1) as f64 * g.step;
            assert!(last_node >= x[n - 1] - 1e-9, "case {case}");
            assert!(last_node < x[n - 1] + g.step, "case {case}");
            non_uniform_count += usize::from(!g.identity);
            for method in [
                DirectMethod::RichardsonLucy { iterations: 10 },
                DirectMethod::Wiener { noise: Some(0.01) },
            ] {
                let d = deconvolve(&signal, &irf, 0.0, method).unwrap();
                assert_eq!(d.values.len(), n);
                assert!(
                    d.values.iter().all(|v| v.is_finite()),
                    "case {case} {method:?} : {:?}",
                    d.values
                );
            }
        }
        assert!(
            non_uniform_count >= 20,
            "{non_uniform_count} non-uniform grids"
        );
    }

    /// IRF with peak 1 at x = 3 (x = 0..=9), whose two edges are `first` and
    /// `last`.
    fn irf_with_edges(first: f64, last: f64) -> Series {
        let mut y = vec![0.0, 0.4, 0.8, 1.0, 0.8, 0.4, 0.2, 0.1, 0.05, 0.0];
        y[0] = first;
        y[9] = last;
        Series::new(grid(10, 1.0), y)
    }

    fn signal_grid() -> Grid {
        Grid {
            start: 0.0,
            step: 1.0,
            n: 100,
            identity: true,
        }
    }

    /// C2 (#313): the kernel is cut if the IRF stops above 1 % of its
    /// peak. 5 % and 1.1 % warn, 0.9 % and 0.5 % do not.
    #[test]
    fn an_irf_cut_above_one_percent_of_its_peak_is_reported() {
        let g = signal_grid();
        for (edge, want) in [(0.05, true), (0.011, true), (0.009, false), (0.005, false)] {
            assert_eq!(
                irf_truncated(&irf_with_edges(0.0, edge), &g, 0.0),
                want,
                "end edge {edge}"
            );
            assert_eq!(
                irf_truncated(&irf_with_edges(edge, 0.0), &g, 0.0),
                want,
                "start edge {edge}"
            );
        }
    }

    /// An IRF point outside the kernel window, above 1 %, is
    /// lost; below 1 %, not. The shift moves the window.
    #[test]
    fn an_irf_point_outside_the_window_is_reported_depending_on_the_shift() {
        let g = signal_grid();
        let irf = irf_with_edges(0.0, 0.0);
        assert!(!irf_truncated(&irf, &g, 0.0));
        // Shift −2.5: the window starts at 2.5; the point x = 2 (0.8) is outside.
        assert!(irf_truncated(&irf, &g, -2.5));
        // Shift −9: only x = 9 (0) remains; x = 8 (0.05) is above 1 %.
        assert!(irf_truncated(&irf, &g, -9.0));
        // Positive shift: the window extends before 0 and after 99 − shift.
        assert!(irf_truncated(&irf, &g, 95.0));
    }

    #[test]
    fn direct_deconvolution_reports_a_cut_irf_and_keeps_the_renormalization() {
        let step = 1.0;
        let irf = irf_with_edges(0.0, 0.05);
        let signal = Series::new(
            grid(64, step),
            (0..64).map(|i| libm::exp(-(i as f64) / 8.0)).collect(),
        );
        let m = DirectMethod::Wiener { noise: Some(0.01) };
        let d = deconvolve(&signal, &irf, 0.0, m).unwrap();
        assert!(d.warnings.irf_truncated);
        let ok = deconvolve(&signal, &irf_with_edges(0.0, 0.0), 0.0, m).unwrap();
        assert!(!ok.warnings.irf_truncated);
    }

    /// C5 (#313): amplitudes with a zero sum do not define a mean
    /// lifetime: NaN, never ±∞.
    #[test]
    fn a_zero_denominator_gives_nan_and_not_infinity() {
        assert!(ratio_or_nan(3.0, 0.0).is_nan());
        assert!(ratio_or_nan(-3.0, 0.0).is_nan());
        assert_eq!(ratio_or_nan(6.0, 3.0), 2.0);
    }

    /// C5 end to end: two amplitudes fixed at +5 and −5 (zero sum) give
    /// no mean lifetime.
    #[test]
    fn amplitudes_with_a_zero_sum_give_nan_mean_lifetimes() {
        let step = 0.05;
        let irf = irf_series(400, step, 1.0, 0.1);
        let signal = synth(&irf, step, &[(10.0, 1.0)], 1.0);
        let fixed = |v: f64| ParamSetting {
            initial: Some(v),
            fixed: true,
            ..ParamSetting::default()
        };
        let spec = ReconvSpec {
            components: 2,
            // bkg, A1, tau1, A2, tau2, shift
            params: vec![
                ParamSetting::default(),
                fixed(5.0),
                fixed(1.0),
                fixed(-5.0),
                fixed(2.0),
                fixed(0.0),
            ],
            shift_initial: 0.0,
            fit_shift: false,
            window: None,
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        };
        let r = reconvolve(&signal, &irf, &spec).unwrap();
        assert!(r.tau_amplitude_weighted.is_nan(), "{r:?}");
    }

    // ── Huge Y: exact power-of-two rescaling (#575) ─────────────────────

    fn big_irf() -> Series {
        irf_series(40, 0.1, 1.0, 0.3)
    }

    fn finite(v: &[f64]) -> bool {
        v.iter().all(|x| x.is_finite())
    }

    /// Decay whose largest value is in [1, 2): `x` uniform or not.
    fn decay(uniform: bool) -> Series {
        let mut x = grid(60, 0.1);
        if !uniform {
            x[20] += 0.04;
            x[21] += 0.07;
            x[40] -= 0.03;
        }
        let y = x
            .iter()
            .enumerate()
            .map(|(i, t)| 1.5 * libm::exp(-t / 2.0) + 0.01 * ((i % 5) as f64))
            .collect();
        Series::new(x, y)
    }

    fn scaled(s: &Series, e: i32) -> Series {
        Series::new(
            s.x.clone(),
            s.y.iter().map(|v| libm::scalbn(*v, e)).collect(),
        )
    }

    #[test]
    fn richardson_lucy_on_huge_y_stays_finite_and_warns() {
        let signal = Series::new(vec![0.0, 1.0, 2.0], vec![1e308; 3]);
        let irf = Series::new(vec![0.0, 1.0, 2.0], vec![1.0, 0.0, 0.0]);
        let r = deconvolve(
            &signal,
            &irf,
            0.0,
            DirectMethod::RichardsonLucy { iterations: 5 },
        )
        .unwrap();
        assert!(r.warnings.signal_rescaled);
        assert!(finite(&r.values), "{:?}", r.values);
        for v in &r.values {
            assert!((v - 1e308).abs() <= 1e-9 * 1e308, "{v}");
        }
    }

    #[test]
    fn wiener_on_huge_y_keeps_the_noise_ratio_of_the_unscaled_signal() {
        let irf = big_irf();
        let method = DirectMethod::Wiener { noise: None };
        // 2^700 is an exact power of two: the scaled signal is exactly Y = 1.
        let top = libm::scalbn(1.0, 700);
        let huge = deconvolve(&Series::new(grid(8, 1.0), vec![top; 8]), &irf, 0.0, method).unwrap();
        let plain = deconvolve(
            &Series::new(grid(8, 1.0), vec![1e200; 8]),
            &irf,
            0.0,
            method,
        )
        .unwrap();
        assert!(plain.warnings.signal_rescaled && finite(&plain.values));
        let one = deconvolve(&Series::new(grid(8, 1.0), vec![1.0; 8]), &irf, 0.0, method).unwrap();
        assert!(huge.warnings.signal_rescaled);
        assert!(finite(&huge.values));
        assert!(huge.noise_ratio.unwrap().is_finite());
        assert_eq!(
            huge.noise_ratio.unwrap().to_bits(),
            one.noise_ratio.unwrap().to_bits()
        );
    }

    #[test]
    fn rescaling_is_exactly_homogeneous() {
        let irf = big_irf();
        for uniform in [true, false] {
            let small = decay(uniform);
            let big = scaled(&small, 1000);
            for method in [
                DirectMethod::RichardsonLucy { iterations: 20 },
                DirectMethod::Wiener { noise: None },
                DirectMethod::Wiener { noise: Some(1e-4) },
            ] {
                let a = deconvolve(&small, &irf, 0.0, method).unwrap();
                let b = deconvolve(&big, &irf, 0.0, method).unwrap();
                assert!(!a.warnings.signal_rescaled);
                assert!(b.warnings.signal_rescaled);
                assert_eq!(a.values.len(), b.values.len());
                for (s, l) in a.values.iter().zip(&b.values) {
                    assert_eq!(libm::scalbn(*s, 1000).to_bits(), l.to_bits());
                }
                assert_eq!(
                    a.noise_ratio.map(f64::to_bits),
                    b.noise_ratio.map(f64::to_bits),
                    "{method:?} uniform={uniform}"
                );
            }
        }
    }

    #[test]
    fn the_rescaling_threshold_is_two_to_the_400() {
        let irf = big_irf();
        let method = DirectMethod::Wiener { noise: Some(0.01) };
        let at = libm::scalbn(1.0, 400);
        let mk = |top: f64| {
            let mut y = vec![0.5 * top; 30];
            y[3] = top;
            Series::new(grid(30, 0.1), y)
        };
        let r = deconvolve(&mk(at), &irf, 0.0, method).unwrap();
        assert!(!r.warnings.signal_rescaled);
        let r = deconvolve(&mk(at.next_up()), &irf, 0.0, method).unwrap();
        assert!(r.warnings.signal_rescaled);
        // Ordinary data are untouched.
        let r = deconvolve(&decay(true), &irf, 0.0, method).unwrap();
        assert!(!r.warnings.signal_rescaled);
    }

    // ── Lot 3 of #575: tiny Y, overflowing result, huge IRF ──────────────

    #[test]
    fn a_tiny_y_is_scaled_up_exactly_without_a_warning() {
        let irf = big_irf();
        for uniform in [true, false] {
            let normal = decay(uniform);
            let tiny = scaled(&normal, -600);
            for method in [
                DirectMethod::RichardsonLucy { iterations: 20 },
                DirectMethod::Wiener { noise: None },
                DirectMethod::Wiener { noise: Some(1e-4) },
            ] {
                let a = deconvolve(&normal, &irf, 0.0, method).unwrap();
                let b = deconvolve(&tiny, &irf, 0.0, method).unwrap();
                assert!(!a.warnings.signal_rescaled && !b.warnings.signal_rescaled);
                for (s, l) in a.values.iter().zip(&b.values) {
                    assert_eq!(libm::scalbn(*s, -600).to_bits(), l.to_bits());
                }
                assert_eq!(
                    a.noise_ratio.map(f64::to_bits),
                    b.noise_ratio.map(f64::to_bits),
                    "{method:?} uniform={uniform}"
                );
            }
        }
        // A plain 1e-160 signal: finite, no message.
        let r = deconvolve(
            &Series::new(grid(8, 1.0), vec![1e-160; 8]),
            &irf,
            0.0,
            DirectMethod::Wiener { noise: None },
        )
        .unwrap();
        assert!(!r.warnings.signal_rescaled && finite(&r.values));
    }

    #[test]
    fn a_result_that_overflows_once_scaled_back_is_refused() {
        // A Wiener filter without regularization amplifies the flat
        // spectrum of a spike by 1/|H| (about 4000 for this Gaussian response).
        let irf = big_irf();
        let y: Vec<f64> = (0..32).map(|i| if i == 0 { 1e308 } else { 0.0 }).collect();
        let signal = Series::new(grid(32, 0.1), y);
        let err = deconvolve(
            &signal,
            &irf,
            0.0,
            DirectMethod::Wiener { noise: Some(0.0) },
        )
        .err()
        .unwrap();
        assert_eq!(err, invalid_signal());
        // The same shape at a size that does not overflow is accepted.
        let ok = deconvolve(
            &scaled(&signal, -900),
            &irf,
            0.0,
            DirectMethod::Wiener { noise: Some(0.0) },
        );
        assert!(ok.is_ok());
    }

    #[test]
    fn a_huge_irf_gives_the_same_kernel_and_results() {
        let shape = big_irf();
        let huge = scaled(&shape, 1022);
        let signal = decay(true);
        for method in [
            DirectMethod::RichardsonLucy { iterations: 20 },
            DirectMethod::Wiener { noise: None },
        ] {
            let a = deconvolve(&signal, &shape, 0.0, method).unwrap();
            let b = deconvolve(&signal, &huge, 0.0, method).unwrap();
            assert_eq!(a, b, "{method:?}");
            assert!(!b.warnings.signal_rescaled);
        }
        let spec = ReconvSpec {
            components: 1,
            params: vec![],
            shift_initial: 0.0,
            fit_shift: false,
            window: None,
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        };
        let a = reconvolve(&signal, &shape, &spec).unwrap();
        let b = reconvolve(&signal, &huge, &spec).unwrap();
        assert_eq!(a, b);
    }

    fn decay_spec(params: Vec<ParamSetting>) -> ReconvSpec {
        ReconvSpec {
            components: 1,
            params,
            shift_initial: 0.0,
            fit_shift: false,
            window: None,
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        }
    }

    fn bkg_of(r: &Reconvolution) -> f64 {
        r.values[r.names.iter().position(|n| n == "bkg").unwrap()]
    }

    fn mode_spec(mode: ReconvBackground, rise_limit: Option<f64>) -> ReconvSpec {
        ReconvSpec {
            background: mode,
            rise_limit,
            subtract_response_floor: false,
            response_rise_limit: None,
            ..decay_spec(vec![ParamSetting::default(); 4])
        }
    }

    /// Signal with channels before time zero: the response starts to rise at
    /// 1.55, so the 31 first points hold only the background.
    fn dark_counts() -> (Series, Series) {
        let step = 0.05;
        let irf = irf_series(800, step, 2.0, 0.15);
        let signal = synth(&irf, step, &[(100.0, 1.5)], 3.0);
        (signal, irf)
    }

    #[test]
    fn none_wins_over_a_free_row_of_the_table() {
        let (signal, irf) = dark_counts();
        let r = reconvolve(&signal, &irf, &mode_spec(ReconvBackground::None, None)).unwrap();
        let pos = r.names.iter().position(|n| n == "bkg").unwrap();
        assert_eq!(r.values[pos].to_bits(), 0.0f64.to_bits());
        assert_eq!(r.errors[pos], None);
        assert_eq!(r.background_points, 0);
    }

    #[test]
    fn before_the_rise_fixes_the_background_at_the_mean_of_those_channels() {
        let (signal, irf) = dark_counts();
        let r = reconvolve(
            &signal,
            &irf,
            &mode_spec(ReconvBackground::BeforeRise, None),
        )
        .unwrap();
        let rise = rise_x(&irf, 0.0, None).unwrap();
        let before: Vec<f64> = signal
            .x
            .iter()
            .zip(&signal.y)
            .filter(|(x, _)| **x < rise)
            .map(|(_, y)| *y)
            .collect();
        assert_eq!(before.len(), 31);
        let mean = before.iter().sum::<f64>() / 31.0;
        let pos = r.names.iter().position(|n| n == "bkg").unwrap();
        assert_eq!(r.values[pos].to_bits(), mean.to_bits());
        assert_eq!(r.errors[pos], None);
        assert_eq!(r.background_points, 31);
        assert!(!r.warnings.no_point_before_rise);
        // The row of the table does not matter in this mode.
        let mut freed = mode_spec(ReconvBackground::BeforeRise, None);
        freed.params[0].initial = Some(42.0);
        let again = reconvolve(&signal, &irf, &freed).unwrap();
        assert_eq!(again.values[pos].to_bits(), mean.to_bits());
    }

    #[test]
    fn the_rise_adds_the_shift_and_does_not_subtract_the_floor_of_the_response() {
        let (_, irf) = dark_counts();
        let base = rise_x(&irf, 0.0, None).unwrap();
        assert_eq!(
            rise_x(&irf, 0.5, None).unwrap().to_bits(),
            (base + 0.5).to_bits()
        );
        // A floor under the whole response moves neither the peak above it nor
        // the point where 1 % of the height is reached.
        let floor = Series::new(irf.x.clone(), irf.y.iter().map(|y| y + 5.0).collect());
        assert_eq!(rise_x(&floor, 0.0, None).unwrap().to_bits(), base.to_bits());
        // A typed limit replaces it, shift included.
        assert_eq!(rise_x(&irf, 0.5, Some(1.0)), Some(1.0));
        assert_eq!(
            rise_x(&Series::new(vec![0.0, 1.0], vec![2.0, 2.0]), 0.0, None),
            None
        );
    }

    #[test]
    fn the_shift_moves_the_zone_read_even_when_it_is_fitted() {
        let (signal, irf) = dark_counts();
        let mut spec = mode_spec(ReconvBackground::BeforeRise, None);
        spec.shift_initial = 0.5;
        spec.fit_shift = true;
        let r = reconvolve(&signal, &irf, &spec).unwrap();
        let rise = rise_x(&irf, 0.5, None).unwrap();
        let n = signal.x.iter().filter(|x| **x < rise).count();
        assert!(n > 31);
        assert_eq!(r.background_points, n);
    }

    #[test]
    fn a_typed_limit_overrides_the_automatic_rise() {
        let (signal, irf) = dark_counts();
        let r = reconvolve(
            &signal,
            &irf,
            &mode_spec(ReconvBackground::BeforeRise, Some(0.975)),
        )
        .unwrap();
        assert_eq!(r.background_points, 20);
    }

    #[test]
    fn no_point_before_the_rise_gives_a_zero_background_and_a_warning() {
        let (signal, irf) = dark_counts();
        let r = reconvolve(
            &signal,
            &irf,
            &mode_spec(ReconvBackground::BeforeRise, Some(-1.0)),
        )
        .unwrap();
        let pos = r.names.iter().position(|n| n == "bkg").unwrap();
        assert_eq!(r.values[pos].to_bits(), 0.0f64.to_bits());
        assert_eq!(r.background_points, 0);
        assert!(r.warnings.no_point_before_rise);
        // The other modes never raise it.
        let none = reconvolve(
            &signal,
            &irf,
            &mode_spec(ReconvBackground::None, Some(-1.0)),
        )
        .unwrap();
        assert!(!none.warnings.no_point_before_rise);
    }

    #[test]
    fn default_params_fix_the_background_at_zero_and_leave_the_rest_free() {
        let params = ReconvSpec::default_params(2);
        assert_eq!(params.len(), 6);
        assert!(params[0].fixed);
        assert_eq!(params[0].initial, Some(0.0));
        assert!(params[1..].iter().all(|p| *p == ParamSetting::default()));
    }

    /// #645, invariant 12: an old calculation (all-default list, or an empty one
    /// as in the demo) keeps its free background, bit for bit.
    #[test]
    fn an_old_list_keeps_a_free_background() {
        let step = 0.05;
        let irf = irf_series(800, step, 2.0, 0.15);
        let signal = synth(&irf, step, &[(100.0, 1.5)], 3.0);
        let all_default = vec![ParamSetting::default(); 4];
        let a = reconvolve(&signal, &irf, &decay_spec(all_default)).unwrap();
        let b = reconvolve(&signal, &irf, &decay_spec(vec![])).unwrap();
        assert!((bkg_of(&a) - 3.0).abs() < 1e-3, "bkg {}", bkg_of(&a));
        assert!((bkg_of(&b) - 3.0).abs() < 1e-3);
        for (x, y) in a.values.iter().zip(&b.values) {
            assert_eq!(x.to_bits(), y.to_bits());
        }
        // Freed in the table with no start: the same bits as the default list.
        let mut freed = vec![ParamSetting::default(); 4];
        freed[0] = ParamSetting {
            fixed: false,
            initial: None,
            ..ParamSetting::default()
        };
        let c = reconvolve(&signal, &irf, &decay_spec(freed)).unwrap();
        for (x, y) in a.values.iter().zip(&c.values) {
            assert_eq!(x.to_bits(), y.to_bits());
        }
        // Freed with a start of 0: still recovers the background.
        let mut from_zero = ReconvSpec::default_params(1);
        from_zero[0].fixed = false;
        let d = reconvolve(&signal, &irf, &decay_spec(from_zero)).unwrap();
        assert!((bkg_of(&d) - 3.0).abs() < 1e-3, "bkg {}", bkg_of(&d));
    }

    #[test]
    fn a_background_fixed_at_zero_is_exact_and_costs_no_degree_of_freedom() {
        let step = 0.05;
        let irf = irf_series(800, step, 2.0, 0.15);
        let signal = synth(&irf, step, &[(100.0, 1.5)], 0.0);
        let fixed = reconvolve(&signal, &irf, &decay_spec(ReconvSpec::default_params(1))).unwrap();
        let free = reconvolve(&signal, &irf, &decay_spec(vec![])).unwrap();
        let pos = fixed.names.iter().position(|n| n == "bkg").unwrap();
        assert_eq!(fixed.values[pos].to_bits(), 0.0f64.to_bits());
        assert_eq!(fixed.errors[pos], None);
        assert_eq!(fixed.dof, free.dof + 1);
    }

    // ── Response floor (#658) ──────────────────────────────────────────

    /// Triangle response: 0 before x = 2, peak 1 at 2.5, back to 0 at 3.5.
    fn triangle_irf() -> Series {
        let x = grid(200, 0.1);
        let y = x
            .iter()
            .map(|&t| {
                if t < 2.0 || t >= 3.5 {
                    0.0
                } else if t < 2.5 {
                    (t - 2.0) / 0.5
                } else {
                    (3.5 - t) / 1.0
                }
            })
            .collect();
        Series::new(x, y)
    }

    fn lifted(irf: &Series, by: f64) -> Series {
        Series::new(irf.x.clone(), irf.y.iter().map(|y| y + by).collect())
    }

    fn grid_of_irf(irf: &Series) -> Grid {
        Grid {
            start: irf.x[0],
            step: irf.x[1] - irf.x[0],
            n: irf.len(),
            identity: true,
        }
    }

    fn floor_spec(subtract: bool) -> ReconvSpec {
        ReconvSpec {
            background: ReconvBackground::None,
            subtract_response_floor: subtract,
            ..decay_spec(ReconvSpec::default_params(1))
        }
    }

    fn tau_of(r: &Reconvolution) -> f64 {
        r.values[r.names.iter().position(|n| n == "tau1").unwrap()]
    }

    #[test]
    fn the_floor_is_subtracted_before_the_response_is_normalized() {
        let clean = triangle_irf();
        let floored = lifted(&clean, 0.05);
        let (corrected, level, points) = subtract_response_floor(&floored, None).unwrap();
        assert!((level - 0.05).abs() < 1e-15);
        assert_eq!(points, 21);
        let g = grid_of_irf(&clean);
        let a = kernel(&corrected, &g, g.n, 0.0, false).unwrap();
        let b = kernel(&clean, &g, g.n, 0.0, true).unwrap();
        for (a, b) in a.iter().zip(&b) {
            assert!((a - b).abs() < 1e-12, "{a} vs {b}");
        }
        // Normalizing first would not give it back.
        let raw = kernel(&floored, &g, g.n, 0.0, true).unwrap();
        assert!(raw.iter().zip(&b).any(|(a, b)| (a - b).abs() > 1e-4));
    }

    /// Gaussian response on a 5 % floor and the signal it would give without.
    fn floored_gaussian() -> (Series, Series, Series) {
        let step = 0.05;
        let clean = irf_series(800, step, 2.0, 0.15);
        let signal = synth(&clean, step, &[(100.0, 1.5)], 0.0);
        let floored = lifted(&clean, 0.05);
        (signal, clean, floored)
    }

    #[test]
    fn subtracting_the_floor_gives_the_lifetime_of_the_clean_response() {
        let (signal, clean, floored) = floored_gaussian();
        let reference = tau_of(&reconvolve(&signal, &clean, &floor_spec(false)).unwrap());
        let ticked = tau_of(&reconvolve(&signal, &floored, &floor_spec(true)).unwrap());
        let unticked = tau_of(&reconvolve(&signal, &floored, &floor_spec(false)).unwrap());
        assert!((reference - 1.5).abs() < 1e-3, "{reference}");
        assert!((ticked - reference).abs() < 0.02 * reference, "{ticked}");
        assert!((unticked - reference).abs() > 0.1 * reference, "{unticked}");
    }

    #[test]
    fn the_truncation_warning_reads_the_corrected_response() {
        let (signal, _, floored) = floored_gaussian();
        let off = reconvolve(&signal, &floored, &floor_spec(false)).unwrap();
        assert!(off.warnings.irf_truncated);
        let on = reconvolve(&signal, &floored, &floor_spec(true)).unwrap();
        assert!(!on.warnings.irf_truncated);
        assert!(!on.warnings.no_response_point_before_rise);
    }

    #[test]
    fn the_background_before_the_rise_does_not_depend_on_the_response_floor() {
        let (signal, clean, floored) = floored_gaussian();
        let signal = Series::new(signal.x.clone(), signal.y.iter().map(|y| y + 3.0).collect());
        let mut spec = floor_spec(false);
        spec.background = ReconvBackground::BeforeRise;
        let off = reconvolve(&signal, &floored, &spec).unwrap();
        spec.subtract_response_floor = true;
        let on = reconvolve(&signal, &floored, &spec).unwrap();
        let reference = reconvolve(&signal, &clean, &spec).unwrap();
        assert_eq!(on.background_points, off.background_points);
        assert_eq!(on.background_points, reference.background_points);
        assert_eq!(bkg_of(&on).to_bits(), bkg_of(&off).to_bits());
        assert!(on.background_points > 0);
    }

    #[test]
    fn unticked_ignores_the_floor_and_its_limit() {
        let (signal, _, floored) = floored_gaussian();
        let a = reconvolve(&signal, &floored, &floor_spec(false)).unwrap();
        let mut spec = floor_spec(false);
        spec.response_rise_limit = Some(1.0);
        let b = reconvolve(&signal, &floored, &spec).unwrap();
        assert_eq!(a, b);
        assert_eq!((a.response_floor, a.response_floor_points), (0.0, 0));
        assert!(!a.warnings.no_response_point_before_rise);
        let d0 = deconvolve(
            &signal,
            &floored,
            0.0,
            DirectMethod::Wiener { noise: Some(1e-3) },
        )
        .unwrap();
        let d1 = deconvolve_with_floor(
            &signal,
            &floored,
            0.0,
            DirectMethod::Wiener { noise: Some(1e-3) },
            ResponseFloor {
                subtract: false,
                rise_limit: Some(1.0),
            },
        )
        .unwrap();
        assert_eq!(d0, d1);
    }

    /// Deterministic pseudo-random standard normal numbers (Box-Muller on an LCG).
    fn normals(n: usize, seed: u64) -> Vec<f64> {
        let mut state = seed;
        let mut uniform = move || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((state >> 11) as f64 + 0.5) / (1u64 << 53) as f64
        };
        (0..n)
            .map(|_| {
                let (u, v) = (uniform(), uniform());
                libm::sqrt(-2.0 * libm::log(u)) * libm::cos(2.0 * std::f64::consts::PI * v)
            })
            .collect()
    }

    /// Gaussian response (peak 1000, centred at 2.0, σ 0.15) on a floor of 20
    /// counts, with Poisson-like noise: σ = sqrt(counts). Its true foot (1 % of
    /// the height above the floor) lies near t = 1.545.
    fn counted_gaussian(noise: f64) -> Series {
        let step = 0.05;
        let clean = irf_series(800, step, 2.0, 0.15);
        let z = normals(800, 7);
        let y = clean
            .y
            .iter()
            .zip(&z)
            .map(|(g, z)| {
                let counts = 1000.0 * g + 20.0;
                counts + noise * libm::sqrt(counts) * z
            })
            .collect();
        Series::new(clean.x.clone(), y)
    }

    #[test]
    fn a_noisy_floor_does_not_fool_the_rise() {
        let irf = counted_gaussian(1.0);
        let rise = rise_x(&irf, 0.0, None).unwrap();
        assert!((rise - 1.545).abs() < 0.2, "{rise}");
        let (level, points) = response_floor(&irf, None).unwrap();
        assert!(points > 25, "{points}");
        assert!((level - 20.0).abs() < 3.0, "{level}");
    }

    #[test]
    fn a_noise_spike_in_the_floor_does_not_move_the_rise() {
        let quiet = irf_series(800, 0.05, 2.0, 0.15);
        let lift = |spike: bool| {
            let mut y: Vec<f64> = quiet.y.iter().map(|g| 1000.0 * g + 20.0).collect();
            if spike {
                // 15 % of the height above the floor, well before the rise.
                y[5] += 0.15 * 980.0;
            }
            Series::new(quiet.x.clone(), y)
        };
        let with = rise_x(&lift(true), 0.0, None).unwrap();
        let without = rise_x(&lift(false), 0.0, None).unwrap();
        assert_eq!(with.to_bits(), without.to_bits());
        assert!((with - 1.545).abs() < 0.1, "{with}");
        assert_eq!(response_floor(&lift(true), None).unwrap().1, 31);
    }

    #[test]
    fn a_peak_at_the_first_point_leaves_nothing_before_the_rise() {
        let x = grid(100, 0.1);
        let y: Vec<f64> = x.iter().map(|t| 5.0 + libm::exp(-t / 0.3)).collect();
        let irf = Series::new(x.clone(), y);
        assert_eq!(rise_x(&irf, 0.25, None), Some(0.25));
        assert_eq!(response_floor(&irf, None), None);
    }

    #[test]
    fn negatives_are_kept_after_the_floor_except_for_richardson_lucy() {
        let step = 0.05;
        let clean = irf_series(800, step, 2.0, 0.15);
        let noisy = counted_gaussian(1.0);
        let signal = synth(&clean, step, &[(100.0, 1.5)], 0.0);
        let (corrected, ..) = subtract_response_floor(&noisy, None).unwrap();
        assert!(corrected.y.iter().any(|v| *v < 0.0));
        let g = grid_of_irf(&clean);
        let kept = kernel(&corrected, &g, g.n, 0.0, false).unwrap();
        let clipped = kernel(&corrected, &g, g.n, 0.0, true).unwrap();
        assert!(kept.iter().any(|v| *v < 0.0));
        assert!((kept.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        assert!(clipped.iter().all(|v| *v >= 0.0));
        // Clipping the noise of the floor leaves a positive mass before the
        // rise; kept, the noise cancels out there.
        let before: usize = 30;
        let mass = |h: &[f64]| h[..before].iter().sum::<f64>();
        assert!(mass(&kept).abs() < 0.2 * mass(&clipped));
        // The fit takes the unclipped kernel when the floor was subtracted.
        let ticked = tau_of(&reconvolve(&signal, &noisy, &floor_spec(true)).unwrap());
        assert!((ticked - 1.5).abs() < 0.05, "{ticked}");
        // Same corrected response, unticked: its negatives are clipped first.
        let clipped_fit = tau_of(&reconvolve(&signal, &corrected, &floor_spec(false)).unwrap());
        assert!(
            (ticked - clipped_fit).abs() > 0.01,
            "{ticked} {clipped_fit}"
        );
        // Richardson-Lucy never sees a negative kernel: its values stay >= 0.
        let floor = ResponseFloor {
            subtract: true,
            rise_limit: None,
        };
        let m = DirectMethod::RichardsonLucy { iterations: 20 };
        let d = deconvolve_with_floor(&signal, &noisy, 0.0, m, floor).unwrap();
        assert!(d.response_floor_points > 0);
        assert!(d.values.iter().all(|v| v.is_finite() && *v >= 0.0));
    }

    #[test]
    fn a_typed_response_limit_replaces_the_automatic_rise() {
        let floored = lifted(&triangle_irf(), 0.05);
        assert_eq!(response_floor(&floored, None).unwrap().1, 21);
        let (level, points) = response_floor(&floored, Some(1.0)).unwrap();
        assert_eq!(points, 10);
        assert!((level - 0.05).abs() < 1e-15);
        // A limit before the first point leaves nothing to read.
        assert_eq!(response_floor(&floored, Some(-1.0)), None);
    }

    #[test]
    fn a_negative_floor_is_subtracted_too() {
        let clean = triangle_irf();
        let sunk = lifted(&clean, -0.05);
        let (corrected, level, _) = subtract_response_floor(&sunk, None).unwrap();
        assert!((level + 0.05).abs() < 1e-15);
        let g = grid_of_irf(&clean);
        let a = kernel(&corrected, &g, g.n, 0.0, false).unwrap();
        let b = kernel(&clean, &g, g.n, 0.0, true).unwrap();
        for (a, b) in a.iter().zip(&b) {
            assert!((a - b).abs() < 1e-12);
        }
        // Left alone, the clip at 0 would have cut the whole floor.
        let raw = kernel(&sunk, &g, g.n, 0.0, true).unwrap();
        assert!(raw.iter().zip(&b).any(|(a, b)| (a - b).abs() > 1e-4));
    }

    #[test]
    fn a_response_without_point_before_its_rise_is_left_alone_with_a_warning() {
        let step = 0.05;
        let signal = synth(
            &irf_series(400, step, 0.0, 0.15),
            step,
            &[(100.0, 1.5)],
            0.0,
        );
        // Starts at its peak: nothing lies before the rise.
        let x = grid(400, step);
        let y: Vec<f64> = x.iter().map(|t| 0.05 + libm::exp(-t / 0.3)).collect();
        let at_peak = Series::new(x.clone(), y);
        assert_eq!(response_floor(&at_peak, None), None);
        let flat = Series::new(x, vec![0.7; 400]);
        assert_eq!(response_floor(&flat, Some(5.0)), None);
        for irf in [&at_peak, &flat] {
            let on = reconvolve(&signal, irf, &floor_spec(true)).unwrap();
            let off = reconvolve(&signal, irf, &floor_spec(false)).unwrap();
            assert!(on.warnings.no_response_point_before_rise);
            assert!(!off.warnings.no_response_point_before_rise);
            assert_eq!((on.response_floor, on.response_floor_points), (0.0, 0));
            assert_eq!(on.fitted, off.fitted);
            let floor = ResponseFloor {
                subtract: true,
                rise_limit: None,
            };
            let m = DirectMethod::RichardsonLucy { iterations: 5 };
            let d = deconvolve_with_floor(&signal, irf, 0.0, m, floor).unwrap();
            assert!(d.warnings.no_response_point_before_rise);
            assert_eq!(d.values, deconvolve(&signal, irf, 0.0, m).unwrap().values);
        }
    }

    #[test]
    fn the_floor_and_its_points_are_reported() {
        let (signal, _, floored) = floored_gaussian();
        let r = reconvolve(&signal, &floored, &floor_spec(true)).unwrap();
        assert!((r.response_floor - 0.05).abs() < 1e-3);
        assert!(r.response_floor_points > 20);
    }

    #[test]
    fn direct_deconvolution_on_a_floored_response_matches_the_clean_one() {
        let step = 0.1;
        let clean = triangle_irf();
        let signal = synth(&clean, step, &[(100.0, 1.5)], 0.0);
        let floored = lifted(&clean, 0.05);
        let floor = ResponseFloor {
            subtract: true,
            rise_limit: None,
        };
        for method in [
            DirectMethod::RichardsonLucy { iterations: 20 },
            DirectMethod::Wiener { noise: Some(1e-3) },
        ] {
            let want = deconvolve(&signal, &clean, 0.0, method).unwrap();
            let got = deconvolve_with_floor(&signal, &floored, 0.0, method, floor).unwrap();
            let raw = deconvolve(&signal, &floored, 0.0, method).unwrap();
            let scale = want.values.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            let diff = |a: &[f64], b: &[f64]| {
                a.iter()
                    .zip(b)
                    .fold(0.0f64, |m, (a, b)| m.max((a - b).abs()))
                    / scale
            };
            assert!(diff(&got.values, &want.values) < 1e-8, "{method:?}");
            assert!(diff(&raw.values, &want.values) > 1e-3, "{method:?}");
            assert_eq!(got.response_floor_points, 21);
        }
    }
}

#[cfg(test)]
mod x_scaling {
    use super::*;
    use crate::fit::ParamSetting;

    fn p2(v: f64, e: i32) -> f64 {
        libm::scalbn(v, e)
    }

    fn scaled(s: &Series, k: i32) -> Series {
        Series::new(s.x.iter().map(|&v| p2(v, k)).collect(), s.y.clone())
    }

    /// An IRF centred at `c` and a signal made with it (one decay `tau`).
    fn pair(c: f64, tau: f64) -> (Series, Series) {
        let step = 0.05;
        let n = 400;
        let x: Vec<f64> = (0..n).map(|i| i as f64 * step).collect();
        let g = |t: f64, c: f64| libm::exp(-(t - c).powi(2) / (2.0 * 0.15 * 0.15));
        let irf = Series::new(x.clone(), x.iter().map(|t| g(*t, 2.0)).collect());
        let shifted: Vec<f64> = x.iter().map(|t| g(*t, c)).collect();
        let sum: f64 = shifted.iter().sum();
        let h: Vec<f64> = shifted.iter().map(|v| v / sum).collect();
        let u: Vec<f64> = x.iter().map(|t| 60.0 * libm::exp(-t / tau)).collect();
        let d = convolve(&h, &u);
        (irf, Series::new(x, d.iter().map(|v| v + 1.0).collect()))
    }

    fn spec(k: i32) -> ReconvSpec {
        ReconvSpec {
            components: 1,
            params: vec![],
            shift_initial: 0.0,
            fit_shift: false,
            window: Some((p2(3.0, k), p2(19.0, k))),
            background: ReconvBackground::Fitted,
            rise_limit: None,
            subtract_response_floor: false,
            response_rise_limit: None,
        }
    }

    fn close(got: f64, want: f64, tol: f64) -> bool {
        (got - want).abs() <= tol * want.abs()
    }

    #[test]
    fn the_window_and_the_tau_bounds_are_read_in_the_users_units() {
        let (irf, signal) = pair(2.0, 2.5);
        let clean = reconvolve(&signal, &irf, &spec(0)).unwrap();
        for k in [-600, 600] {
            let mut sp = spec(k);
            // A tau between 2 and 3 in user units: the true 2.5 lies inside.
            sp.params = vec![
                ParamSetting::default(),
                ParamSetting::default(),
                ParamSetting {
                    min: Some(p2(2.0, k)),
                    max: Some(p2(3.0, k)),
                    ..Default::default()
                },
            ];
            let r = reconvolve(&scaled(&signal, k), &scaled(&irf, k), &sp)
                .unwrap_or_else(|e| panic!("k={k}: {e:?}"));
            let tau = r.values[2];
            assert!(close(tau, p2(2.5, k), 1e-3), "k={k}: tau {tau:e}");
            assert!(tau >= p2(2.0, k) && tau <= p2(3.0, k));
            // The window kept the same points, the Y parameters did not move.
            assert_eq!(r.points, clean.points, "k={k}");
            assert!(close(r.values[0], clean.values[0], 1e-3));
            assert!(close(r.values[1], clean.values[1], 1e-3));
            // The means of tau are in X, the returned X is the raw one.
            assert!(close(r.tau_amplitude_weighted, p2(2.5, k), 1e-3));
            assert!(close(r.tau_intensity_weighted, p2(2.5, k), 1e-3));
            assert_eq!(r.x[1], p2(0.05, k));
            assert_eq!(r.fitted.len(), signal.len());
        }
    }

    #[test]
    fn the_fitted_shift_is_in_the_users_units() {
        // The signal was made with an IRF shifted by +0.3.
        let (irf, signal) = pair(2.3, 2.0);
        for k in [-600, 600] {
            let mut sp = spec(k);
            sp.window = None;
            sp.fit_shift = true;
            sp.shift_initial = p2(0.1, k);
            let r = reconvolve(&scaled(&signal, k), &scaled(&irf, k), &sp)
                .unwrap_or_else(|e| panic!("k={k}: {e:?}"));
            let shift = *r.values.last().unwrap();
            assert!(close(shift, p2(0.3, k), 2e-2), "k={k}: shift {shift:e}");
        }
    }

    /// #645: a minimum on a kink of the shift is not a stall; a kink with a
    /// descending side still is. Model `1 + |a| + k·a + b·x`: the best offset is
    /// −0.3, out of reach for k = 0.5 (`|a| + k·a ≥ 0`, corner minimum at a = 0,
    /// b = 1.9), within reach for k = 1.5 (descent for a < 0).
    #[test]
    fn a_corner_minimum_of_the_shift_is_not_a_stall() {
        let x: Vec<f64> = (0..5).map(f64::from).collect();
        // Noise orthogonal to 1 and to x, then the offset −0.3.
        let noise = [0.1, -0.2, 0.0, 0.2, -0.1];
        let y: Vec<f64> = x
            .iter()
            .zip(noise)
            .map(|(x, e)| 1.0 + 2.0 * x + e - 0.3)
            .collect();
        let kinked = |k: f64| Term {
            x: &x,
            y: &y,
            sigma: None,
            eval: Box::new(move |p: &[f64], out: &mut [f64]| {
                for (o, xi) in out.iter_mut().zip(0..) {
                    *o = 1.0 + p[0].abs() + k * p[0] + p[1] * f64::from(xi);
                }
            }),
        };
        let slots = vec![Slot::new("shift", 0.0), Slot::new("b", 1.9)];
        let terms = [kinked(0.5)];
        let sol = solve_problem(&slots, &terms, Options::default()).unwrap();
        assert!(
            sol.stalled,
            "the solver reports the corner as a stall: {sol:?}"
        );
        assert!(is_shift_corner_minimum(&slots, &terms, &sol, 0, 1.0));
        // A held shift: never a corner minimum of a free shift.
        let mut held = slots.clone();
        held[0].fixed = true;
        assert!(!is_shift_corner_minimum(&held, &terms, &sol, 0, 1.0));
        // Slope 1.5 on the right, 0.5 descending on the left: not a minimum.
        let descending = [kinked(1.5)];
        assert!(!is_shift_corner_minimum(&slots, &descending, &sol, 0, 1.0));
    }
}
