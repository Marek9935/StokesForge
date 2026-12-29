//! Where a value falls along an axis: the transformed space of its scale.
//! Here and not in the renderer so that reading a file can keep a point at the
//! same height on another axis (#769).

use crate::axis::{AxisScale, AxisTransform};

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
