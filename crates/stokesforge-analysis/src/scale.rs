//! Exact scaling of Y and X by a power of two (#575, #588, #599).
//!
//! A Y whose largest finite magnitude is above `2^400` or below `2^-400`
//! is divided by `2^e` before a calculation (the sums of squares would
//! overflow to infinity, or underflow into the fixed floors), then the
//! results in Y units are multiplied back. A power of two changes only the
//! exponent of a float, so the scaling is exact.
//!
//! The fits (`fit`, `peaks`, reconvolution) scale X the same way, from a
//! much lower threshold, `2^±`[`X_RESCALE_ABOVE_EXPONENT`]: X in about
//! `[2.3e-10, 4.3e9]` is never touched, so its results stay identical to the
//! bit. A parameter that has units of X and Y (`xc`, `fwhm`, `tau`, a slope,
//! a polynomial coefficient `c_n`, an area…) is brought back by ONE
//! `scalbn(v, kx·ex + ky·ey)` ([`rescale_back`]): scaling Y then X separately
//! could overflow in between. A brought-back value that leaves the range of
//! `f64` refuses the fit ([`AnalysisError::FittedValueOutOfRange`]).

use crate::deconv::RESCALE_ABOVE_EXPONENT;
use crate::error::AnalysisError;

/// X is scaled by the fits only when its largest finite magnitude is above
/// `2^32` or below `2^-32` (#599).
pub(crate) const X_RESCALE_ABOVE_EXPONENT: i32 = 32;

/// The exponent `e` such that `v · 2^-e` brings the largest finite `|v|` of
/// `series` into `[1, 2)`, when it is above `2^limit` (`e > 0`) or below
/// `2^-limit` (`e < 0`); `None` otherwise (including no finite non-zero
/// value). The extent of X is never read, only its largest magnitude (the
/// extent can overflow while every X is finite).
pub(crate) fn rescale_exponent_beyond<'a>(
    series: impl IntoIterator<Item = &'a [f64]>,
    limit: i32,
) -> Option<i32> {
    let max = series
        .into_iter()
        .flatten()
        .filter(|v| v.is_finite())
        .fold(0.0_f64, |m, v| m.max(v.abs()));
    if max == 0.0 {
        return None;
    }
    if max > libm::scalbn(1.0, limit) || max < libm::scalbn(1.0, -limit) {
        Some(libm::ilogb(max))
    } else {
        None
    }
}

/// [`rescale_exponent_beyond`] of Y, past `2^RESCALE_ABOVE_EXPONENT`.
pub(crate) fn rescale_exponent_of<'a>(ys: impl IntoIterator<Item = &'a [f64]>) -> Option<i32> {
    rescale_exponent_beyond(ys, RESCALE_ABOVE_EXPONENT)
}

/// [`rescale_exponent_beyond`] of the X of a fit, past
/// `2^`[`X_RESCALE_ABOVE_EXPONENT`].
pub(crate) fn x_rescale_exponent_of<'a>(xs: impl IntoIterator<Item = &'a [f64]>) -> Option<i32> {
    rescale_exponent_beyond(xs, X_RESCALE_ABOVE_EXPONENT)
}

/// [`rescale_exponent_of`] for one series.
pub(crate) fn rescale_exponent(y: &[f64]) -> Option<i32> {
    rescale_exponent_of([y])
}

/// `v · 2^-e`, for every element.
pub(crate) fn scaled_down(v: &[f64], e: i32) -> Vec<f64> {
    v.iter().map(|x| libm::scalbn(*x, -e)).collect()
}

/// Exact power-of-two scaling of the X and Y of a point set (#595): the
/// points are brought to `(x·2^-ex, y·2^-ey)` before a calculation that
/// squares or divides them, and a Y result is multiplied back by `2^ey`.
/// An exponent of 0 (normal range) leaves every number untouched, so the
/// ordinary results stay bit-identical.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PointScaling {
    pub(crate) ex: i32,
    pub(crate) ey: i32,
}

impl PointScaling {
    /// One exponent for the X of `pts`, one for their Y (0 when in range).
    pub(crate) fn of(pts: &[(f64, f64)]) -> Self {
        let xs: Vec<f64> = pts.iter().map(|p| p.0).collect();
        let ys: Vec<f64> = pts.iter().map(|p| p.1).collect();
        PointScaling {
            ex: rescale_exponent(&xs).unwrap_or(0),
            ey: rescale_exponent(&ys).unwrap_or(0),
        }
    }

    /// `x · 2^-ex`.
    pub(crate) fn down_x(self, x: f64) -> f64 {
        libm::scalbn(x, -self.ex)
    }

    /// `y · 2^ey`: a Y result brought back to the original units. A value
    /// too large to be stored becomes infinite, like any other overflow.
    pub(crate) fn up_y(self, y: f64) -> f64 {
        libm::scalbn(y, self.ey)
    }

    /// The points scaled down.
    pub(crate) fn points_down(self, pts: &[(f64, f64)]) -> Vec<(f64, f64)> {
        pts.iter()
            .map(|p| (libm::scalbn(p.0, -self.ex), libm::scalbn(p.1, -self.ey)))
            .collect()
    }
}

/// `v · 2^e`, a finite value that becomes infinite refusing the whole
/// calculation (the result no longer fits). For a value that may
/// legitimately underflow (a fitted curve); a parameter goes through
/// [`rescale_back`].
pub(crate) fn back(v: f64, e: i32) -> Result<f64, AnalysisError> {
    let r = libm::scalbn(v, e);
    if v.is_finite() && !r.is_finite() {
        Err(AnalysisError::FittedValueOutOfRange)
    } else {
        Ok(r)
    }
}

/// A parameter of a fit done on `x · 2^-ex`, `y · 2^-ey` brought back to the
/// user's units: `v · 2^(kx·ex + ky·ey)` in ONE scaling, `kx` and `ky` being
/// the powers of X and Y in the unit of the parameter. A finite value that
/// overflows, or a non-zero value that underflows to 0, refuses the fit
/// ([`AnalysisError::FittedValueOutOfRange`]); a subnormal result is accepted.
pub(crate) fn rescale_back(
    v: f64,
    kx: i32,
    ex: i32,
    ky: i32,
    ey: i32,
) -> Result<f64, AnalysisError> {
    let e = kx.saturating_mul(ex).saturating_add(ky.saturating_mul(ey));
    let r = libm::scalbn(v, e);
    if v.is_finite() && (!r.is_finite() || (v != 0.0 && r == 0.0)) {
        Err(AnalysisError::FittedValueOutOfRange)
    } else {
        Ok(r)
    }
}

/// [`rescale_back`] of an optional value (a standard error).
pub(crate) fn rescale_back_opt(
    v: Option<f64>,
    kx: i32,
    ex: i32,
    ky: i32,
    ey: i32,
) -> Result<Option<f64>, AnalysisError> {
    v.map(|x| rescale_back(x, kx, ex, ky, ey)).transpose()
}

/// A setting given in the user's units, brought to the scaled units: the
/// inverse of [`rescale_back`] (no refusal: an infinite bound stays infinite).
pub(crate) fn rescale_down(v: f64, kx: i32, ex: i32, ky: i32, ey: i32) -> f64 {
    libm::scalbn(
        v,
        -kx.saturating_mul(ex).saturating_add(ky.saturating_mul(ey)),
    )
}

/// A statistic of degree 2 in Y (an unweighted χ²) brought back: `v · 4^e`.
/// Too large to be stored: `NaN` and `true`.
pub(crate) fn back_square(v: f64, e: i32) -> (f64, bool) {
    let r = libm::scalbn(v, 2 * e);
    if v.is_finite() && !r.is_finite() {
        (f64::NAN, true)
    } else {
        (r, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_exponent_comes_from_the_largest_series() {
        let up = libm::scalbn(1.0, RESCALE_ABOVE_EXPONENT);
        let huge = [up.next_up()];
        let small = [1.0, 2.0];
        let tiny = [libm::scalbn(1.0, -500)];
        assert_eq!(rescale_exponent_of([&huge[..], &small[..]]), Some(400));
        assert_eq!(rescale_exponent_of([&small[..], &huge[..]]), Some(400));
        // A tiny curve beside a normal one is not enough to rescale.
        assert_eq!(rescale_exponent_of([&tiny[..], &small[..]]), None);
        assert_eq!(rescale_exponent_of([&tiny[..]]), Some(-500));
    }

    #[test]
    fn scaling_back_refuses_an_overflow_and_empties_a_square_that_overflows() {
        assert_eq!(back(3.0, 2), Ok(12.0));
        assert!(back(f64::NAN, 5).is_ok_and(f64::is_nan));
        assert!(back(1e300, 100).is_err());
        assert_eq!(back_square(1.0, 3), (64.0, false));
        let (v, too_large) = back_square(1e300, 100);
        assert!(v.is_nan() && too_large);
        assert!(back_square(f64::NAN, 3).0.is_nan() && !back_square(f64::NAN, 3).1);
    }

    #[test]
    fn the_rescaling_thresholds_are_two_to_the_400_and_its_inverse() {
        let up = libm::scalbn(1.0, 400);
        let down = libm::scalbn(1.0, -400);
        assert_eq!(rescale_exponent(&[up, 0.5, f64::NAN, f64::INFINITY]), None);
        assert_eq!(rescale_exponent(&[-up]), None);
        assert_eq!(rescale_exponent(&[up.next_up()]), Some(400));
        assert_eq!(rescale_exponent(&[down, 0.0]), None);
        assert_eq!(rescale_exponent(&[down.next_down()]), Some(-401));
        assert_eq!(rescale_exponent(&[0.0, 0.0]), None);
        assert_eq!(rescale_exponent(&[f64::NAN, f64::INFINITY]), None);
        // A subnormal maximum is read with its true exponent.
        assert_eq!(rescale_exponent(&[5e-324]), Some(-1074));
    }

    #[test]
    fn the_x_threshold_is_two_to_the_32_and_its_inverse() {
        let up = libm::scalbn(1.0, 32);
        let down = libm::scalbn(1.0, -32);
        // The threshold itself is inside; one ulp beyond is scaled.
        assert_eq!(x_rescale_exponent_of([&[up, 1.0][..]]), None);
        assert_eq!(x_rescale_exponent_of([&[-up][..]]), None);
        assert_eq!(x_rescale_exponent_of([&[up.next_up()][..]]), Some(32));
        assert_eq!(x_rescale_exponent_of([&[down, 0.0][..]]), None);
        assert_eq!(x_rescale_exponent_of([&[down.next_down()][..]]), Some(-33));
        assert_eq!(
            x_rescale_exponent_of([&[libm::scalbn(1.0, -33)][..]]),
            Some(-33)
        );
        // The ordinary range, 2.3e-10 to 4.3e9, is never scaled.
        assert_eq!(x_rescale_exponent_of([&[1e-9, 4.0e9][..]]), None);
        // The exponent comes from the largest |x| of ALL the series, not from
        // the span (which overflows while every x is finite).
        let big = libm::scalbn(1.0, 1021);
        assert_eq!(
            x_rescale_exponent_of([&[-big, 1.0][..], &[big][..]]),
            Some(1021)
        );
        assert_eq!(
            x_rescale_exponent_of([&[f64::NAN, f64::INFINITY, 0.0][..]]),
            None
        );
    }

    #[test]
    fn a_value_comes_back_by_one_combined_exponent() {
        assert_eq!(rescale_back(3.0, 1, 4, 1, 2), Ok(3.0 * 64.0));
        assert_eq!(
            rescale_back(3.0, -2, 5, 1, 4),
            Ok(3.0 * libm::scalbn(1.0, -6))
        );
        // Y then X separately would overflow in between: 2^1000 · 2^-1000.
        assert_eq!(rescale_back(1.5, -1, 1000, 1, 1000), Ok(1.5));
        assert_eq!(rescale_back(0.0, 3, 900, 1, 900), Ok(0.0));
        assert!(rescale_back(f64::NAN, 1, 5, 0, 0).is_ok_and(f64::is_nan));
        assert_eq!(rescale_back(f64::INFINITY, 1, 5, 0, 0), Ok(f64::INFINITY));
    }

    #[test]
    fn a_value_that_leaves_the_range_is_refused_but_a_subnormal_is_accepted() {
        let out = Err(AnalysisError::FittedValueOutOfRange);
        // Overflow.
        assert_eq!(rescale_back(1.5, 1, 1024, 0, 0), out);
        assert_eq!(rescale_back(-1.5, 0, 0, 1, 1100), out);
        // A non-zero value that underflows to 0.
        assert_eq!(rescale_back(1.5, 1, -1100, 0, 0), out);
        assert_eq!(rescale_back(5e-324, 1, -1, 0, 0), out);
        // A subnormal result is accepted, the largest one included.
        assert_eq!(rescale_back(1.0, 1, -1074, 0, 0), Ok(5e-324));
        assert!(rescale_back(1.5, 1, -1060, 0, 0).is_ok_and(|v| v > 0.0 && v < f64::MIN_POSITIVE));
        assert_eq!(
            rescale_back(1.0, 1, 1023, 0, 0),
            Ok(libm::scalbn(1.0, 1023))
        );
    }

    #[test]
    fn a_setting_goes_down_by_the_inverse_exponent() {
        assert_eq!(rescale_down(8.0, 1, 3, 0, 0), 1.0);
        assert_eq!(rescale_down(8.0, -1, 3, 1, 4), 4.0);
        assert_eq!(rescale_down(f64::INFINITY, 1, 3, 0, 0), f64::INFINITY);
        assert_eq!(
            rescale_down(f64::NEG_INFINITY, 2, 9, 1, 1),
            f64::NEG_INFINITY
        );
    }
}
