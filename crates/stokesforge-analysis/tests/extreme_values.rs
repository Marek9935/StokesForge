//! Every operation-level contract on extreme values (#592): what `ops::run`
//! does on a huge or a tiny X and Y.
//!
//! This file is THE place for these contracts. Function-level limits stay in
//! the `#[cfg(test)]` modules of `src/` (next to the function they pin);
//! `stokesforge-robustness` (b24) only sweeps random hostile series for
//! panics (and `b14`/`b22` cover the cross-level path through the session).
//!
//! The named tests at the end (`rescale_contracts`, `interpolation_overflow`)
//! pin the contracts a table cell cannot express: Y-unit settings, weights,
//! several curves, thresholds, a custom formula.
//!
//! The table: a `Subject` (a canonical operation, at least one per
//! `OperationKind`) times a `Class` (an exact power-of-two transform of ONE
//! clean curve). The oracle is the clean run itself: every output of the
//! transformed run must be the clean output multiplied by
//! `2^(a·kx + b·ky + c·kr)`, the exponents being declared once per output key
//! (`exponent`). No expected number is typed by hand. `expect` is an
//! exhaustive `match` on both enums with no `_` arm: a new subject or class
//! does not compile without its cells.
//!
//! A cell is `Scaled`, `Warned`, `DocumentedNan`, `Refused` (the calculation
//! is refused with a clear error, see `is_clear_refusal`: `BaselineOutOfRange`
//! for a line baseline, `FittedValueOutOfRange` for a fit) or `Defect(n)`.
//! A defect cell names its bug issue, is skipped by the kind test and has a
//! generated `#[ignore]` test that states the minimal contract: the right
//! scaled value, or a clear `InvalidParameter` refusal. Lifting an `#[ignore]`
//! is the job of the bug fix.

use stokesforge_analysis::baseline::{BaselineMethod, BaselineOp, Interpolation};
use stokesforge_analysis::correct::CorrectOp;
use stokesforge_analysis::deconv::{DirectMethod, ReconvBackground, ReconvSpec};
use stokesforge_analysis::fit::FitSpec;
use stokesforge_analysis::integrate::{IntegrateSpec, Under};
use stokesforge_analysis::model::Model;
use stokesforge_analysis::ops::{
    run, AuxInput, Operation, OperationKind, Outcome, SeriesInput, Warning,
};
use stokesforge_analysis::peaks::{PeakBackground, PeakSeed, PeakShape, PeaksSpec};
use stokesforge_analysis::smooth::{SmoothMethod, SmoothSpec, SmoothWindow};
use stokesforge_analysis::AnalysisError;

// ── Subjects and classes ──────────────────────────────────────────────

/// A canonical operation. Every `OperationKind` has at least one (checked by
/// `every_operation_kind_has_a_subject`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Subject {
    BaselineSegments,
    BaselineLine,
    BaselineSpline,
    Correct,
    Integrate,
    IntegrateLine,
    FitGaussian,
    FitLinear,
    Peaks,
    Reconvolution,
    DirectDeconvolution,
    Smooth,
}

const SUBJECTS: [Subject; 12] = [
    Subject::BaselineSegments,
    Subject::BaselineLine,
    Subject::BaselineSpline,
    Subject::Correct,
    Subject::Integrate,
    Subject::IntegrateLine,
    Subject::FitGaussian,
    Subject::FitLinear,
    Subject::Peaks,
    Subject::Reconvolution,
    Subject::DirectDeconvolution,
    Subject::Smooth,
];

impl Subject {
    fn kind(self) -> OperationKind {
        match self {
            Subject::BaselineSegments | Subject::BaselineLine | Subject::BaselineSpline => {
                OperationKind::Baseline
            }
            Subject::Correct => OperationKind::Correct,
            Subject::Integrate | Subject::IntegrateLine => OperationKind::Integrate,
            Subject::FitGaussian | Subject::FitLinear => OperationKind::Fit,
            Subject::Peaks => OperationKind::Peaks,
            Subject::Reconvolution => OperationKind::Reconvolution,
            Subject::DirectDeconvolution => OperationKind::DirectDeconvolution,
            Subject::Smooth => OperationKind::Smooth,
        }
    }
}

/// An exact power-of-two transform of the clean curve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    HugeY600,
    HugeY1020,
    TinyY600,
    /// Subnormal Y.
    TinyY1030,
    HugeX600,
    HugeX1020,
    TinyX600,
    /// Subnormal X.
    TinyX1030,
    HugeXTinyY,
    TinyXHugeY,
    /// The extent of X (max - min) overflows while every X is finite.
    DifferenceNearOverflow,
    /// X·Y products stay finite just below the overflow.
    ProductNearOverflow,
    /// X·Y products overflow: an output that is a true overflow.
    ProductOverflow,
    /// The response (reference, IRF) is subnormal.
    TinyResponse,
}

const CLASSES: [Class; 14] = [
    Class::HugeY600,
    Class::HugeY1020,
    Class::TinyY600,
    Class::TinyY1030,
    Class::HugeX600,
    Class::HugeX1020,
    Class::TinyX600,
    Class::TinyX1030,
    Class::HugeXTinyY,
    Class::TinyXHugeY,
    Class::DifferenceNearOverflow,
    Class::ProductNearOverflow,
    Class::ProductOverflow,
    Class::TinyResponse,
];

/// Binary exponents applied to X, to Y and to the response Y.
#[derive(Clone, Copy, Debug, Default)]
struct Exps {
    kx: i32,
    ky: i32,
    kr: i32,
}

impl Class {
    fn exps(self) -> Exps {
        let e = |kx, ky, kr| Exps { kx, ky, kr };
        match self {
            Class::HugeY600 => e(0, 600, 0),
            Class::HugeY1020 => e(0, 1020, 0),
            Class::TinyY600 => e(0, -600, 0),
            Class::TinyY1030 => e(0, -1030, 0),
            Class::HugeX600 => e(600, 0, 0),
            Class::HugeX1020 => e(1020, 0, 0),
            Class::TinyX600 => e(-600, 0, 0),
            Class::TinyX1030 => e(-1030, 0, 0),
            Class::HugeXTinyY => e(600, -600, 0),
            Class::TinyXHugeY => e(-600, 1023, 0),
            Class::DifferenceNearOverflow => e(1021, 0, 0),
            Class::ProductNearOverflow => e(506, 506, -506),
            Class::ProductOverflow => e(511, 511, -511),
            Class::TinyResponse => e(0, 0, -1030),
        }
    }
}

// ── The expected outcome of each cell ─────────────────────────────────

#[derive(Clone, Copy, Debug)]
enum Expect {
    /// Every output is the clean output scaled; no warning beyond the clean ones.
    Scaled,
    /// Scaled, and these warnings come on top of the clean ones.
    Warned(&'static [Warning]),
    /// Scaled, except the outputs whose true value overflows: they are `NaN`
    /// (the documented policy; the string says where).
    #[allow(dead_code)] // the reference is read by humans and through `Debug`
    DocumentedNan(&'static str, &'static [Warning]),
    /// The whole calculation is refused because a true result does not fit
    /// in a double (the string says which): `BaselineOutOfRange` for a line
    /// baseline (#594), `FittedValueOutOfRange` for a fit, peaks or a
    /// reconvolution, whose scaled run is right but whose value brought back
    /// overflows or underflows to 0 (#599). See `is_clear_refusal`.
    #[allow(dead_code)] // the reason is read by humans and through `Debug`
    Refused(&'static str),
    /// A known bug: the issue number. The cell is not run by the kind test.
    /// No cell is a defect since #602; the variant stays for the next one.
    #[allow(dead_code)]
    Defect(u32),
}

const RESCALED: &[Warning] = &[Warning::SignalRescaled];
const RESCALED_CHI2: &[Warning] = &[Warning::SignalRescaled, Warning::ReducedChi2TooLarge];

/// An unweighted reduced chi-square grows with the square of Y: above 2^512
/// it truly overflows and is left empty (docs/application/analysis.md, #588).
const CHI2_DOC: &str =
    "docs/application/analysis.md: an unweighted reduced chi2 that overflows is left empty";
/// A division whose true result overflows gives `NaN` and is not counted
/// (docs/application/analysis.md, calculation warnings, #313).
const DIVISION_DOC: &str =
    "docs/application/analysis.md: an overflow with a non-zero divisor is not counted";
/// A line baseline whose slope or intercept does not fit in a double refuses
/// the calculation (docs/application/analysis.md, #594).
const LINE_DOC: &str =
    "docs/application/analysis.md: a line baseline whose slope or intercept does not fit is refused";
/// An infinite area is `NaN` (integrate.rs, #275), in total and per range
/// (#596).
const AREA_DOC: &str = "integrate.rs: an overflowing area is NaN (#275)";

/// The slope of the line is `0.1·2^(ky-kx)`: for `HugeXTinyY` (X·2^600,
/// Y·2^-600) it is `0.1·2^-1200`, below the smallest double, so the fit is
/// refused rather than returning 0 (#599, `FittedValueOutOfRange`).
const SLOPE_UNDERFLOWS: &str = "the true slope 0.1·2^-1200 underflows to 0";

/// The slope of the line is `0.1·2^(ky-kx)`: for `TinyX1030` (X·2^-1030) it
/// is `0.1·2^1030` and for `TinyXHugeY` (X·2^-600, Y·2^1023) `0.1·2^1623`,
/// above the largest double (#599).
const SLOPE_OVERFLOWS: &str = "the true slope 0.1·2^1030 or 0.1·2^1623 overflows";

fn expect(subject: Subject, class: Class) -> Expect {
    use Class::*;
    use Expect::*;
    // The three nonlinear fits scale X by a power of two beyond 2^±32 (#599).
    // A Y beyond 2^400 is rescaled too (a warning, and an unweighted reduced
    // chi2 that overflows beyond 2^512 is left empty, #588): `HugeY*` and
    // `TinyXHugeY` (Y = 2^1023) are the chi2 case, the two `Product*` classes
    // (Y = 2^506 and 2^511, chi2 still finite) only carry the warning.
    let nonlinear = |class: Class, rescaled_chi2: Expect| match class {
        HugeY600 | HugeY1020 | TinyXHugeY => rescaled_chi2,
        ProductNearOverflow | ProductOverflow => Warned(RESCALED),
        TinyY600
        | TinyY1030
        | TinyResponse
        | HugeX600
        | HugeX1020
        | TinyX600
        | TinyX1030
        | HugeXTinyY
        | DifferenceNearOverflow => Scaled,
    };
    match subject {
        Subject::BaselineSegments => match class {
            HugeY600
            | HugeY1020
            | TinyY600
            | TinyY1030
            | HugeX600
            | HugeX1020
            | TinyX600
            | TinyX1030
            | HugeXTinyY
            | TinyXHugeY
            | DifferenceNearOverflow
            | ProductNearOverflow
            | ProductOverflow
            | TinyResponse => Scaled,
        },
        Subject::BaselineLine => match class {
            TinyX1030 | TinyXHugeY => Refused(LINE_DOC),
            HugeY600
            | HugeY1020
            | TinyY600
            | TinyY1030
            | HugeX600
            | HugeX1020
            | TinyX600
            | HugeXTinyY
            | DifferenceNearOverflow
            | ProductNearOverflow
            | ProductOverflow
            | TinyResponse => Scaled,
        },
        Subject::BaselineSpline => match class {
            HugeX600
            | HugeX1020
            | TinyX600
            | TinyX1030
            | HugeXTinyY
            | TinyXHugeY
            | DifferenceNearOverflow
            | HugeY600
            | HugeY1020
            | TinyY600
            | TinyY1030
            | ProductNearOverflow
            | ProductOverflow
            | TinyResponse => Scaled,
        },
        Subject::Correct => match class {
            TinyResponse => DocumentedNan(DIVISION_DOC, &[]),
            HugeY600
            | HugeY1020
            | TinyY600
            | TinyY1030
            | HugeX600
            | HugeX1020
            | TinyX600
            | TinyX1030
            | HugeXTinyY
            | TinyXHugeY
            | DifferenceNearOverflow
            | ProductNearOverflow
            | ProductOverflow => Scaled,
        },
        Subject::Integrate => match class {
            TinyX1030 | DifferenceNearOverflow | ProductOverflow => DocumentedNan(AREA_DOC, &[]),
            HugeY600 | HugeY1020 | TinyY600 | TinyY1030 | HugeX600 | HugeX1020 | TinyX600
            | HugeXTinyY | TinyXHugeY | ProductNearOverflow | TinyResponse => Scaled,
        },
        // The area above the line, probed for real (#603): the areas that overflow cancel.
        Subject::IntegrateLine => match class {
            TinyX1030 => DocumentedNan(AREA_DOC, &[]),
            HugeY600
            | HugeY1020
            | TinyY600
            | TinyY1030
            | HugeX600
            | HugeX1020
            | TinyX600
            | HugeXTinyY
            | TinyXHugeY
            | ProductNearOverflow
            | TinyResponse
            | DifferenceNearOverflow
            | ProductOverflow => Scaled,
        },
        Subject::FitGaussian | Subject::Reconvolution | Subject::Peaks => {
            nonlinear(class, DocumentedNan(CHI2_DOC, RESCALED_CHI2))
        }
        Subject::FitLinear => match class {
            HugeY600 | HugeY1020 => DocumentedNan(CHI2_DOC, RESCALED_CHI2),
            TinyY600 | TinyY1030 | TinyResponse => Scaled,
            TinyX600 | HugeX600 | HugeX1020 | DifferenceNearOverflow => Scaled,
            TinyX1030 | TinyXHugeY => Refused(SLOPE_OVERFLOWS),
            ProductNearOverflow | ProductOverflow => Warned(RESCALED),
            HugeXTinyY => Refused(SLOPE_UNDERFLOWS),
        },
        Subject::DirectDeconvolution => match class {
            HugeY600 | HugeY1020 | TinyXHugeY | ProductNearOverflow | ProductOverflow => {
                Warned(RESCALED)
            }
            TinyY600
            | TinyY1030
            | HugeX600
            | HugeX1020
            | TinyX600
            | TinyX1030
            | HugeXTinyY
            | DifferenceNearOverflow
            | TinyResponse => Scaled,
        },
        Subject::Smooth => match class {
            HugeY600
            | HugeY1020
            | TinyY600
            | TinyY1030
            | HugeX600
            | HugeX1020
            | TinyX600
            | TinyX1030
            | HugeXTinyY
            | TinyXHugeY
            | DifferenceNearOverflow
            | ProductNearOverflow
            | ProductOverflow
            | TinyResponse => Scaled,
        },
    }
}

// ── The clean curves and the transformed scenes ───────────────────────

fn p2(v: f64, e: i32) -> f64 {
    libm::scalbn(v, e)
}

fn scale(v: &[f64], e: i32) -> Vec<f64> {
    v.iter().map(|a| p2(*a, e)).collect()
}

fn lin(a: f64, b: f64, n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| a + (b - a) * i as f64 / (n - 1) as f64)
        .collect()
}

fn gauss(x: f64, y0: f64, a: f64, xc: f64, w: f64) -> f64 {
    y0 + a * libm::exp(-4.0 * std::f64::consts::LN_2 * ((x - xc) / w).powi(2))
}

fn noise(i: usize) -> f64 {
    0.01 * libm::sin(7.0 * i as f64)
}

/// The clean data of a subject: X, Y and the optional response (X, Y). Every
/// |y| and every clean output stays below 2, so that a scaling by 2^1023 is
/// still finite.
struct Clean {
    x: Vec<f64>,
    y: Vec<f64>,
    aux: Option<(Vec<f64>, Vec<f64>)>,
}

fn clean_data(subject: Subject) -> Clean {
    let curve = |f: &dyn Fn(f64, usize) -> f64| {
        let x = lin(-5.0, 5.0, 40);
        let y = x.iter().enumerate().map(|(i, &v)| f(v, i)).collect();
        Clean { x, y, aux: None }
    };
    match subject {
        Subject::BaselineSegments | Subject::BaselineLine | Subject::BaselineSpline => {
            curve(&|v, i| 0.5 + 0.1 * v + 0.02 * v * v + noise(i))
        }
        Subject::Correct => {
            let mut c = curve(&|v, _| 1.0 + 0.1 * v);
            // Two far nodes: the interpolation spans the whole extent of X.
            let ax = vec![-5.5, 5.5];
            let ay = ax.iter().map(|v| 1.0 + 0.05 * v).collect();
            c.aux = Some((ax, ay));
            c
        }
        Subject::Integrate | Subject::IntegrateLine => curve(&|v, _| 1.2 + 0.05 * v - 0.02 * v * v),
        Subject::FitGaussian | Subject::Peaks => {
            curve(&|v, i| gauss(v, 0.1, 1.2, 0.5, 1.0) + noise(i))
        }
        Subject::FitLinear => curve(&|v, i| 0.4 + 0.1 * v + 0.02 * v * v + noise(i)),
        Subject::Smooth => curve(&|v, i| 0.5 + 0.05 * v + 2.0 * noise(i)),
        Subject::Reconvolution | Subject::DirectDeconvolution => {
            let n = 40;
            let x: Vec<f64> = (0..n).map(|i| i as f64 * 0.05).collect();
            let irf: Vec<f64> = x
                .iter()
                .map(|t| libm::exp(-(t - 0.5_f64).powi(2) / (2.0 * 0.1 * 0.1)))
                .collect();
            let sum: f64 = irf.iter().sum();
            let u: Vec<f64> = x.iter().map(|t| 1.2 * libm::exp(-t / 0.5)).collect();
            let y = (0..n)
                .map(|k| {
                    (0..=k).map(|j| irf[j] / sum * u[k - j]).sum::<f64>()
                        + 0.2
                        + 0.01 * libm::sin(k as f64)
                })
                .collect();
            Clean {
                aux: Some((x.clone(), irf)),
                x,
                y,
            }
        }
    }
}

struct Scene {
    op: Operation,
    input: SeriesInput,
    aux: Option<AuxInput>,
}

fn scene(subject: Subject, e: Exps) -> Scene {
    let c = clean_data(subject);
    let (kx, ky, kr) = (e.kx, e.ky, e.kr);
    let px = |v: f64| p2(v, kx);
    let py = |v: f64| p2(v, ky);
    let anchors = |xs: &[f64], interpolation| BaselineMethod::Anchors {
        points: xs
            .iter()
            .map(|&xv| (px(xv), py(0.5 + 0.1 * xv + 0.02 * xv * xv)))
            .collect(),
        interpolation,
    };
    let baseline = |method| Operation::Baseline {
        method,
        op: BaselineOp::Subtract,
        keep_baseline: true,
    };
    let fit = |model| Operation::Fit {
        spec: FitSpec {
            model,
            params: vec![],
        },
        range: None,
        residuals: false,
    };
    let reconv_spec = ReconvSpec {
        components: 1,
        params: vec![],
        shift_initial: px(0.0),
        fit_shift: false,
        window: None,
        background: ReconvBackground::Fitted,
        rise_limit: None,
        subtract_response_floor: false,
        response_rise_limit: None,
    };
    let op = match subject {
        Subject::BaselineSegments => {
            baseline(anchors(&[-5.0, -1.5, 2.0, 5.0], Interpolation::Segments))
        }
        Subject::BaselineSpline => {
            baseline(anchors(&[-5.0, -2.0, 1.0, 3.0, 5.0], Interpolation::Spline))
        }
        Subject::BaselineLine => baseline(BaselineMethod::Line {
            p1: (px(-4.0), py(0.5 + 0.1 * -4.0 + 0.02 * 16.0)),
            p2: (px(4.0), py(0.5 + 0.4 + 0.02 * 16.0)),
        }),
        Subject::Correct => Operation::Correct {
            op: CorrectOp::Divide,
        },
        Subject::Integrate => Operation::Integrate {
            spec: IntegrateSpec {
                ranges: vec![(px(-4.0), px(4.0))],
                under: Under::Zero,
                cumulative: true,
                normalize: true,
            },
        },
        Subject::IntegrateLine => Operation::Integrate {
            spec: IntegrateSpec {
                ranges: vec![(px(-4.0), px(4.0))],
                under: Under::Line,
                cumulative: false,
                normalize: true,
            },
        },
        Subject::FitGaussian => fit(Model::Gaussian),
        Subject::FitLinear => fit(Model::Linear),
        Subject::Peaks => Operation::Peaks {
            spec: PeaksSpec {
                shape: PeakShape::Gaussian,
                background: PeakBackground::Constant,
                seeds: vec![PeakSeed {
                    center: px(0.5),
                    height: None,
                    fwhm: None,
                }],
                link_widths: false,
                center_window: None,
            },
            auto: None,
            range: None,
            residuals: false,
        },
        Subject::Reconvolution => Operation::Reconvolution {
            spec: reconv_spec,
            residuals: false,
        },
        Subject::DirectDeconvolution => Operation::DirectDeconvolution {
            method: DirectMethod::Wiener { noise: Some(0.01) },
            shift: px(0.0),
            subtract_response_floor: false,
            response_rise_limit: None,
        },
        Subject::Smooth => Operation::Smooth {
            spec: SmoothSpec {
                method: SmoothMethod::SavitzkyGolay { order: 2 },
                window: SmoothWindow::XUnits(px(1.0)),
            },
        },
    };
    Scene {
        op,
        input: SeriesInput {
            x: scale(&c.x, kx),
            y: scale(&c.y, ky),
            sigma: None,
        },
        aux: c.aux.map(|(ax, ay)| AuxInput {
            x: scale(&ax, kx),
            y: scale(&ay, kr),
        }),
    }
}

fn run_scene(s: &Scene) -> Result<Outcome, AnalysisError> {
    run(&s.op, std::slice::from_ref(&s.input), s.aux.as_ref(), &[]).map(|mut v| v.remove(0))
}

// ── The scaling exponents of the outputs ──────────────────────────────

/// `2^(x·kx + y·ky + r·kr)`: how an output scales.
#[derive(Clone, Copy)]
struct Exp {
    x: i32,
    y: i32,
    r: i32,
}

const NONE: Exp = Exp { x: 0, y: 0, r: 0 };
const X: Exp = Exp { x: 1, y: 0, r: 0 };
const Y: Exp = Exp { x: 0, y: 1, r: 0 };
const XY: Exp = Exp { x: 1, y: 1, r: 0 };

/// Declared once per output key and per kind; an unknown key panics so that a
/// new output cannot slip past the oracle.
fn exponent(kind: OperationKind, key: &str) -> Exp {
    let known = match kind {
        OperationKind::Baseline => match key {
            "corrected" | "baseline" => Some(Y),
            "baseline.points" => Some(NONE),
            "baseline.slope" => Some(Exp { x: -1, y: 1, r: 0 }),
            "baseline.intercept" => Some(Y),
            _ => None,
        },
        OperationKind::Correct => match key {
            "corrected" => Some(Exp { x: 0, y: 1, r: -1 }),
            "count.out_of_reference" => Some(NONE),
            _ => None,
        },
        OperationKind::Integrate => match key {
            "area" | "area.total" | "cumulative" => Some(XY),
            "area.from" | "area.to" => Some(X),
            "normalized" => Some(Exp { x: -1, y: 0, r: 0 }),
            _ => None,
        },
        OperationKind::Fit => match key {
            "param.y0" | "param.A" | "param.intercept" | "fit" | "residuals" => Some(Y),
            "param.xc" | "param.fwhm" => Some(X),
            "param.slope" => Some(Exp { x: -1, y: 1, r: 0 }),
            "stat.r_squared" | "stat.dof" | "stat.points" => Some(NONE),
            "stat.reduced_chi2" => Some(Exp { x: 0, y: 2, r: 0 }),
            _ => None,
        },
        OperationKind::Peaks => match key {
            "peak.height" | "background.y0" | "fit" | "peak" | "peaks_sum" | "background"
            | "residuals" => Some(Y),
            "peak.area" => Some(XY),
            "peak.center" | "peak.fwhm" => Some(X),
            "peak.area_percent" | "stat.r_squared" | "stat.dof" | "stat.points" => Some(NONE),
            "stat.reduced_chi2" => Some(Exp { x: 0, y: 2, r: 0 }),
            _ => None,
        },
        OperationKind::Reconvolution => match key {
            "param.bkg" | "param.A1" | "fit" | "residuals" | "component" | "background" => Some(Y),
            "param.tau1" | "param.shift" | "stat.tau_amplitude" | "stat.tau_intensity" => Some(X),
            "stat.r_squared" | "stat.dof" | "stat.points" | "count.background_points" => Some(NONE),
            "stat.reduced_chi2" => Some(Exp { x: 0, y: 2, r: 0 }),
            _ => None,
        },
        OperationKind::DirectDeconvolution => match key {
            "deconvolved" => Some(Y),
            "stat.noise_ratio" => Some(NONE),
            _ => None,
        },
        OperationKind::Smooth => match key {
            "smoothed" => Some(Y),
            "count.window" => Some(NONE),
            _ => None,
        },
        OperationKind::Combination => match key {
            "fit" | "residuals" | "reference" => Some(Y),
            k if k.starts_with("param.w") => Some(Exp { x: 0, y: 1, r: -1 }),
            "stat.r_squared" | "stat.dof" | "stat.points" | "count.out_of_reference" => Some(NONE),
            "stat.reduced_chi2" => Some(Exp { x: 0, y: 2, r: 0 }),
            _ => None,
        },
    };
    known.unwrap_or_else(|| panic!("{kind:?}: output key '{key}' has no declared exponent"))
}

// ── The oracle ────────────────────────────────────────────────────────

/// Absolute slack, in the subnormal range where the transformed input itself
/// lost bits.
const FLOOR: f64 = 1e-317;

/// What a run gave, compared with the clean run.
#[derive(Debug)]
enum Verdict {
    /// Same shape as the clean run, every output scaled. `nan` lists the
    /// outputs whose true value overflows and that are `NaN`.
    Scaled {
        added: Vec<Warning>,
        nan: Vec<String>,
    },
    Refused(AnalysisError),
    /// A difference, in words.
    #[allow(dead_code)] // read through `Debug` in the failure message
    Mismatch(String),
}

fn tolerance(subject: Subject) -> f64 {
    match subject.kind() {
        OperationKind::Baseline
        | OperationKind::Correct
        | OperationKind::Integrate
        | OperationKind::Smooth
        | OperationKind::Combination
        | OperationKind::DirectDeconvolution => 1e-9,
        OperationKind::Fit | OperationKind::Peaks | OperationKind::Reconvolution => 1e-6,
    }
}

/// One scalar against its oracle; `scale` is the magnitude the tolerance is
/// relative to.
fn compare(got: f64, clean: f64, e: i32, scale_ref: Option<f64>, tol: f64) -> Result<bool, String> {
    let want = p2(clean, e);
    if clean.is_nan() {
        return if got.is_nan() {
            Ok(false)
        } else {
            Err(format!("expected NaN, got {got:e}"))
        };
    }
    if !want.is_finite() {
        return if got.is_nan() {
            Ok(true)
        } else {
            Err(format!("true value overflows, expected NaN, got {got:e}"))
        };
    }
    if !got.is_finite() {
        return Err(format!("got {got:e}, expected {want:e}"));
    }
    let scale_ref = scale_ref.unwrap_or(want.abs());
    if (got - want).abs() <= tol * scale_ref + FLOOR {
        Ok(false)
    } else {
        Err(format!("got {got:e}, expected {want:e}"))
    }
}

fn judge_outcome(subject: Subject, e: Exps, clean: &Outcome, got: &Outcome) -> Verdict {
    let kind = subject.kind();
    let tol = tolerance(subject);
    let exp_of = |key: &str| {
        let x = exponent(kind, key);
        x.x * e.kx + x.y * e.ky + x.r * e.kr
    };
    let mut nan = Vec::new();
    let total_is_nan = got
        .values
        .iter()
        .any(|w| w.key == "area.total" && w.value.is_nan());
    if got.skipped != clean.skipped {
        return Verdict::Mismatch(format!("skipped {} vs {}", got.skipped, clean.skipped));
    }
    for v in &clean.values {
        let Some(w) = got
            .values
            .iter()
            .find(|w| w.key == v.key && w.index == v.index)
        else {
            return Verdict::Mismatch(format!("value {} #{:?} missing", v.key, v.index));
        };
        let s = exp_of(&v.key);
        match compare(w.value, v.value, s, None, tol) {
            Ok(true) => nan.push(v.key.clone()),
            Ok(false) => {}
            Err(m) => return Verdict::Mismatch(format!("value {} #{:?}: {m}", v.key, v.index)),
        }
        match (v.error, w.error) {
            (None, None) => {}
            (Some(a), Some(b)) => {
                if let Err(m) = compare(b, a, s, None, tol.max(1e-4)) {
                    return Verdict::Mismatch(format!("error of {} #{:?}: {m}", v.key, v.index));
                }
            }
            (a, b) => {
                return Verdict::Mismatch(format!("error of {}: {a:?} vs {b:?}", v.key));
            }
        }
    }
    for c in &clean.columns {
        let Some(d) = got
            .columns
            .iter()
            .find(|d| d.key == c.key && d.index == c.index)
        else {
            return Verdict::Mismatch(format!("column {} #{:?} missing", c.key, c.index));
        };
        if d.data.len() != c.data.len() {
            return Verdict::Mismatch(format!("column {} length", c.key));
        }
        let s = exp_of(c.key);
        let top = c
            .data
            .iter()
            .filter(|v| v.is_finite())
            .fold(0.0_f64, |m, v| m.max(p2(*v, s).abs()));
        let mut overflowed = false;
        for (i, (a, b)) in c.data.iter().zip(&d.data).enumerate() {
            // A NaN total area makes the normalization NaN (integrate.rs, #275).
            if c.key == "normalized" && total_is_nan && b.is_nan() {
                overflowed = true;
                continue;
            }
            match compare(*b, *a, s, Some(top), tol) {
                Ok(o) => overflowed |= o,
                Err(m) => return Verdict::Mismatch(format!("column {} row {i}: {m}", c.key)),
            }
        }
        if overflowed {
            nan.push(c.key.to_string());
        }
    }
    let added: Vec<Warning> = got
        .warnings
        .iter()
        .filter(|w| !clean.warnings.contains(w))
        .cloned()
        .collect();
    if clean.warnings.iter().any(|w| !got.warnings.contains(w)) {
        return Verdict::Mismatch(format!(
            "a clean warning vanished: {:?} -> {:?}",
            clean.warnings, got.warnings
        ));
    }
    Verdict::Scaled { added, nan }
}

fn judge(subject: Subject, class: Class) -> Verdict {
    let clean = run_scene(&scene(subject, Exps::default()))
        .unwrap_or_else(|e| panic!("{subject:?}: the clean run fails: {e:?}"));
    match run_scene(&scene(subject, class.exps())) {
        Err(e) => Verdict::Refused(e),
        Ok(got) => judge_outcome(subject, class.exps(), &clean, &got),
    }
}

/// `Ok` when the verdict is what the cell promises.
fn meets(expect: Expect, verdict: &Verdict) -> Result<(), String> {
    let bad = || Err(format!("expected {expect:?}, observed {verdict:?}"));
    match (expect, verdict) {
        (Expect::Scaled, Verdict::Scaled { added, nan }) if added.is_empty() && nan.is_empty() => {
            Ok(())
        }
        (Expect::Warned(set), Verdict::Scaled { added, nan })
            if nan.is_empty() && added.as_slice() == set =>
        {
            Ok(())
        }
        (Expect::DocumentedNan(_, set), Verdict::Scaled { added, nan })
            if added.as_slice() == set && !nan.is_empty() =>
        {
            Ok(())
        }
        (Expect::Refused(_), Verdict::Refused(e)) if is_clear_refusal(e) => Ok(()),
        _ => bad(),
    }
}

fn run_subject(subject: Subject) {
    let mut failures = Vec::new();
    for class in CLASSES {
        let ex = expect(subject, class);
        if matches!(ex, Expect::Defect(_)) {
            continue;
        }
        if let Err(m) = meets(ex, &judge(subject, class)) {
            failures.push(format!("[{subject:?} x {class:?}] {m}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// A clear refusal: `InvalidParameter` on the signal (deconvolution, #575),
/// `BaselineOutOfRange` (line baseline, #594) or `FittedValueOutOfRange` (fit,
/// peaks, reconvolution, #599). Another package adds its own here.
fn is_clear_refusal(e: &AnalysisError) -> bool {
    match e {
        AnalysisError::InvalidParameter { name } => name == "signal",
        AnalysisError::BaselineOutOfRange | AnalysisError::FittedValueOutOfRange => true,
        _ => false,
    }
}

/// The minimal contract of a defect cell: the right scaled value, or a clear
/// refusal (`is_clear_refusal`). It never imposes a fix. Unused while no
/// cell is a defect (#602).
#[allow(dead_code)]
fn assert_defect_contract(subject: Subject, class: Class) {
    match judge(subject, class) {
        Verdict::Scaled { .. } => {}
        Verdict::Refused(e) if is_clear_refusal(&e) => {}
        other => panic!("[{subject:?} x {class:?}] {other:?}"),
    }
}

// ── One test per subject ──────────────────────────────────────────────

macro_rules! subject_test {
    ($name:ident, $subject:expr) => {
        #[test]
        fn $name() {
            run_subject($subject);
        }
    };
}

subject_test!(
    baseline_segments_on_extreme_values,
    Subject::BaselineSegments
);
subject_test!(baseline_line_on_extreme_values, Subject::BaselineLine);
subject_test!(baseline_spline_on_extreme_values, Subject::BaselineSpline);
subject_test!(correct_on_extreme_values, Subject::Correct);
subject_test!(integrate_on_extreme_values, Subject::Integrate);
subject_test!(integrate_line_on_extreme_values, Subject::IntegrateLine);
subject_test!(fit_gaussian_on_extreme_values, Subject::FitGaussian);
subject_test!(fit_linear_on_extreme_values, Subject::FitLinear);
subject_test!(peaks_on_extreme_values, Subject::Peaks);
subject_test!(reconvolution_on_extreme_values, Subject::Reconvolution);
subject_test!(
    direct_deconvolution_on_extreme_values,
    Subject::DirectDeconvolution
);
subject_test!(smooth_on_extreme_values, Subject::Smooth);

/// The defect cells: one `#[ignore]` test each, generated with the registry
/// that `every_defect_cell_is_registered_with_its_issue` checks against
/// `expect`.
macro_rules! defect_tests {
    ($($name:ident: $subject:ident, $class:ident, $issue:literal, $why:literal;)*) => {
        const REGISTERED: &[(Subject, Class, u32)] =
            &[$((Subject::$subject, Class::$class, $issue)),*];
        $(
            #[test]
            #[ignore = concat!("#", $issue, ": ", $why)]
            fn $name() {
                assert_defect_contract(Subject::$subject, Class::$class);
            }
        )*
    };
}

defect_tests! {}

#[test]
fn every_operation_kind_has_a_subject() {
    // The linear combination (#644) has its own module below
    // (`combination_extremes`): its scene needs several references, which a
    // `Scene` does not carry yet.
    for kind in OperationKind::ALL
        .into_iter()
        .filter(|k| *k != OperationKind::Combination)
    {
        assert!(
            SUBJECTS.iter().any(|s| s.kind() == kind),
            "{kind:?} has no subject"
        );
    }
}

#[test]
fn every_subject_builds_its_own_kind() {
    for s in SUBJECTS {
        assert_eq!(scene(s, Exps::default()).op.kind(), s.kind(), "{s:?}");
    }
}

#[test]
fn every_defect_cell_is_registered_with_its_issue() {
    for subject in SUBJECTS {
        for class in CLASSES {
            if let Expect::Defect(n) = expect(subject, class) {
                assert_ne!(n, 0, "[{subject:?} x {class:?}] has no issue number");
                assert!(
                    REGISTERED.contains(&(subject, class, n)),
                    "[{subject:?} x {class:?}] has no ignored test for #{n}"
                );
            }
        }
    }
    for (subject, class, n) in REGISTERED {
        assert!(
            matches!(expect(*subject, *class), Expect::Defect(m) if m == *n),
            "[{subject:?} x {class:?}] has an ignored test but is no longer a defect of #{n}"
        );
    }
}

// Fit, decomposition into peaks and reconvolution on a huge or a tiny Y
// (#588): the calculation runs on Y divided by an exact power of two, the
// Y-unit results are multiplied back. Every "exact" comparison below uses a
// base curve whose largest `|y|` is in `[1, 2)`, so that the scaled curve is
// bit-for-bit the base curve.
mod rescale_contracts {
    use stokesforge_analysis::deconv::{ReconvBackground, ReconvSpec, RESCALE_ABOVE_EXPONENT};
    use stokesforge_analysis::fit::{FitSpec, ParamSetting};
    use stokesforge_analysis::model::Model;
    use stokesforge_analysis::ops::{run, AuxInput, Operation, Outcome, SeriesInput, Warning};
    use stokesforge_analysis::peaks::{PeakBackground, PeakSeed, PeakShape, PeaksSpec};
    use stokesforge_analysis::AnalysisError;

    fn pow2(v: f64, e: i32) -> f64 {
        libm::scalbn(v, e)
    }

    fn val(o: &Outcome, key: &str) -> f64 {
        o.values
            .iter()
            .find(|v| v.key == key)
            .unwrap_or_else(|| panic!("value '{key}' missing"))
            .value
    }

    fn err(o: &Outcome, key: &str) -> Option<f64> {
        o.values.iter().find(|v| v.key == key).unwrap().error
    }

    fn indexed(o: &Outcome, key: &str, i: usize) -> f64 {
        o.values
            .iter()
            .find(|v| v.key == key && v.index == Some(i))
            .unwrap_or_else(|| panic!("value '{key}' #{i} missing"))
            .value
    }

    fn gauss(x: f64, y0: f64, a: f64, xc: f64, w: f64) -> f64 {
        y0 + a * libm::exp(-4.0 * std::f64::consts::LN_2 * ((x - xc) / w).powi(2))
    }

    /// A noisy Gaussian on 50 points, its maximum brought into `[1, 2)`.
    fn base_gaussian() -> SeriesInput {
        let x: Vec<f64> = (0..50).map(|i| i as f64 * 10.0 / 49.0).collect();
        let mut y: Vec<f64> = x
            .iter()
            .enumerate()
            .map(|(i, &v)| gauss(v, 0.1, 1.2, 5.0, 1.0) + 0.01 * libm::sin(7.0 * i as f64))
            .collect();
        normalize(&mut y);
        SeriesInput { x, y, sigma: None }
    }

    /// Divides by the power of two that brings the largest `|y|` into `[1, 2)`.
    fn normalize(y: &mut [f64]) {
        let max = y.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        let e = libm::ilogb(max);
        for v in y.iter_mut() {
            *v = pow2(*v, -e);
        }
    }

    fn scaled(inp: &SeriesInput, e: i32) -> SeriesInput {
        SeriesInput {
            x: inp.x.clone(),
            y: inp.y.iter().map(|v| pow2(*v, e)).collect(),
            sigma: inp
                .sigma
                .as_ref()
                .map(|s| s.iter().map(|v| pow2(*v, e)).collect()),
        }
    }

    fn fit_op(model: Model, params: Vec<ParamSetting>) -> Operation {
        Operation::Fit {
            spec: FitSpec { model, params },
            range: None,
            residuals: false,
        }
    }

    fn fit_one(op: &Operation, inp: &SeriesInput) -> Result<Outcome, AnalysisError> {
        run(op, std::slice::from_ref(inp), None, &[]).map(|mut v| v.remove(0))
    }

    fn setting(
        initial: Option<f64>,
        fixed: bool,
        min: Option<f64>,
        max: Option<f64>,
    ) -> ParamSetting {
        ParamSetting {
            initial,
            fixed,
            min,
            max,
            shared: false,
        }
    }

    fn close(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * a.abs().max(b.abs())
    }

    #[test]
    fn the_rescaled_fit_is_the_unscaled_fit_times_a_power_of_two() {
        let base = base_gaussian();
        // y0 fixed, a maximum on A: the settings in Y units are scaled too.
        let settings = |e: i32| {
            vec![
                setting(Some(pow2(0.1, e)), true, None, None),
                setting(None, false, None, Some(pow2(5.0, e))),
            ]
        };
        let a = fit_one(&fit_op(Model::Gaussian, settings(0)), &base).unwrap();
        for e in [600, 500, -600] {
            let b = fit_one(&fit_op(Model::Gaussian, settings(e)), &scaled(&base, e)).unwrap();
            for key in ["param.y0", "param.A"] {
                assert_eq!(
                    val(&b, key).to_bits(),
                    pow2(val(&a, key), e).to_bits(),
                    "{key} {e}"
                );
                assert_eq!(
                    err(&b, key).map(f64::to_bits),
                    err(&a, key).map(|v| pow2(v, e).to_bits()),
                    "{key} error {e}"
                );
            }
            for key in ["param.xc", "param.fwhm", "stat.r_squared", "stat.dof"] {
                assert_eq!(val(&b, key).to_bits(), val(&a, key).to_bits(), "{key} {e}");
            }
            for key in ["param.xc", "param.fwhm"] {
                assert_eq!(
                    err(&b, key).map(f64::to_bits),
                    err(&a, key).map(f64::to_bits)
                );
            }
            assert_eq!(b.warnings.contains(&Warning::SignalRescaled), e > 0, "{e}");
        }
        // The reduced χ² of an unweighted fit grows with the square of Y.
        let b = fit_one(&fit_op(Model::Gaussian, settings(500)), &scaled(&base, 500)).unwrap();
        assert_eq!(
            val(&b, "stat.reduced_chi2").to_bits(),
            pow2(val(&a, "stat.reduced_chi2"), 1000).to_bits()
        );
    }

    #[test]
    fn a_constrained_line_on_a_huge_y_converges_to_the_right_values() {
        // A starting slope of 3e160 for a true slope of 1e160: the unscaled
        // residual (1e160)² overflows at the start.
        let x: Vec<f64> = (0..10).map(|i| i as f64).collect();
        let y: Vec<f64> = x
            .iter()
            .map(|v| 1e160 * (1.0 + v) * (1.0 + 1e-3 * libm::sin(3.0 * v)))
            .collect();
        let inp = SeriesInput { x, y, sigma: None };
        let params = vec![
            setting(None, false, None, None),
            setting(Some(3e160), false, Some(0.0), None),
        ];
        let o = fit_one(&fit_op(Model::Linear, params), &inp).unwrap();
        assert!(
            close(val(&o, "param.slope"), 1e160, 1e-2),
            "{}",
            val(&o, "param.slope")
        );
        assert!(
            close(val(&o, "param.intercept"), 1e160, 1e-2),
            "{}",
            val(&o, "param.intercept")
        );
        assert!(o.warnings.contains(&Warning::SignalRescaled));
    }

    #[test]
    fn a_polynomial_on_the_qr_path_scales_its_coefficients_and_errors() {
        let x: Vec<f64> = (0..30).map(|i| i as f64 * 0.1).collect();
        let mut y: Vec<f64> = x
            .iter()
            .enumerate()
            .map(|(i, v)| 1.0 + 0.5 * v + 0.1 * v * v + 0.01 * libm::sin(5.0 * i as f64))
            .collect();
        normalize(&mut y);
        let base = SeriesInput { x, y, sigma: None };
        let op = fit_op(Model::Polynomial { degree: 2 }, vec![]);
        let a = fit_one(&op, &base).unwrap();
        let b = fit_one(&op, &scaled(&base, 600)).unwrap();
        for k in 0..3 {
            let key = format!("param.c{k}");
            assert!(
                close(val(&b, &key), pow2(val(&a, &key), 600), 1e-12),
                "{key}"
            );
            let (ea, eb) = (err(&a, &key).unwrap(), err(&b, &key).unwrap());
            assert!(close(eb, pow2(ea, 600), 1e-12), "{key} error");
        }
        assert!(b.warnings.contains(&Warning::SignalRescaled));
    }

    fn two_peaks() -> SeriesInput {
        let x: Vec<f64> = (0..120).map(|i| i as f64 * 0.25).collect();
        let mut y: Vec<f64> = x
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                gauss(v, 0.05, 1.0, 10.0, 3.0)
                    + gauss(v, 0.0, 0.6, 20.0, 4.0)
                    + 0.002 * libm::sin(3.0 * i as f64)
            })
            .collect();
        normalize(&mut y);
        SeriesInput { x, y, sigma: None }
    }

    fn peaks_op(heights: Option<[f64; 2]>) -> Operation {
        let seed = |c: f64, k: usize| PeakSeed {
            center: c,
            height: heights.map(|h| h[k]),
            fwhm: None,
        };
        Operation::Peaks {
            spec: PeaksSpec {
                shape: PeakShape::Gaussian,
                background: PeakBackground::Constant,
                seeds: vec![seed(10.0, 0), seed(20.0, 1)],
                link_widths: false,
                center_window: None,
            },
            auto: None,
            range: None,
            residuals: false,
        }
    }

    #[test]
    fn peaks_on_a_huge_y_scale_heights_and_areas_only() {
        let base = two_peaks();
        let a = fit_one(&peaks_op(Some([0.9, 0.5])), &base).unwrap();
        let b = fit_one(
            &peaks_op(Some([pow2(0.9, 600), pow2(0.5, 600)])),
            &scaled(&base, 600),
        )
        .unwrap();
        for i in [1, 2] {
            for key in ["peak.height", "peak.area"] {
                assert_eq!(
                    indexed(&b, key, i).to_bits(),
                    pow2(indexed(&a, key, i), 600).to_bits()
                );
            }
            for key in ["peak.center", "peak.fwhm", "peak.area_percent"] {
                assert_eq!(
                    indexed(&b, key, i).to_bits(),
                    indexed(&a, key, i).to_bits(),
                    "{key}"
                );
            }
        }
        assert_eq!(
            val(&b, "background.y0").to_bits(),
            pow2(val(&a, "background.y0"), 600).to_bits()
        );
        // The curves written to the sheet come from the scaled-back model.
        for key in ["background", "peaks_sum", "peak"] {
            let col = |o: &Outcome| {
                o.columns
                    .iter()
                    .find(|c| c.key == key)
                    .unwrap()
                    .data
                    .clone()
            };
            let expected: Vec<u64> = col(&a).iter().map(|v| pow2(*v, 600).to_bits()).collect();
            let got: Vec<u64> = col(&b).iter().map(|v| v.to_bits()).collect();
            assert_eq!(got, expected, "{key}");
        }
        assert!(b.warnings.contains(&Warning::SignalRescaled));
        assert!(!a.warnings.contains(&Warning::SignalRescaled));
    }

    #[test]
    fn reconvolution_on_a_huge_y_scales_the_background_and_amplitudes_only() {
        let n = 200;
        let x: Vec<f64> = (0..n).map(|i| i as f64 * 0.05).collect();
        let irf_y: Vec<f64> = x
            .iter()
            .map(|t| libm::exp(-(t - 1.0_f64).powi(2) / (2.0 * 0.1 * 0.1)))
            .collect();
        let aux = AuxInput {
            x: x.clone(),
            y: irf_y.clone(),
        };
        let sum: f64 = irf_y.iter().sum();
        let u: Vec<f64> = x.iter().map(|t| 50.0 * libm::exp(-t / 1.5)).collect();
        let mut y: Vec<f64> = (0..n)
            .map(|k| {
                (0..=k).map(|j| irf_y[j] / sum * u[k - j]).sum::<f64>()
                    + 0.5
                    + 0.01 * libm::sin(k as f64)
            })
            .collect();
        normalize(&mut y);
        let base = SeriesInput { x, y, sigma: None };
        let op = Operation::Reconvolution {
            spec: ReconvSpec {
                components: 1,
                params: vec![],
                shift_initial: 0.0,
                fit_shift: false,
                window: None,
                background: ReconvBackground::Fitted,
                rise_limit: None,
                subtract_response_floor: false,
                response_rise_limit: None,
            },
            residuals: false,
        };
        let a = run(&op, std::slice::from_ref(&base), Some(&aux), &[])
            .unwrap()
            .remove(0);
        let b = run(&op, &[scaled(&base, 600)], Some(&aux), &[])
            .unwrap()
            .remove(0);
        for key in ["param.bkg", "param.A1"] {
            assert_eq!(
                val(&b, key).to_bits(),
                pow2(val(&a, key), 600).to_bits(),
                "{key}"
            );
        }
        for key in ["param.tau1", "param.shift", "stat.r_squared"] {
            assert_eq!(val(&b, key).to_bits(), val(&a, key).to_bits(), "{key}");
        }
        assert!(b.warnings.contains(&Warning::SignalRescaled));
        assert!(!a.warnings.contains(&Warning::SignalRescaled));
    }

    #[test]
    fn a_weighted_fit_keeps_its_reduced_chi2_and_scales_sigma_with_y() {
        let mut base = base_gaussian();
        base.sigma = Some(base.y.iter().map(|y| 0.01 * (1.0 + y)).collect());
        let op = fit_op(Model::Gaussian, vec![]);
        let a = fit_one(&op, &base).unwrap();
        let b = fit_one(&op, &scaled(&base, 600)).unwrap();
        assert!(b.warnings.contains(&Warning::SignalRescaled));
        assert!(!b.warnings.contains(&Warning::ReducedChi2TooLarge));
        assert_eq!(
            val(&b, "stat.reduced_chi2").to_bits(),
            val(&a, "stat.reduced_chi2").to_bits()
        );
        assert_eq!(
            val(&b, "param.A").to_bits(),
            pow2(val(&a, "param.A"), 600).to_bits()
        );
    }

    #[test]
    fn the_rescaling_threshold_of_the_fits_is_two_to_the_400() {
        // An exact line (QR path): its largest |y| is the last point.
        let top = pow2(1.0, RESCALE_ABOVE_EXPONENT);
        let x: Vec<f64> = (0..10).map(|i| i as f64).collect();
        let mut y: Vec<f64> = x.iter().map(|v| top * (0.5 + 0.5 * v / 9.0)).collect();
        y[9] = top;
        let mut inp = SeriesInput { x, y, sigma: None };
        let op = fit_op(Model::Linear, vec![]);
        let at = fit_one(&op, &inp).unwrap();
        assert!(!at.warnings.contains(&Warning::SignalRescaled));
        inp.y[9] = top.next_up();
        let above = fit_one(&op, &inp).unwrap();
        assert!(above.warnings.contains(&Warning::SignalRescaled));
        // Below: the tiny side, silent.
        let low = pow2(1.0, -RESCALE_ABOVE_EXPONENT);
        for v in &mut inp.y {
            *v = *v / top * low;
        }
        inp.y[9] = low;
        assert!(fit_one(&op, &inp).unwrap().warnings.is_empty());
    }

    #[test]
    fn a_custom_formula_refuses_a_huge_y_with_its_own_error() {
        let mut inp = base_gaussian();
        for v in &mut inp.y {
            *v *= 1e200;
        }
        let op = fit_op(
            Model::Custom {
                formula: "y0+A*exp(-4*ln(2)*((x-xc)/w)^2)".into(),
            },
            vec![],
        );
        assert_eq!(
            fit_one(&op, &inp).unwrap_err(),
            AnalysisError::CustomModelYTooLarge
        );
        // A tiny Y is left as it is: no refusal of this kind.
        for v in &mut inp.y {
            *v *= 1e-400;
        }
        assert_ne!(
            fit_one(&op, &inp).err(),
            Some(AnalysisError::CustomModelYTooLarge)
        );
    }

    #[test]
    fn a_global_fit_uses_one_scale_from_the_largest_curve() {
        let a = base_gaussian();
        let mut b = base_gaussian();
        for v in &mut b.y {
            *v *= 0.5;
        }
        let params = vec![
            setting(None, false, None, None),
            setting(None, false, None, None),
            ParamSetting {
                shared: true,
                ..Default::default()
            },
            ParamSetting {
                shared: true,
                ..Default::default()
            },
        ];
        let op = fit_op(Model::Gaussian, params);
        let out = run(&op, &[scaled(&a, 600), scaled(&b, 590)], None, &[]).unwrap();
        assert!(out[0].warnings.contains(&Warning::SignalRescaled));
        let (a1, a2) = (val(&out[0], "param.A"), val(&out[1], "param.A"));
        assert!(close(a1 / a2, 2048.0, 0.1), "{a1} {a2}");
        assert!(a1.is_finite() && a1 > 1e170);
        assert!((val(&out[0], "param.xc") - 5.0).abs() < 0.1);
    }
}

/// An interpolation whose X difference overflows must not empty the kernel of
/// a direct deconvolution (#585). Kept apart from the table: the IRF has two
/// nodes spanning the whole f64 range, which no class builds.
mod interpolation_overflow {
    use stokesforge_analysis::deconv::{deconvolve, DirectMethod};
    use stokesforge_analysis::series::Series;
    use stokesforge_analysis::AnalysisError;

    #[test]
    fn an_irf_spanning_the_whole_f64_range_still_gives_a_kernel() {
        let signal = Series::new(vec![-0.5e308, 0.0, 0.5e308], vec![0.0, 1.0, 0.0]);
        let irf = Series::new(vec![-1e308, 1e308], vec![0.0, 2.0]);
        match deconvolve(
            &signal,
            &irf,
            0.0,
            DirectMethod::Wiener { noise: Some(0.01) },
        ) {
            Ok(r) => assert!(r.values.iter().all(|v| v.is_finite()), "{:?}", r.values),
            Err(AnalysisError::EmptyResponse) => panic!("the kernel is empty"),
            Err(e) => panic!("unexpected refusal: {e:?}"),
        }
    }
}

mod integral_step_overflow {
    use stokesforge_analysis::integrate::{integrate, IntegrateSpec, Under};
    use stokesforge_analysis::series::Series;

    fn spec(under: Under) -> IntegrateSpec {
        IntegrateSpec {
            ranges: vec![],
            under,
            cumulative: false,
            normalize: false,
        }
    }

    #[test]
    fn an_x_step_wider_than_f64_max_gives_the_finite_area() {
        let s = Series::new(vec![-1e308, 1e308], vec![0.5, 0.5]);
        assert_eq!(integrate(&s, &spec(Under::Zero)).unwrap().total, 1e308);
    }

    #[test]
    fn a_true_overflow_is_still_nan() {
        let s = Series::new(vec![-1e308, 1e308], vec![1.5, 1.5]);
        assert!(integrate(&s, &spec(Under::Zero)).unwrap().total.is_nan());
    }
}

// Weighted sum of reference spectra on a huge or a tiny Y (#644): the fit
// runs on Y and the reference columns divided by exact powers of two, so
// scaling Y by `2^k` scales the weights and their errors by
// exactly `2^k`. (Not a cell of the table above: a `Scene` carries one reference at most;
// `every_operation_kind_has_a_subject` exempts it.)
mod combination_extremes {
    use stokesforge_analysis::combination::{combine, CombinationSpec};
    use stokesforge_analysis::ops::{AuxInput, SeriesInput};

    fn run(k: i32) -> stokesforge_analysis::combination::Combination {
        let xs: Vec<f64> = (0..20).map(f64::from).collect();
        let s1 = |x: f64| 1.0 + x;
        let s2 = |x: f64| (x - 9.0) * (x - 9.0) / 10.0;
        let y: Vec<f64> = xs
            .iter()
            .map(|&x| {
                let v = 0.3 * s1(x) + 0.7 * s2(x) + 0.05 * (((x * 7.0) % 5.0) - 2.0);
                libm::scalbn(v, k)
            })
            .collect();
        let refs: Vec<AuxInput> = [s1, s2]
            .iter()
            .map(|f| AuxInput {
                x: xs.clone(),
                y: xs.iter().map(|&x| f(x)).collect(),
            })
            .collect();
        let data = SeriesInput {
            x: xs,
            y,
            sigma: None,
        };
        let spec = CombinationSpec {
            non_negative: false,
            range: None,
        };
        combine(&data, &refs, &spec).unwrap()
    }

    #[test]
    fn weights_scale_exactly_with_y() {
        let base = run(0);
        for k in [996, -996] {
            let r = run(k);
            let pairs = base.weights.iter().zip(&r.weights);
            for (b, g) in pairs {
                assert_eq!(g.value, libm::scalbn(b.value, k), "k = {k}");
                assert_eq!(
                    g.error.unwrap(),
                    libm::scalbn(b.error.unwrap(), k),
                    "k = {k}"
                );
            }
            assert!((r.r_squared - base.r_squared).abs() < 1e-15);
        }
    }
}

// The floor of the response on a huge response (#658): it is measured in the
// units the kernel scales by an exact power of two (#575), so a response
// multiplied by 2^500 gives the very kernel, and the floor, of the unscaled one.
mod response_floor_on_a_huge_response {
    use stokesforge_analysis::deconv::{
        deconvolve_with_floor, response_floor, DirectMethod, ResponseFloor,
    };
    use stokesforge_analysis::series::Series;

    #[test]
    fn a_response_times_two_to_the_1020_gives_the_same_floor_and_kernel() {
        let x: Vec<f64> = (0..200).map(|i| i as f64 * 0.1).collect();
        let irf_y: Vec<f64> = x
            .iter()
            .map(|t| 0.5 + libm::exp(-(t - 5.0_f64).powi(2) / 0.5))
            .collect();
        let huge_y: Vec<f64> = irf_y.iter().map(|v| libm::scalbn(*v, 1020)).collect();
        let signal_y: Vec<f64> = x.iter().map(|t| 3.0 * libm::exp(-t / 2.0)).collect();
        let signal = Series::new(x.clone(), signal_y);
        let plain = Series::new(x.clone(), irf_y);
        let huge = Series::new(x, huge_y);
        let (level, points) = response_floor(&plain, None).unwrap();
        let (big_level, big_points) = response_floor(&huge, None).unwrap();
        assert_eq!(points, big_points);
        assert_eq!(libm::scalbn(level, 1020).to_bits(), big_level.to_bits());
        let floor = ResponseFloor {
            subtract: true,
            rise_limit: None,
        };
        for method in [
            DirectMethod::RichardsonLucy { iterations: 10 },
            DirectMethod::Wiener { noise: Some(1e-3) },
        ] {
            let a = deconvolve_with_floor(&signal, &plain, 0.0, method, floor).unwrap();
            let b = deconvolve_with_floor(&signal, &huge, 0.0, method, floor).unwrap();
            assert_eq!(a.values, b.values, "{method:?}");
            assert_eq!(a.response_floor_points, b.response_floor_points);
        }
    }
}
