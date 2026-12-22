//! The margins of the automatic framing (#529).
//!
//! An axis whose range is computed from the data leaves an empty band on each
//! side of the plot area, expressed in percent of the data extent. The values
//! are a user preference (`stokesforge-app-state`), never part of the graph
//! description: a new graph writes the range they give once, and does not
//! follow them afterwards. `Bottom` and `Top` name the edges of the frame, so
//! on an inverted axis `bottom` applies to the high bound.

/// Empty space left by the automatic framing, in percent of the data extent,
/// per edge of the plot area (`1.0` = 1 %).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoMargins {
    /// Left edge of the frame (horizontal axis).
    pub left: f64,
    /// Right edge of the frame (horizontal axis).
    pub right: f64,
    /// Bottom edge of the frame (vertical axes).
    pub bottom: f64,
    /// Top edge of the frame (vertical axes).
    pub top: f64,
}

impl Default for AutoMargins {
    /// Data edge to edge horizontally, 1 % below and 5 % above (#529).
    fn default() -> Self {
        Self {
            left: 0.0,
            right: 0.0,
            bottom: 1.0,
            top: 5.0,
        }
    }
}

/// Which pair of margins an axis takes: its own direction on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisRole {
    /// The bottom (and top) axis: `left` and `right` margins.
    Horizontal,
    /// The left and right axes: `bottom` and `top` margins.
    Vertical,
}

impl AutoMargins {
    /// Margins of an axis, in percent: `(low, high)` of the **data**, once
    /// the direction is known. `Bottom` and `Top` (`Left` and `Right`) are
    /// edges of the frame, so on an inverted axis the first edge is the high
    /// bound. Negative or non-finite values count as 0.
    fn along(self, role: AxisRole, inverted: bool) -> (f64, f64) {
        let (first, second) = match role {
            AxisRole::Horizontal => (self.left, self.right),
            AxisRole::Vertical => (self.bottom, self.top),
        };
        let clean = |percent: f64| {
            if percent.is_finite() {
                percent.max(0.0)
            } else {
                0.0
            }
        };
        let (first, second) = (clean(first), clean(second));
        if inverted {
            (second, first)
        } else {
            (first, second)
        }
    }
}

/// The automatic framing of an axis, in the transformed space and in
/// increasing direction: the one rule of the graph (`pipeline::padded`) and
/// of the analysis preview (`interact::fit_range`), #269.
///
/// `data` is the extent of the data (`None`: `(0, 1)`). `baseline` is the
/// transformed zero of a bar series: it is part of the extent, and a bound
/// that lands on it takes **no** margin (the bars sit on the frame). A
/// logarithmic axis snaps to whole decades and ignores the margins; a
/// constant extent widens by 5 % of its value (1 at zero) on each side;
/// a margin that would overflow leaves the bound where it is.
pub fn auto_frame(
    scale: impl Into<stokesforge_plot::AxisTransform>,
    role: AxisRole,
    margins: AutoMargins,
    inverted: bool,
    data: Option<(f64, f64)>,
    baseline: Option<f64>,
) -> (f64, f64) {
    let transform = scale.into();
    let scale = transform.scale;
    // With nothing, or a single value, in its domain, a fraction or reciprocal
    // axis takes its usual range around it instead of a fraction of nothing
    // (#684).
    if data.is_none_or(|(min, max)| min == max) {
        if let Some(framed) = sparse_frame(transform, data.map(|(min, _)| min)) {
            return framed;
        }
    }
    let Some((mut min, mut max)) = data else {
        return (0.0, 1.0);
    };
    if let Some(baseline) = baseline {
        min = min.min(baseline);
        max = max.max(baseline);
    }
    if scale.is_logarithmic() {
        return crate::scale::snap_to_decades((min, max));
    }
    if min == max {
        let pad = if min == 0.0 { 1.0 } else { min.abs() * 0.05 };
        return in_domain(scale, (min, max), (min - pad, max + pad));
    }
    let (low, high) = margins.along(role, inverted);
    let low = if baseline == Some(min) { 0.0 } else { low };
    let high = if baseline == Some(max) { 0.0 } else { high };
    let span = max - min;
    if !span.is_finite() {
        return (min, max);
    }
    let framed = (min - span * low / 100.0, max + span * high / 100.0);
    if framed.0.is_finite() && framed.1.is_finite() {
        in_domain(scale, (min, max), framed)
    } else {
        (min, max)
    }
}

/// The usual range of a scale that has almost no data to frame (#684), in the
/// transformed space; `value` is the transformed single value, `None` for no
/// data at all.
///
/// - Probability, Probit, Logit: 1 % to 99 % (0.01 to 0.99), widened to hold a
///   value in the tails.
/// - Reciprocal, Offset Reciprocal: half to double the value, on its side of
///   the pole; with no data, 1 to 10 (`x + offset` for the offset form).
///
/// `None` for the other scales: the logarithmic ones already snap to the whole
/// power holding the value (1 to the base with none), the linear ones keep
/// their margins.
fn sparse_frame(
    transform: stokesforge_plot::AxisTransform,
    value: Option<f64>,
) -> Option<(f64, f64)> {
    use crate::scale::{forward, inverse};
    use stokesforge_plot::AxisScale;
    let scale = transform.scale;
    match scale {
        AxisScale::Probability | AxisScale::Probit | AxisScale::Logit => {
            let (mut low, mut high) = (0.01, 0.99);
            if let Some(p) = value
                .map(|t| inverse(transform, t))
                .filter(|p| p.is_finite())
            {
                low = f64::min(low, p / 2.0);
                high = f64::max(high, p + (1.0 - p) / 2.0);
            }
            let (low, high) = (forward(transform, low)?, forward(transform, high)?);
            Some(crate::scale::confine(
                scale,
                (low, high),
                (low, high),
                false,
            ))
        }
        AxisScale::Reciprocal | AxisScale::OffsetReciprocal => {
            let offset = if scale == AxisScale::OffsetReciprocal {
                transform.offset
            } else {
                0.0
            };
            let u = match value {
                Some(t) => -1.0 / t,
                None => 1.0,
            };
            let (a, b) = if value.is_some() {
                (u / 2.0, u * 2.0)
            } else {
                (1.0, 10.0)
            };
            let (a, b) = (
                forward(transform, a - offset)?,
                forward(transform, b - offset)?,
            );
            Some((a.min(b), a.max(b)))
        }
        _ => None,
    }
}

/// A framing that stays where its scale can place it (#656), given the extent
/// of the data it frames. On a reciprocal axis a margin must not carry the
/// edge across the pole (`t = 0`): the edge then takes half the distance of the
/// data to the pole (the axis reaches twice the extreme value). A fraction
/// axis never frames 0 or 1: its transformed bounds are capped
/// ([`crate::scale::confine`]), so the framed fractions stay strictly inside.
fn in_domain(
    scale: stokesforge_plot::AxisScale,
    data: (f64, f64),
    framed: (f64, f64),
) -> (f64, f64) {
    let mut framed = framed;
    if scale.is_one_sided() {
        if data.1 < 0.0 && framed.1 >= 0.0 {
            framed.1 = data.1 / 2.0;
        }
        if data.0 > 0.0 && framed.0 <= 0.0 {
            framed.0 = data.0 / 2.0;
        }
    }
    crate::scale::confine(scale, data, framed, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_plot::AxisScale::{Linear, Log};

    fn frame(role: AxisRole, inverted: bool, data: (f64, f64)) -> (f64, f64) {
        auto_frame(
            Linear,
            role,
            AutoMargins::default(),
            inverted,
            Some(data),
            None,
        )
    }

    fn close(actual: (f64, f64), expected: (f64, f64)) {
        assert!(
            (actual.0 - expected.0).abs() < 1e-9 && (actual.1 - expected.1).abs() < 1e-9,
            "{actual:?} != {expected:?}"
        );
    }

    #[test]
    fn the_horizontal_axis_runs_edge_to_edge_by_default() {
        close(frame(AxisRole::Horizontal, false, (0.0, 2.0)), (0.0, 2.0));
    }

    #[test]
    fn a_vertical_axis_leaves_one_percent_below_and_five_above() {
        close(frame(AxisRole::Vertical, false, (10.0, 30.0)), (9.8, 31.0));
    }

    #[test]
    fn bottom_is_the_bottom_of_the_frame_on_an_inverted_axis() {
        close(frame(AxisRole::Vertical, true, (10.0, 30.0)), (9.0, 30.2));
    }

    #[test]
    fn a_bar_baseline_takes_no_margin_and_a_log_axis_ignores_them() {
        let bars = auto_frame(
            Linear,
            AxisRole::Vertical,
            AutoMargins::default(),
            false,
            Some((3.0, 7.0)),
            Some(0.0),
        );
        close(bars, (0.0, 7.0 + 7.0 * 0.05));
        let log = auto_frame(
            Log,
            AxisRole::Vertical,
            AutoMargins::default(),
            false,
            Some((0.0, 3.0)),
            None,
        );
        assert_eq!(log, crate::scale::snap_to_decades((0.0, 3.0)));
    }

    #[test]
    fn extreme_data_never_gives_a_non_finite_bound() {
        let (low, high) = frame(AxisRole::Vertical, false, (-f64::MAX, f64::MAX));
        assert!(low.is_finite() && high.is_finite());
    }

    /// #684: one value (or none) in a fraction scale's domain frames the usual
    /// 1 %..99 % range, in data values. Witness: the former 5 % pad around the
    /// transformed value.
    #[test]
    fn a_fraction_axis_with_one_or_no_value_frames_one_to_ninety_nine_percent() {
        use crate::scale::{forward, inverse};
        use stokesforge_plot::AxisScale::{Logit, Probability, Probit};
        for scale in [Probability, Probit, Logit] {
            for data in [None, Some(forward(scale, 0.5).unwrap())] {
                let data = data.map(|t| (t, t));
                let (low, high) = auto_frame(
                    scale,
                    AxisRole::Horizontal,
                    AutoMargins::default(),
                    false,
                    data,
                    None,
                );
                assert!((inverse(scale, low) - 0.01).abs() < 1e-9, "{scale:?} {low}");
                assert!(
                    (inverse(scale, high) - 0.99).abs() < 1e-9,
                    "{scale:?} {high}"
                );
            }
        }
    }

    /// #684: a logarithmic axis with one value frames the power holding it,
    /// with none 1 to the base. Witness: a margin around the value.
    #[test]
    fn a_log_axis_with_one_or_no_value_frames_the_power_holding_it() {
        use crate::scale::inverse;
        let frame = |scale, data| {
            let (low, high) = auto_frame(
                scale,
                AxisRole::Horizontal,
                AutoMargins::default(),
                false,
                data,
                None,
            );
            (inverse(scale, low), inverse(scale, high))
        };
        let t = 300f64.log10();
        let (low, high) = frame(Log, Some((t, t)));
        assert!((low - 100.0).abs() < 1e-6 && (high - 1000.0).abs() < 1e-6);
        let (low, high) = frame(Log, None);
        assert!((low - 1.0).abs() < 1e-9 && (high - 10.0).abs() < 1e-9);
        let (low, high) = frame(stokesforge_plot::AxisScale::Log2, None);
        assert!((low - 1.0).abs() < 1e-9 && (high - 2.0).abs() < 1e-9);
        let t = 5f64.ln();
        let (low, high) = frame(stokesforge_plot::AxisScale::Ln, Some((t, t)));
        assert!(low <= 5.0 && 5.0 <= high, "{low}..{high}");
    }

    /// #684: a reciprocal axis with one value frames half to double it, with
    /// none 1 to 10. Witness: the former 5 % pad.
    #[test]
    fn a_reciprocal_axis_with_one_or_no_value_frames_half_to_double() {
        use crate::scale::{forward, inverse};
        use stokesforge_plot::AxisScale::Reciprocal;
        let frame = |data| {
            let (a, b) = auto_frame(
                Reciprocal,
                AxisRole::Horizontal,
                AutoMargins::default(),
                false,
                data,
                None,
            );
            let (a, b) = (inverse(Reciprocal, a), inverse(Reciprocal, b));
            (a.min(b), a.max(b))
        };
        let t = forward(Reciprocal, 4.0).unwrap();
        let (low, high) = frame(Some((t, t)));
        assert!(
            (low - 2.0).abs() < 1e-9 && (high - 8.0).abs() < 1e-9,
            "{low}..{high}"
        );
        let (low, high) = frame(None);
        assert!(
            (low - 1.0).abs() < 1e-9 && (high - 10.0).abs() < 1e-9,
            "{low}..{high}"
        );
    }
}
