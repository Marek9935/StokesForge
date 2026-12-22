//! Axis scales — task R5.2, "logarithmic" half.
//!
//! # The decision: transform the data, not the coordinate type
//!
//! Plotters can make a logarithmic axis by itself
//! ([`plotters::coord::combinators::LogRange`]), and that is **not** what is
//! done here. The reason lies in the work package's single pipeline
//! (`architecture-choisie.md` §8): `LogRange` changes the *type* of the
//! coordinate, hence the type of the `ChartContext`. With two axes, two
//! scales, and a secondary axis that has its own, the function that draws a
//! panel would have to exist in **eight** monomorphizations — or be cut into
//! eight branches each of which would redraw the same thing. This is exactly
//! the divergence the single pipeline exists to prevent, and it would come
//! in through the door of the type system.
//!
//! Here, a single coordinate type — linear `f64` — and the scale is applied
//! **to the values**: the plot area reasons in log₁₀, and only two places
//! know there is a scale, the input ([`forward`]) and the labeling
//! ([`format_tick`]). The price paid is real and fits in one line: the ticks
//! are **powers** (every whole exponent, or every n-th one) when the
//! interval holds three of them or more, and round **data values** (2, 5, 10,
//! 2.2…) below that ([`ticks_as_data`], #680), not the logarithmic minor ticks
//! that `LogRange` can place — those are drawn by the pipeline
//! ([`minor_key_points`], #344). No other piece of the rendering — series, bars, legend, secondary axis — has
//! to know which of the two scales is in force.
//!
//! # Unrepresentable values disappear, and it is said
//!
//! On a logarithmic scale, zero and negatives have no image. They are
//! **removed** from the plot, as `NaN`s already are (the base's missing
//! value). What matters is that it is done in the same place for both
//! backends, and that the framing ignores them: an entirely negative series
//! on a log axis draws nothing rather than making the figure fail.

use stokesforge_core::number_format::format_tick as format_linear_tick;
use stokesforge_plot::{AxisDerivation, AxisScale, AxisSpec, AxisTransform, TickNotation};

/// Image of a value in the space where the plot area works.
///
/// `None` when the value has no image: non-finite, or outside the domain of the
/// scale (zero/negative on a logarithmic scale, the pole of a reciprocal one,
/// a fraction that is not strictly between 0 and 1). Every scale is
/// **increasing** (the reciprocal ones work on -1/x, not 1/x): "From" stays on
/// the left or bottom whatever the scale, and `explicit_range` reads `low < high`
/// in the transformed space the same way as in the data space.
pub fn forward(scale: impl Into<AxisTransform>, value: f64) -> Option<f64> {
    let transform = scale.into();
    // The domain of the scale (`ScaleDomain`) decides what has an image; the
    // arms below only compute it. Ln and Log2 are Log10 with another unit on
    // the transformed axis: the same screen positions (#656).
    if !transform.accepts(value) {
        return None;
    }
    let t = match transform.scale {
        AxisScale::Linear => value,
        AxisScale::Log => value.log10(),
        AxisScale::Ln => value.ln(),
        AxisScale::Log2 => value.log2(),
        AxisScale::Reciprocal => -1.0 / value,
        AxisScale::OffsetReciprocal => -1.0 / (value + transform.offset),
        AxisScale::Probability | AxisScale::Probit => normal_quantile(value),
        AxisScale::Logit => value.ln() - (-value).ln_1p(),
    };
    t.is_finite().then_some(t)
}

/// Back to the data space. Inverse of [`forward`] where the latter is
/// defined. At the pole of a reciprocal scale (`t` = 0) there is no value:
/// the result is not finite, and every caller keeps `t` away from it.
pub fn inverse(scale: impl Into<AxisTransform>, t: f64) -> f64 {
    let transform = scale.into();
    match transform.scale {
        AxisScale::Linear => t,
        AxisScale::Log => 10f64.powf(t),
        AxisScale::Ln => t.exp(),
        AxisScale::Log2 => 2f64.powf(t),
        AxisScale::Reciprocal => -1.0 / t,
        AxisScale::OffsetReciprocal => -1.0 / t - transform.offset,
        AxisScale::Probability | AxisScale::Probit => normal_cdf(t),
        AxisScale::Logit => 1.0 / (1.0 + (-t).exp()),
    }
}

/// The normal quantile Φ⁻¹(p), for `0 < p < 1`: Wichura's algorithm AS241
/// (PPND16), accurate to about 1e-16 on the whole interval.
fn normal_quantile(p: f64) -> f64 {
    let q = p - 0.5;
    if q.abs() <= 0.425 {
        let r = 0.180625 - q * q;
        return q * poly(
            r,
            &[
                3.387_132_872_796_366_5,
                1.331_416_678_917_843_8e2,
                1.971_590_950_306_551_3e3,
                1.373_169_376_550_946_2e4,
                4.592_195_393_154_987e4,
                6.726_577_092_700_87e4,
                3.343_057_558_358_813e4,
                2.509_080_928_730_122_7e3,
            ],
        ) / poly(
            r,
            &[
                1.0,
                4.231_333_070_160_091e1,
                6.871_870_074_920_579e2,
                5.394_196_021_424_751e3,
                2.121_379_430_158_659_7e4,
                3.930_789_580_009_271e4,
                2.872_908_573_572_194_3e4,
                5.226_495_278_852_854e3,
            ],
        );
    }
    let tail = if q < 0.0 { p } else { 1.0 - p };
    let r = (-tail.ln()).sqrt();
    let value = if r <= 5.0 {
        let r = r - 1.6;
        poly(
            r,
            &[
                1.423_437_110_749_683_5,
                4.630_337_846_156_546,
                5.769_497_221_460_691,
                3.647_848_324_763_204_5,
                1.270_458_252_452_368_4,
                2.417_807_251_774_506e-1,
                2.272_384_498_926_918_4e-2,
                7.745_450_142_783_414e-4,
            ],
        ) / poly(
            r,
            &[
                1.0,
                2.053_191_626_637_759,
                1.676_384_830_183_803_8,
                6.897_673_349_851e-1,
                1.481_039_764_274_800_8e-1,
                1.519_866_656_361_645_7e-2,
                5.475_938_084_995_345e-4,
                1.050_750_071_644_416_9e-9,
            ],
        )
    } else {
        let r = r - 5.0;
        poly(
            r,
            &[
                6.657_904_643_501_103,
                5.463_784_911_164_114,
                1.784_826_539_917_291_3,
                2.965_605_718_285_048_7e-1,
                2.653_218_952_657_612_4e-2,
                1.242_660_947_388_078_4e-3,
                2.711_555_568_743_487_6e-5,
                2.010_334_399_292_288_1e-7,
            ],
        ) / poly(
            r,
            &[
                1.0,
                5.998_322_065_558_88e-1,
                1.369_298_809_227_358e-1,
                1.487_536_129_085_061_5e-2,
                7.868_691_311_456_133e-4,
                1.846_318_317_510_054_7e-5,
                1.421_511_758_316_446e-7,
                2.044_263_103_389_939_7e-15,
            ],
        )
    };
    if q < 0.0 {
        -value
    } else {
        value
    }
}

/// `c[0] + c[1] r + c[2] r² …`, by Horner's rule.
fn poly(r: f64, coefficients: &[f64]) -> f64 {
    coefficients.iter().rev().fold(0.0, |sum, &c| sum * r + c)
}

/// The normal distribution function Φ(t): the inverse of [`normal_quantile`].
fn normal_cdf(t: f64) -> f64 {
    let x = t / std::f64::consts::SQRT_2;
    if x >= 0.0 {
        1.0 - 0.5 * erfc_positive(x)
    } else {
        0.5 * erfc_positive(-x)
    }
}

/// erfc(x) for `x >= 0`: the positive-term series of erf below 3, the
/// continued fraction beyond (where erfc is tiny and a difference to 1 would
/// lose every digit).
fn erfc_positive(x: f64) -> f64 {
    if x < 3.0 {
        // erf(x) = 2/sqrt(pi) e^(-x²) Σ 2ⁿ x^(2n+1) / (1·3·5…(2n+1))
        let mut term = x;
        let mut sum = x;
        let mut n = 0.0;
        while term > 1e-17 * sum {
            n += 1.0;
            term *= 2.0 * x * x / (2.0 * n + 1.0);
            sum += term;
            if n > 500.0 {
                break;
            }
        }
        1.0 - 2.0 / std::f64::consts::PI.sqrt() * (-x * x).exp() * sum
    } else {
        // erfc(x) = e^(-x²) / (x sqrt(pi)) · 1 / (1 + (1/(2x²)) / (1 + (2/(2x²)) / (1 + …)))
        let mut fraction = 0.0;
        for k in (1..=60).rev() {
            fraction = (f64::from(k) / (2.0 * x * x)) / (1.0 + fraction);
        }
        (-x * x).exp() / (x * std::f64::consts::PI.sqrt()) / (1.0 + fraction)
    }
}

/// The side of the pole a one-sided scale (Reciprocal, Offset Reciprocal)
/// frames and shows, in the transformed space where the pole is `t = 0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// No pole: every value counts.
    Both,
    /// `t < 0`: the side of the positive `x` (`x + offset > 0`).
    Below,
    /// `t > 0`: the negative side.
    Above,
}

impl Side {
    /// The side Auto framing keeps, given the lowest transformed value of the
    /// data: the positive-`x` side whenever some data lies on it (Origin's
    /// rule, the other side is hidden), else the only side there is.
    pub fn of(scale: impl Into<AxisTransform>, lowest: f64) -> Self {
        if !scale.into().scale.is_one_sided() {
            Side::Both
        } else if lowest < 0.0 {
            Side::Below
        } else {
            Side::Above
        }
    }

    /// The transformed value is on this side.
    pub fn holds(self, t: f64) -> bool {
        match self {
            Side::Both => true,
            Side::Below => t < 0.0,
            Side::Above => t > 0.0,
        }
    }
}

/// How close to the pole of a reciprocal scale an interval may come
/// (transformed space): 1e-9 is a value of 1e9. Zoom and pan stop there.
const POLE_MARGIN: f64 = 1e-9;
/// The transformed bound of a fraction scale: Φ(-8) is 6e-16, still a number
/// strictly above 0, and 1 - 6e-16 is still strictly below 1.
const QUANTILE_LIMIT: f64 = 8.0;
/// The same for Logit (e^-35 is 6e-16).
const LOGIT_LIMIT: f64 = 35.0;

/// Keeps an interval of the transformed space inside what the scale can place
/// (zoom and pan stop at the edge of the domain, #656): for a reciprocal scale
/// it stays on the side of the pole the original interval was on; for a
/// fraction scale it stays inside the range of fractions that still differ
/// from 0 and 1. `shift` says the interval moves as a whole (a pan: its extent
/// is kept), otherwise each end is clamped alone (a zoom).
pub fn confine(
    scale: impl Into<AxisTransform>,
    original: (f64, f64),
    (a, b): (f64, f64),
    shift: bool,
) -> (f64, f64) {
    let scale = scale.into().scale;
    let (low, high): (f64, f64) = match scale {
        AxisScale::Reciprocal | AxisScale::OffsetReciprocal => {
            if original.0 + original.1 < 0.0 {
                (f64::NEG_INFINITY, -POLE_MARGIN)
            } else {
                (POLE_MARGIN, f64::INFINITY)
            }
        }
        AxisScale::Probability | AxisScale::Probit => (-QUANTILE_LIMIT, QUANTILE_LIMIT),
        AxisScale::Logit => (-LOGIT_LIMIT, LOGIT_LIMIT),
        _ => return (a, b),
    };
    if shift {
        let (lowest, highest) = (a.min(b), a.max(b));
        let delta = if lowest < low {
            low - lowest
        } else if highest > high {
            high - highest
        } else {
            0.0
        };
        (a + delta, b + delta)
    } else {
        (a.clamp(low, high), b.clamp(low, high))
    }
}

/// Number of ticks Plotters aims for by default on an axis.
pub const DEFAULT_LABELS: usize = 11;

/// The most ticks an axis can ask for: one per power on a logarithmic scale
/// that writes powers ([`decade_label_count`]), Plotters' default otherwise,
/// and so on a logarithmic one that writes data values
/// ([`ticks_as_data`], #680). This is only the upper bound of [`tick_count`],
/// which is what every caller must use: the count of a drawn axis depends on
/// its length in pixels (#397).
pub fn max_label_count(scale: impl Into<AxisTransform>, range: (f64, f64)) -> usize {
    let transform = scale.into();
    if ticks_as_data(transform, range) {
        return DEFAULT_LABELS;
    }
    match transform.scale {
        AxisScale::Log | AxisScale::Ln | AxisScale::Log2 => decade_label_count(range),
        _ => DEFAULT_LABELS,
    }
}

/// Number of whole powers (whole numbers) inside an interval of the
/// transformed space of a logarithmic scale, either order, with a tolerance
/// for the rounding of the trip through `forward` (`forward(1000)` is
/// 2.9999999999999996).
fn whole_powers((a, b): (f64, f64)) -> u64 {
    if !a.is_finite() || !b.is_finite() {
        return u64::MAX;
    }
    let (low, high) = if a <= b { (a, b) } else { (b, a) };
    let first = (low - 1e-9).ceil();
    let last = (high + 1e-9).floor();
    if last < first {
        0
    } else {
        (last - first) as u64 + 1
    }
}

/// Whether the ticks of an axis are written as **data values** (2, 5, 10,
/// 2.2…) rather than as evenly spaced points of the transformed space (#680).
/// True on the scales that are uneven in the transformed space, and on a
/// logarithmic scale (Log10, Ln, Log2) whose interval holds fewer than three
/// whole powers: with so few powers, a label per power says nothing, or
/// nothing at all. Depends only on the scale and the interval, so the count
/// loop of [`tick_count`] cannot flip it as the count falls.
pub fn ticks_as_data(scale: impl Into<AxisTransform>, range: (f64, f64)) -> bool {
    let scale = scale.into().scale;
    scale.has_uneven_ticks()
        || (matches!(scale, AxisScale::Log | AxisScale::Ln | AxisScale::Log2)
            && whole_powers(range) < 3)
}

/// Whether a logarithmic scale writes powers (three whole powers or more).
fn is_log_powers(transform: AxisTransform, range: (f64, f64)) -> bool {
    matches!(
        transform.scale,
        AxisScale::Log | AxisScale::Ln | AxisScale::Log2
    ) && !ticks_as_data(transform, range)
}

/// Pixels an axis gives to one tick (#397). A horizontal axis is calibrated
/// so that the plot area of a default one-cell graph (480 x 360 pt) still
/// asks for the maximum count of ticks ([`DEFAULT_LABELS`]) on both axes.
pub const TICK_SPACING_X: f64 = 29.0;
/// As [`TICK_SPACING_X`] for a vertical axis, whose labels are one text height
/// tall and so can be packed closer.
pub const TICK_SPACING_Y: f64 = 20.0;
/// Free space kept between two neighbouring labels, in pixels.
pub const MIN_LABEL_GAP: f64 = 6.0;

/// The direction of an axis, which decides what a label measures along it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisDirection {
    /// Labels side by side: their width counts.
    Horizontal,
    /// Labels one above the other: their height counts.
    Vertical,
}

/// How many ticks to ask Plotters for on an axis of `length` pixels (#397),
/// the **single** count shared by the labels, the tick marks, the minor ticks,
/// the decimals and the "Label every" origin of that axis.
///
/// Starts from the density (one tick per [`TICK_SPACING_X`] or
/// [`TICK_SPACING_Y`] pixels, never above [`max_label_count`]), then removes
/// ticks as long as two neighbouring labels, measured by `extent` (their size
/// along the axis, in pixels) and kept [`MIN_LABEL_GAP`] apart, would touch.
/// A degenerate interval or length leaves the upper bound.
pub fn tick_count(
    scale: impl Into<AxisTransform>,
    range: (f64, f64),
    length: f64,
    direction: AxisDirection,
    decimal_comma: bool,
    extent: &dyn Fn(&str) -> f64,
) -> usize {
    tick_count_scaled(
        scale,
        range,
        length,
        direction,
        decimal_comma,
        1.0,
        LabelForm::default(),
        extent,
    )
}

/// How an axis writes its tick labels beyond the factor (#689): the notation
/// and the significant digits of the scientific and engineering ones. The
/// default is the writing every axis had before the setting existed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LabelForm {
    /// How the labels are written.
    pub notation: TickNotation,
    /// Significant digits of [`TickNotation::Scientific`] and
    /// [`TickNotation::Engineering`].
    pub digits: usize,
}

impl Default for LabelForm {
    fn default() -> Self {
        Self {
            notation: TickNotation::Automatic,
            digits: usize::from(stokesforge_plot::DEFAULT_TICK_LABEL_DIGITS),
        }
    }
}

impl LabelForm {
    /// The form an axis asks for: its notation and its (sanitised) digits.
    pub fn of(axis: &AxisSpec) -> Self {
        Self {
            notation: axis.tick_label_notation,
            digits: axis.tick_label_digits(),
        }
    }
}

/// [`tick_count`] for labels written times `multiplier` (#676) in the notation
/// of `form` (#689): the collisions are measured on the displayed text.
#[allow(clippy::too_many_arguments)]
pub fn tick_count_scaled(
    scale: impl Into<AxisTransform>,
    range: (f64, f64),
    length: f64,
    direction: AxisDirection,
    decimal_comma: bool,
    multiplier: f64,
    form: LabelForm,
    extent: &dyn Fn(&str) -> f64,
) -> usize {
    let scale = scale.into();
    let cap = max_label_count(scale, range);
    let span = range.1 - range.0;
    if !length.is_finite() || length <= 0.0 || !span.is_finite() || span == 0.0 {
        return cap;
    }
    let spacing = match direction {
        AxisDirection::Horizontal => TICK_SPACING_X,
        AxisDirection::Vertical => TICK_SPACING_Y,
    };
    let mut count = cap.min(((length / spacing).floor() as usize).max(2));
    // An uneven scale keeps every tick and drops the labels that collide
    // ([`TickFormat::with_collisions`]) instead of thinning the ticks.
    if ticks_as_data(scale, range) {
        return count;
    }
    while count > 2 {
        let format = TickFormat::scaled(scale, range, count, multiplier)
            .with_notation(form.notation, form.digits)
            .with_decimal_comma(decimal_comma);
        let mut marks: Vec<(f64, f64)> = key_points_scaled(scale, range, count, multiplier)
            .into_iter()
            .map(|t| {
                (
                    ((t - range.0) / span * length).abs(),
                    extent(&format.format(t)),
                )
            })
            .collect();
        marks.sort_by(|a, b| a.0.total_cmp(&b.0));
        let fits = marks
            .windows(2)
            .all(|pair| pair[1].0 - pair[0].0 >= (pair[0].1 + pair[1].1) / 2.0 + MIN_LABEL_GAP);
        if fits {
            break;
        }
        count -= 1;
    }
    count
}

/// The ticks Plotters will place on a linear interval.
pub fn linear_key_points(range: (f64, f64), labels: usize) -> Vec<f64> {
    use plotters::coord::ranged1d::{BoldPoints, Ranged};
    use plotters::coord::types::RangedCoordf64;
    if !range.0.is_finite() || !range.1.is_finite() {
        return Vec::new();
    }
    RangedCoordf64::from(range.0..range.1).key_points(BoldPoints(labels))
}

/// The coordinate every graph axis is built on: Plotters' linear `f64` range,
/// with the key points of the axis imposed from outside.
///
/// Positions are those of `RangedCoordf64` (not one pixel moves); what differs
/// is only where Plotters is told to draw its labels and grid lines. Linear and
/// the logarithmic scales over three powers or more delegate to Plotters' own
/// key points (a logarithmic axis imposes only the bold ones, and only when
/// they differ); the scales that are uneven in the transformed space, and a
/// logarithmic axis over fewer than three powers, carry **their** key points
/// ([`key_points`], [`minor_key_points`]), so the labels and the grid agree
/// with the tick marks the pipeline draws by hand. One type for every axis keeps
/// the single drawing path of the pipeline (see the module documentation).
#[derive(Clone)]
pub struct TickedRange {
    inner: plotters::coord::types::RangedCoordf64,
    imposed: Option<Imposed>,
    /// A linear axis whose labels show the value times a factor (#676): the
    /// range as displayed and the factor, for Plotters' light points to fall on
    /// round displayed numbers too.
    displayed: Option<(plotters::coord::types::RangedCoordf64, f64)>,
}

#[derive(Clone)]
struct Imposed {
    bold: Vec<f64>,
    /// `None`: Plotters' own light points.
    light: Option<Vec<f64>>,
}

impl TickedRange {
    /// The axis of `range` (transformed space, either order). `labels` is the
    /// tick count of the axis ([`tick_count`]); `minor` says whether the light
    /// grid lines (the minor ticks of the uneven scales) are wanted.
    pub fn new(
        scale: impl Into<AxisTransform>,
        range: (f64, f64),
        labels: usize,
        minor: bool,
    ) -> Self {
        Self::new_scaled(scale, range, labels, minor, 1.0)
    }

    /// [`TickedRange::new`] for labels written times `multiplier` (#676): the
    /// bold and light points fall on round displayed numbers, so the grid stays
    /// on the tick marks and the labels.
    pub fn new_scaled(
        scale: impl Into<AxisTransform>,
        range: (f64, f64),
        labels: usize,
        minor: bool,
        multiplier: f64,
    ) -> Self {
        let transform = scale.into();
        let m = effective_multiplier(transform.scale, multiplier);
        let mut displayed = None;
        let imposed = if ticks_as_data(transform, range) {
            Some(Imposed {
                bold: key_points_scaled(transform, range, labels, m),
                light: Some(if minor {
                    minor_key_points_scaled(transform, range, None, labels, m)
                } else {
                    Vec::new()
                }),
            })
        } else if m != 1.0 {
            displayed = Some((
                plotters::coord::types::RangedCoordf64::from(range.0 * m..range.1 * m),
                m,
            ));
            Some(Imposed {
                bold: key_points_scaled(transform, range, labels, m),
                light: minor.then(|| minor_key_points_scaled(transform, range, None, labels, m)),
            })
        } else if is_log_powers(transform, range) {
            // Powers: the light points stay Plotters', so no grid pixel
            // moves; the bold ones are imposed only when the guard of
            // [`key_points`] moved them.
            let bold = key_points(transform, range, labels);
            (bold != linear_key_points(range, labels)).then_some(Imposed { bold, light: None })
        } else {
            None
        };
        Self {
            inner: plotters::coord::types::RangedCoordf64::from(range.0..range.1),
            imposed,
            displayed,
        }
    }
}

impl TickedRange {
    /// The axis of `range` with its major and minor points imposed from
    /// outside (#657): the unevenly spaced ticks of a derived top axis
    /// ([`DerivedTicks`]). Positions are those of Plotters' linear range.
    pub fn with_points(range: (f64, f64), bold: Vec<f64>, light: Vec<f64>) -> Self {
        Self {
            inner: plotters::coord::types::RangedCoordf64::from(range.0..range.1),
            imposed: Some(Imposed {
                bold,
                light: Some(light),
            }),
            displayed: None,
        }
    }
}

impl plotters::coord::ranged1d::Ranged for TickedRange {
    type FormatOption = plotters::coord::ranged1d::DefaultFormatting;
    type ValueType = f64;

    /// Plotters' `RangedCoordf64::map`, with the pixel saturated instead of
    /// added with overflow: deep in a zoom, a point far outside the range
    /// maps billions of pixels away and `limit.0 + offset as i32` panicked
    /// in debug (wrapped in release), seen at the #656 trial. Same pixels as
    /// Plotters everywhere else.
    fn map(&self, value: &f64, limit: (i32, i32)) -> i32 {
        let range = self.inner.range();
        let logic = (value - range.start) / (range.end - range.start);
        if range.start == range.end || !logic.is_finite() {
            return self.inner.map(value, limit);
        }
        let actual = f64::from(limit.1) - f64::from(limit.0);
        let offset = if actual >= 0.0 {
            (actual * logic + 1e-3).floor()
        } else {
            (actual * logic - 1e-3).ceil()
        };
        (f64::from(limit.0) + offset).clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
    }

    fn key_points<Hint: plotters::coord::ranged1d::KeyPointHint>(&self, hint: Hint) -> Vec<f64> {
        let Some(imposed) = &self.imposed else {
            return self.inner.key_points(hint);
        };
        if hint.max_num_points() == 0 {
            return Vec::new();
        }
        if hint.weight().allow_light_points() {
            match (&imposed.light, &self.displayed) {
                (Some(light), _) => light.clone(),
                (None, Some((shown, m))) => {
                    shown.key_points(hint).into_iter().map(|v| v / m).collect()
                }
                (None, None) => self.inner.key_points(hint),
            }
        } else {
            imposed.bold.clone()
        }
    }

    fn range(&self) -> std::ops::Range<f64> {
        self.inner.range()
    }
}

/// The major ticks of an axis, in the transformed space: **the** one key
/// point function every drawing path reads (tick marks, labels, grid, label
/// reserves, tick count, analysis preview), on every backend (invariant 5).
///
/// Linear, and the logarithmic scales over three whole powers or more, are
/// evenly spaced in the transformed space: Plotters' own key points
/// ([`linear_key_points`]), lowered on a logarithmic axis until all are whole.
/// The other scales (1/x, probability, logit) and a logarithmic axis over
/// fewer than three powers ([`ticks_as_data`]) carry nice **data** values
/// mapped to the transformed space, thinned to fit `labels` ([`uneven_ticks_scaled`]),
/// in increasing order.
pub fn key_points(scale: impl Into<AxisTransform>, range: (f64, f64), labels: usize) -> Vec<f64> {
    key_points_scaled(scale, range, labels, 1.0)
}

/// The multiplier a scale reads: the finite value above 0 on the scales whose
/// labels are decimal data values ([`AxisScale::takes_label_factor`]), else 1.
fn effective_multiplier(scale: AxisScale, multiplier: f64) -> f64 {
    if scale.takes_label_factor() && multiplier.is_finite() && multiplier > 0.0 {
        multiplier
    } else {
        1.0
    }
}

/// [`key_points`] for labels written times `multiplier` (#676, form 676-1 card
/// F3): the ticks are the round **displayed** numbers (factor 2.54: 0.5, 1,
/// 1.5), returned as data values. The scales that write powers or probits
/// ignore the factor.
pub fn key_points_scaled(
    scale: impl Into<AxisTransform>,
    range: (f64, f64),
    labels: usize,
    multiplier: f64,
) -> Vec<f64> {
    let transform = scale.into();
    let m = effective_multiplier(transform.scale, multiplier);
    if ticks_as_data(transform, range) {
        uneven_ticks_scaled(transform, range, labels, m).majors
    } else if is_log_powers(transform, range) {
        whole_power_points(range, labels)
    } else {
        linear_key_points_scaled(range, labels, m)
    }
}

/// [`linear_key_points`] of the displayed interval `range * m`, back in data.
fn linear_key_points_scaled(range: (f64, f64), labels: usize, m: f64) -> Vec<f64> {
    if m == 1.0 {
        return linear_key_points(range, labels);
    }
    // A tick on a bound of the range stays on it despite the division.
    let tolerance = (range.1 - range.0).abs() * 1e-9;
    linear_key_points((range.0 * m, range.1 * m), labels)
        .into_iter()
        .map(|v| v / m)
        .map(|v| {
            [range.0, range.1]
                .into_iter()
                .find(|bound| (bound - v).abs() <= tolerance)
                .unwrap_or(v)
        })
        .collect()
}

/// The key points of a logarithmic axis that writes powers: Plotters' own,
/// with `labels` lowered until every one is whole (a half step would be
/// written as a raw value, #680). Failing that, the whole powers themselves,
/// every n-th one.
fn whole_power_points(range: (f64, f64), labels: usize) -> Vec<f64> {
    let is_whole = |points: &[f64]| points.iter().all(|t| (t - t.round()).abs() <= 1e-9);
    for count in (2..=labels).rev() {
        let points = linear_key_points(range, count);
        if is_whole(&points) {
            return points;
        }
    }
    let (low, high) = if range.0 <= range.1 {
        range
    } else {
        (range.1, range.0)
    };
    let first = (low - 1e-9).ceil();
    let last = (high + 1e-9).floor();
    let total = whole_powers(range);
    let stride = total.div_ceil(labels.max(1) as u64).max(1) as usize;
    let mut points = Vec::new();
    let mut t = first;
    while t <= last {
        points.push(t);
        t += stride as f64;
    }
    points
}

/// Candidate tick values of a fraction scale, each with the rank at which it
/// joins: rank 0 is kept alone on a short axis, rank 2 completes a long one.
const FRACTION_TICKS: [(f64, u8); 27] = [
    (1e-6, 0),
    (1e-5, 0),
    (1e-4, 0),
    (0.001, 0),
    (0.005, 2),
    (0.01, 0),
    (0.02, 2),
    (0.05, 1),
    (0.1, 0),
    (0.2, 1),
    (0.3, 2),
    (0.4, 2),
    (0.5, 0),
    (0.6, 2),
    (0.7, 2),
    (0.8, 1),
    (0.9, 0),
    (0.95, 1),
    (0.98, 2),
    (0.99, 0),
    (0.995, 2),
    (0.999, 0),
    (0.9999, 0),
    (0.99999, 0),
    (0.999999, 0),
    (0.3333, 3),
    (0.6667, 3),
];

/// Mantissas of a reciprocal axis within a decade, with their rank (1 and the
/// 2-5 pair first, then the rest).
const DECADE_MANTISSAS: [(f64, u8); 9] = [
    (1.0, 0),
    (2.0, 1),
    (5.0, 1),
    (3.0, 2),
    (4.0, 2),
    (6.0, 2),
    (7.0, 2),
    (8.0, 2),
    (9.0, 2),
];

/// The ticks of a scale that is uneven in the transformed space (#656).
struct Uneven {
    /// The major ticks, in the transformed space, increasing.
    majors: Vec<f64>,
    /// The same, from the most important to the least: round decades first,
    /// then the 2 and 5, then the rest; ties go to the one nearest the middle of
    /// the axis. Labels are kept in this order until they collide.
    order: Vec<f64>,
    /// The minor ticks, increasing.
    minors: Vec<f64>,
}

impl Uneven {
    fn none() -> Self {
        Self {
            majors: Vec::new(),
            order: Vec::new(),
            minors: Vec::new(),
        }
    }
}

/// The ticks of a scale that is uneven in the transformed space. The majors are
/// the `labels` most important ranked candidates of the scale inside the range
/// (a tick whose label would collide stays a tick, unlabelled: see
/// [`TickFormat::with_collisions`]); the minors are the candidates left out. A
/// range too narrow for two candidates falls back on Plotters' nice values
/// **of the data**. With a factor `m` (#676) the candidates of the reciprocal
/// scales and the fallback are picked among round **displayed** numbers (data
/// times `m`); the fraction candidates of Probability and Logit stay (their
/// labels are the products).
fn uneven_ticks_scaled(
    transform: AxisTransform,
    range: (f64, f64),
    labels: usize,
    m: f64,
) -> Uneven {
    uneven_ticks_with_floor(transform, range, labels, m, 2)
}

/// [`uneven_ticks_scaled`] that falls back on the nice values of the data
/// when the ranked candidates give fewer than `floor` majors (the plain axes
/// take 2; the derived top axis asks for more, #657: over 1.55 to 3.10 only 2
/// and 3 are round candidates, which leaves the axis nearly bare).
fn uneven_ticks_with_floor(
    transform: AxisTransform,
    range: (f64, f64),
    labels: usize,
    m: f64,
    floor: usize,
) -> Uneven {
    let m = effective_multiplier(transform.scale, m);
    let (low_t, high_t) = if range.0 <= range.1 {
        range
    } else {
        (range.1, range.0)
    };
    if labels == 0 || !low_t.is_finite() || !high_t.is_finite() || low_t == high_t {
        return Uneven::none();
    }
    let (a, b) = (inverse(transform, low_t), inverse(transform, high_t));
    if !a.is_finite() || !b.is_finite() {
        return Uneven::none();
    }
    let (low, high) = if a <= b { (a, b) } else { (b, a) };
    // A tick on the bound of the range stays in despite the rounding of the
    // trip through `inverse` (0.001 comes back as 0.0010000000000000002).
    let tolerance = (high_t - low_t) * 1e-9;
    let inside = |value: f64| {
        forward(transform, value).is_some_and(|t| t >= low_t - tolerance && t <= high_t + tolerance)
    };
    let (wide_low, wide_high) = (low - low.abs() * 1e-9, high + high.abs() * 1e-9);
    let middle = (low_t + high_t) / 2.0;
    let ranked: Vec<(f64, u8)> = match transform.scale {
        AxisScale::Probability | AxisScale::Logit => FRACTION_TICKS
            .iter()
            .copied()
            .filter(|&(value, _)| inside(value))
            .collect(),
        AxisScale::Reciprocal | AxisScale::Log | AxisScale::Ln | AxisScale::Log2 => {
            decade_candidates((wide_low * m, wide_high * m))
                .into_iter()
                .map(|(value, rank)| (value / m, rank))
                .filter(|&(value, _)| inside(value))
                .collect()
        }
        // Evenly spaced in x, not in 1/x: the nice values of the data.
        _ => Vec::new(),
    };
    // A logarithmic range with only one or two round values (2..3 holds
    // exactly those) is better served by Plotters' finer data values.
    let ranked = if matches!(
        transform.scale,
        AxisScale::Log | AxisScale::Ln | AxisScale::Log2
    ) && ranked.len() < 3
    {
        Vec::new()
    } else {
        ranked
    };
    let ticks = finish_ticks(transform, ranked, labels, middle, u8::MAX);
    if ticks.majors.len() >= floor {
        return ticks;
    }
    // No candidate pair inside the range (a narrow one), or an Offset
    // Reciprocal axis: Plotters' nice values of the data.
    let majors: Vec<(f64, u8)> = linear_key_points_scaled((low, high), labels, m)
        .into_iter()
        .filter(|&value| inside(value))
        .map(|value| (value, 0))
        .collect();
    let minors = minor_key_points_scaled(AxisScale::Linear, (low, high), None, labels, m)
        .into_iter()
        .filter(|&value| inside(value))
        .map(|value| (value, 1));
    finish_ticks(
        transform,
        majors.into_iter().chain(minors).collect(),
        labels,
        middle,
        0,
    )
}

/// 1-2-5 (then 3, 4, 6…) values of every decade of an interval that lies on
/// one side of 0.
fn decade_candidates((low, high): (f64, f64)) -> Vec<(f64, u8)> {
    let sign = if low + high < 0.0 { -1.0 } else { 1.0 };
    let (near, far) = (low.abs().min(high.abs()), low.abs().max(high.abs()));
    if near <= 0.0 || !far.is_finite() {
        return Vec::new();
    }
    let first = near.log10().floor() as i32 - 1;
    let last = far.log10().ceil() as i32 + 1;
    if last - first > 600 {
        return Vec::new();
    }
    let mut points = Vec::new();
    for exponent in first..=last {
        let decade = 10f64.powi(exponent);
        for &(mantissa, rank) in &DECADE_MANTISSAS {
            let value = sign * mantissa * decade;
            if value >= low && value <= high {
                points.push((value, rank));
            }
        }
    }
    points
}

/// Chooses the majors among ranked candidates: the `labels` most important
/// ones of rank `max_rank` or less. See [`uneven_ticks_scaled`].
fn finish_ticks(
    transform: AxisTransform,
    ranked: Vec<(f64, u8)>,
    labels: usize,
    middle: f64,
    max_rank: u8,
) -> Uneven {
    let mut images: Vec<(f64, u8)> = ranked
        .into_iter()
        .filter_map(|(value, rank)| forward(transform, value).map(|t| (t, rank)))
        .collect();
    images.sort_by(|x, y| {
        x.1.cmp(&y.1)
            .then((x.0 - middle).abs().total_cmp(&(y.0 - middle).abs()))
    });
    images.dedup_by(|x, y| x.0 == y.0);
    let split = images
        .iter()
        .take_while(|(_, rank)| *rank <= max_rank)
        .count()
        .min(labels);
    let order: Vec<f64> = images[..split].iter().map(|&(t, _)| t).collect();
    let mut majors = order.clone();
    majors.sort_by(f64::total_cmp);
    let mut minors: Vec<f64> = images[split..].iter().map(|&(t, _)| t).collect();
    minors.sort_by(f64::total_cmp);
    Uneven {
        majors,
        order,
        minors,
    }
}

/// The minor ticks of an axis (#344), in the transformed space: those drawn
/// between the major ticks of [`linear_key_points`], never overlapping one.
///
/// Linear: `count` minor ticks between two major ones; without `count`, the
/// major step is cut in 5, or in 4 when its mantissa is 2 (0.2 → 0.05);
/// Plotters only produces the mantissas 1, 2 and 5, and a step of 0.4
/// between two minor ticks would be ugly. The minor ticks also extend beyond
/// the outermost major ticks, up to the axis bounds. Logarithmic (`count`
/// has no effect): the multiples 2 to 9 of each decade; when the major step
/// exceeds a decade, the interleaved decades. `Ln` and `Log2`: no minor tick
/// below a step of two units, then the interleaved powers, as on `Log`. Over
/// fewer than three whole powers ([`ticks_as_data`]) the minors are the round
/// data values left out of the majors (2, 5 major; 3, 4, 6, 7 minor). Empty
/// if the interval is not finite or is zero.
pub fn minor_key_points(
    scale: impl Into<AxisTransform>,
    range: (f64, f64),
    count: Option<u8>,
    labels: usize,
) -> Vec<f64> {
    minor_key_points_scaled(scale, range, count, labels, 1.0)
}

/// [`minor_key_points`] between the major ticks of [`key_points_scaled`]
/// (#676): a linear axis cuts the displayed step, so the minors fall on round
/// displayed numbers too.
pub fn minor_key_points_scaled(
    scale: impl Into<AxisTransform>,
    range: (f64, f64),
    count: Option<u8>,
    labels: usize,
    multiplier: f64,
) -> Vec<f64> {
    let transform = scale.into();
    let scale = transform.scale;
    let m = effective_multiplier(scale, multiplier);
    if ticks_as_data(transform, range) {
        return uneven_ticks_scaled(transform, range, labels, m).minors;
    }
    if m != 1.0 {
        return minor_key_points(transform, (range.0 * m, range.1 * m), count, labels)
            .into_iter()
            .map(|v| v / m)
            .collect();
    }
    let (low, high) = if range.0 <= range.1 {
        range
    } else {
        (range.1, range.0)
    };
    if !low.is_finite() || !high.is_finite() || high <= low {
        return Vec::new();
    }
    let majors = key_points(transform, range, labels);
    let [first, second, ..] = majors[..] else {
        return Vec::new();
    };
    let step = (second - first).abs();
    if step <= 0.0 || !step.is_finite() {
        return Vec::new();
    }
    let tolerance = step * 1e-6;
    let is_major = |value: f64| {
        majors
            .iter()
            .any(|major| (major - value).abs() <= tolerance)
    };
    let inside = |value: f64| value >= low - tolerance && value <= high + tolerance;
    let mut points = Vec::new();
    match scale {
        AxisScale::Linear | AxisScale::Probit => {
            let exponent = step.log10().floor();
            let mantissa = step / 10f64.powf(exponent);
            let divisions = match count {
                Some(count) => f64::from(count.clamp(1, 99)) + 1.0,
                None if (mantissa - 2.0).abs() < 0.01 => 4.0,
                None => 5.0,
            };
            let sub = step / divisions;
            let origin = first.min(second);
            let from = ((low - origin) / sub).floor() as i64;
            let to = ((high - origin) / sub).ceil() as i64;
            for index in from..=to {
                let value = origin + index as f64 * sub;
                if inside(value) && !is_major(value) {
                    points.push(value);
                }
            }
        }
        AxisScale::Log | AxisScale::Ln | AxisScale::Log2 => {
            if step < 0.99 {
                return Vec::new();
            }
            let lowest = low.floor() as i64 - 1;
            let highest = high.ceil() as i64;
            for decade in lowest..=highest {
                let decade = decade as f64;
                if step < 1.5 {
                    // Only a base-10 axis has the multiples 2 to 9 to place;
                    // Ln and Log2 keep their major ticks alone until the step
                    // exceeds one unit (#656).
                    if scale != AxisScale::Log {
                        continue;
                    }
                    for multiple in 2..=9 {
                        let value = decade + f64::from(multiple).log10();
                        if inside(value) && !is_major(value) {
                            points.push(value);
                        }
                    }
                } else if inside(decade) && !is_major(decade) {
                    points.push(decade);
                }
            }
        }
        // Handled above: their minor ticks come with their major ones.
        AxisScale::Reciprocal
        | AxisScale::OffsetReciprocal
        | AxisScale::Probability
        | AxisScale::Logit => {}
    }
    points
}

/// The smallest number of decimals that writes all the ticks of an axis
/// without altering them: 0 when they are all integers.
fn decimals_for(points: &[f64]) -> usize {
    decimals_up_to(points, 10)
}

/// [`decimals_for`] with a higher cap, for the Decimal notation (#689): a tick
/// of 1e-12 never reads "0".
fn decimals_up_to(points: &[f64], cap: usize) -> usize {
    // Above the usual cap the tolerance is purely relative, so 1e-12 is not 0.
    let floor = if cap > 10 { 0.0 } else { 1.0 };
    (0..=cap)
        .find(|&decimals| {
            let factor = 10f64.powi(decimals as i32);
            points.iter().all(|value| {
                let scaled = value * factor;
                (scaled - scaled.round()).abs() <= 1e-6 * scaled.abs().max(floor)
            })
        })
        .unwrap_or(cap)
}

/// How to write the ticks of an axis: the same number of decimals
/// everywhere, none when all are integers ("0, 100, 200", not
/// "0.0, 100.0, 200.0" as Plotters' default formatting gives).
#[derive(Debug, Clone)]
pub struct TickFormat {
    transform: AxisTransform,
    decimals: usize,
    comma: bool,
    /// One number in `every` is written, from `origin` in steps of `step`
    /// (#344); `every` at 1 writes them all.
    every: u32,
    origin: f64,
    step: f64,
    /// The key points of a scale that is uneven in the transformed space: the
    /// number "one in `every`" is then counted along them.
    points: Vec<f64>,
    /// The ticks are data values ([`ticks_as_data`]): written as such, and
    /// counted along `points` for "one in `every`".
    data: bool,
    /// The same ticks, the most important first, and the interval they are on:
    /// what [`TickFormat::with_collisions`] reads.
    order: Vec<f64>,
    range: (f64, f64),
    /// Ticks whose label collides with a more important one: written empty.
    hidden: Vec<f64>,
    /// The labels show the value times this (#676), finite and above 0. The one
    /// place the factor is applied. 1 on the scales that do not read it.
    multiplier: f64,
    /// How the labels are written (#689); [`TickNotation::Automatic`] is the
    /// code every axis had before the setting.
    notation: TickNotation,
    /// Significant digits of the scientific and engineering notations.
    digits: usize,
    /// A displayed value this close to 0 (1e-9 of the largest tick) is the zero
    /// itself in the other notations: accumulated noise, never "1.2×10⁻¹⁷".
    zero_below: f64,
    /// The decimals every label of a Linear axis has in the Decimal notation,
    /// the shared count of the displayed ticks (#689).
    decimal_places: usize,
}

impl TickFormat {
    /// The format of the axis of this interval (in the transformed space).
    pub fn new(scale: impl Into<AxisTransform>, range: (f64, f64), labels: usize) -> Self {
        Self::scaled(scale, range, labels, 1.0)
    }

    /// [`TickFormat::new`] with the labels showing the value times
    /// `multiplier` (#676); the decimals are those of the displayed numbers.
    /// A multiplier that is not finite and above 0 reads as 1.
    pub fn scaled(
        scale: impl Into<AxisTransform>,
        range: (f64, f64),
        labels: usize,
        multiplier: f64,
    ) -> Self {
        let transform = scale.into();
        // Only the scales whose labels are decimal data values read the factor.
        let multiplier = effective_multiplier(transform.scale, multiplier);
        let mut points = Vec::new();
        let mut order = Vec::new();
        let data = ticks_as_data(transform, range);
        let decimals = match transform.scale {
            AxisScale::Linear => decimals_for(&linear_key_points(
                (range.0 * multiplier, range.1 * multiplier),
                labels,
            )),
            // Probits: 5 + t, written with the decimals of those numbers.
            AxisScale::Probit => decimals_for(
                &linear_key_points(range, labels)
                    .into_iter()
                    .map(probit_of)
                    .collect::<Vec<_>>(),
            ),
            AxisScale::Log | AxisScale::Ln | AxisScale::Log2 if !data => 0,
            // Data values: the decimals of the ticks themselves ("2, 3", "2.2,
            // 2.4"), written like a linear axis (e notation out of range).
            AxisScale::Log | AxisScale::Ln | AxisScale::Log2 => {
                let ticks = uneven_ticks_scaled(transform, range, labels, multiplier);
                points = ticks.majors;
                order = ticks.order;
                let values: Vec<f64> = points
                    .iter()
                    .map(|&t| inverse(transform, t) * multiplier)
                    .collect();
                decimals_for(&values)
            }
            _ => {
                let ticks = uneven_ticks_scaled(transform, range, labels, multiplier);
                points = ticks.majors;
                order = ticks.order;
                let biggest = points
                    .iter()
                    .map(|&t| (inverse(transform, t) * multiplier).abs())
                    .filter(|value| value.is_finite())
                    .fold(0.0, f64::max);
                // Ten significant digits of the largest tick, no more.
                let magnitude = if biggest > 0.0 {
                    biggest.log10().floor() as i64
                } else {
                    0
                };
                (9 - magnitude).clamp(0, 12) as usize
            }
        };
        // The largest displayed tick, for the noise around 0 of the notations.
        let biggest = match transform.scale {
            AxisScale::Linear => range.0.abs().max(range.1.abs()) * multiplier,
            _ => points
                .iter()
                .map(|&t| (inverse(transform, t) * multiplier).abs())
                .filter(|value| value.is_finite())
                .fold(0.0, f64::max),
        };
        let decimal_places = match transform.scale {
            AxisScale::Linear => decimals_up_to(
                &linear_key_points((range.0 * multiplier, range.1 * multiplier), labels),
                20,
            ),
            _ => 0,
        };
        Self {
            transform,
            decimals,
            comma: false,
            every: 1,
            origin: 0.0,
            step: 0.0,
            points,
            data,
            order,
            range,
            hidden: Vec::new(),
            multiplier,
            notation: TickNotation::Automatic,
            digits: usize::from(stokesforge_plot::DEFAULT_TICK_LABEL_DIGITS),
            decimal_places,
            zero_below: if biggest.is_finite() {
                biggest * 1e-9
            } else {
                0.0
            },
        }
    }

    /// Writes the labels in `notation` (#689), the scientific and engineering
    /// ones with `digits` significant digits. [`TickNotation::Automatic`] keeps
    /// the writing of the scale; the Ln and Probit scales (powers of e, probits)
    /// have no other, so they keep it whatever is asked.
    pub fn with_notation(mut self, notation: TickNotation, digits: usize) -> Self {
        self.notation = match self.transform.scale {
            AxisScale::Ln | AxisScale::Probit => TickNotation::Automatic,
            _ => notation,
        };
        self.digits = digits.clamp(1, 12);
        self
    }

    /// Drops the labels that would touch another (#656), on a scale whose ticks
    /// are not evenly spaced. The ticks are taken from the most important
    /// (the round decades, then 2 and 5, then the rest) and a label is kept
    /// when it clears every label already kept by [`MIN_LABEL_GAP`]; the tick of
    /// a dropped label stays, unlabelled. `length` is the axis length in pixels
    /// and `extent` measures a text along the axis, as for [`tick_count`].
    /// Linear, Probit and the logarithmic scales over three powers or more are untouched.
    pub fn with_collisions(mut self, length: f64, extent: &dyn Fn(&str) -> f64) -> Self {
        let span = self.range.1 - self.range.0;
        if !self.data || !length.is_finite() || length <= 0.0 || !span.is_finite() || span == 0.0 {
            return self;
        }
        let mut kept: Vec<(f64, f64)> = Vec::new();
        let mut hidden = Vec::new();
        for &t in &self.order {
            let text = self.format(t);
            if text.is_empty() {
                continue;
            }
            let at = ((t - self.range.0) / span * length).abs();
            let size = extent(&text);
            let clear = kept
                .iter()
                .all(|&(other, wide)| (at - other).abs() >= (size + wide) / 2.0 + MIN_LABEL_GAP);
            if clear {
                kept.push((at, size));
            } else {
                hidden.push(t);
            }
        }
        self.hidden = hidden;
        self
    }

    /// Writes only one number in `every` (#344): the first of the major
    /// ticks of `range`, then one every `every`. 0 and 1 write them all.
    pub fn with_label_every(mut self, every: u8, range: (f64, f64), labels: usize) -> Self {
        let majors = key_points_scaled(self.transform, range, labels, self.multiplier);
        if ticks_as_data(self.transform, range) {
            self.every = u32::from(every.max(1));
            self.points = majors;
        } else if let [first, second, ..] = majors[..] {
            self.every = u32::from(every.max(1));
            self.origin = first;
            self.step = second - first;
        }
        self
    }

    /// Writes the comma as the decimal separator (#223, graph setting).
    pub fn with_decimal_comma(mut self, comma: bool) -> Self {
        self.comma = comma;
        self
    }

    /// The label of a tick, in the transformed space.
    pub fn format(&self, t: f64) -> String {
        if self.every > 1 && !self.is_written(t) {
            return String::new();
        }
        if self
            .hidden
            .iter()
            .any(|h| (h - t).abs() <= 1e-9 * (1.0 + t.abs()))
        {
            return String::new();
        }
        let text = if self.notation == TickNotation::Automatic {
            self.automatic_label(t)
        } else {
            self.notated_label(t)
        };
        if self.comma {
            text.replace('.', ",")
        } else {
            text
        }
    }

    /// The label of a tick in the notation of its scale, as it has always been
    /// written ([`TickNotation::Automatic`]).
    fn automatic_label(&self, t: f64) -> String {
        let f = self.multiplier;
        match self.transform.scale {
            AxisScale::Linear => {
                let shown = t * f;
                if !shown.is_finite() {
                    return String::new();
                }
                format_linear_tick(shown, self.decimals)
            }
            // Each label with its own decimals, never more than the axis's: the
            // ticks span decades, so "0.1, 1, 10", not "0.10, 1.00, 10.00" (#685).
            AxisScale::Log | AxisScale::Ln | AxisScale::Log2 if self.data => {
                let value = inverse(self.transform, t) * f;
                if !value.is_finite() {
                    return String::new();
                }
                format_data_tick(value, decimals_for(&[value]).min(self.decimals))
            }
            // The powers keep their own writing: the factor is ignored on the
            // logarithmic scales (#676, card F5).
            AxisScale::Log => format_decade(t),
            AxisScale::Ln => format_ln_power(t),
            AxisScale::Log2 => format_binary_power(t),
            AxisScale::Reciprocal
            | AxisScale::OffsetReciprocal
            | AxisScale::Logit
            | AxisScale::Probability => {
                let value = inverse(self.transform, t) * f;
                if !value.is_finite() {
                    return String::new();
                }
                format_data_value(value, self.decimals)
            }
            // Probits are not data values: the factor is ignored (#676, card F5).
            AxisScale::Probit => probit_label(t, self.decimals),
        }
    }

    /// The label of a tick in a notation other than Automatic (#689): the
    /// displayed value (tick times factor) written by the notation. **The one
    /// place** that decides it, on every scale that has a value to write.
    fn notated_label(&self, t: f64) -> String {
        let value = match self.transform.scale {
            // The powers are exact: written as powers, not rounded values.
            AxisScale::Log | AxisScale::Log2 if !self.data => return self.power_label(t),
            AxisScale::Linear => {
                let shown = t * self.multiplier;
                if self.notation == TickNotation::Decimal {
                    return self.decimal_label(shown);
                }
                shown
            }
            _ => inverse(self.transform, t) * self.multiplier,
        };
        write_notation(value, self.notation, self.digits, self.zero_below)
    }

    /// A Linear tick in the Decimal notation: the axis's shared decimals, like
    /// Automatic, never an exponent.
    fn decimal_label(&self, shown: f64) -> String {
        if !shown.is_finite() {
            return String::new();
        }
        let shown = if shown.abs() <= self.zero_below {
            0.0
        } else {
            shown
        };
        let text = format!("{shown:.*}", self.decimal_places);
        if text
            .trim_start_matches('-')
            .chars()
            .all(|c| c == '0' || c == '.')
        {
            text.trim_start_matches('-').to_owned()
        } else {
            text
        }
    }

    /// The label of a decade (Log) or a power of two (Log2) in another
    /// notation: "10000000", "10⁶", "1M"; 2^21 as the number it is.
    fn power_label(&self, t: f64) -> String {
        if !t.is_finite() {
            return String::new();
        }
        let rounded = t.round();
        let whole = (t - rounded).abs() <= 1e-9;
        if !whole {
            let value = inverse(self.transform, t);
            return write_notation(value, self.notation, self.digits, 0.0);
        }
        let exponent = rounded as i32;
        match (self.transform.scale, self.notation) {
            (AxisScale::Log, TickNotation::Scientific) => format!("10{}", superscript(exponent)),
            (AxisScale::Log, TickNotation::Engineering) => format_engineering_decade(exponent),
            (AxisScale::Log, _) => {
                write_notation(10f64.powi(exponent), self.notation, self.digits, 0.0)
            }
            _ => write_notation(2f64.powi(exponent), self.notation, self.digits, 0.0),
        }
    }

    /// Whether the tick at `t` is one of those written ("one in `every`").
    fn is_written(&self, t: f64) -> bool {
        if self.data {
            let nearest = self
                .points
                .iter()
                .enumerate()
                .min_by(|a, b| (a.1 - t).abs().total_cmp(&(b.1 - t).abs()));
            return nearest.is_none_or(|(index, _)| index % self.every as usize == 0);
        }
        if self.step == 0.0 {
            return true;
        }
        let index = ((t - self.origin) / self.step).round() as i64;
        index.rem_euclid(i64::from(self.every)) == 0
    }
}

/// The probit of a position of the transformed space: 5 + the normal
/// quantile, the unit of the labels of a Probit axis (3, 4, 5, 6, 7).
fn probit_of(t: f64) -> f64 {
    5.0 + t
}

/// The label of a tick of a Probit axis, from its position `t`. **The one
/// place** the Probit labelling is decided: the probits 5 + t (#656, form
/// 656-2), on ticks evenly spaced in `t` like a linear axis. Writing the
/// fractions as Probability does would be `format_data_value(inverse(Probit, t),
/// decimals)` on the uneven ticks again.
fn probit_label(t: f64, decimals: usize) -> String {
    format_linear_tick(probit_of(t), decimals)
}

/// A data value written with at most `decimals` decimals and no useless zero,
/// no sign on a zero ("-0").
fn format_data_value(value: f64, decimals: usize) -> String {
    if !value.is_finite() {
        return String::new();
    }
    let text = format!("{value:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    if text == "-0" {
        "0".to_owned()
    } else {
        text
    }
}

/// The ticks of an axis, in data space, with their label: what the graph
/// places, for a caller that paints by itself (the preview of the analysis
/// window, #261).
///
/// `range` is in data space, in display order (an inverted axis is given
/// `(top, bottom)`). The step comes from [`linear_key_points`] with
/// [`tick_count`] in the transformed space (`length` pixels long, `extent`
/// measuring a label along the axis), the format from [`TickFormat`]: the same
/// path as the pipeline, hence the same ticks as a graph with the same
/// framing. Empty if a bound has no image on the scale ([`forward`]).
pub fn axis_ticks(
    scale: impl Into<AxisTransform>,
    range: (f64, f64),
    decimal_comma: bool,
    length: f64,
    direction: AxisDirection,
    extent: &dyn Fn(&str) -> f64,
) -> Vec<(f64, String)> {
    axis_ticks_scaled(scale, range, decimal_comma, length, direction, 1.0, extent)
}

/// [`axis_ticks`] with the labels written times `multiplier` (#676); the
/// positions are unchanged.
pub fn axis_ticks_scaled(
    scale: impl Into<AxisTransform>,
    range: (f64, f64),
    decimal_comma: bool,
    length: f64,
    direction: AxisDirection,
    multiplier: f64,
    extent: &dyn Fn(&str) -> f64,
) -> Vec<(f64, String)> {
    let scale = scale.into();
    let (Some(low), Some(high)) = (forward(scale, range.0), forward(scale, range.1)) else {
        return Vec::new();
    };
    let transformed = (low, high);
    let count = tick_count_scaled(
        scale,
        transformed,
        length,
        direction,
        decimal_comma,
        multiplier,
        LabelForm::default(),
        extent,
    );
    let format = TickFormat::scaled(scale, transformed, count, multiplier)
        .with_decimal_comma(decimal_comma)
        .with_collisions(length, extent);
    key_points_scaled(scale, transformed, count, multiplier)
        .into_iter()
        .map(|t| (inverse(scale, t), format.format(t)))
        .collect()
}

/// Widens a logarithmic interval to the whole decades that enclose it.
///
/// This is what makes the ticks fall on 1, 10, 100 rather than on 3.16 and
/// 31.6: Plotters chooses its key points in the space where it works — here
/// log₁₀ — and an interval with integer bounds naturally makes it place
/// integer steps.
pub fn snap_to_decades((lo, hi): (f64, f64)) -> (f64, f64) {
    if !lo.is_finite() || !hi.is_finite() {
        return (0.0, 1.0);
    }
    let (low, high) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    let mut low = low.floor();
    let mut high = high.ceil();
    if high <= low {
        high = low + 1.0;
    }
    // A file can carry oversized bounds; beyond that, the ticks describe
    // nothing anymore and `powf` leaves `f64`.
    low = low.clamp(-300.0, 300.0);
    high = high.clamp(low + 1.0, 301.0);
    if lo <= hi {
        (low, high)
    } else {
        (high, low)
    }
}

/// How many ticks to ask for on a given logarithmic interval.
///
/// One per decade (only where powers are written, [`ticks_as_data`]), capped at
/// the number Plotters aims for by default (11):
/// beyond that it chooses a step of several decades by itself, which is the
/// wanted behavior.
pub fn decade_label_count((lo, hi): (f64, f64)) -> usize {
    let decades = (hi - lo).abs().round() as usize;
    decades.saturating_add(1).clamp(2, 11)
}

/// Label of a tick, in the transformed space.
///
/// For a linear scale, returns the value as is — the function exists so the
/// caller does not have to wonder which one to call, but the pipeline only
/// places a formatter for the scales that need one ([`needs_formatter`]), to
/// leave Plotters' default formatting intact where it suits.
pub fn format_tick(scale: impl Into<AxisTransform>, t: f64) -> String {
    let transform = scale.into();
    match transform.scale {
        AxisScale::Linear => format_plain(t),
        AxisScale::Log => format_decade(t),
        AxisScale::Ln => format_ln_power(t),
        AxisScale::Log2 => format_binary_power(t),
        AxisScale::Probit => probit_label(t, 6),
        _ => format_data_value(inverse(transform, t), 9),
    }
}

/// `10^t`, written as a reader would write it.
///
/// Decimal as long as it stays readable (from 0.0001 to 1,000,000), power of
/// ten beyond. A non-integer exponent — the axis writes data values then
/// ([`ticks_as_data`]), but this function has no range to know — returns the
/// value with about ten significant digits.
fn format_decade(t: f64) -> String {
    if !t.is_finite() {
        return String::new();
    }
    let rounded = t.round();
    if (t - rounded).abs() > 1e-9 {
        return format_significant(inverse(AxisScale::Log, t));
    }
    let exponent = rounded as i32;
    if (-4..=6).contains(&exponent) {
        format_plain(10f64.powi(exponent))
    } else {
        format!("1e{exponent}")
    }
}

/// `e^t`, written with a Unicode superscript exponent (#656): "e⁻¹", "e⁰",
/// "e¹", "e²". The **single** place the Ln label is decided: writing the
/// decimal value instead (0.368, 1, 2.718…) is a change of this function
/// alone. A non-integer exponent (a narrow interval) returns the value with about ten significant digits.
fn format_ln_power(t: f64) -> String {
    if !t.is_finite() {
        return String::new();
    }
    let rounded = t.round();
    if (t - rounded).abs() > 1e-9 {
        return format_significant(inverse(AxisScale::Ln, t));
    }
    format!("e{}", superscript(rounded as i32))
}

/// `2^t`, written as a reader would write it: decimal (1, 2, 4, 8…) while it
/// stays readable (2^-6 to 2^20), `2^n` with a superscript exponent beyond.
/// A non-integer exponent returns the value with about ten significant digits.
fn format_binary_power(t: f64) -> String {
    if !t.is_finite() {
        return String::new();
    }
    let rounded = t.round();
    if (t - rounded).abs() > 1e-9 {
        return format_significant(inverse(AxisScale::Log2, t));
    }
    let exponent = rounded as i32;
    if (-6..=20).contains(&exponent) {
        format_plain(2f64.powi(exponent))
    } else {
        format!("2{}", superscript(exponent))
    }
}

/// A value in a notation other than Automatic (#689). `zero_below`: what is
/// closer to 0 than this is the zero. No sign on a zero.
fn write_notation(value: f64, notation: TickNotation, digits: usize, zero_below: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    if value.abs() <= zero_below {
        return "0".to_owned();
    }
    match notation {
        TickNotation::Automatic | TickNotation::Decimal => format_positional(value),
        TickNotation::Scientific => format_scientific(value, digits),
        TickNotation::Engineering => format_engineering(value, digits),
    }
}

/// The value in full, never an exponent (#689): twelve significant digits (the
/// noise of the arithmetic is dropped), then every digit it needs.
fn format_positional(value: f64) -> String {
    let clean = format!("{value:.11e}").parse::<f64>().unwrap_or(value);
    let text = format!("{clean}");
    if text == "-0" {
        "0".to_owned()
    } else {
        text
    }
}

/// "1.5×10⁶", "1.0×10⁶", "-2.00×10⁻⁷": `digits` significant digits, zeros
/// kept, plain rounding (9.96e5 at 2 digits is "1.0×10⁶"). The decimal comma is
/// applied afterwards.
fn format_scientific(value: f64, digits: usize) -> String {
    let text = format!("{value:.*e}", digits.max(1) - 1);
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    format!("{mantissa}×10{}", superscript(exponent))
}

/// The SI prefix of a power of ten that is a multiple of three, `None` beyond
/// yocto and yotta.
fn si_prefix(exponent: i32) -> Option<&'static str> {
    // µ is U+00B5 (the micro sign), the one the sample files and the fonts use.
    const PREFIXES: [&str; 17] = [
        "y", "z", "a", "f", "p", "n", "\u{b5}", "m", "", "k", "M", "G", "T", "P", "E", "Z", "Y",
    ];
    let index = exponent / 3 + 8;
    (exponent % 3 == 0 && (0..17).contains(&index)).then(|| PREFIXES[index as usize])
}

/// "250k", "1.5M", "3.3µ", "12n": the exponent a multiple of three (#689), the
/// mantissa from 1 to 999 with `digits` significant digits, zeros kept, the
/// integer part never rounded (250000 at 2 digits is "250k"). Beyond the
/// prefixes (±24) it falls back to "1.0×10³⁰".
fn format_engineering(value: f64, digits: usize) -> String {
    let digits = digits.max(1);
    let magnitude = value.abs();
    let sign = if value < 0.0 { "-" } else { "" };
    let exponent: i32 = format!("{magnitude:e}")
        .split_once('e')
        .and_then(|(_, exponent)| exponent.parse().ok())
        .unwrap_or(0);
    let mut engineering = exponent.div_euclid(3) * 3;
    let mantissa_of = |engineering: i32| {
        if engineering < 0 {
            magnitude * 10f64.powi(-engineering)
        } else {
            magnitude / 10f64.powi(engineering)
        }
    };
    let mut mantissa = mantissa_of(engineering);
    let mut integer_digits = (exponent - engineering + 1) as usize;
    let mut text = format!("{mantissa:.*}", digits.saturating_sub(integer_digits));
    let written = text.split('.').next().map_or(0, str::len);
    if written > integer_digits {
        if written >= 4 {
            // 999.96 rounds to 1000: the next prefix, "1.00M".
            engineering += 3;
            mantissa = mantissa_of(engineering);
            text = format!("{mantissa:.*}", digits - 1);
        } else {
            integer_digits = written;
            text = format!("{mantissa:.*}", digits.saturating_sub(integer_digits));
        }
    }
    match si_prefix(engineering) {
        Some(prefix) => format!("{sign}{text}{prefix}"),
        None => format_scientific(value, digits),
    }
}

/// A decade in engineering notation: "1M", "10M", "100k", "1m" (#689). Beyond
/// the prefixes it is the power of ten.
fn format_engineering_decade(exponent: i32) -> String {
    let engineering = exponent.div_euclid(3) * 3;
    match si_prefix(engineering) {
        Some(prefix) => format!("{}{prefix}", 10u32.pow((exponent - engineering) as u32)),
        None => format!("10{}", superscript(exponent)),
    }
}

/// An integer in Unicode superscript digits, with a superscript minus.
fn superscript(value: i32) -> String {
    const DIGITS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    let mut text = String::new();
    if value < 0 {
        text.push('⁻');
    }
    for digit in value.unsigned_abs().to_string().bytes() {
        text.push(DIGITS[usize::from(digit - b'0')]);
    }
    text
}

/// A data value written like a linear tick, with its own decimals (at most 9):
/// what a logarithmic label becomes when its exponent is not a whole number
/// and nobody told it the axis's decimals (#680), never a raw `f64`.
fn format_significant(value: f64) -> String {
    format_data_tick(value, decimals_for(&[value]).min(9))
}

/// A data value of a logarithmic axis written like a linear tick: `decimals`
/// inside [1e-4, 1e6), `e` notation outside, where the decimals of the axis
/// (at most 10) would round a tiny value to zero.
fn format_data_tick(value: f64, decimals: usize) -> String {
    if value != 0.0 && !(1e-4..1e6).contains(&value.abs()) {
        format_linear_tick(value, 20)
    } else {
        format_linear_tick(value, decimals)
    }
}

/// A number without useless zeros, and without surprise scientific notation.
fn format_plain(value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    let text = format!("{value}");
    // `{}` on an `f64` switches to scientific notation beyond 1e16; the
    // values this path sees are bounded by `snap_to_decades`.
    text
}

// ---------------------------------------------------------------------------
// The top axis in a unit derived from the bottom one (#657)
// ---------------------------------------------------------------------------

/// A band of the crossing case (a bottom range that holds 0 under `k / x`):
/// the part of the span, on each side of 0, left without ticks, where the
/// derived values would pile up.
const DERIVED_DEAD_ZONE: f64 = 50.0;

/// Majors a derived top axis wants from the round candidates (1, 2, 5, 3…)
/// before it falls back on the nice values of its unit.
const DERIVED_MIN_MAJORS: usize = 4;

/// The derived axis seen as an axis of its own: the scale `vs` its values are
/// ticked on, and its range in that scale's transformed space (increasing).
/// A linear bottom under `k * x` gives a Linear one, under `k / x` a Reciprocal
/// one (the bottom positions are `-x / k` there, evenly spaced); a logarithmic
/// bottom gives a Log one. The ticks, their labels and their collisions are
/// then the ones of that scale, written once (no private formatter).
struct DerivedAxis {
    vs: AxisTransform,
    vrange: (f64, f64),
    /// Linear bottom, `k / x`, range holding 0: the two branches are ticked by
    /// hand ([`crossing_ticks`]).
    crossing: bool,
    /// The bottom's data range (low, high).
    data: (f64, f64),
}

impl DerivedAxis {
    fn of(derivation: AxisDerivation, bottom: AxisTransform, range: (f64, f64)) -> Option<Self> {
        if !bottom.scale.allows_derived_top() {
            return None;
        }
        let (xa, xb) = (inverse(bottom, range.0), inverse(bottom, range.1));
        if !xa.is_finite() || !xb.is_finite() {
            return None;
        }
        let data = (xa.min(xb), xa.max(xb));
        let sorted = |a: f64, b: f64| (a.min(b), a.max(b));
        let k = derivation.constant();
        let linear = bottom.scale == AxisScale::Linear;
        if linear && !derivation.is_reciprocal() {
            let (va, vb) = (derivation.forward(xa)?, derivation.forward(xb)?);
            let vs = AxisTransform::from(AxisScale::Linear);
            return Some(Self {
                vs,
                vrange: sorted(va, vb),
                crossing: false,
                data,
            });
        }
        if linear {
            let vs = AxisTransform::from(AxisScale::Reciprocal);
            let crossing = xa == 0.0 || xb == 0.0 || (xa < 0.0) != (xb < 0.0);
            // -1 / v is -x / k: the bottom position, scaled.
            let vrange = if crossing {
                sorted(-xa / k, -xb / k)
            } else {
                sorted(
                    forward(vs, derivation.forward(xa)?)?,
                    forward(vs, derivation.forward(xb)?)?,
                )
            };
            return Some(Self {
                vs,
                vrange,
                crossing,
                data,
            });
        }
        let (va, vb) = (derivation.forward(xa)?, derivation.forward(xb)?);
        let vs = AxisTransform::from(AxisScale::Log);
        Some(Self {
            vs,
            vrange: sorted(forward(vs, va)?, forward(vs, vb)?),
            crossing: false,
            data,
        })
    }
}

/// The ticks of a range that holds 0 under `k / x`: numbers on both branches
/// (negative on the left), none at 0 itself nor in the band of a fiftieth of
/// the span around it. Returns `(x, v, rank)` of every round candidate.
fn crossing_ticks(derivation: AxisDerivation, (low, high): (f64, f64)) -> Vec<(f64, f64, u8)> {
    let k = derivation.constant();
    let span = high - low;
    let dead = span / DERIVED_DEAD_ZONE;
    if !span.is_finite() || span <= 0.0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut branch = |from: f64, to: f64| {
        // `from` and `to` are bottom values on one side of 0, `from` nearer 0.
        let (a, b) = (k / from, k / to);
        for (v, rank) in decade_candidates((a.min(b), a.max(b))) {
            if let Some(x) = derivation.inverse(v) {
                out.push((x, v, rank));
            }
        }
    };
    if high > dead {
        branch(dead.max(0.0), high);
    }
    if low < -dead {
        branch(-dead, low);
    }
    out
}

/// The ticks of the top axis of an ordinary layer when it shows a unit derived
/// point for point from the bottom axis (#657). The majors fall on **round
/// values of the derived unit**, so they are unevenly spaced along the bottom
/// axis; they are given as positions in the bottom's transformed space (what
/// the plot area maps), with the label of each. The numbers are written by
/// [`TickFormat`] of the derived axis, like any other axis.
#[derive(Debug, Clone)]
pub struct DerivedTicks {
    /// The bottom's transformed range the positions live in.
    range: (f64, f64),
    format: TickFormat,
    /// `(position, value in the transformed space of the derived axis)`,
    /// increasing in position.
    majors: Vec<(f64, f64)>,
    /// Indices of `majors`, most important first.
    order: Vec<usize>,
    minors: Vec<f64>,
    hidden: Vec<usize>,
    every: u32,
}

impl DerivedTicks {
    /// The ticks of the bottom range `range` (transformed space, either
    /// order), `labels` of them (see [`derived_tick_count`]); `minor_count`
    /// forces the subdivisions of a linear derived axis. Empty when the bottom
    /// scale cannot carry a derived axis, or the range has no image.
    pub fn new(
        derivation: AxisDerivation,
        bottom: impl Into<AxisTransform>,
        range: (f64, f64),
        labels: usize,
        minor_count: Option<u8>,
    ) -> Self {
        let bottom = bottom.into();
        let empty = |format: TickFormat| Self {
            range,
            format,
            majors: Vec::new(),
            order: Vec::new(),
            minors: Vec::new(),
            hidden: Vec::new(),
            every: 1,
        };
        let Some(axis) = DerivedAxis::of(derivation, bottom, range) else {
            return empty(TickFormat::new(AxisScale::Linear, (0.0, 1.0), 2));
        };
        let place = |vt: f64| -> Option<f64> {
            let x = derivation.inverse(inverse(axis.vs, vt))?;
            forward(bottom, x)
        };
        let (vt_majors, vt_order, vt_minors, format_range) = if axis.crossing {
            let mut ranked = crossing_ticks(derivation, axis.data);
            let middle = (axis.data.0 + axis.data.1) / 2.0;
            ranked.sort_by(|a, b| {
                a.2.cmp(&b.2)
                    .then((a.0 - middle).abs().total_cmp(&(b.0 - middle).abs()))
            });
            ranked.dedup_by(|a, b| a.0 == b.0);
            let split = ranked.len().min(labels);
            let vt = |&(_, v, _): &(f64, f64, u8)| forward(axis.vs, v);
            let order: Vec<f64> = ranked[..split].iter().filter_map(vt).collect();
            let mut majors = order.clone();
            majors.sort_by(f64::total_cmp);
            let minors: Vec<f64> = ranked[split..].iter().filter_map(vt).collect();
            (majors, order, minors, axis.vrange)
        } else if ticks_as_data(axis.vs, axis.vrange) {
            let floor = labels.clamp(2, DERIVED_MIN_MAJORS);
            let ticks = uneven_ticks_with_floor(axis.vs, axis.vrange, labels, 1.0, floor);
            (ticks.majors, ticks.order, ticks.minors, axis.vrange)
        } else {
            let majors = key_points(axis.vs, axis.vrange, labels);
            let minors = minor_key_points(axis.vs, axis.vrange, minor_count, labels);
            (majors.clone(), majors, minors, axis.vrange)
        };
        let mut majors: Vec<(f64, f64)> = vt_majors
            .iter()
            .filter_map(|&vt| place(vt).map(|position| (position, vt)))
            .collect();
        majors.sort_by(|a, b| a.0.total_cmp(&b.0));
        let order = vt_order
            .iter()
            .filter_map(|&vt| majors.iter().position(|major| major.1 == vt))
            .collect();
        let minors: Vec<f64> = vt_minors.into_iter().filter_map(place).collect();
        Self {
            range,
            format: TickFormat::scaled(axis.vs, format_range, labels, 1.0),
            majors,
            order,
            minors,
            hidden: Vec::new(),
            every: 1,
        }
    }

    /// The major ticks, as positions in the bottom's transformed space.
    pub fn majors(&self) -> Vec<f64> {
        self.majors.iter().map(|major| major.0).collect()
    }

    /// The minor ticks, same space.
    pub fn minors(&self) -> Vec<f64> {
        self.minors.clone()
    }

    /// Writes the labels in the notation and digits of the **top** axis (#689),
    /// never the bottom's.
    pub fn with_notation(mut self, notation: TickNotation, digits: usize) -> Self {
        self.format = self.format.with_notation(notation, digits);
        self
    }

    /// Writes the comma as the decimal separator (graph setting).
    pub fn with_decimal_comma(mut self, comma: bool) -> Self {
        self.format = self.format.with_decimal_comma(comma);
        self
    }

    /// Writes only one number in `every`, counted along the majors.
    pub fn with_label_every(mut self, every: u8) -> Self {
        self.every = u32::from(every.max(1));
        self
    }

    /// Drops the labels that would touch another, the most important kept
    /// first (the round decades, then 2 and 5, then the rest); the tick of a
    /// dropped label stays, unlabelled. `length` is the bottom axis length in
    /// pixels and `extent` measures a text along it.
    pub fn with_collisions(mut self, length: f64, extent: &dyn Fn(&str) -> f64) -> Self {
        let span = self.range.1 - self.range.0;
        if !length.is_finite() || length <= 0.0 || !span.is_finite() || span == 0.0 {
            return self;
        }
        let mut kept: Vec<(f64, f64)> = Vec::new();
        let mut hidden = Vec::new();
        for &index in &self.order {
            let (position, vt) = self.majors[index];
            let text = self.format.format(vt);
            if text.is_empty() {
                continue;
            }
            let at = ((position - self.range.0) / span * length).abs();
            let size = extent(&text);
            let clear = kept
                .iter()
                .all(|&(other, wide)| (at - other).abs() >= (size + wide) / 2.0 + MIN_LABEL_GAP);
            if clear {
                kept.push((at, size));
            } else {
                hidden.push(index);
            }
        }
        self.hidden = hidden;
        self
    }

    /// The label of the tick at `position` (empty where nothing is written).
    pub fn label(&self, position: f64) -> String {
        let tolerance = 1e-9 * (1.0 + position.abs());
        let Some(index) = self
            .majors
            .iter()
            .position(|major| (major.0 - position).abs() <= tolerance)
        else {
            return String::new();
        };
        if index % self.every as usize != 0 || self.hidden.contains(&index) {
            return String::new();
        }
        self.format.format(self.majors[index].1)
    }
}

/// The tick count of the derived top axis of `length` pixels: the one count
/// for its labels, marks and minor ticks ([`tick_count`] on the derived axis,
/// the labels measured by `extent`). The bottom axis keeps its own.
pub fn derived_tick_count(
    derivation: AxisDerivation,
    bottom: impl Into<AxisTransform>,
    range: (f64, f64),
    length: f64,
    decimal_comma: bool,
    form: LabelForm,
    extent: &dyn Fn(&str) -> f64,
) -> usize {
    match DerivedAxis::of(derivation, bottom.into(), range) {
        // The factor of the bottom never applies to the derived axis (#657);
        // the notation and digits are those of the top axis (#689).
        Some(axis) => tick_count_scaled(
            axis.vs,
            axis.vrange,
            length,
            AxisDirection::Horizontal,
            decimal_comma,
            1.0,
            form,
            extent,
        ),
        None => DEFAULT_LABELS,
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn one_number_in_n_is_written_starting_with_the_first() {
        let range = (0.0, 10.0);
        let all = TickFormat::new(AxisScale::Linear, range, DEFAULT_LABELS);
        let thin = all.clone().with_label_every(3, range, DEFAULT_LABELS);
        let shown: Vec<f64> = linear_key_points(range, DEFAULT_LABELS)
            .into_iter()
            .filter(|&t| !thin.format(t).is_empty())
            .collect();
        assert_eq!(shown, vec![0.0, 3.0, 6.0, 9.0]);
        assert_eq!(
            all.clone()
                .with_label_every(1, range, DEFAULT_LABELS)
                .format(1.0),
            "1"
        );
        assert_eq!(
            all.with_label_every(0, range, DEFAULT_LABELS).format(1.0),
            "1"
        );
    }

    #[test]
    fn a_number_of_minor_ticks_forces_the_subdivisions() {
        let minor = minor_key_points(AxisScale::Linear, (0.0, 10.0), Some(1), DEFAULT_LABELS);
        assert_eq!(minor.len(), 10, "one in the middle of each step");
        assert!((minor[0] - 0.5).abs() < 1e-9);
        let nine = minor_key_points(AxisScale::Linear, (0.0, 10.0), Some(9), DEFAULT_LABELS);
        assert_eq!(nine.len(), 90);
    }

    fn approx(points: &[f64], wanted: &[f64]) -> bool {
        points.len() == wanted.len() && points.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-9)
    }

    #[test]
    fn linear_minor_ticks_cut_the_step_in_five() {
        let minor = minor_key_points(AxisScale::Linear, (0.0, 10.0), None, DEFAULT_LABELS);
        assert_eq!(minor.len(), 40);
        assert!(approx(&minor[..4], &[0.2, 0.4, 0.6, 0.8]));
        let majors = linear_key_points((0.0, 10.0), DEFAULT_LABELS);
        assert!(minor
            .iter()
            .all(|m| majors.iter().all(|major| (major - m).abs() > 1e-9)));
    }

    #[test]
    fn a_step_with_mantissa_two_is_cut_in_four() {
        let majors = linear_key_points((0.0, 1.6), DEFAULT_LABELS);
        assert!((majors[1] - majors[0] - 0.2).abs() < 1e-9, "{majors:?}");
        let minor = minor_key_points(AxisScale::Linear, (0.0, 1.6), None, DEFAULT_LABELS);
        assert_eq!(minor.len(), 24);
        assert!(approx(&minor[..3], &[0.05, 0.1, 0.15]));
    }

    #[test]
    fn minor_ticks_extend_to_the_bounds() {
        let minor = minor_key_points(AxisScale::Linear, (-0.5, 10.5), None, DEFAULT_LABELS);
        assert!(minor.iter().any(|m| (m + 0.4).abs() < 1e-9));
        assert!(minor.iter().any(|m| (m - 10.4).abs() < 1e-9));
        assert!(minor.iter().all(|m| (-0.5..=10.5).contains(m)));
    }

    #[test]
    fn an_inverted_axis_has_the_same_minor_ticks() {
        let mut direct = minor_key_points(AxisScale::Linear, (0.0, 10.0), None, DEFAULT_LABELS);
        let mut inverse = minor_key_points(AxisScale::Linear, (10.0, 0.0), None, DEFAULT_LABELS);
        direct.sort_by(f64::total_cmp);
        inverse.sort_by(f64::total_cmp);
        assert!(approx(&direct, &inverse));
    }

    #[test]
    fn logarithmic_minor_ticks_are_the_multiples_from_two_to_nine() {
        let minor = minor_key_points(AxisScale::Log, (0.0, 3.0), None, 4);
        assert_eq!(minor.len(), 24);
        assert!((minor[0] - 2f64.log10()).abs() < 1e-9);
        assert!((minor[7] - 9f64.log10()).abs() < 1e-9);
        assert!((minor[8] - (1.0 + 2f64.log10())).abs() < 1e-9);
    }

    #[test]
    fn beyond_a_decade_of_step_the_minor_ticks_are_the_interleaved_decades() {
        let majors = linear_key_points((0.0, 20.0), max_label_count(AxisScale::Log, (0.0, 20.0)));
        assert!(majors[1] - majors[0] >= 1.5, "{majors:?}");
        let minor = minor_key_points(AxisScale::Log, (0.0, 20.0), None, DEFAULT_LABELS);
        assert!(!minor.is_empty());
        assert!(minor.iter().all(|m| (m - m.round()).abs() < 1e-9));
        assert!(minor
            .iter()
            .all(|m| majors.iter().all(|major| (major - m).abs() > 1e-9)));
    }

    #[test]
    fn a_degenerate_interval_has_no_minor_ticks() {
        assert!(minor_key_points(AxisScale::Linear, (5.0, 5.0), None, DEFAULT_LABELS).is_empty());
        assert!(
            minor_key_points(AxisScale::Linear, (f64::NAN, 1.0), None, DEFAULT_LABELS).is_empty()
        );
    }
    use super::*;

    #[test]
    fn linear_is_the_identity() {
        assert_eq!(forward(AxisScale::Linear, -3.5), Some(-3.5));
        assert_eq!(inverse(AxisScale::Linear, -3.5), -3.5);
    }

    #[test]
    fn log_rejects_what_has_no_image() {
        assert_eq!(forward(AxisScale::Log, 0.0), None);
        assert_eq!(forward(AxisScale::Log, -1.0), None);
        assert_eq!(forward(AxisScale::Log, f64::NAN), None);
        assert_eq!(forward(AxisScale::Log, f64::INFINITY), None);
        assert_eq!(forward(AxisScale::Log, 100.0), Some(2.0));
    }

    #[test]
    fn the_non_finite_also_disappears_in_linear() {
        // Same rule on both sides: what has no place on the axis does not go
        // on it, and it is not an error.
        assert_eq!(forward(AxisScale::Linear, f64::NAN), None);
        assert_eq!(forward(AxisScale::Linear, f64::NEG_INFINITY), None);
    }

    #[test]
    fn every_scale_round_trips_inside_its_domain() {
        for scale in AxisScale::ALL {
            for value in [0.001, 0.5, 1.0, 2.0, 7.389, 1234.5] {
                if !AxisTransform::from(scale).accepts(value) {
                    continue;
                }
                let t = forward(scale, value).expect("inside the domain");
                let back = inverse(scale, t);
                assert!(
                    (back - value).abs() <= 1e-9 * value.abs(),
                    "{scale:?} {value}"
                );
            }
        }
    }

    #[test]
    fn ln_and_log2_refuse_what_log_refuses() {
        for scale in [AxisScale::Ln, AxisScale::Log2] {
            assert_eq!(forward(scale, 0.0), None, "{scale:?}");
            assert_eq!(forward(scale, -1.0), None, "{scale:?}");
            assert_eq!(forward(scale, f64::NAN), None, "{scale:?}");
        }
        assert_eq!(forward(AxisScale::Ln, 1.0), Some(0.0));
        assert_eq!(forward(AxisScale::Log2, 8.0), Some(3.0));
    }

    #[test]
    fn ln_and_log2_place_a_point_where_log_does() {
        // The same data window gives the same fraction on the three axes.
        let fraction = |scale: AxisScale| {
            let (lo, hi) = (forward(scale, 1.0)?, forward(scale, 1000.0)?);
            Some((forward(scale, 10.0)? - lo) / (hi - lo))
        };
        let log = fraction(AxisScale::Log).unwrap();
        for scale in [AxisScale::Ln, AxisScale::Log2] {
            assert!((fraction(scale).unwrap() - log).abs() < 1e-12, "{scale:?}");
        }
    }

    #[test]
    fn ln_ticks_are_the_powers_of_e() {
        let labels = |range| {
            axis_ticks(
                AxisScale::Ln,
                range,
                false,
                600.0,
                AxisDirection::Horizontal,
                &|text: &str| text.chars().count() as f64 * 7.0,
            )
        };
        let ticks = labels((std::f64::consts::E.powi(-1), std::f64::consts::E.powi(3)));
        let names: Vec<&str> = ticks.iter().map(|(_, label)| label.as_str()).collect();
        assert_eq!(names, ["e⁻¹", "e⁰", "e¹", "e²", "e³"]);
        for ((value, _), n) in ticks.iter().zip(-1..) {
            assert!((value - std::f64::consts::E.powi(n)).abs() < 1e-9);
        }
    }

    #[test]
    fn log2_ticks_are_the_powers_of_two() {
        let ticks = axis_ticks(
            AxisScale::Log2,
            (0.5, 16.0),
            false,
            600.0,
            AxisDirection::Horizontal,
            &|text: &str| text.chars().count() as f64 * 7.0,
        );
        let names: Vec<&str> = ticks.iter().map(|(_, label)| label.as_str()).collect();
        assert_eq!(names, ["0.5", "1", "2", "4", "8", "16"]);
        assert_eq!(format_tick(AxisScale::Log2, 21.0), "2²¹");
        assert_eq!(format_tick(AxisScale::Log2, -7.0), "2⁻⁷");
        assert_eq!(format_tick(AxisScale::Log2, 20.0), "1048576");
    }

    #[test]
    fn linear_and_log_labels_are_unchanged() {
        assert_eq!(format_tick(AxisScale::Linear, 2.5), "2.5");
        assert_eq!(format_tick(AxisScale::Log, 3.0), "1000");
        assert_eq!(format_tick(AxisScale::Log, 7.0), "1e7");
    }

    #[test]
    fn log_bounds_snap_to_decades() {
        assert_eq!(snap_to_decades((0.3, 2.7)), (0.0, 3.0));
        // A degenerate interval must remain an interval.
        assert_eq!(snap_to_decades((2.0, 2.0)), (2.0, 3.0));
        // An inverted axis keeps its direction.
        assert_eq!(snap_to_decades((2.7, 0.3)), (3.0, 0.0));
    }

    #[test]
    fn oversized_bounds_are_capped() {
        let (lo, hi) = snap_to_decades((-1e300, 1e300));
        assert!(lo >= -300.0 && hi <= 301.0 && lo < hi, "{lo}..{hi}");
        assert!(inverse(AxisScale::Log, hi).is_finite() || hi > 300.0);
    }

    #[test]
    fn a_log_tick_reads_as_a_number() {
        assert_eq!(format_tick(AxisScale::Log, 0.0), "1");
        assert_eq!(format_tick(AxisScale::Log, 2.0), "100");
        assert_eq!(format_tick(AxisScale::Log, -2.0), "0.01");
        assert_eq!(format_tick(AxisScale::Log, 9.0), "1e9");
    }

    #[test]
    fn a_non_integer_log_tick_returns_its_value() {
        let label = format_tick(AxisScale::Log, 0.5);
        assert!(label.starts_with("3.16"), "{label}");
        assert!(label.len() <= 11, "{label}");
    }

    // Sub-decade logarithmic axes write data values (#680).

    fn lg(value: f64) -> f64 {
        value.log10()
    }

    fn data_values(scale: AxisScale, range: (f64, f64), labels: usize) -> Vec<f64> {
        key_points(scale, range, labels)
            .into_iter()
            .map(|t| inverse(scale, t))
            .collect()
    }

    fn labels_of(scale: AxisScale, range: (f64, f64), labels: usize) -> Vec<String> {
        let format = TickFormat::new(scale, range, labels);
        key_points(scale, range, labels)
            .into_iter()
            .map(|t| format.format(t))
            .collect()
    }

    #[test]
    fn a_log_axis_over_two_to_seven_has_a_tick_on_each_integer() {
        let values = data_values(AxisScale::Log, (lg(2.0), lg(7.0)), 11);
        let wanted = [2.0, 3.0, 4.0, 5.0, 6.0, 7.0];
        assert_eq!(values.len(), 6, "{values:?}");
        assert!(
            values.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-9),
            "{values:?}"
        );
    }

    #[test]
    fn a_sub_decade_log_axis_asks_for_the_default_count_and_writes_integers() {
        let range = (lg(2.0), lg(7.0));
        assert_eq!(max_label_count(AxisScale::Log, range), 11);
        let ticks = axis_ticks(
            AxisScale::Log,
            (2.0, 7.0),
            false,
            600.0,
            AxisDirection::Vertical,
            &tall,
        );
        let labels: Vec<&str> = ticks.iter().map(|(_, text)| text.as_str()).collect();
        assert_eq!(labels, ["2", "3", "4", "5", "6", "7"]);
    }

    /// #685: a log axis under two decades (0.02 to 1.5, 0.5 to 50) writes round
    /// values, each without useless zeros, never a half decade (0.0316227766…).
    #[test]
    fn a_log_axis_under_two_decades_writes_short_round_values() {
        for (low, high, wanted) in [
            (0.02, 1.5, &["0.02", "0.05", "0.1", "0.2", "0.5", "1"][..]),
            (0.5, 50.0, &["0.5", "1", "2", "5", "10", "20", "50"][..]),
        ] {
            let labels: Vec<String> = axis_ticks(
                AxisScale::Log,
                (low, high),
                false,
                600.0,
                AxisDirection::Vertical,
                &tall,
            )
            .into_iter()
            .map(|(_, text)| text)
            .filter(|text| !text.is_empty())
            .collect();
            for label in wanted {
                assert!(
                    labels.iter().any(|l| l == label),
                    "{low}..{high}: {labels:?}"
                );
            }
            assert!(
                labels.iter().all(|l| l.len() <= 4),
                "{low}..{high}: {labels:?}"
            );
        }
    }

    #[test]
    fn sub_decade_log_labels_use_e_notation_out_of_the_linear_range() {
        let small = labels_of(AxisScale::Log, (lg(2e-13), lg(7e-13)), 11);
        assert!(small.iter().all(|l| l != "0" && !l.is_empty()), "{small:?}");
        assert!(small.iter().any(|l| l == "2e-13"), "{small:?}");
        let large = labels_of(AxisScale::Log, (lg(2e8), lg(7e8)), 11);
        assert!(large.iter().any(|l| l == "2e8"), "{large:?}");
        assert!(large.iter().all(|l| l.contains('e')), "{large:?}");
    }

    #[test]
    fn the_decimal_comma_applies_to_sub_decade_log_labels() {
        let range = (lg(2.1), lg(2.9));
        let format = TickFormat::new(AxisScale::Log, range, 6).with_decimal_comma(true);
        let labels: Vec<String> = key_points(AxisScale::Log, range, 6)
            .into_iter()
            .map(|t| format.format(t))
            .collect();
        assert!(labels.iter().any(|l| l == "2,2"), "{labels:?}");
    }

    #[test]
    fn a_short_sub_decade_log_axis_blanks_the_colliding_labels() {
        let ticks = axis_ticks(
            AxisScale::Log,
            (2.0, 7.0),
            false,
            70.0,
            AxisDirection::Vertical,
            &tall,
        );
        let shown: Vec<&str> = ticks
            .iter()
            .map(|(_, text)| text.as_str())
            .filter(|text| !text.is_empty())
            .collect();
        assert!(shown.len() >= 2 && shown.len() < ticks.len(), "{ticks:?}");
        assert!(shown.contains(&"2"), "{ticks:?}");
        assert!(shown.contains(&"5"), "{ticks:?}");
    }

    #[test]
    fn a_very_narrow_log_axis_writes_plotters_nice_data_values() {
        let labels = labels_of(AxisScale::Log, (lg(2.1), lg(2.9)), 6);
        assert!(labels.len() >= 2, "{labels:?}");
        assert!(labels.iter().any(|l| l == "2.2"), "{labels:?}");
        assert!(labels.iter().any(|l| l == "2.4"), "{labels:?}");
        let mut unique = labels.clone();
        unique.dedup();
        assert_eq!(unique, labels, "{labels:?}");
    }

    #[test]
    fn ln_and_log2_sub_power_axes_write_short_data_values() {
        let ln = labels_of(AxisScale::Ln, (2f64.ln(), 7f64.ln()), 11);
        assert_eq!(ln, ["2", "3", "4", "5", "6", "7"]);
        let binary = labels_of(AxisScale::Log2, (2f64.log2(), 3f64.log2()), 11);
        assert!(binary.iter().any(|l| l == "2.2"), "{binary:?}");
        for label in ln.iter().chain(&binary) {
            assert!(label.len() <= 12, "{label}");
        }
    }

    #[test]
    fn one_decade_writes_data_values_and_two_decades_write_powers() {
        let one = labels_of(AxisScale::Log, (0.0, 1.0), 11);
        for wanted in ["1", "2", "5", "10"] {
            assert!(one.iter().any(|l| l == wanted), "{one:?}");
        }
        assert!(ticks_as_data(AxisScale::Log, (0.0, 1.0)));
        assert!(!ticks_as_data(AxisScale::Log, (0.0, 2.0)));
        let two = labels_of(AxisScale::Log, (0.0, 2.0), 3);
        assert_eq!(two, ["1", "10", "100"]);
        // The test is reversible and does not depend on the order of the bounds.
        assert!(!ticks_as_data(AxisScale::Log, (2.0, 0.0)));
        assert!(ticks_as_data(AxisScale::Log, (1.0, 0.0)));
    }

    #[test]
    fn a_power_axis_never_gets_a_half_step() {
        let mut ranges = Vec::new();
        for low in 0..40 {
            for span in 0..30 {
                let low = -1.0 + f64::from(low) * 0.05;
                ranges.push((low, low + 2.0 + f64::from(span) * 0.1));
            }
        }
        let mut guarded = 0;
        for range in ranges {
            if ticks_as_data(AxisScale::Log, range) {
                continue;
            }
            for labels in 2..=11 {
                let plotters = linear_key_points(range, labels);
                if plotters.iter().any(|t| (t - t.round()).abs() > 1e-9) {
                    guarded += 1;
                }
                for point in key_points(AxisScale::Log, range, labels) {
                    assert!(
                        (point - point.round()).abs() < 1e-9,
                        "{range:?} {labels}: {point}"
                    );
                }
            }
        }
        assert!(guarded > 0, "the guard is never exercised");
    }

    #[test]
    fn a_ticked_range_imposes_the_data_ticks_of_a_sub_decade_log_axis() {
        use plotters::coord::ranged1d::{BoldPoints, Ranged};
        let range = (lg(2.0), lg(7.0));
        let ticked = TickedRange::new(AxisScale::Log, range, 11, true);
        assert_eq!(
            ticked.key_points(BoldPoints(11)),
            key_points(AxisScale::Log, range, 11)
        );
    }

    #[test]
    fn a_sub_decade_log_axis_has_minor_ticks_for_the_left_out_integers() {
        let range = (lg(2.0), lg(7.0));
        let minor = minor_key_points(AxisScale::Log, range, None, 2);
        let values: Vec<f64> = minor.iter().map(|&t| inverse(AxisScale::Log, t)).collect();
        assert!(approx(&values, &[3.0, 4.0, 6.0, 7.0]), "{values:?}");
    }

    #[test]
    fn label_every_counts_along_the_data_ticks_of_a_sub_decade_axis() {
        let range = (lg(2.0), lg(7.0));
        let thin = TickFormat::new(AxisScale::Log, range, 11).with_label_every(2, range, 11);
        let shown = key_points(AxisScale::Log, range, 11)
            .into_iter()
            .filter(|&t| !thin.format(t).is_empty())
            .count();
        assert_eq!(shown, 3);
    }

    #[test]
    fn the_number_of_ticks_follows_the_decades() {
        assert_eq!(decade_label_count((0.0, 3.0)), 4);
        assert_eq!(decade_label_count((0.0, 40.0)), 11);
        assert_eq!(decade_label_count((1.0, 1.0)), 2);
    }

    fn ticks(range: (f64, f64)) -> Vec<String> {
        let format = TickFormat::new(AxisScale::Linear, range, DEFAULT_LABELS);
        linear_key_points(range, DEFAULT_LABELS)
            .into_iter()
            .map(|t| format.format(t))
            .collect()
    }

    #[test]
    fn integer_ticks_are_written_without_decimals() {
        let labels = ticks((-40.0, 840.0));
        assert!(labels.contains(&"0".to_owned()), "{labels:?}");
        assert!(labels.contains(&"200".to_owned()), "{labels:?}");
        assert!(labels.iter().all(|l| !l.contains('.')), "{labels:?}");
    }

    #[test]
    fn fractional_ticks_keep_the_same_number_of_decimals() {
        let labels = ticks((-0.6, 0.6));
        assert!(labels.contains(&"0.0".to_owned()), "{labels:?}");
        assert!(labels.contains(&"-0.2".to_owned()), "{labels:?}");
        assert!(labels
            .iter()
            .all(|l| l.ends_with(|c: char| c.is_ascii_digit())));
    }

    #[test]
    fn a_zero_has_no_sign() {
        assert_eq!(format_linear_tick(-0.0, 0), "0");
        assert_eq!(format_linear_tick(-1e-12, 1), "0.0");
        assert_eq!(format_linear_tick(-2.0, 0), "-2");
    }

    #[test]
    fn the_comma_replaces_the_point_in_ticks() {
        let linear_format = TickFormat::new(AxisScale::Linear, (0.0, 1.0), DEFAULT_LABELS);
        let comma_format = linear_format.clone().with_decimal_comma(true);
        assert_eq!(linear_format.format(0.5), "0.5");
        assert_eq!(comma_format.format(0.5), "0,5");
        // A log scale also writes its decimal powers with the comma.
        let log = TickFormat::new(AxisScale::Log, (-2.0, 2.0), 5).with_decimal_comma(true);
        assert_eq!(log.format(-1.0), "0,1");
    }

    #[test]
    fn the_ticks_of_a_linear_axis_are_the_pipeline_ones() {
        let range = (0.0, 10.0);
        let ticks = axis_ticks(
            AxisScale::Linear,
            range,
            false,
            2000.0,
            AxisDirection::Horizontal,
            &|s| 7.0 * s.len() as f64,
        );
        let expected = linear_key_points(range, DEFAULT_LABELS);
        assert!(expected.len() > 2, "{expected:?}");
        assert_eq!(ticks.iter().map(|t| t.0).collect::<Vec<_>>(), expected);
        assert_eq!(ticks.first().map(|t| t.1.as_str()), Some("0"));
        assert_eq!(ticks.last().map(|t| t.1.as_str()), Some("10"));
    }

    #[test]
    fn an_inverted_axis_has_the_same_ticks() {
        let sorted = |range| {
            let mut values: Vec<f64> = axis_ticks(
                AxisScale::Linear,
                range,
                false,
                2000.0,
                AxisDirection::Horizontal,
                &|s| 7.0 * s.len() as f64,
            )
            .iter()
            .map(|t| t.0)
            .collect();
            values.sort_by(f64::total_cmp);
            values
        };
        let (forward_ticks, reversed_ticks) = (sorted((0.0, 10.0)), sorted((10.0, 0.0)));
        assert!(forward_ticks.len() > 2);
        assert_eq!(forward_ticks, reversed_ticks);
    }

    #[test]
    fn logarithmic_ticks_are_the_decades() {
        let ticks = axis_ticks(
            AxisScale::Log,
            (1.0, 1000.0),
            false,
            2000.0,
            AxisDirection::Horizontal,
            &|s| 7.0 * s.len() as f64,
        );
        let data: Vec<f64> = ticks.iter().map(|t| t.0.round()).collect();
        assert_eq!(data, vec![1.0, 10.0, 100.0, 1000.0]);
        let labels: Vec<&str> = ticks.iter().map(|t| t.1.as_str()).collect();
        assert_eq!(labels, ["1", "10", "100", "1000"]);
    }

    #[test]
    fn the_decimal_comma_follows_the_setting() {
        let range = (0.0, 1.0);
        let dotted = axis_ticks(
            AxisScale::Linear,
            range,
            false,
            2000.0,
            AxisDirection::Horizontal,
            &|s| 7.0 * s.len() as f64,
        );
        let comma = axis_ticks(
            AxisScale::Linear,
            range,
            true,
            2000.0,
            AxisDirection::Horizontal,
            &|s| 7.0 * s.len() as f64,
        );
        assert!(dotted.iter().any(|t| t.1 == "0.5"), "{dotted:?}");
        assert!(comma.iter().any(|t| t.1 == "0,5"), "{comma:?}");
        assert!(comma.iter().all(|t| !t.1.contains('.')), "{comma:?}");
    }

    #[test]
    fn a_bound_without_image_gives_no_ticks() {
        assert!(axis_ticks(
            AxisScale::Log,
            (0.0, 100.0),
            false,
            2000.0,
            AxisDirection::Horizontal,
            &|s| 7.0 * s.len() as f64
        )
        .is_empty());
        assert!(axis_ticks(
            AxisScale::Log,
            (-5.0, 100.0),
            false,
            2000.0,
            AxisDirection::Horizontal,
            &|s| 7.0 * s.len() as f64
        )
        .is_empty());
        assert!(axis_ticks(
            AxisScale::Linear,
            (0.0, f64::NAN),
            false,
            2000.0,
            AxisDirection::Horizontal,
            &|s| 7.0 * s.len() as f64
        )
        .is_empty());
    }

    /// Width of a label for these tests: 7 px a character.
    fn wide(text: &str) -> f64 {
        7.0 * text.chars().count() as f64
    }

    /// Height of a label for these tests.
    fn tall(_: &str) -> f64 {
        14.0
    }

    /// The labels of `count` ticks of `range`, as `(pixel, size along the axis)`.
    fn placed(
        scale: AxisScale,
        range: (f64, f64),
        count: usize,
        length: f64,
        extent: &dyn Fn(&str) -> f64,
    ) -> Vec<(f64, f64)> {
        let format = TickFormat::new(scale, range, count);
        let mut marks: Vec<(f64, f64)> = linear_key_points(range, count)
            .into_iter()
            .map(|t| {
                (
                    (t - range.0) / (range.1 - range.0) * length,
                    extent(&format.format(t)),
                )
            })
            .collect();
        marks.sort_by(|a, b| a.0.total_cmp(&b.0));
        marks
    }

    fn assert_apart(marks: &[(f64, f64)]) {
        for pair in marks.windows(2) {
            assert!(
                pair[1].0 - pair[0].0 >= (pair[0].1 + pair[1].1) / 2.0 + MIN_LABEL_GAP,
                "{marks:?}"
            );
        }
    }

    #[test]
    fn a_narrow_horizontal_axis_asks_for_fewer_ticks_that_do_not_touch() {
        let range = (-67.5, 317.5);
        let count = tick_count(
            AxisScale::Linear,
            range,
            120.0,
            AxisDirection::Horizontal,
            false,
            &wide,
        );
        assert!(count < DEFAULT_LABELS, "{count}");
        assert_apart(&placed(AxisScale::Linear, range, count, 120.0, &wide));
    }

    #[test]
    fn the_default_one_cell_graph_keeps_its_eleven_ticks() {
        // The frame of a default graph (`FALLBACK_FRAME`: 392 x 284).
        for range in [(0.0, 10.0), (-67.5, 317.5), (0.0, 1.0), (-5.0, 105.0)] {
            let x = tick_count(
                AxisScale::Linear,
                range,
                392.0,
                AxisDirection::Horizontal,
                false,
                &wide,
            );
            let y = tick_count(
                AxisScale::Linear,
                range,
                284.0,
                AxisDirection::Vertical,
                false,
                &tall,
            );
            assert_eq!((x, y), (DEFAULT_LABELS, DEFAULT_LABELS), "{range:?}");
        }
        // And the legacy page (480 x 360 with a title): its plot area is shorter.
        let legacy = tick_count(
            AxisScale::Linear,
            (0.0, 10.0),
            240.0,
            AxisDirection::Vertical,
            false,
            &tall,
        );
        assert_eq!(legacy, DEFAULT_LABELS);
    }

    #[test]
    fn long_labels_take_ticks_away_after_the_density() {
        // "1234.55" is 49 px wide: with eleven ticks on a 392 px axis (39 px
        // each) the numbers touch although the density alone allows them.
        let range = (1234.5, 1234.9);
        let count = tick_count(
            AxisScale::Linear,
            range,
            392.0,
            AxisDirection::Horizontal,
            false,
            &wide,
        );
        assert!(count < DEFAULT_LABELS, "{count}");
        assert_apart(&placed(AxisScale::Linear, range, count, 392.0, &wide));
    }

    #[test]
    fn a_short_vertical_axis_uses_the_text_height() {
        let range = (0.0, 100.0);
        let count = tick_count(
            AxisScale::Linear,
            range,
            90.0,
            AxisDirection::Vertical,
            false,
            &tall,
        );
        assert!(count < DEFAULT_LABELS, "{count}");
        assert_apart(&placed(AxisScale::Linear, range, count, 90.0, &tall));
    }

    #[test]
    fn a_dense_logarithmic_axis_labels_fewer_decades() {
        let range = (-6.0, 6.0);
        assert_eq!(max_label_count(AxisScale::Log, range), 11);
        let count = tick_count(
            AxisScale::Log,
            range,
            150.0,
            AxisDirection::Horizontal,
            false,
            &wide,
        );
        assert!(count < 11, "{count}");
        assert_apart(&placed(AxisScale::Log, range, count, 150.0, &wide));
        // A long axis keeps one tick per decade, as before.
        let few = (0.0, 3.0);
        assert_eq!(
            tick_count(
                AxisScale::Log,
                few,
                392.0,
                AxisDirection::Horizontal,
                false,
                &wide
            ),
            4
        );
    }

    #[test]
    fn a_degenerate_axis_keeps_the_upper_bound() {
        for (range, length) in [
            ((1.0, 1.0), 200.0),
            ((0.0, 10.0), 0.0),
            ((0.0, f64::NAN), 200.0),
        ] {
            assert_eq!(
                tick_count(
                    AxisScale::Linear,
                    range,
                    length,
                    AxisDirection::Horizontal,
                    false,
                    &wide
                ),
                DEFAULT_LABELS
            );
        }
    }

    // -- reciprocal, probability, probit, logit (#656) ---------------------

    const NEW_SCALES: [AxisScale; 5] = [
        AxisScale::Reciprocal,
        AxisScale::OffsetReciprocal,
        AxisScale::Probability,
        AxisScale::Probit,
        AxisScale::Logit,
    ];

    fn inside_values(scale: AxisScale) -> Vec<f64> {
        match scale.domain() {
            stokesforge_plot::ScaleDomain::Fraction => {
                vec![1e-6, 0.001, 0.05, 0.3, 0.5, 0.9, 0.975, 0.999, 0.999999]
            }
            _ => vec![-1000.0, -5.0, -0.5, 0.25, 1.0, 40.0, 5000.0],
        }
    }

    /// Every new scale comes back from its own image.
    #[test]
    fn the_new_scales_round_trip() {
        for scale in NEW_SCALES {
            for value in inside_values(scale) {
                let t = forward(scale, value).expect("inside the domain");
                let back = inverse(scale, t);
                assert!(
                    (back - value).abs() <= 1e-9 * value.abs().max(1e-3),
                    "{scale:?} {value} -> {t} -> {back}"
                );
            }
        }
    }

    /// The pole of each scale has no image, nor has anything out of the
    /// domain.
    #[test]
    fn the_poles_and_the_bounds_have_no_image() {
        assert_eq!(forward(AxisScale::Reciprocal, 0.0), None);
        let offset = AxisTransform::new(AxisScale::OffsetReciprocal, 273.15);
        assert_eq!(forward(offset, -273.15), None);
        assert!(forward(offset, 0.0).is_some());
        for scale in [AxisScale::Probability, AxisScale::Probit, AxisScale::Logit] {
            for value in [0.0, 1.0, -0.1, 1.5, f64::NAN] {
                assert_eq!(forward(scale, value), None, "{scale:?} {value}");
            }
        }
    }

    /// Increasing in the data: "From" stays on the left. Plain 1/x would
    /// reverse the axis and `explicit_range` would then read the range upside
    /// down without a word.
    #[test]
    fn every_new_scale_increases_with_the_data() {
        for scale in NEW_SCALES {
            let mut previous = f64::NEG_INFINITY;
            let mut values = inside_values(scale);
            values.sort_by(f64::total_cmp);
            // One side of the pole only: the sign of the data decides.
            let shift = if scale == AxisScale::OffsetReciprocal {
                stokesforge_plot::DEFAULT_SCALE_OFFSET
            } else {
                0.0
            };
            for side in [
                values
                    .iter()
                    .copied()
                    .filter(|v| v + shift > 0.0)
                    .collect::<Vec<_>>(),
                values
                    .iter()
                    .copied()
                    .filter(|v| v + shift < 0.0)
                    .collect::<Vec<_>>(),
            ] {
                for value in side {
                    let t = forward(scale, value).unwrap();
                    assert!(t > previous || previous == f64::NEG_INFINITY, "{scale:?}");
                    previous = t;
                }
                previous = f64::NEG_INFINITY;
            }
        }
        assert!(forward(AxisScale::Reciprocal, 2.0) > forward(AxisScale::Reciprocal, 1.0));
        assert!(forward(AxisScale::Reciprocal, -1.0) > forward(AxisScale::Reciprocal, -2.0));
    }

    /// Known values of the normal quantile, and its symmetry.
    #[test]
    fn the_normal_quantile_matches_the_tables() {
        let z = |p: f64| forward(AxisScale::Probability, p).unwrap();
        assert!((z(0.975) - 1.959_964).abs() < 1e-6, "{}", z(0.975));
        assert!((z(0.5)).abs() < 1e-12);
        assert!((z(0.84134474606854) - 1.0).abs() < 1e-9);
        // Near the tails (the other branches of the algorithm).
        assert!((z(0.001) + 3.090_232_306).abs() < 1e-8, "{}", z(0.001));
        assert!((z(0.999) - 3.090_232_306).abs() < 1e-8, "{}", z(0.999));
        assert!((z(1e-6) + 4.753_424_309).abs() < 1e-8);
        assert!((z(1e-12) + 7.034_483_825).abs() < 1e-6);
        for p in [0.001, 0.02, 0.3, 0.45] {
            assert!((z(p) + z(1.0 - p)).abs() < 1e-12, "{p}");
        }
    }

    #[test]
    fn logit_is_the_log_odds() {
        let t = forward(AxisScale::Logit, 0.75).unwrap();
        assert!((t - 3f64.ln()).abs() < 1e-12);
        assert!((inverse(AxisScale::Logit, 0.0) - 0.5).abs() < 1e-15);
        let probit = forward(AxisScale::Probit, 0.9);
        assert_eq!(probit, forward(AxisScale::Probability, 0.9));
    }

    /// The ticks of a reciprocal axis are nice **data** values, not evenly
    /// spaced in the transformed space.
    #[test]
    fn reciprocal_ticks_are_nice_data_values() {
        let tr = AxisTransform::from(AxisScale::Reciprocal);
        let range = (forward(tr, 0.5).unwrap(), forward(tr, 10.0).unwrap());
        let points = key_points(tr, range, DEFAULT_LABELS);
        let data: Vec<f64> = points.iter().map(|&t| inverse(tr, t)).collect();
        assert!(data.len() >= 4, "{data:?}");
        for value in &data {
            let mantissa = value / 10f64.powf(value.log10().floor());
            assert!(
                (mantissa.round() - mantissa).abs() < 1e-9,
                "{value} is not nice"
            );
        }
        assert!(data.windows(2).all(|w| w[0] < w[1]), "{data:?}");
        assert!(points.windows(2).all(|w| w[0] < w[1]));
        // Not evenly spaced in t.
        let steps: Vec<f64> = points.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(steps.iter().any(|s| (s - steps[0]).abs() > 1e-6));
    }

    #[test]
    fn a_negative_reciprocal_range_has_negative_ticks() {
        let tr = AxisTransform::from(AxisScale::Reciprocal);
        let range = (forward(tr, -10.0).unwrap(), forward(tr, -1.0).unwrap());
        let data: Vec<f64> = key_points(tr, range, DEFAULT_LABELS)
            .iter()
            .map(|&t| inverse(tr, t))
            .collect();
        assert!(data.len() >= 3 && data.iter().all(|v| *v < 0.0), "{data:?}");
    }

    /// Probability ticks come from the fraction table, thinned to fit.
    #[test]
    fn probability_ticks_come_from_the_table() {
        let tr = AxisTransform::from(AxisScale::Probability);
        let range = (forward(tr, 0.0005).unwrap(), forward(tr, 0.9995).unwrap());
        let wide = key_points(tr, range, 40);
        let data: Vec<f64> = wide.iter().map(|&t| inverse(tr, t)).collect();
        for wanted in [0.001, 0.01, 0.05, 0.1, 0.5, 0.9, 0.95, 0.99, 0.999] {
            assert!(
                data.iter().any(|v| (v - wanted).abs() < 1e-9),
                "{wanted} missing from {data:?}"
            );
        }
        assert!(data.iter().all(|v| *v > 0.0005 && *v < 0.9995));
        let few = key_points(tr, range, 5);
        assert!((2..=5).contains(&few.len()), "{few:?}");
        // Symmetric around 0.5: the quantiles of p and 1 - p are opposite.
        let t: Vec<f64> = key_points(tr, range, 11);
        for value in &t {
            assert!(t.iter().any(|other| (other + value).abs() < 1e-9), "{t:?}");
        }
    }

    #[test]
    fn a_narrow_fraction_range_falls_back_on_nice_data_values() {
        let tr = AxisTransform::from(AxisScale::Logit);
        let range = (forward(tr, 0.30).unwrap(), forward(tr, 0.35).unwrap());
        let data: Vec<f64> = key_points(tr, range, DEFAULT_LABELS)
            .iter()
            .map(|&t| inverse(tr, t))
            .collect();
        assert!(data.len() >= 2, "{data:?}");
        assert!(data.iter().all(|v| (0.30..=0.35).contains(&(v + 1e-12))));
    }

    #[test]
    fn the_labels_of_probability_and_logit_are_fractions() {
        for scale in [AxisScale::Probability, AxisScale::Logit] {
            let tr = AxisTransform::from(scale);
            let range = (forward(tr, 0.001).unwrap(), forward(tr, 0.999).unwrap());
            let count = 11;
            let format = TickFormat::new(tr, range, count);
            let labels: Vec<String> = key_points(tr, range, count)
                .into_iter()
                .map(|t| format.format(t))
                .collect();
            assert!(labels.contains(&"0.001".to_owned()), "{labels:?}");
            assert!(labels.contains(&"0.5".to_owned()), "{labels:?}");
            assert!(labels.contains(&"0.999".to_owned()), "{labels:?}");
        }
        let tr = AxisTransform::new(AxisScale::OffsetReciprocal, 273.15);
        let range = (forward(tr, 0.0).unwrap(), forward(tr, 100.0).unwrap());
        let format = TickFormat::new(tr, range, 11);
        let labels: Vec<String> = key_points(tr, range, 11)
            .into_iter()
            .map(|t| format.format(t))
            .collect();
        assert!(labels.contains(&"0".to_owned()), "no 0 in {labels:?}");
        assert!(labels.contains(&"100".to_owned()), "{labels:?}");
    }

    /// One label in two goes by the order of the ticks on an uneven axis.
    #[test]
    fn label_every_counts_along_the_uneven_ticks() {
        let tr = AxisTransform::from(AxisScale::Probability);
        let range = (forward(tr, 0.001).unwrap(), forward(tr, 0.999).unwrap());
        let all = key_points(tr, range, 11);
        let thin = TickFormat::new(tr, range, 11).with_label_every(2, range, 11);
        let shown = all.iter().filter(|&&t| !thin.format(t).is_empty()).count();
        assert_eq!(shown, all.len().div_ceil(2));
    }

    /// Zoom and pan stop at the edge of the domain.
    #[test]
    fn confine_keeps_a_range_on_its_side_of_the_pole() {
        let tr = AxisTransform::from(AxisScale::Reciprocal);
        let (a, b) = confine(tr, (-2.0, -0.5), (-1.0, 0.7), true);
        assert!(a < b && b <= -1e-9 + 1e-15, "{a} {b}");
        assert!((b - a - 1.7).abs() < 1e-9, "a pan keeps the extent");
        let (a, b) = confine(tr, (0.1, 1.0), (-0.3, 2.0), false);
        assert!(a >= 1e-9 && b == 2.0);
        let p = AxisTransform::from(AxisScale::Probability);
        let (a, b) = confine(p, (-1.0, 1.0), (-50.0, 50.0), false);
        assert!(a > -9.0 && b < 9.0);
        assert!(inverse(p, b) < 1.0 && inverse(p, a) > 0.0);
    }

    /// The coordinate Plotters draws labels and grid from carries the key
    /// points of the scale, and keeps Plotters' own for Linear and the logs
    /// (so their pixels do not move).
    #[test]
    fn the_coordinate_carries_the_key_points_of_the_scale() {
        use plotters::coord::ranged1d::{BoldPoints, Ranged};
        let tr = AxisTransform::from(AxisScale::Probability);
        let range = (forward(tr, 0.001).unwrap(), forward(tr, 0.999).unwrap());
        let coordinate = TickedRange::new(tr, range, 11, true);
        let bold = coordinate.key_points(BoldPoints(11));
        assert_eq!(bold, key_points(tr, range, 11));
        assert!(coordinate.key_points(BoldPoints(0)).is_empty());
        for scale in [
            AxisScale::Linear,
            AxisScale::Log,
            AxisScale::Ln,
            AxisScale::Log2,
        ] {
            let range = (0.0, 3.0);
            let coordinate = TickedRange::new(scale, range, 4, true);
            let plain = plotters::coord::types::RangedCoordf64::from(range.0..range.1);
            assert_eq!(
                coordinate.key_points(BoldPoints(4)),
                plain.key_points(BoldPoints(4)),
                "{scale:?}"
            );
            assert_eq!(coordinate.map(&1.25, (0, 300)), plain.map(&1.25, (0, 300)));
        }
    }

    /// Deep in a zoom, a point far outside the range maps past `i32`: the
    /// pixel saturates instead of panicking on an overflowing add (crash of
    /// the #656 trial, Plotters' own `map` adds with overflow).
    #[test]
    fn a_point_far_outside_a_deep_zoom_saturates_instead_of_overflowing() {
        use plotters::coord::ranged1d::Ranged;
        let coordinate = TickedRange::new(AxisScale::Linear, (0.0, 1e-9), 4, true);
        assert_eq!(coordinate.map(&1e6, (100, 900)), i32::MAX);
        assert_eq!(coordinate.map(&-1e6, (100, 900)), i32::MIN);
        assert_eq!(coordinate.map(&1e6, (900, 100)), i32::MIN);
        assert_eq!(coordinate.map(&5e-10, (100, 900)), 500);
    }

    /// #656 (form 656-2): a Probit axis is labelled in probits, 5 + the normal
    /// quantile, on ticks evenly spaced like a linear axis; finer steps appear
    /// when zoomed in. Probability keeps its fractions.
    #[test]
    fn probit_is_labelled_in_probits_on_even_ticks() {
        let tr = AxisTransform::from(AxisScale::Probit);
        let labels = |from: f64, to: f64| -> Vec<String> {
            let range = (forward(tr, from).unwrap(), forward(tr, to).unwrap());
            let format = TickFormat::new(tr, range, 11);
            key_points(tr, range, 11)
                .into_iter()
                .map(|t| format.format(t))
                .collect()
        };
        let wide = labels(0.001, 0.999);
        for wanted in ["3", "4", "5", "6", "7"] {
            assert!(wide.contains(&wanted.to_owned()), "{wide:?}");
        }
        let range = (forward(tr, 0.001).unwrap(), forward(tr, 0.999).unwrap());
        let points = key_points(tr, range, 11);
        let steps: Vec<f64> = points.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(
            steps.iter().all(|s| (s - steps[0]).abs() < 1e-9),
            "even in t"
        );
        let fine = labels(0.4, 0.6);
        assert!(fine.iter().any(|l| l.contains('.')), "{fine:?}");
        assert!(
            fine.iter()
                .any(|l| l.parse::<f64>().is_ok_and(|v| (v - 5.0).abs() < 1e-9)),
            "{fine:?}"
        );
    }

    fn char_width(text: &str) -> f64 {
        text.chars().count() as f64 * 7.0
    }

    /// The x positions and widths of the labels an axis writes.
    fn shown(tr: AxisTransform, range: (f64, f64), length: f64) -> Vec<(f64, f64)> {
        let count = tick_count(
            tr,
            range,
            length,
            AxisDirection::Horizontal,
            false,
            &char_width,
        );
        let format = TickFormat::new(tr, range, count).with_collisions(length, &char_width);
        key_points(tr, range, count)
            .into_iter()
            .filter_map(|t| {
                let text = format.format(t);
                (!text.is_empty()).then(|| {
                    (
                        (t - range.0) / (range.1 - range.0) * length,
                        char_width(&text),
                    )
                })
            })
            .collect()
    }

    /// #656 (form 656-2): when labels collide, the round values that fit are
    /// kept, not just the decades. Witness: the old fallback on rank 0 alone
    /// (two labels), or no filter at all (overlapping labels).
    #[test]
    fn a_reciprocal_axis_keeps_every_label_that_fits() {
        let tr = AxisTransform::from(AxisScale::Reciprocal);
        let range = (forward(tr, 0.5).unwrap(), forward(tr, 20.0).unwrap());
        let mut labels = shown(tr, range, 400.0);
        assert!(labels.len() > 2, "{labels:?}");
        labels.sort_by(|a, b| a.0.total_cmp(&b.0));
        for pair in labels.windows(2) {
            assert!(
                pair[1].0 - pair[0].0 >= (pair[0].1 + pair[1].1) / 2.0,
                "labels overlap: {labels:?}"
            );
        }
    }

    #[test]
    fn probability_keeps_its_round_fractions_where_they_fit() {
        let tr = AxisTransform::from(AxisScale::Probability);
        let range = (forward(tr, 0.001).unwrap(), forward(tr, 0.999).unwrap());
        let format = TickFormat::new(tr, range, 11).with_collisions(500.0, &char_width);
        let labels: Vec<String> = key_points(tr, range, 11)
            .into_iter()
            .map(|t| format.format(t))
            .collect();
        for wanted in ["0.01", "0.5", "0.99"] {
            assert!(labels.contains(&wanted.to_owned()), "{labels:?}");
        }
    }

    // -- #676: the tick labels times a factor

    fn factor_labels(scale: AxisScale, range: (f64, f64), factor: f64) -> Vec<String> {
        axis_ticks_scaled(
            scale,
            range,
            false,
            400.0,
            AxisDirection::Horizontal,
            factor,
            &|text| text.len() as f64 * 8.0,
        )
        .into_iter()
        .map(|(_, label)| label)
        .collect()
    }

    #[test]
    fn a_linear_axis_writes_the_value_times_the_factor() {
        // Positions are those of the data: only the text moves.
        let at_one = axis_ticks(
            AxisScale::Linear,
            (0.0, 1.0),
            false,
            400.0,
            AxisDirection::Horizontal,
            &|text| text.len() as f64 * 8.0,
        );
        let scaled = axis_ticks_scaled(
            AxisScale::Linear,
            (0.0, 1.0),
            false,
            400.0,
            AxisDirection::Horizontal,
            100.0,
            &|text| text.len() as f64 * 8.0,
        );
        let positions = |ticks: &[(f64, String)]| ticks.iter().map(|t| t.0).collect::<Vec<_>>();
        for (one, hundred) in positions(&at_one).iter().zip(positions(&scaled)) {
            assert!((one - hundred).abs() < 1e-9, "{one} {hundred}");
        }
        assert_eq!(at_one.len(), scaled.len());
        let labels: Vec<&str> = scaled.iter().map(|t| t.1.as_str()).collect();
        assert_eq!(labels.first(), Some(&"0"));
        assert_eq!(labels.last(), Some(&"100"));
        assert!(labels.contains(&"20"), "{labels:?}");
        // 0.07 x 100 is 7.000000000000001: written "7".
        let noisy = factor_labels(AxisScale::Linear, (0.0, 0.07), 100.0);
        assert!(noisy.iter().all(|l| l.parse::<u32>().is_ok()), "{noisy:?}");
    }

    /// F5: the logarithmic scales and Probit write powers or probits, the factor
    /// is ignored there. Witness: the guard of `TickFormat::scaled` removed
    /// (Log writes 1, 10, 100, ...).
    #[test]
    fn the_factor_is_ignored_on_the_scales_that_do_not_write_decimals() {
        let format = TickFormat::scaled(AxisScale::Log, (-2.0, 2.0), 5, 100.0);
        let labels: Vec<String> = (-2..=2).map(|t| format.format(f64::from(t))).collect();
        assert_eq!(labels, ["0.01", "0.1", "1", "10", "100"]);
        let sub_decade = factor_labels(AxisScale::Log, (2.0, 7.0), 10.0);
        assert!(sub_decade.contains(&"2".to_owned()), "{sub_decade:?}");
        assert!(sub_decade.contains(&"3".to_owned()), "{sub_decade:?}");
        for scale in [AxisScale::Ln, AxisScale::Log2, AxisScale::Probit] {
            let range = if scale == AxisScale::Probit {
                (-2.0, 2.0)
            } else {
                (0.0, 6.0)
            };
            assert_eq!(
                factor_labels(scale, range, 100.0),
                factor_labels(scale, range, 1.0),
                "{scale:?}"
            );
        }
    }

    #[test]
    fn the_fraction_scales_write_the_value_times_the_factor() {
        let probability = factor_labels(AxisScale::Probability, (0.01, 0.99), 100.0);
        for wanted in ["1", "50", "99"] {
            assert!(
                probability.contains(&wanted.to_owned()),
                "{wanted} in {probability:?}"
            );
        }
        // Not a power of ten: the fraction candidates stay, the labels are the
        // products.
        let odd = factor_labels(AxisScale::Logit, (0.01, 0.99), 2.0);
        assert!(odd.contains(&"1".to_owned()), "{odd:?}");
        assert!(odd.contains(&"0.02".to_owned()), "{odd:?}");
    }

    /// F3: the ticks are round displayed numbers. Witness: the majors taken in
    /// data (factor 2.54 would write 0.508, 1.016...).
    #[test]
    fn a_linear_axis_ticks_on_round_displayed_numbers() {
        let labels = factor_labels(AxisScale::Linear, (0.0, 1.0), 2.54);
        assert!(labels.len() >= 4, "{labels:?}");
        for label in &labels {
            let value: f64 = label.parse().unwrap();
            assert!(
                (value * 2.0 - (value * 2.0).round()).abs() < 1e-9,
                "{label} in {labels:?}"
            );
        }
        let majors = key_points_scaled(AxisScale::Linear, (0.0, 1.0), 6, 2.54);
        assert!(majors.iter().all(|t| (0.0..=1.0 + 1e-9).contains(t)));
        // The minor ticks cut the displayed step.
        let minors = minor_key_points_scaled(AxisScale::Linear, (0.0, 1.0), None, 6, 2.54);
        for minor in minors {
            let shown = minor * 2.54 * 10.0;
            assert!((shown - shown.round()).abs() < 1e-9, "{minor}");
        }
    }

    #[test]
    fn a_reciprocal_axis_ticks_on_round_displayed_numbers() {
        let labels = factor_labels(AxisScale::Reciprocal, (0.5, 20.0), 3.0);
        assert!(labels.len() >= 3, "{labels:?}");
        for label in labels.iter().filter(|l| !l.is_empty()) {
            let value: f64 = label.parse().unwrap();
            let mantissa = value / 10f64.powf(value.log10().floor());
            assert!(
                (mantissa - mantissa.round()).abs() < 1e-9,
                "{label} in {labels:?}"
            );
        }
        // Offset Reciprocal falls back on Plotters' values of the displayed range.
        let transform = AxisTransform {
            scale: AxisScale::OffsetReciprocal,
            offset: 0.0,
        };
        let range = (
            forward(transform, 1.0).unwrap(),
            forward(transform, 9.0).unwrap(),
        );
        let majors = key_points_scaled(transform, range, 6, 2.54);
        assert!(majors.len() >= 2);
        for t in majors {
            let shown = inverse(transform, t) * 2.54 * 2.0;
            assert!((shown - shown.round()).abs() < 1e-6, "{t}");
        }
    }

    #[test]
    fn an_extreme_factor_never_panics_and_never_writes_inf() {
        for factor in [1e308, f64::MIN_POSITIVE / 4.0, 5e-324, -0.0, 0.0] {
            for scale in [
                AxisScale::Linear,
                AxisScale::Log,
                AxisScale::Ln,
                AxisScale::Log2,
                AxisScale::Reciprocal,
                AxisScale::Logit,
                AxisScale::Probability,
                AxisScale::Probit,
            ] {
                let range = match scale {
                    AxisScale::Probability | AxisScale::Logit => (0.1, 0.9),
                    AxisScale::Probit => (-2.0, 2.0),
                    _ => (1.0, 1e300),
                };
                for text in factor_labels(scale, range, factor) {
                    assert!(!text.contains("inf") && !text.contains("NaN"), "{text}");
                }
            }
        }
    }

    /// The labels of an axis in a notation (#689), the key points of the scale.
    fn notated(
        scale: AxisScale,
        range: (f64, f64),
        labels: usize,
        notation: TickNotation,
        digits: usize,
    ) -> Vec<String> {
        let format = TickFormat::new(scale, range, labels).with_notation(notation, digits);
        key_points(scale, range, labels)
            .into_iter()
            .map(|t| format.format(t))
            .collect()
    }

    /// #689: Automatic is the writing the scales always had, wide numbers
    /// included, and the other notations never move it. Witness: Automatic
    /// routed through the notation writer ("5.0×10⁵" instead of "500000").
    #[test]
    fn automatic_is_the_writing_of_the_scale() {
        let automatic =
            |scale, range, labels| notated(scale, range, labels, TickNotation::Automatic, 2);
        assert_eq!(
            automatic(AxisScale::Linear, (0.0, 2e6), 5),
            ["0", "500000", "1e6", "1.5e6", "2e6"]
        );
        assert_eq!(
            automatic(AxisScale::Linear, (0.0, 2e6), 5),
            labels_of(AxisScale::Linear, (0.0, 2e6), 5)
        );
        let format = TickFormat::scaled(AxisScale::Probability, (-6.0, 6.0), 7, 1e-9)
            .with_notation(TickNotation::Automatic, 2);
        let plain = TickFormat::scaled(AxisScale::Probability, (-6.0, 6.0), 7, 1e-9);
        for t in [-4.0, 0.0, 2.5] {
            assert_eq!(format.format(t), plain.format(t));
        }
        assert_eq!(format_decade(7.0), "1e7");
        assert_eq!(format_binary_power(20.0), "1048576");
        assert_eq!(format_binary_power(21.0), "2\u{b2}\u{b9}");
        let log = TickFormat::new(AxisScale::Log, (0.0, 7.0), 8)
            .with_notation(TickNotation::Automatic, 2);
        assert_eq!(log.format(7.0), "1e7");
    }

    /// Scientific: a fixed count of significant digits, zeros kept, plain
    /// rounding (#689). Witness: the trailing zeros trimmed ("1×10⁶").
    #[test]
    fn scientific_keeps_the_digits_and_the_zeros() {
        let sci = |digits| {
            notated(
                AxisScale::Linear,
                (0.0, 2e6),
                5,
                TickNotation::Scientific,
                digits,
            )
        };
        assert_eq!(sci(2), ["0", "5.0×10⁵", "1.0×10⁶", "1.5×10⁶", "2.0×10⁶"]);
        assert_eq!(sci(3)[3], "1.50×10⁶");
        assert_eq!(sci(1)[3], "2×10⁶");
        assert_eq!(format_scientific(9.96e5, 2), "1.0×10⁶");
        assert_eq!(format_scientific(-2.5e-7, 2), "-2.5×10⁻⁷");
        assert_eq!(format_scientific(0.5, 2), "5.0×10⁻¹");
    }

    /// Engineering: SI prefixes, the integer part never rounded (#689).
    /// Witness: the micro sign written as U+03BC, and the carry dropped
    /// ("1000k").
    #[test]
    fn engineering_writes_si_prefixes() {
        assert_eq!(format_engineering(250_000.0, 2), "250k");
        assert_eq!(format_engineering(1.5e6, 2), "1.5M");
        assert_eq!(format_engineering(1.5e6, 3), "1.50M");
        assert_eq!(format_engineering(3.3e-6, 2), "3.3\u{b5}");
        assert_eq!(format_engineering(12e-9, 2), "12n");
        assert_eq!(format_engineering(0.5, 2), "500m");
        assert_eq!(format_engineering(7.0, 2), "7.0");
        assert_eq!(format_engineering(999_960.0, 3), "1.00M");
        assert_eq!(format_engineering(999_960.0, 2), "1.0M");
        assert_eq!(format_engineering(-1.5e6, 2), "-1.5M");
        assert_eq!(format_engineering(1e30, 2), "1.0×10³⁰");
        assert_eq!(format_engineering(2e-30, 2), "2.0×10⁻³⁰");
        assert_eq!(format_engineering(1e24, 2), "1.0Y");
        let axis = notated(
            AxisScale::Linear,
            (0.0, 2e6),
            5,
            TickNotation::Engineering,
            2,
        );
        assert_eq!(axis, ["0", "500k", "1.0M", "1.5M", "2.0M"]);
    }

    /// Decimal: in full, never an exponent, a tiny tick never "0" (#689).
    /// Witness: Decimal falling back to Automatic.
    #[test]
    fn decimal_writes_every_digit() {
        let decimal =
            |scale, range, labels| notated(scale, range, labels, TickNotation::Decimal, 2);
        assert_eq!(
            TickFormat::new(AxisScale::Log2, (0.0, 21.0), 22)
                .with_notation(TickNotation::Decimal, 2)
                .format(21.0),
            "2097152"
        );
        assert_eq!(
            TickFormat::new(AxisScale::Log, (0.0, 7.0), 8)
                .with_notation(TickNotation::Decimal, 2)
                .format(7.0),
            "10000000"
        );
        assert_eq!(
            decimal(AxisScale::Linear, (0.0, 2.0), 5),
            ["0.0", "0.5", "1.0", "1.5", "2.0"]
        );
        let tiny = decimal(AxisScale::Linear, (1e-12, 5e-12), 5);
        assert_eq!(tiny.len(), 5, "{tiny:?}");
        let mut distinct = tiny.clone();
        distinct.dedup();
        assert_eq!(distinct.len(), 5, "{tiny:?}");
        assert!(
            tiny.iter().all(|text| text != "0" && !text.contains('e')),
            "{tiny:?}"
        );
        assert_eq!(
            TickFormat::scaled(AxisScale::Probability, (-6.0, 6.0), 7, 1e-9)
                .with_notation(TickNotation::Decimal, 2)
                .format(0.0),
            "0.0000000005"
        );
    }

    /// The powers and the scales without another form (#689): decades,
    /// Log2 values, Ln and Probit stay what they are.
    #[test]
    fn decades_follow_the_notation_and_ln_and_probit_ignore_it() {
        let log = |notation, t| {
            TickFormat::new(AxisScale::Log, (0.0, 7.0), 8)
                .with_notation(notation, 2)
                .format(t)
        };
        assert_eq!(log(TickNotation::Scientific, 6.0), "10⁶");
        assert_eq!(log(TickNotation::Engineering, 6.0), "1M");
        assert_eq!(log(TickNotation::Engineering, 7.0), "10M");
        assert_eq!(log(TickNotation::Engineering, -3.0), "1m");
        assert_eq!(log(TickNotation::Decimal, -3.0), "0.001");
        for notation in [
            TickNotation::Decimal,
            TickNotation::Scientific,
            TickNotation::Engineering,
        ] {
            let ln = TickFormat::new(AxisScale::Ln, (0.0, 4.0), 5).with_notation(notation, 2);
            assert_eq!(ln.format(2.0), "e\u{b2}");
            let probit =
                TickFormat::new(AxisScale::Probit, (-2.0, 2.0), 5).with_notation(notation, 2);
            assert_eq!(
                probit.format(0.0),
                TickFormat::new(AxisScale::Probit, (-2.0, 2.0), 5).format(0.0)
            );
        }
        let log2 = |notation| {
            TickFormat::new(AxisScale::Log2, (0.0, 21.0), 22)
                .with_notation(notation, 2)
                .format(21.0)
        };
        assert_eq!(log2(TickNotation::Scientific), "2.1×10⁶");
        assert_eq!(log2(TickNotation::Engineering), "2.1M");
    }

    /// The factor comes first, the decimal comma after, noise around 0 is the
    /// zero, an ASCII minus (#689). Witness: the comma applied before writing.
    #[test]
    fn the_notations_follow_the_factor_the_comma_and_the_zero() {
        let comma = TickFormat::scaled(AxisScale::Linear, (0.0, 2e6), 5, 1.0)
            .with_notation(TickNotation::Engineering, 2)
            .with_decimal_comma(true);
        assert_eq!(comma.format(1.5e6), "1,5M");
        let sci = TickFormat::scaled(AxisScale::Linear, (0.0, 2e6), 5, 1.0)
            .with_notation(TickNotation::Scientific, 2)
            .with_decimal_comma(true);
        assert_eq!(sci.format(1.5e6), "1,5×10⁶");
        assert_eq!(sci.format(1e-12), "0");
        assert_eq!(sci.format(-1.5e6), "-1,5×10⁶");
        let factor = TickFormat::scaled(AxisScale::Linear, (0.0, 2.0), 5, 1e6)
            .with_notation(TickNotation::Engineering, 2);
        assert_eq!(factor.format(1.5), "1.5M");
    }

    /// #657: the ticks of 400-800 nm in cm⁻¹ are round wavenumbers placed at
    /// 1e7 / v, so unevenly spaced along the bottom. Witness: reuse the
    /// bottom's key points (even in nm, labels not round).
    #[test]
    fn a_wavenumber_axis_over_nanometres_ticks_round_values_unevenly() {
        let ticks = DerivedTicks::new(
            AxisDerivation::NmToWavenumber,
            AxisScale::Linear,
            (400.0, 800.0),
            6,
            None,
        );
        let majors = ticks.majors();
        assert!(majors.len() >= 3, "{majors:?}");
        for &position in &majors {
            assert!((400.0..=800.0).contains(&position), "{position}");
            let text = ticks.label(position);
            let value: f64 = text.parse().expect(&text);
            assert!(
                (1e7 / value - position).abs() < 1e-6,
                "{text} at {position}"
            );
            assert_eq!(value % 500.0, 0.0, "{text} is not round");
        }
        let gaps: Vec<f64> = majors.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(
            gaps.windows(2).any(|g| (g[0] - g[1]).abs() > 1.0),
            "{gaps:?}"
        );
        let at_500 = majors.iter().find(|p| (**p - 500.0).abs() < 1e-6).copied();
        assert_eq!(at_500.map(|p| ticks.label(p)).as_deref(), Some("20000"));
    }

    /// #657 card R3: a range that holds 0 under `k / x` ticks both branches,
    /// negative on the left, none at 0, nothing not finite. Witness: remove
    /// the dead band / the domain filter.
    #[test]
    fn a_range_crossing_zero_ticks_both_branches_without_a_tick_at_zero() {
        for range in [
            (-100.0, 800.0),
            (0.0, 800.0),
            (-800.0, 0.0),
            (800.0, -100.0),
        ] {
            let ticks = DerivedTicks::new(
                AxisDerivation::NmToWavenumber,
                AxisScale::Linear,
                range,
                8,
                None,
            );
            let majors = ticks.majors();
            assert!(!majors.is_empty(), "{range:?}");
            for &position in &majors {
                assert!(position.is_finite() && position != 0.0, "{position}");
                let text = ticks.label(position);
                assert!(!text.contains("NaN") && !text.contains("inf"), "{text}");
            }
            for &position in ticks.minors().iter() {
                assert!(position.is_finite() && position != 0.0);
            }
        }
        let ticks = DerivedTicks::new(
            AxisDerivation::NmToWavenumber,
            AxisScale::Linear,
            (-100.0, 800.0),
            8,
            None,
        );
        let majors = ticks.majors();
        assert!(majors.iter().any(|p| *p < 0.0), "{majors:?}");
        assert!(majors.iter().any(|p| *p > 0.0), "{majors:?}");
        let negative = majors.iter().find(|p| **p < 0.0).unwrap();
        assert!(
            ticks.label(*negative).starts_with('-'),
            "{}",
            ticks.label(*negative)
        );
    }

    /// The labelled majors of the derived top axis of `length` px, counted and
    /// thinned as the render does, 8.8 px a character.
    fn labelled_derived(
        derivation: AxisDerivation,
        range: (f64, f64),
        length: f64,
    ) -> (Vec<(f64, String)>, DerivedTicks) {
        let width = |text: &str| 8.8 * text.chars().count() as f64;
        let count = derived_tick_count(
            derivation,
            AxisScale::Linear,
            range,
            length,
            false,
            LabelForm::default(),
            &width,
        );
        let ticks = DerivedTicks::new(derivation, AxisScale::Linear, range, count, None)
            .with_collisions(length, &width);
        let labelled = ticks
            .majors()
            .into_iter()
            .map(|p| (p, ticks.label(p)))
            .filter(|(_, text)| !text.is_empty())
            .collect();
        (labelled, ticks)
    }

    /// #657: the derived labels keep the gap the bottom ones keep
    /// ([`MIN_LABEL_GAP`] between neighbours), and a label is dropped only for
    /// touching a kept one, never for its place in the range: 400-800 nm in
    /// cm⁻¹ on 435 px. Witness: a collision filter that keeps every label (a
    /// pair closer than the gap) or drops the first one whatever its room.
    #[test]
    fn derived_labels_keep_the_bottom_gap_and_a_drop_is_always_a_collision() {
        let width = |text: &str| 8.8 * text.chars().count() as f64;
        let (labelled, ticks) =
            labelled_derived(AxisDerivation::NmToWavenumber, (400.0, 800.0), 435.0);
        assert!(labelled.len() >= 3, "{labelled:?}");
        let at = |position: f64| (position - 400.0) / 400.0 * 435.0;
        let near = |a: &(f64, String), b: &(f64, String)| {
            (at(a.0) - at(b.0)).abs() < (width(&a.1) + width(&b.1)) / 2.0 + MIN_LABEL_GAP
        };
        for pair in labelled.windows(2) {
            assert!(!near(&pair[0], &pair[1]), "too close: {pair:?}");
        }
        let all: Vec<(f64, String)> = ticks
            .majors()
            .into_iter()
            .map(|p| {
                (
                    p,
                    ticks.format.format(
                        ticks.majors[ticks.majors.iter().position(|m| m.0 == p).unwrap()].1,
                    ),
                )
            })
            .collect();
        assert!(all.len() > labelled.len(), "the crowded end drops one");
        for dropped in all.iter().filter(|a| !labelled.iter().any(|l| l.0 == a.0)) {
            assert!(
                labelled.iter().any(|kept| near(dropped, kept)),
                "{dropped:?} dropped with room: {labelled:?}"
            );
        }
    }

    /// #657: nm to eV over 400-800 nm (1.55 to 3.10 eV) is not left with "2"
    /// and "3": a density comparable to a plain axis of that length. Witness:
    /// the floor of majors back to 2.
    #[test]
    fn a_short_derived_range_is_not_left_nearly_bare() {
        let (labelled, _) = labelled_derived(AxisDerivation::NmToEv, (400.0, 800.0), 435.0);
        assert!(
            (4..=9).contains(&labelled.len()),
            "{} labels: {labelled:?}",
            labelled.len()
        );
    }

    /// #657: a log bottom ticks the decades of the derived unit. Witness: the
    /// linear candidates (nothing round on a log axis).
    #[test]
    fn a_logarithmic_bottom_gives_derived_decades() {
        let range = (2.0, 4.0);
        let ticks = DerivedTicks::new(
            AxisDerivation::NmToWavenumber,
            AxisScale::Log,
            range,
            11,
            None,
        );
        let majors = ticks.majors();
        assert!(!majors.is_empty());
        // 100-10000 nm: 1e5 .. 1e3 cm⁻¹, powers of ten.
        let texts: Vec<String> = majors.iter().map(|p| ticks.label(*p)).collect();
        for (position, text) in majors.iter().zip(&texts) {
            let value: f64 = text.parse().expect(text);
            assert!(
                (value.log10() - value.log10().round()).abs() < 1e-9,
                "{text}"
            );
            assert!(
                (1e7f64.log10() - value.log10() - position).abs() < 1e-9,
                "{text}"
            );
        }
    }

    /// #657: a zoom changes the derived ticks (they read the range given, not
    /// the bottom's ticks). Witness: ticks of the first range reused.
    #[test]
    fn the_derived_ticks_follow_the_range() {
        let wide = DerivedTicks::new(
            AxisDerivation::NmToWavenumber,
            AxisScale::Linear,
            (400.0, 800.0),
            6,
            None,
        );
        let zoom = DerivedTicks::new(
            AxisDerivation::NmToWavenumber,
            AxisScale::Linear,
            (480.0, 520.0),
            6,
            None,
        );
        assert!(zoom.majors().iter().all(|p| (480.0..=520.0).contains(p)));
        assert_ne!(wide.majors(), zoom.majors());
    }

    /// #657: a bottom scale other than linear or log has no derived ticks;
    /// colliding labels are dropped and the tick stays; one in n is written.
    #[test]
    fn an_unsupported_bottom_is_empty_and_collisions_and_every_apply() {
        let none = DerivedTicks::new(
            AxisDerivation::NmToWavenumber,
            AxisScale::Reciprocal,
            (0.1, 0.5),
            6,
            None,
        );
        assert!(none.majors().is_empty());
        let wide = |text: &str| text.len() as f64 * 8.0;
        let ticks = DerivedTicks::new(
            AxisDerivation::NmToWavenumber,
            AxisScale::Linear,
            (-100.0, 800.0),
            12,
            None,
        );
        let before = ticks
            .majors()
            .iter()
            .filter(|p| !ticks.label(**p).is_empty())
            .count();
        let crowded = ticks.clone().with_collisions(300.0, &wide);
        let after = crowded
            .majors()
            .iter()
            .filter(|p| !crowded.label(**p).is_empty())
            .count();
        assert_eq!(crowded.majors().len(), ticks.majors().len());
        assert!(after < before, "{after} {before}");
        let every = DerivedTicks::new(
            AxisDerivation::NmToWavenumber,
            AxisScale::Linear,
            (400.0, 800.0),
            6,
            None,
        )
        .with_label_every(2);
        let written = every
            .majors()
            .iter()
            .filter(|p| !every.label(**p).is_empty())
            .count();
        assert_eq!(written, every.majors().len().div_ceil(2));
    }

    /// #657: every preset gives finite ticks on a spread of ranges.
    #[test]
    fn every_preset_survives_every_range() {
        let ranges = [
            (400.0, 800.0),
            (-1.0, 1.0),
            (0.0, 1e-9),
            (1e9, 1e12),
            (-1e12, 1e12),
            (5.0, 5.0),
            (800.0, 400.0),
        ];
        for derivation in AxisDerivation::ALL {
            for scale in [AxisScale::Linear, AxisScale::Log] {
                for range in ranges {
                    let ticks = DerivedTicks::new(derivation, scale, range, 8, None);
                    for position in ticks.majors().into_iter().chain(ticks.minors()) {
                        assert!(position.is_finite());
                        let text = ticks.label(position);
                        assert!(!text.contains("NaN") && !text.contains("inf"), "{text}");
                    }
                }
            }
        }
    }
}
