//! Exact scaling of Y by a power of two (#575, #588).
//!
//! A Y whose largest finite magnitude is above `2^400` or below `2^-400`
//! is divided by `2^e` before a calculation (the sums of squares would
//! overflow to infinity, or underflow into the fixed floors), then the
//! results in Y units are multiplied back. A power of two changes only the
//! exponent of a float, so the scaling is exact.

use crate::deconv::RESCALE_ABOVE_EXPONENT;
use crate::error::AnalysisError;

/// The exponent `e` such that `y · 2^-e` brings the largest finite `|y|` of
/// `ys` into `[1, 2)`, when it is above `2^RESCALE_ABOVE_EXPONENT` (`e > 0`)
/// or below `2^-RESCALE_ABOVE_EXPONENT` (`e < 0`); `None` otherwise (including
/// no finite non-zero value).
pub(crate) fn rescale_exponent_of<'a>(ys: impl IntoIterator<Item = &'a [f64]>) -> Option<i32> {
    let max = ys
        .into_iter()
        .flatten()
        .filter(|v| v.is_finite())
        .fold(0.0_f64, |m, v| m.max(v.abs()));
    if max == 0.0 {
        return None;
    }
    let limit = RESCALE_ABOVE_EXPONENT;
    if max > libm::scalbn(1.0, limit) || max < libm::scalbn(1.0, -limit) {
        Some(libm::ilogb(max))
    } else {
        None
    }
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
/// calculation (the same refusal as #575: the result no longer fits).
pub(crate) fn back(v: f64, e: i32) -> Result<f64, AnalysisError> {
    let r = libm::scalbn(v, e);
    if v.is_finite() && !r.is_finite() {
        Err(AnalysisError::InvalidParameter {
            name: "signal".into(),
        })
    } else {
        Ok(r)
    }
}

/// [`back`] of an optional value (a standard error).
pub(crate) fn back_opt(v: Option<f64>, e: i32) -> Result<Option<f64>, AnalysisError> {
    v.map(|x| back(x, e)).transpose()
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
}
