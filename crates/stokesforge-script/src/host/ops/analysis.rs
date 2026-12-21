//! `pyst.analysis` (#181), served to the runner (#639, lot L3b): the
//! computations of the Analysis menu, from a script.
//!
//! Each operation describes **one operation** of `stokesforge-analysis` on a
//! series (a Y column, its optional X) and records it as a project
//! calculation: the same output columns, the same trace, the same automatic
//! recalculation as from the analysis window. The write is a
//! `Command::AddCalculation` of the script's write group: a single Ctrl+Z
//! (or `pyst.undo()`) undoes the calculation with its columns.
//!
//! # The calls
//!
//! `analysis.baseline`, `analysis.correct`, `analysis.smooth`,
//! `analysis.integrate`, `analysis.fit`, `analysis.peaks`,
//! `analysis.reconvolve`, `analysis.deconvolve`, `analysis.combination` and
//! `analysis.readiness`
//! ([`OPS`]). The arguments are a JSON object with the names of the Python
//! parameters; the stub (`python/pyst/analysis.py`) encodes every value:
//!
//! - a handle is `{id, epoch}`, a list of handles a JSON array;
//! - a number that is not finite is the text `"nan"`, `"inf"` or `"-inf"`
//!   (JSON has no such number; the point `(nan, nan)` of `readiness` means
//!   "not placed yet");
//! - a tuple is an array; `None` is `null` or absent.
//!
//! A value of the wrong type is refused as `invalid_value` ("argument … has the
//! wrong type"), with the same messages as before for what the operation
//! itself refuses.
//!
//! # What is answered
//!
//! `{columns, values, errors, warnings}` for one series, `{series: [...]}` for a
//! batch (#201). `columns`, `values` and `errors` are **lists of `[key, value]`
//! pairs** in the order of the calculation (a JSON object would lose it); a
//! column is a handle `{id, epoch}`, a value a number encoded as above. The stub
//! builds the dictionaries.
//!
//! # Batches (#201)
//!
//! `y` accepts a handle **or a list** of handles: the batch is a single
//! multi-series calculation, as in the analysis window, undone by a single
//! Ctrl+Z. `x` and `sigma` apply to all the series (one handle) or one per
//! series (a list of the same length). `fit(shared=[names])` makes it a
//! global fit.
//!
//! # Names of the written columns
//!
//! Long name, unit and comment are those of the analysis window, through the
//! single rule of `stokesforge-core` (`OutputName`, #256): "Intensity
//! (B-corr)", "Baseline of B"... The unit is the source's, the comment is
//! the family title. Only difference: the text is always in English (the
//! interface language does not go through scripts). The name is frozen at
//! creation; recalculation rewrites only the data.
//!
//! The operation builders (`baseline_operation`, `fit_operation`...) and
//! [`run_operation`] are shared with the embedded surface (`crate::analysis`)
//! until it is removed.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use serde_json::{json, Map, Value};
use stokesforge_analysis::baseline::{BaselineMethod, BaselineOp, Interpolation};
use stokesforge_analysis::correct::CorrectOp;
use stokesforge_analysis::deconv::{DirectMethod, ReconvBackground, ReconvSpec};
use stokesforge_analysis::fit::{FitSpec, ParamSetting};
use stokesforge_analysis::integrate::{IntegrateSpec, Under};
use stokesforge_analysis::model::Model;
use stokesforge_analysis::ops::{AutoDetect, Operation, Readiness, Warning, MAX_REFERENCES};
use stokesforge_analysis::peaks::{PeakBackground, PeakSeed, PeakShape, PeaksSpec};
use stokesforge_analysis::smooth::{SmoothMethod, SmoothSpec, SmoothWindow};
use stokesforge_analysis::AnalysisError;
use stokesforge_commands::Command;
use stokesforge_core::{
    compute, family_english, output_unit, validate_references, wants_output, AuxRef, Calculation,
    CalculationDraft, ColumnMeta, Computed, NodeId, OutputChoice, OutputDraft, OutputName,
    SeriesRef, SeriesResult, Tree,
};

use super::dispatch::{Answer, Refusal};
use crate::bridge::{checked_node, HostError};
use crate::context::ScriptContext;

/// The operations of this module.
pub(crate) const OPS: &[&str] = &[
    "analysis.baseline",
    "analysis.correct",
    "analysis.smooth",
    "analysis.integrate",
    "analysis.fit",
    "analysis.peaks",
    "analysis.reconvolve",
    "analysis.deconvolve",
    "analysis.combination",
    "analysis.readiness",
];

/// Whether `op` is served here.
pub(crate) fn serves(op: &str) -> bool {
    OPS.contains(&op)
}

fn invalid(message: impl Into<String>) -> HostError {
    HostError::InvalidValue(message.into())
}

pub(crate) fn choice<T: Copy>(
    name: &str,
    value: &str,
    options: &[(&str, T)],
) -> Result<T, HostError> {
    options
        .iter()
        .find(|(key, _)| *key == value)
        .map(|(_, v)| *v)
        .ok_or_else(|| {
            let known: Vec<String> = options.iter().map(|(k, _)| format!("\"{k}\"")).collect();
            invalid(format!(
                "unknown {name} \"{value}\": use {}",
                known.join(", ")
            ))
        })
}

pub(crate) fn finite_range(
    name: &str,
    range: Option<(f64, f64)>,
) -> Result<Option<(f64, f64)>, HostError> {
    match range {
        Some((a, b)) if a.is_finite() && b.is_finite() => Ok(Some((a.min(b), a.max(b)))),
        Some(_) => Err(invalid(format!("{name} must hold finite numbers"))),
        None => Ok(None),
    }
}

/// The batch to record. The name, unit and comment of each column are the
/// core rule (`OutputName`, `output_unit`, `family_english`): the same as
/// those of the analysis window, in English; `wants_output` chooses the
/// columns written.
#[allow(clippy::too_many_arguments)]
fn draft(
    tree: &Tree,
    series: &[SeriesRef],
    op: Operation,
    aux: Option<AuxRef>,
    references: Vec<AuxRef>,
    computed: Computed,
    auto_recalc: bool,
    peaks: OutputChoice,
) -> CalculationDraft {
    let kind = op.kind();
    let outputs = computed
        .columns
        .iter()
        .filter(|c| wants_output(&op, &c.key, peaks))
        .map(|c| {
            let source = &series[c.series];
            OutputDraft {
                series: c.series,
                key: c.key.clone(),
                index: c.index,
                meta: ColumnMeta {
                    long_name: OutputName::of(tree, kind, source, &c.key, c.index).english(),
                    unit: output_unit(tree, source, &c.key),
                    comment: family_english(kind).to_string(),
                    ..ColumnMeta::default()
                },
                data: c.data.clone(),
            }
        })
        .collect();
    CalculationDraft {
        operation: op,
        series: series.to_vec(),
        aux,
        references,
        outputs,
        results: computed.results,
        auto_recalc,
        low_r2_dialog: true,
        destination: None,
    }
}

fn host<T>(result: Result<T, impl std::fmt::Display>) -> Result<T, HostError> {
    result.map_err(|e| invalid(e.to_string()))
}

/// A handle read from an argument, before validation against the snapshot.
pub(crate) type Raw = (NodeId, u64);

/// The input handles: one or several series (a **batch**, a single
/// multi-series calculation as in the analysis window, #201).
pub(crate) struct Inputs {
    /// `y` was a list: the result is returned series by series.
    pub(crate) batch: bool,
    pub(crate) y: Vec<Raw>,
    /// One X per series (the same one repeated when only one is given).
    pub(crate) x: Vec<Option<Raw>>,
    pub(crate) sigma: Vec<Option<Raw>>,
    pub(crate) aux: Option<(Raw, Option<Raw>)>,
    /// The reference columns of a linear combination, each with its own X.
    pub(crate) references: Vec<(Raw, Option<Raw>)>,
}

/// One or several handles, and whether it was a list.
pub(crate) type HandleList = (Vec<Raw>, bool);

impl Inputs {
    /// Gathers the `y`, `x`, `sigma` arguments (each a handle or a list): a
    /// single handle for `x` or `sigma` applies to all the series.
    pub(crate) fn assemble(
        y: HandleList,
        x: Option<HandleList>,
        sigma: Option<HandleList>,
        aux: Option<(Raw, Option<Raw>)>,
        references: Vec<(Raw, Option<Raw>)>,
    ) -> Result<Self, HostError> {
        let (y, batch) = y;
        let spread = |name: &str, arg: Option<HandleList>| -> Result<Vec<Option<Raw>>, HostError> {
            let Some((list, many)) = arg else {
                return Ok(vec![None; y.len()]);
            };
            match (many, list.len()) {
                (false, _) => Ok(vec![Some(list[0]); y.len()]),
                (true, n) if n == y.len() => Ok(list.into_iter().map(Some).collect()),
                (true, n) => Err(invalid(format!(
                    "{name} has {n} handles but y has {}: give one handle or one per series",
                    y.len()
                ))),
            }
        };
        let x = spread("x", x)?;
        let sigma = spread("sigma", sigma)?;
        Ok(Self {
            batch,
            y,
            x,
            sigma,
            aux,
            references,
        })
    }

    fn all(&self) -> impl Iterator<Item = Raw> + '_ {
        self.y
            .iter()
            .copied()
            .chain(self.x.iter().flatten().copied())
            .chain(self.sigma.iter().flatten().copied())
            .chain(
                self.aux
                    .iter()
                    .flat_map(|(y, x)| std::iter::once(*y).chain(*x)),
            )
            .chain(
                self.references
                    .iter()
                    .flat_map(|(y, x)| std::iter::once(*y).chain(*x)),
            )
    }
}

/// The English sentence of a computation warning.
pub(crate) fn warning_text(warning: &Warning) -> String {
    match warning {
        Warning::SignalStepNotUniform => "the X step is not constant".to_string(),
        Warning::IrfStepMismatch => "the response has a different X step".to_string(),
        Warning::NegativeClipped(n) => format!("{n} negative points were set to zero"),
        Warning::NotConverged => {
            "the fit did not converge: the model does not reach the data".to_string()
        }
        Warning::Undetermined(n) => {
            format!("{n} parameter(s) are not determined by the data (no uncertainty)")
        }
        Warning::IrfTruncated => {
            "the response is cut off above 1% of its peak (missing tail taken as zero)".to_string()
        }
        Warning::BridgedReferenceGap(n) => {
            format!("{n} point(s) were interpolated across an empty cell of the reference")
        }
        Warning::DivisionByZero(n) => format!("{n} division(s) by zero were left empty"),
        Warning::SignalRescaled => {
            "very large Y values: calculated at another scale, the result is exact".to_string()
        }
        Warning::NoPointBeforeRise => {
            "no signal point before the rise of the response: the background is 0".to_string()
        }
        Warning::NoResponsePointBeforeRise => {
            "no response point before its rise: no floor was subtracted".to_string()
        }
        Warning::ReducedChi2TooLarge => {
            "the reduced chi-squared is too large to be stored: left empty".to_string()
        }
        Warning::ShiftedX => "the polynomial was fitted with constraints on X values far from 0: \
             precision may be low (center X, e.g. subtract its mean)"
            .to_string(),
    }
}

/// What a recorded calculation says: the calculation, the results of each
/// series and the epoch of the project after the write.
pub(crate) type Recorded = (Arc<Calculation>, Vec<SeriesResult>, u64);

/// The key of an output column in the dictionary of the script
/// (`"peak.2"` for the second peak).
pub(crate) fn output_key(key: &str, index: Option<usize>) -> String {
    match index {
        Some(i) if key == "peak" || key == "reference" => format!("{key}.{i}"),
        _ => key.to_string(),
    }
}

/// The key of a result value (`"peak.height.1"`).
pub(crate) fn value_key(key: &str, index: Option<usize>) -> String {
    match index {
        Some(i) => format!("{key}.{i}"),
        None => key.to_string(),
    }
}

/// Records the operation: reads, computes, writes in the script's group and
/// returns what was recorded. The values are always kept (#564).
pub(crate) fn run_operation(
    context: &ScriptContext,
    op: Operation,
    inputs: &Inputs,
    auto_recalc: bool,
    replace_original: bool,
    peaks: OutputChoice,
) -> Result<Recorded, HostError> {
    let session = context.session();
    let prepare = |snapshot: &stokesforge_session::Snapshot| {
        for (id, epoch) in inputs.all() {
            checked_node(snapshot, id, epoch)?;
        }
        let series: Vec<SeriesRef> = (0..inputs.y.len())
            .map(|i| SeriesRef {
                x: inputs.x[i].map(|h| h.0),
                y: inputs.y[i].0,
                sigma: inputs.sigma[i].map(|h| h.0),
            })
            .collect();
        let aux = inputs.aux.map(|(y, x)| AuxRef {
            x: x.map(|h| h.0),
            y: y.0,
        });
        let references: Vec<AuxRef> = inputs
            .references
            .iter()
            .map(|(y, x)| AuxRef {
                x: x.map(|h| h.0),
                y: y.0,
            })
            .collect();
        validate_references(&op, &series, aux.as_ref(), &references)
            .map_err(|e| HostError::InvalidValue(e.to_string()))?;
        let computed = compute(&snapshot.tree, &op, &series, aux.as_ref(), &references)
            .map_err(|e| HostError::InvalidValue(e.to_string()))?;
        Ok::<_, HostError>((series, aux, references, computed))
    };
    let snapshot = session.snapshot().map_err(HostError::from_session)?;
    let (mut series, mut aux, mut references, mut computed) = prepare(&snapshot)?;
    let mut tree = snapshot.tree.clone();
    // The earlier calculations: ours is the one added to them, even if
    // another client creates one at the same moment.
    let mut known: BTreeSet<NodeId> = snapshot.tree.calculations().keys().copied().collect();
    if context.begin_write()? {
        // The group has just opened: read again to validate the epoch.
        let snapshot = session.snapshot().map_err(HostError::from_session)?;
        (series, aux, references, computed) = prepare(&snapshot)?;
        tree = snapshot.tree.clone();
        known = snapshot.tree.calculations().keys().copied().collect();
    }
    let values = computed.results.clone();
    let mut draft = draft(
        &tree,
        &series,
        op.clone(),
        aux,
        references,
        computed,
        auto_recalc,
        peaks,
    );
    if replace_original {
        draft.complete_for_replacement(&tree);
        let mut ids: Vec<NodeId> = series
            .iter()
            .flat_map(|s| [Some(s.y), s.x, s.sigma].into_iter().flatten())
            .collect();
        if let Some(aux) = &draft.aux {
            ids.push(aux.y);
            ids.extend(aux.x);
        }
        ids.sort();
        ids.dedup();
        let expected_versions = ids
            .iter()
            .filter_map(|id| {
                tree.node(*id)
                    .and_then(|n| n.as_column())
                    .map(|c| (*id, c.version()))
            })
            .collect();
        session
            .execute(Command::ReplaceAnalysisData {
                draft,
                expected_versions,
            })
            .map_err(HostError::from_session)?;
        let after = session.snapshot().map_err(HostError::from_session)?;
        let calc = Calculation {
            operation: op.clone(),
            series: series.clone(),
            aux: inputs.aux.map(|(y, x)| AuxRef {
                y: y.0,
                x: x.map(|h| h.0),
            }),
            references: Vec::new(),
            outputs: series
                .iter()
                .enumerate()
                .map(|(rank, s)| stokesforge_core::OutputRef {
                    series: rank,
                    key: if matches!(op, Operation::Smooth { .. }) {
                        "smoothed"
                    } else {
                        "corrected"
                    }
                    .into(),
                    index: None,
                    column: Some(s.y),
                })
                .collect(),
            results: values.clone(),
            auto_recalc: false,
            low_r2_dialog: true,
            stale: None,
        };
        return Ok((Arc::new(calc), values, after.epoch));
    }
    session
        .execute(Command::AddCalculation { draft })
        .map_err(HostError::from_session)?;
    let after = session.snapshot().map_err(HostError::from_session)?;
    let calc = after
        .tree
        .calculations()
        .iter()
        .rfind(|(id, _)| !known.contains(id))
        .map(|(_, c)| c.clone())
        .ok_or_else(|| HostError::InvalidValue("the calculation was not recorded".into()))?;
    Ok((calc, values, after.epoch))
}

/// The "baseline" operation described by the arguments of `baseline`
/// (shared with `readiness`).
pub(crate) fn baseline_operation(
    method: &str,
    points: Vec<(f64, f64)>,
    zones: Option<Vec<(f64, f64)>>,
    degree: u32,
    interpolation: &str,
    op: &str,
    keep_baseline: bool,
) -> Result<Operation, HostError> {
    let method = match method {
        "constant" => {
            let zones = zones.unwrap_or_default();
            match (points.as_slice(), zones.as_slice()) {
                ([point], []) => BaselineMethod::Constant { point: *point },
                ([], [zone]) => BaselineMethod::ConstantZone { zone: *zone },
                _ => {
                    return Err(invalid(
                        "method \"constant\" needs exactly one point or one zone",
                    ))
                }
            }
        }
        "line" => {
            let [p1, p2] = points[..] else {
                return Err(invalid("method \"line\" needs exactly two points"));
            };
            BaselineMethod::Line { p1, p2 }
        }
        "zones" => BaselineMethod::Zones {
            zones: zones.ok_or_else(|| invalid("method \"zones\" needs zones=[(from, to), …]"))?,
            degree,
        },
        "anchors" => BaselineMethod::Anchors {
            points,
            interpolation: choice(
                "interpolation",
                interpolation,
                &[
                    ("segments", Interpolation::Segments),
                    ("spline", Interpolation::Spline),
                ],
            )?,
        },
        other => {
            return Err(invalid(format!(
                "unknown method \"{other}\": use \"constant\", \"anchors\", \"line\" or \"zones\""
            )))
        }
    };
    let op = choice(
        "op",
        op,
        &[
            ("subtract", BaselineOp::Subtract),
            ("divide", BaselineOp::Divide),
        ],
    )?;
    Ok(Operation::Baseline {
        method,
        op,
        keep_baseline,
    })
}

/// The "correct" operation.
pub(crate) fn correct_operation(op: &str) -> Result<Operation, HostError> {
    let op = choice(
        "op",
        op,
        &[
            ("divide", CorrectOp::Divide),
            ("multiply", CorrectOp::Multiply),
            ("subtract", CorrectOp::Subtract),
        ],
    )?;
    Ok(Operation::Correct { op })
}

/// The "smooth" operation.
pub(crate) fn smooth_operation(
    method: &str,
    window: f64,
    window_unit: &str,
    order: usize,
) -> Result<Operation, HostError> {
    let method = match choice(
        "method",
        method,
        &[("adjacent", 0), ("savitzky-golay", 1), ("median", 2)],
    )? {
        0 => SmoothMethod::AdjacentAverage,
        1 => SmoothMethod::SavitzkyGolay { order },
        _ => SmoothMethod::Median,
    };
    let window = match choice(
        "window_unit",
        window_unit,
        &[("points", true), ("x", false)],
    )? {
        true if window.is_finite() && window.fract() == 0.0 && window >= 0.0 => {
            SmoothWindow::Points(window as usize)
        }
        true => return Err(invalid("window must be a whole number of points")),
        false => SmoothWindow::XUnits(window),
    };
    Ok(Operation::Smooth {
        spec: SmoothSpec { method, window },
    })
}

/// The "integral" operation described by the arguments of `integrate`
/// (shared with `readiness`).
pub(crate) fn integrate_operation(
    ranges: Option<Vec<(f64, f64)>>,
    under: &str,
    cumulative: bool,
    normalize: bool,
) -> Result<Operation, HostError> {
    let under = choice(
        "under",
        under,
        &[("zero", Under::Zero), ("line", Under::Line)],
    )?;
    let spec = IntegrateSpec {
        ranges: ranges.unwrap_or_default(),
        under,
        cumulative,
        normalize,
    };
    Ok(Operation::Integrate { spec })
}

/// The "fit" operation described by the arguments of `fit` (shared
/// with `readiness`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn fit_operation(
    model: &str,
    degree: u32,
    initial: Option<HashMap<String, f64>>,
    bounds: Option<HashMap<String, (f64, f64)>>,
    fixed: Option<Vec<String>>,
    shared: Option<Vec<String>>,
    fit_range: Option<(f64, f64)>,
    residuals: bool,
    lenient: bool,
) -> Result<Operation, HostError> {
    let model = match model {
        "linear" => Model::Linear,
        "polynomial" => Model::Polynomial { degree },
        "exponential" => Model::Exponential,
        "exponential_offset" => Model::ExponentialOffset,
        "exponential2" => Model::Exponential2,
        "logarithm" => Model::Logarithm,
        "power" => Model::Power,
        "gaussian" => Model::Gaussian,
        "lorentzian" => Model::Lorentzian,
        formula => Model::Custom {
            formula: formula.to_string(),
        },
    };
    let range = finite_range("fit_range", fit_range)?;
    let compiled = match model.compile() {
        Ok(compiled) => compiled,
        // `readiness` must be able to *say* that an expression is unreadable:
        // the operation is then returned without parameters, and it is the
        // one that carries the refusal (`Operation::readiness`).
        Err(_) if lenient => {
            return Ok(Operation::Fit {
                spec: FitSpec {
                    model,
                    params: Vec::new(),
                },
                range,
                residuals,
            })
        }
        Err(error) => return host(Err(error)),
    };
    // Entry check (#438): a number an `f64` cannot hold is refused here, while
    // the lenient path (`readiness`) returns the operation and reports it.
    if !lenient {
        if let Some(error) = model.out_of_range_literal() {
            return host(Err(AnalysisError::BadExpression(error)));
        }
    }
    let names: Vec<String> = compiled.params().iter().map(|p| p.name.clone()).collect();
    let (initial, bounds, fixed, shared) = (
        initial.unwrap_or_default(),
        bounds.unwrap_or_default(),
        fixed.unwrap_or_default(),
        shared.unwrap_or_default(),
    );
    for name in initial
        .keys()
        .chain(bounds.keys())
        .chain(fixed.iter())
        .chain(shared.iter())
    {
        if !names.contains(name) {
            return Err(invalid(format!(
                "the model has no parameter \"{name}\": its parameters are {}",
                names.join(", ")
            )));
        }
    }
    let params = names
        .iter()
        .map(|name| ParamSetting {
            initial: initial.get(name).copied(),
            fixed: fixed.contains(name),
            min: bounds.get(name).map(|b| b.0),
            max: bounds.get(name).map(|b| b.1),
            shared: shared.contains(name),
        })
        .collect();
    Ok(Operation::Fit {
        spec: FitSpec { model, params },
        range,
        residuals,
    })
}

/// The "peaks" operation.
#[allow(clippy::too_many_arguments)]
pub(crate) fn peaks_operation(
    shape: &str,
    background: &str,
    centers: Option<Vec<f64>>,
    link_widths: bool,
    center_window: Option<f64>,
    prominence: f64,
    max_peaks: usize,
    fit_range: Option<(f64, f64)>,
    residuals: bool,
) -> Result<Operation, HostError> {
    let shape = choice(
        "shape",
        shape,
        &[
            ("gaussian", PeakShape::Gaussian),
            ("lorentzian", PeakShape::Lorentzian),
            ("voigt", PeakShape::Voigt),
        ],
    )?;
    let background = choice(
        "background",
        background,
        &[
            ("none", PeakBackground::None),
            ("constant", PeakBackground::Constant),
            ("linear", PeakBackground::Linear),
        ],
    )?;
    if !(prominence > 0.0 && prominence <= 1.0) {
        return Err(invalid("prominence must be in ]0, 1]"));
    }
    let seeds = centers
        .unwrap_or_default()
        .into_iter()
        .map(|center| PeakSeed {
            center,
            height: None,
            fwhm: None,
        })
        .collect();
    Ok(Operation::Peaks {
        spec: PeaksSpec {
            shape,
            background,
            seeds,
            link_widths,
            center_window,
        },
        auto: Some(AutoDetect {
            min_prominence: prominence,
            max_peaks,
        }),
        range: finite_range("fit_range", fit_range)?,
        residuals,
    })
}

/// The "reconvolution" operation: one argument per keyword of `pyst`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn reconvolve_operation(
    components: usize,
    shift: f64,
    fit_shift: bool,
    window: Option<(f64, f64)>,
    background: &str,
    rise: Option<f64>,
    subtract_response_floor: bool,
    response_rise: Option<f64>,
    residuals: bool,
) -> Result<Operation, HostError> {
    if !(1..=4).contains(&components) {
        return Err(invalid("components must be between 1 and 4"));
    }
    let background = choice(
        "background",
        background,
        &[
            ("none", ReconvBackground::None),
            ("before_rise", ReconvBackground::BeforeRise),
            ("fitted", ReconvBackground::Fitted),
        ],
    )?;
    let spec = ReconvSpec {
        components,
        params: vec![ParamSetting::default(); 2 + 2 * components],
        shift_initial: shift,
        fit_shift,
        window: finite_range("window", window)?,
        background,
        rise_limit: rise,
        subtract_response_floor,
        response_rise_limit: response_rise,
    };
    Ok(Operation::Reconvolution { spec, residuals })
}

/// The "direct deconvolution" operation.
pub(crate) fn deconvolve_operation(
    method: &str,
    iterations: usize,
    noise: Option<f64>,
    shift: f64,
    subtract_response_floor: bool,
    response_rise: Option<f64>,
) -> Result<Operation, HostError> {
    let method = match method {
        "richardson-lucy" => DirectMethod::RichardsonLucy { iterations },
        "wiener" => DirectMethod::Wiener { noise },
        other => {
            return Err(invalid(format!(
                "unknown method \"{other}\": use \"richardson-lucy\" or \"wiener\""
            )))
        }
    };
    Ok(Operation::DirectDeconvolution {
        method,
        shift,
        subtract_response_floor,
        response_rise_limit: response_rise,
    })
}

/// The "linear combination" operation (#644). The references are not part of
/// it: the call carries them (1 to [`MAX_REFERENCES`], checked by the caller).
pub(crate) fn combination_operation(
    non_negative: bool,
    fit_range: Option<(f64, f64)>,
    residuals: bool,
) -> Result<Operation, HostError> {
    Ok(Operation::Combination {
        non_negative,
        range: finite_range("fit_range", fit_range)?,
        residuals,
    })
}

/// What `readiness` says of an operation.
pub(crate) struct ReadinessReport {
    /// `needs_points`: `(needed, have)`.
    pub(crate) points: Option<(usize, usize)>,
    pub(crate) reason: Option<&'static str>,
    pub(crate) message: Option<String>,
}

/// The same rule as the Apply button of the analysis window.
pub(crate) fn readiness_report(operation: &Operation) -> ReadinessReport {
    let mut points = None;
    let (reason, message) = match operation.readiness() {
        Readiness::Ready => (None, None),
        Readiness::NeedsPoints { needed, have } => {
            points = Some((needed, have));
            (
                Some("needs_points"),
                Some(format!("{needed} point(s) are needed, {have} placed")),
            )
        }
        Readiness::NeedsZone => (
            Some("needs_zone"),
            Some("at least one zone must be placed".to_string()),
        ),
        Readiness::BadExpression(error) => (Some("bad_expression"), Some(error.to_string())),
        Readiness::NoParameter => (
            Some("no_parameter"),
            Some("the model has no parameter to fit".to_string()),
        ),
        Readiness::Invalid(error) => (Some("invalid"), Some(error.to_string())),
    };
    ReadinessReport {
        points,
        reason,
        message,
    }
}

/// The message of an unknown analysis kind for `readiness`.
pub(crate) fn unknown_kind(kind: &str) -> HostError {
    invalid(format!(
        "unknown analysis \"{kind}\": use \"baseline\", \"correct\", \"smooth\", \
         \"integrate\", \"fit\", \"peaks\", \"reconvolve\", \"deconvolve\" or \"combination\""
    ))
}

// -- decoding the arguments -----------------------------------------------------

fn wrong_type(name: &str) -> HostError {
    invalid(format!("argument \"{name}\" has the wrong type"))
}

/// A number: a JSON number, or the text of a number JSON cannot hold.
fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => match s.as_str() {
            "nan" => Some(f64::NAN),
            "inf" => Some(f64::INFINITY),
            "-inf" => Some(f64::NEG_INFINITY),
            _ => None,
        },
        _ => None,
    }
}

/// A number for an answer: the text form when JSON cannot hold it.
fn number_json(value: f64) -> Value {
    if value.is_finite() {
        json!(value)
    } else if value.is_nan() {
        json!("nan")
    } else if value > 0.0 {
        json!("inf")
    } else {
        json!("-inf")
    }
}

fn pair(value: &Value) -> Option<(f64, f64)> {
    match value.as_array()?.as_slice() {
        [a, b] => Some((number(a)?, number(b)?)),
        _ => None,
    }
}

fn pairs(value: &Value) -> Option<Vec<(f64, f64)>> {
    value.as_array()?.iter().map(pair).collect()
}

fn strings(value: &Value) -> Option<Vec<String>> {
    value
        .as_array()?
        .iter()
        .map(|v| v.as_str().map(str::to_owned))
        .collect()
}

fn numbers(value: &Value) -> Option<Vec<f64>> {
    value.as_array()?.iter().map(number).collect()
}

fn number_map(value: &Value) -> Option<HashMap<String, f64>> {
    value
        .as_object()?
        .iter()
        .map(|(k, v)| Some((k.clone(), number(v)?)))
        .collect()
}

fn bounds_map(value: &Value) -> Option<HashMap<String, (f64, f64)>> {
    value
        .as_object()?
        .iter()
        .map(|(k, v)| Some((k.clone(), pair(v)?)))
        .collect()
}

fn whole<T: TryFrom<u64>>(value: &Value) -> Option<T> {
    value.as_u64().and_then(|n| T::try_from(n).ok())
}

/// The keyword arguments of a call, taken one by one. A missing or `null`
/// argument is the default.
struct Args<'a> {
    map: &'a Map<String, Value>,
    seen: Vec<String>,
}

impl<'a> Args<'a> {
    fn new(args: &'a Value) -> Result<Self, Refusal> {
        let map = args
            .as_object()
            .ok_or_else(|| Refusal::runtime("the call has no arguments"))?;
        Ok(Self {
            map,
            seen: Vec::new(),
        })
    }

    fn opt<T>(
        &mut self,
        name: &str,
        decode: impl Fn(&Value) -> Option<T>,
    ) -> Result<Option<T>, HostError> {
        self.seen.push(name.to_string());
        match self.map.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => decode(value).map(Some).ok_or_else(|| wrong_type(name)),
        }
    }

    fn or<T>(
        &mut self,
        name: &str,
        default: T,
        decode: impl Fn(&Value) -> Option<T>,
    ) -> Result<T, HostError> {
        Ok(self.opt(name, decode)?.unwrap_or(default))
    }

    fn text(&mut self, name: &str, default: &str) -> Result<String, HostError> {
        self.or(name, default.to_string(), |v| v.as_str().map(str::to_owned))
    }

    fn flag(&mut self, name: &str, default: bool) -> Result<bool, HostError> {
        self.or(name, default, Value::as_bool)
    }

    fn float(&mut self, name: &str, default: f64) -> Result<f64, HostError> {
        self.or(name, default, number)
    }

    fn handles(&mut self, name: &str) -> Result<Option<HandleList>, HostError> {
        self.seen.push(name.to_string());
        match self.map.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => handles(name, value).map(Some),
        }
    }

    /// A single handle (`reference`, `response`, ...), required or not.
    fn one_handle(&mut self, name: &str) -> Result<Option<Raw>, HostError> {
        self.seen.push(name.to_string());
        match self.map.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => raw_handle(value)
                .map(Some)
                .ok_or_else(|| invalid(format!("{name} must be a handle"))),
        }
    }

    fn expect_empty(&self) -> Result<(), HostError> {
        match self.map.keys().find(|key| !self.seen.contains(key)) {
            Some(key) => Err(invalid(format!("unknown option \"{key}\""))),
            None => Ok(()),
        }
    }
}

fn raw_handle(value: &Value) -> Option<Raw> {
    Some((
        NodeId::from_raw(value.get("id")?.as_u64()?),
        value.get("epoch")?.as_u64()?,
    ))
}

/// `Handle` or list of `Handle`.
fn handles(name: &str, value: &Value) -> Result<HandleList, HostError> {
    if let Some(one) = raw_handle(value) {
        return Ok((vec![one], false));
    }
    let many = value
        .as_array()
        .ok_or_else(|| invalid(format!("{name} must be a handle or a list of handles")))?;
    if many.is_empty() {
        return Err(invalid(format!("{name} is an empty list")));
    }
    let list = many
        .iter()
        .map(|item| {
            raw_handle(item).ok_or_else(|| invalid(format!("{name} must hold only handles")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((list, true))
}

fn y_handles(args: &mut Args<'_>) -> Result<HandleList, HostError> {
    args.handles("y")?
        .ok_or_else(|| invalid("y must be a handle or a list of handles"))
}

/// The `references` of a linear combination: a list of 1 to
/// [`MAX_REFERENCES`] handles (a single handle is a list of one).
fn reference_handles(args: &mut Args<'_>) -> Result<Vec<(Raw, Option<Raw>)>, HostError> {
    let (list, _) = args
        .handles("references")?
        .ok_or_else(|| invalid("references must be a handle or a list of handles"))?;
    if list.len() > MAX_REFERENCES {
        return Err(invalid(format!(
            "references holds {} handles: a linear combination takes 1 to {MAX_REFERENCES}",
            list.len()
        )));
    }
    Ok(list.into_iter().map(|y| (y, None)).collect())
}

/// Adds the `reference_x` handles (one per reference, `None` for the row
/// numbers 1, 2, 3... as for the other calls, or a single handle for all).
fn reference_handles_x(
    args: &mut Args<'_>,
    references: Vec<(Raw, Option<Raw>)>,
) -> Result<Vec<(Raw, Option<Raw>)>, HostError> {
    let Some(value) = args.map.get("reference_x") else {
        args.seen.push("reference_x".to_string());
        return Ok(references);
    };
    args.seen.push("reference_x".to_string());
    let xs: Vec<Option<Raw>> = match value {
        Value::Null => return Ok(references),
        Value::Array(items) => items
            .iter()
            .map(|item| match item {
                Value::Null => Ok(None),
                other => raw_handle(other)
                    .map(Some)
                    .ok_or_else(|| invalid("reference_x must hold only handles or None")),
            })
            .collect::<Result<_, _>>()?,
        other => {
            let one = raw_handle(other)
                .ok_or_else(|| invalid("reference_x must be a handle or a list of handles"))?;
            vec![Some(one); references.len()]
        }
    };
    if xs.len() != references.len() {
        return Err(invalid(format!(
            "reference_x has {} entries but references has {}: give one per reference",
            xs.len(),
            references.len()
        )));
    }
    Ok(references
        .into_iter()
        .zip(xs)
        .map(|((y, _), x)| (y, x))
        .collect())
}

/// The inputs of a call: `y`, `x`, optionally `sigma` and a reference.
fn inputs(
    args: &mut Args<'_>,
    sigma: bool,
    reference: Option<(&str, &str)>,
) -> Result<Inputs, HostError> {
    let y = y_handles(args)?;
    let aux = match reference {
        Some((name, name_x)) => {
            let first = args
                .one_handle(name)?
                .ok_or_else(|| invalid(format!("{name} must be a handle")))?;
            Some((first, args.one_handle(name_x)?))
        }
        None => None,
    };
    let x = args.handles("x")?;
    let sigma = if sigma { args.handles("sigma")? } else { None };
    Inputs::assemble(y, x, sigma, aux, Vec::new())
}

// -- the answers -----------------------------------------------------------------

fn handle_json(id: NodeId, epoch: u64) -> Value {
    json!({ "id": id.raw(), "epoch": epoch })
}

/// One series' answer: `columns`, `values`, `errors`, `warnings`.
fn series_json(calc: &Calculation, series: usize, result: &SeriesResult, epoch: u64) -> Value {
    let columns: Vec<Value> = calc
        .outputs
        .iter()
        .filter(|o| o.series == series)
        .filter_map(|out| {
            let id = out.column?;
            Some(json!([
                output_key(&out.key, out.index),
                handle_json(id, epoch)
            ]))
        })
        .collect();
    let mut values = Vec::new();
    let mut errors = Vec::new();
    for v in &result.values {
        let key = value_key(&v.key, v.index);
        values.push(json!([key, number_json(v.value)]));
        if let Some(e) = v.error {
            errors.push(json!([key, number_json(e)]));
        }
    }
    let warnings: Vec<String> = result.warnings.iter().map(warning_text).collect();
    json!({ "columns": columns, "values": values, "errors": errors, "warnings": warnings })
}

/// The answer: flat for a single series, `{series: [...]}` for a batch.
pub(crate) fn recorded_json(batch: bool, recorded: &Recorded) -> Value {
    let (calc, values, epoch) = recorded;
    if !batch {
        let one = values.first().cloned().unwrap_or_default();
        return series_json(calc, 0, &one, *epoch);
    }
    let list: Vec<Value> = values
        .iter()
        .enumerate()
        .map(|(i, result)| series_json(calc, i, result, *epoch))
        .collect();
    json!({ "series": list })
}

fn answer(value: Value) -> Answer {
    Answer {
        result: Some(value),
        ..Answer::default()
    }
}

/// Records `operation` on the inputs and answers.
fn record(
    context: &ScriptContext,
    operation: Operation,
    inputs: &Inputs,
    auto_recalc: bool,
    replace_original: bool,
    peaks: OutputChoice,
) -> Result<Answer, Refusal> {
    let recorded = run_operation(
        context,
        operation,
        inputs,
        auto_recalc,
        replace_original,
        peaks,
    )?;
    Ok(answer(recorded_json(inputs.batch, &recorded)))
}

/// Serves one call of [`OPS`].
pub(crate) fn serve(context: &ScriptContext, op: &str, args: &Value) -> Result<Answer, Refusal> {
    let mut args = Args::new(args)?;
    let args = &mut args;
    match op {
        "analysis.baseline" => {
            let operation = baseline_operation(
                &args.text("method", "anchors")?,
                args.or("points", Vec::new(), pairs)?,
                args.opt("zones", pairs)?,
                args.or("degree", 1, whole::<u32>)?,
                &args.text("interpolation", "segments")?,
                &args.text("op", "subtract")?,
                args.flag("keep_baseline", false)?,
            )?;
            let inputs = inputs(args, false, None)?;
            let auto_recalc = args.flag("auto_recalc", true)?;
            let replace = args.flag("replace_original", false)?;
            record(
                context,
                operation,
                &inputs,
                auto_recalc,
                replace,
                OutputChoice::default(),
            )
        }
        "analysis.correct" => {
            let operation = correct_operation(&args.text("op", "divide")?)?;
            let inputs = inputs(args, false, Some(("reference", "reference_x")))?;
            let auto_recalc = args.flag("auto_recalc", true)?;
            let replace = args.flag("replace_original", false)?;
            record(
                context,
                operation,
                &inputs,
                auto_recalc,
                replace,
                OutputChoice::default(),
            )
        }
        "analysis.smooth" => {
            let operation = smooth_operation(
                &args.text("method", "adjacent")?,
                args.float("window", 5.0)?,
                &args.text("window_unit", "points")?,
                args.or("order", 2, whole::<usize>)?,
            )?;
            let inputs = inputs(args, false, None)?;
            let auto_recalc = args.flag("auto_recalc", true)?;
            let replace = args.flag("replace_original", false)?;
            record(
                context,
                operation,
                &inputs,
                auto_recalc,
                replace,
                OutputChoice::default(),
            )
        }
        "analysis.integrate" => {
            let operation = integrate_operation(
                args.opt("ranges", pairs)?,
                &args.text("under", "zero")?,
                args.flag("cumulative", false)?,
                args.flag("normalize", false)?,
            )?;
            let inputs = inputs(args, false, None)?;
            let auto_recalc = args.flag("auto_recalc", true)?;
            record(
                context,
                operation,
                &inputs,
                auto_recalc,
                false,
                OutputChoice::default(),
            )
        }
        "analysis.fit" => {
            let operation = fit_operation(
                &args.text("model", "linear")?,
                args.or("degree", 3, whole::<u32>)?,
                args.opt("initial", number_map)?,
                args.opt("bounds", bounds_map)?,
                args.opt("fixed", strings)?,
                args.opt("shared", strings)?,
                args.opt("fit_range", pair)?,
                args.flag("residuals", false)?,
                false,
            )?;
            let inputs = inputs(args, true, None)?;
            let auto_recalc = args.flag("auto_recalc", true)?;
            record(
                context,
                operation,
                &inputs,
                auto_recalc,
                false,
                OutputChoice::default(),
            )
        }
        "analysis.peaks" => {
            let operation = peaks_operation(
                &args.text("shape", "gaussian")?,
                &args.text("background", "constant")?,
                args.opt("centers", numbers)?,
                args.flag("link_widths", false)?,
                args.opt("center_window", number)?,
                args.float("prominence", 0.05)?,
                args.or("max_peaks", 6, whole::<usize>)?,
                args.opt("fit_range", pair)?,
                args.flag("residuals", false)?,
            )?;
            let inputs = inputs(args, false, None)?;
            let auto_recalc = args.flag("auto_recalc", true)?;
            // `peak_columns` covers the peaks and the background, as before.
            let peak_columns = args.flag("peak_columns", true)?;
            let peaks = OutputChoice {
                peak_columns,
                peak_background: peak_columns,
                sum_column: args.flag("sum_column", true)?,
                ..OutputChoice::default()
            };
            record(context, operation, &inputs, auto_recalc, false, peaks)
        }
        "analysis.reconvolve" => {
            let operation = reconvolve_operation(
                args.or("components", 1, whole::<usize>)?,
                args.float("shift", 0.0)?,
                args.flag("fit_shift", true)?,
                args.opt("window", pair)?,
                &args.text("background", "before_rise")?,
                args.opt("rise", number)?,
                args.flag("subtract_response_floor", false)?,
                args.opt("response_rise", number)?,
                args.flag("residuals", false)?,
            )?;
            let inputs = inputs(args, false, Some(("response", "response_x")))?;
            let auto_recalc = args.flag("auto_recalc", false)?;
            record(
                context,
                operation,
                &inputs,
                auto_recalc,
                false,
                OutputChoice::default(),
            )
        }
        "analysis.deconvolve" => {
            let operation = deconvolve_operation(
                &args.text("method", "richardson-lucy")?,
                args.or("iterations", 50, whole::<usize>)?,
                args.opt("noise", number)?,
                args.float("shift", 0.0)?,
                args.flag("subtract_response_floor", false)?,
                args.opt("response_rise", number)?,
            )?;
            let inputs = inputs(args, false, Some(("response", "response_x")))?;
            let auto_recalc = args.flag("auto_recalc", false)?;
            record(
                context,
                operation,
                &inputs,
                auto_recalc,
                false,
                OutputChoice::default(),
            )
        }
        "analysis.combination" => {
            let operation = combination_operation(
                args.flag("non_negative", false)?,
                args.opt("fit_range", pair)?,
                args.flag("residuals", false)?,
            )?;
            let y = y_handles(args)?;
            let references = reference_handles(args)?;
            let x = args.handles("x")?;
            let sigma = args.handles("sigma")?;
            let mut inputs = Inputs::assemble(y, x, sigma, None, references)?;
            inputs.references = reference_handles_x(args, inputs.references)?;
            let auto_recalc = args.flag("auto_recalc", true)?;
            let choice = OutputChoice {
                reference_columns: args.flag("reference_columns", false)?,
                ..OutputChoice::default()
            };
            record(context, operation, &inputs, auto_recalc, false, choice)
        }
        "analysis.readiness" => Ok(answer(readiness(args)?)),
        other => Err(Refusal::runtime(format!(
            "the host has no operation named {other:?}"
        ))),
    }
}

/// What an analysis is missing before it can be started, **without reading any
/// data** and without writing anything (the same rule as the Apply button of
/// the analysis window). `args` hold `kind` and `options` (an object).
fn readiness(args: &mut Args<'_>) -> Result<Value, HostError> {
    let kind = args.text("kind", "")?;
    let options = match args.map.get("options") {
        None | Some(Value::Null) => Value::Object(Map::new()),
        Some(value @ Value::Object(_)) => value.clone(),
        Some(_) => return Err(wrong_type("options")),
    };
    let mut options = Args::new(&options).map_err(|r| invalid(r.message))?;
    let options = &mut options;
    let option_type = |key: &str| invalid(format!("option \"{key}\" has the wrong type"));
    let operation = match kind.as_str() {
        "baseline" => baseline_operation(
            &options
                .text("method", "anchors")
                .map_err(|_| option_type("method"))?,
            options
                .or("points", Vec::new(), pairs)
                .map_err(|_| option_type("points"))?,
            options
                .opt("zones", pairs)
                .map_err(|_| option_type("zones"))?,
            options
                .or("degree", 1, whole::<u32>)
                .map_err(|_| option_type("degree"))?,
            &options
                .text("interpolation", "segments")
                .map_err(|_| option_type("interpolation"))?,
            &options
                .text("op", "subtract")
                .map_err(|_| option_type("op"))?,
            options
                .flag("keep_baseline", false)
                .map_err(|_| option_type("keep_baseline"))?,
        )?,
        "integrate" => integrate_operation(
            options
                .opt("ranges", pairs)
                .map_err(|_| option_type("ranges"))?,
            &options
                .text("under", "zero")
                .map_err(|_| option_type("under"))?,
            options
                .flag("cumulative", false)
                .map_err(|_| option_type("cumulative"))?,
            options
                .flag("normalize", false)
                .map_err(|_| option_type("normalize"))?,
        )?,
        "fit" => fit_operation(
            &options
                .text("model", "linear")
                .map_err(|_| option_type("model"))?,
            options
                .or("degree", 3, whole::<u32>)
                .map_err(|_| option_type("degree"))?,
            options
                .opt("initial", number_map)
                .map_err(|_| option_type("initial"))?,
            options
                .opt("bounds", bounds_map)
                .map_err(|_| option_type("bounds"))?,
            options
                .opt("fixed", strings)
                .map_err(|_| option_type("fixed"))?,
            options
                .opt("shared", strings)
                .map_err(|_| option_type("shared"))?,
            options
                .opt("fit_range", pair)
                .map_err(|_| option_type("fit_range"))?,
            options
                .flag("residuals", false)
                .map_err(|_| option_type("residuals"))?,
            true,
        )?,
        "correct" | "smooth" | "peaks" | "reconvolve" | "deconvolve" | "combination" => {
            options.expect_empty()?;
            return Ok(json!({ "ready": true, "reason": null, "message": null }));
        }
        other => return Err(unknown_kind(other)),
    };
    options.expect_empty()?;
    let report = readiness_report(&operation);
    let mut result = Map::new();
    if let Some((needed, have)) = report.points {
        result.insert("needed".into(), json!(needed));
        result.insert("have".into(), json!(have));
    }
    result.insert("ready".into(), json!(report.reason.is_none()));
    result.insert("reason".into(), json!(report.reason));
    result.insert("message".into(), json!(report.message));
    Ok(Value::Object(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_core::{Column, Project};
    use stokesforge_session::Session;

    fn context_with_series() -> (ScriptContext, Session, Value, Value) {
        let mut project = Project::new("Ops").unwrap();
        project.add_workbook(project.root(), Some("Book1")).unwrap();
        let sheet = project.resolve_path("[Book1]Sheet1").unwrap();
        let xs: Vec<f64> = (0..10).map(f64::from).collect();
        let ys: Vec<f64> = xs.iter().map(|x| 2.0 * x + 1.0).collect();
        let x = project
            .add_column(sheet, None, Some("X"), Column::from_f64(&xs))
            .unwrap();
        let y = project
            .add_column(sheet, None, Some("Y"), Column::from_f64(&ys))
            .unwrap();
        let actor = Session::spawn(project, None).unwrap();
        let context = ScriptContext::new(
            actor.handle().with_new_identity(),
            Arc::new(crate::context::Shared::default()),
        );
        let epoch = context.session().snapshot().unwrap().epoch;
        let handle = |id: NodeId| json!({ "id": id.raw(), "epoch": epoch });
        (context, actor, handle(x), handle(y))
    }

    fn pairs_of(value: &Value) -> Vec<(String, Value)> {
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|p| (p[0].as_str().unwrap().to_owned(), p[1].clone()))
            .collect()
    }

    /// A number JSON cannot hold travels as text: the point `(nan, 1)` of
    /// `readiness` is "not placed yet". Witness: drop the `"nan"` arm of
    /// `number` and this call is refused as a wrong type.
    #[test]
    fn readiness_reads_nan_sent_as_text_and_counts_the_point_as_not_placed() {
        let (context, _actor, _, _) = context_with_series();
        let answer = serve(
            &context,
            "analysis.readiness",
            &json!({ "kind": "baseline", "options": { "points": [["nan", 1.0]] } }),
        )
        .unwrap();
        let result = answer.result.unwrap();
        assert_eq!(result["ready"], json!(false));
        assert_eq!(result["reason"], json!("needs_points"));
        assert_eq!(
            (result["needed"].as_u64(), result["have"].as_u64()),
            (Some(2), Some(0))
        );
        // A typo is refused, not ignored.
        let refused = serve(
            &context,
            "analysis.readiness",
            &json!({ "kind": "fit", "options": { "modle": "linear" } }),
        )
        .unwrap_err();
        assert_eq!(refused.kind, "invalid_value");
        assert_eq!(refused.message, "unknown option \"modle\"");
    }

    /// The answer keeps the order of the calculation (lists of pairs) and a
    /// refused value changes nothing in the project.
    #[test]
    fn a_fit_answers_pairs_in_order_and_a_refusal_writes_nothing() {
        let (context, _actor, x, y) = context_with_series();
        let refused = serve(
            &context,
            "analysis.fit",
            &json!({ "y": y, "x": x, "model": "a*" }),
        )
        .unwrap_err();
        assert_eq!(refused.kind, "invalid_value");
        assert!(context
            .session()
            .snapshot()
            .unwrap()
            .tree
            .calculations()
            .is_empty());
        let answer = serve(
            &context,
            "analysis.fit",
            &json!({ "y": y, "x": x, "model": "linear", "residuals": true }),
        )
        .unwrap();
        let result = answer.result.unwrap();
        let values = pairs_of(&result["values"]);
        let slope = values.iter().find(|(k, _)| k == "param.slope").unwrap();
        assert!((slope.1.as_f64().unwrap() - 2.0).abs() < 1e-6);
        let columns = pairs_of(&result["columns"]);
        let keys: Vec<&str> = columns.iter().map(|(k, _)| k.as_str()).collect();
        // Not alphabetical: a JSON object would have sorted them.
        assert_eq!(keys, ["residuals", "fit"]);
        assert!(columns[0].1["id"].is_u64() && columns[0].1["epoch"].is_u64());
        assert!(result["warnings"].as_array().unwrap().is_empty());
        // A batch answers one dictionary per series.
        context.finish_write(true).unwrap();
        let batch = serve(
            &context,
            "analysis.integrate",
            &json!({ "y": [y.clone(), y], "x": x }),
        )
        .unwrap();
        assert_eq!(batch.result.unwrap()["series"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn every_listed_operation_is_served_here_and_only_here() {
        let (context, _actor, _, _) = context_with_series();
        for op in OPS {
            assert!(serves(op));
            // An empty call is refused by the operation, never "no such operation".
            let refused = serve(&context, op, &json!({})).unwrap_err();
            assert_ne!(refused.kind, "runtime", "{op}: {}", refused.message);
        }
        assert!(!serves("root") && !serves("analysis.nope"));
        assert_eq!(number_json(f64::NEG_INFINITY), json!("-inf"));
        assert_eq!(number_json(1.5), json!(1.5));
    }
}
