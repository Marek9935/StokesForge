//! A cleaned (X, Y) series, and the basic operations shared by the calculations.
//!
//! The data model says "empty", "text" or `NaN` with a `NaN` (the same
//! vocabulary as `stokesforge-import`): a calculation skips those rows and
//! **counts** them; the count appears in the result (#181, §2).

/// A series of finite `(x, y)` points, in the given order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Series {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
}

/// A series and the number of rows dropped to build it.
#[derive(Debug, Clone, PartialEq)]
pub struct Cleaned {
    pub series: Series,
    /// Rows whose X or Y was not a finite number.
    pub skipped: usize,
}

impl Series {
    pub fn new(x: Vec<f64>, y: Vec<f64>) -> Self {
        debug_assert_eq!(x.len(), y.len());
        Self { x, y }
    }

    pub fn len(&self) -> usize {
        self.x.len()
    }

    pub fn is_empty(&self) -> bool {
        self.x.is_empty()
    }

    /// The points whose X is in `[lo, hi]` (bounds included, in either
    /// order).
    pub fn restricted(&self, lo: f64, hi: f64) -> Series {
        let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
        let mut out = Series::default();
        for (&x, &y) in self.x.iter().zip(&self.y) {
            if x >= lo && x <= hi {
                out.x.push(x);
                out.y.push(y);
            }
        }
        out
    }

    /// Copy sorted by increasing X (stable sort).
    pub fn sorted(&self) -> Series {
        let mut idx: Vec<usize> = (0..self.len()).collect();
        idx.sort_by(|&a, &b| self.x[a].total_cmp(&self.x[b]));
        Series {
            x: idx.iter().map(|&i| self.x[i]).collect(),
            y: idx.iter().map(|&i| self.y[i]).collect(),
        }
    }

    /// `true` if X is non-decreasing.
    pub fn is_ascending(&self) -> bool {
        self.x.windows(2).all(|w| w[0] <= w[1])
    }
}

/// Pairs `x` and `y` row by row and drops the rows where either one is not
/// finite. Only the common length is read: a column longer than the other
/// does not produce dropped rows.
pub fn clean(x: &[f64], y: &[f64]) -> Cleaned {
    let n = x.len().min(y.len());
    let mut series = Series::default();
    let mut skipped = 0;
    for i in 0..n {
        if x[i].is_finite() && y[i].is_finite() {
            series.x.push(x[i]);
            series.y.push(y[i]);
        } else {
            skipped += 1;
        }
    }
    Cleaned { series, skipped }
}

/// Linear interpolation of `(xs, ys)` (increasing X) at `at`. `None` outside
/// the domain `[xs.first, xs.last]`, or if the series is empty.
pub fn interpolate(xs: &[f64], ys: &[f64], at: f64) -> Option<f64> {
    let n = xs.len().min(ys.len());
    if n == 0 || !at.is_finite() {
        return None;
    }
    if n == 1 {
        return (at == xs[0]).then_some(ys[0]);
    }
    if at < xs[0] || at > xs[n - 1] {
        return None;
    }
    // First index whose X >= at.
    let hi = xs[..n].partition_point(|&v| v < at);
    // On a stored X (the first of an equal block) return the stored Y itself:
    // `y0 + (y1 - y0) * 1` is not `y1` when the difference rounds (#427).
    if xs[hi] == at {
        return Some(ys[hi]);
    }
    if hi == 0 {
        return Some(ys[0]);
    }
    // Here `x0 < at < x1`, so `x1 > x0`.
    let (x0, x1) = (xs[hi - 1], xs[hi]);
    let (y0, y1) = (ys[hi - 1], ys[hi]);
    Some(lerp(x0, x1, y0, y1, at))
}

/// The line through `(x0, y0)` and `(x1, y1)` at `at` (`x0 < x1`), shared by
/// `interpolate` and the anchor baselines (#585). The fast path is the plain
/// expression, bit for bit. It falls back to a divide-first form when
/// `x1 - x0`, the result or the product overflows, or when the product
/// underflows and loses its value. A point or `at` that is not finite keeps
/// the plain result. Inside `[x0, x1]` the result stays within `[y0, y1]`;
/// outside (extrapolation) it is neither clamped nor bounded.
pub(crate) fn lerp(x0: f64, x1: f64, y0: f64, y1: f64, at: f64) -> f64 {
    let dx = x1 - x0;
    let p = (y1 - y0) * (at - x0);
    let r = y0 + p / dx;
    let lost = p.abs() < f64::MIN_POSITIVE && y1 != y0 && at != x0;
    if dx.is_finite() && r.is_finite() && !lost {
        return r;
    }
    if [x0, x1, y0, y1, at].iter().all(|v| v.is_finite()) {
        return lerp_divide_first(x0, x1, y0, y1, at);
    }
    r
}

/// Divide first: the fraction `t` is a ratio, so nothing overflows or
/// underflows on the way. Halving (exact except near the subnormals) is done
/// only on the branches that need it.
fn lerp_divide_first(x0: f64, x1: f64, y0: f64, y1: f64, at: f64) -> f64 {
    let dx = x1 - x0;
    let mut t = if dx.is_finite() {
        (at - x0) / dx
    } else {
        (at / 2.0 - x0 / 2.0) / (x1 / 2.0 - x0 / 2.0)
    };
    let inside = x0 <= at && at <= x1;
    if inside {
        t = t.clamp(0.0, 1.0);
    }
    let dy = y1 - y0;
    let res = if dy.is_finite() {
        y0 + t * dy
    } else {
        2.0 * (y0 / 2.0 + t * (y1 / 2.0 - y0 / 2.0))
    };
    if inside {
        res.max(y0.min(y1)).min(y0.max(y1))
    } else {
        res
    }
}

/// Mean of the `count` Y values closest (in X) to `x0`: the "local mean"
/// anchor of points placed with the mouse. `count` is at least 1.
pub fn local_mean(series: &Series, x0: f64, count: usize) -> Option<f64> {
    if series.is_empty() {
        return None;
    }
    let count = count.clamp(1, series.len());
    let mut idx: Vec<usize> = (0..series.len()).collect();
    idx.sort_by(|&a, &b| {
        (series.x[a] - x0)
            .abs()
            .total_cmp(&(series.x[b] - x0).abs())
    });
    let sum: f64 = idx[..count].iter().map(|&i| series.y[i]).sum();
    Some(sum / count as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_drops_and_counts_non_finite_rows() {
        let x = [1.0, f64::NAN, 3.0, 4.0, 5.0];
        let y = [10.0, 20.0, f64::INFINITY, 40.0, 50.0];
        let c = clean(&x, &y);
        assert_eq!(c.series.x, vec![1.0, 4.0, 5.0]);
        assert_eq!(c.series.y, vec![10.0, 40.0, 50.0]);
        assert_eq!(c.skipped, 2);
    }

    #[test]
    fn clean_does_not_count_the_tail_of_a_longer_column() {
        let c = clean(&[1.0, 2.0, 3.0], &[1.0, 2.0]);
        assert_eq!(c.series.len(), 2);
        assert_eq!(c.skipped, 0);
    }

    fn pow2(e: i32) -> f64 {
        let mut v = 1.0_f64;
        let step = if e >= 0 { 2.0 } else { 0.5 };
        for _ in 0..e.abs() {
            v *= step;
        }
        v
    }

    #[test]
    fn interpolate_survives_an_overflowing_x_difference() {
        let (xs, ys) = ([-1e308, 1e308], [0.0, 2.0]);
        let v = interpolate(&xs, &ys, -0.5e308).unwrap();
        assert!((v - 0.5).abs() <= 0.5 * 1e-15, "{v}");
        assert_eq!(interpolate(&xs, &ys, 0.0), Some(1.0));
    }

    #[test]
    fn interpolate_is_exact_on_powers_of_two_when_x_overflows() {
        let (xs, ys) = ([-pow2(1023), pow2(1023)], [0.0, 2.0]);
        assert_eq!(interpolate(&xs, &ys, -pow2(1022)), Some(0.5));
        // Halving Y would lose a bit on subnormals: 0.25 * 5 eps = 1 eps.
        let eps = f64::from_bits(1);
        let ys = [0.0, 5.0 * eps];
        assert_eq!(interpolate(&xs, &ys, -pow2(1022)), Some(eps));
    }

    #[test]
    fn interpolate_survives_an_overflowing_y_difference() {
        assert_eq!(interpolate(&[0.0, 1.0], &[-1e308, 1e308], 0.5), Some(0.0));
    }

    #[test]
    fn interpolate_survives_an_overflowing_product() {
        let v = interpolate(&[0.0, 1e300], &[0.0, 1e300], 0.5e300).unwrap();
        assert!((v - 0.5e300).abs() <= 0.5e300 * 1e-15, "{v}");
    }

    #[test]
    fn interpolate_across_the_whole_range_stays_finite_bounded_and_monotone() {
        let xs = [-f64::MAX, f64::MAX];
        for ys in [[-f64::MAX, f64::MAX], [f64::MAX, -f64::MAX]] {
            let mut prev: Option<f64> = None;
            for k in 1..100 {
                let at = (k as f64 / 50.0 - 1.0) * f64::MAX;
                let v = interpolate(&xs, &ys, at).unwrap();
                assert!(v.is_finite() && v.abs() <= f64::MAX, "{at}: {v}");
                if let Some(p) = prev {
                    if ys[0] < ys[1] {
                        assert!(v >= p, "{p} then {v}");
                    } else {
                        assert!(v <= p, "{p} then {v}");
                    }
                }
                prev = Some(v);
            }
        }
    }

    #[test]
    fn interpolate_next_to_the_last_x_never_leaves_the_y_range() {
        // `t` rounds to 1 and `y0 + 1 * (y1 - y0)` rounds above the last Y.
        let at = 1e308_f64.next_down();
        let (y0, y1) = (-0.005507562651072507, 0.0008610088608533248);
        let v = interpolate(&[-1e308, 1e308], &[y0, y1], at).unwrap();
        assert!(v <= y1, "{v} above {y1}");
    }

    #[test]
    fn interpolate_keeps_a_product_that_underflows() {
        let v = interpolate(&[0.0, 1e-200], &[0.0, 1e-200], 0.5e-200).unwrap();
        assert!((v - 0.5e-200).abs() <= 0.5e-200 * 1e-15, "{v}");
    }

    #[test]
    fn interpolate_is_exact_when_the_product_is_subnormal() {
        // The product is 1e-320, subnormal: dividing it loses ~4 digits.
        let v = interpolate(&[0.0, 2e-160], &[0.0, 1e-160], 1e-160).unwrap();
        assert!((v - 0.5e-160).abs() <= 0.5e-160 * 1e-15, "{v}");
    }

    #[test]
    fn interpolate_with_a_non_finite_y_is_not_repaired() {
        for ys in [[f64::NAN, 1.0], [f64::INFINITY, 1.0]] {
            let v = interpolate(&[0.0, 1.0], &ys, 0.5).unwrap();
            assert!(!v.is_finite(), "{ys:?} gave {v}");
        }
    }

    #[test]
    fn interpolate_returns_the_stored_value_on_a_grid_point() {
        // y0 + (y1 - y0) * 1 would give 0 here (#427).
        assert_eq!(interpolate(&[0.0, 1.0], &[1e20, 1.0], 1.0), Some(1.0));
        assert_eq!(
            interpolate(&[0.0, 1.0, 2.0], &[1e20, 1.0, 5.0], 1.0),
            Some(1.0)
        );
    }

    #[test]
    fn interpolate_on_equal_x_returns_the_first_of_the_block() {
        let (x, y) = ([0.0, 1.0, 1.0, 2.0], [0.0, 3.0, 6.0, 9.0]);
        assert_eq!(interpolate(&x, &y, 1.0), Some(3.0));
    }

    #[test]
    fn interpolate_is_exact_on_a_flat_segment() {
        for k in 0..=100 {
            let at = f64::from(k) / 100.0;
            assert_eq!(
                interpolate(&[0.0, 1.0], &[0.1, 0.1], at),
                Some(0.1),
                "k={k}"
            );
        }
    }

    #[test]
    fn restricted_accepts_reversed_bounds() {
        let s = Series::new(vec![1.0, 2.0, 3.0, 4.0], vec![0.0; 4]);
        assert_eq!(s.restricted(3.0, 2.0).x, vec![2.0, 3.0]);
    }

    #[test]
    fn sorted_range_by_increasing_x() {
        let s = Series::new(vec![3.0, 1.0, 2.0], vec![30.0, 10.0, 20.0]).sorted();
        assert_eq!(s.x, vec![1.0, 2.0, 3.0]);
        assert_eq!(s.y, vec![10.0, 20.0, 30.0]);
        assert!(s.is_ascending());
    }

    #[test]
    fn interpolate_is_linear_and_refuses_extrapolation() {
        let xs = [0.0, 1.0, 3.0];
        let ys = [0.0, 10.0, 30.0];
        assert_eq!(interpolate(&xs, &ys, 0.5), Some(5.0));
        assert_eq!(interpolate(&xs, &ys, 2.0), Some(20.0));
        assert_eq!(interpolate(&xs, &ys, 3.0), Some(30.0));
        assert_eq!(interpolate(&xs, &ys, 3.1), None);
        assert_eq!(interpolate(&xs, &ys, -0.1), None);
        assert_eq!(interpolate(&[], &[], 0.0), None);
    }

    #[test]
    fn local_mean_averages_the_neighbours_in_x() {
        let s = Series::new(
            vec![0.0, 1.0, 2.0, 3.0, 10.0],
            vec![1.0, 2.0, 3.0, 4.0, 100.0],
        );
        assert_eq!(local_mean(&s, 1.0, 1), Some(2.0));
        assert_eq!(local_mean(&s, 1.0, 3), Some(2.0));
        // More neighbours than points: all of them.
        assert_eq!(local_mean(&s, 1.0, 99), Some(22.0));
    }
}
