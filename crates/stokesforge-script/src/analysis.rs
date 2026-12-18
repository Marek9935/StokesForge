//! `pyst.analysis` (#181): the computations of the Analysis menu, from a script.
//!
//! Each function describes **one operation** of `stokesforge-analysis` on a
//! series (a Y column, its optional X) and records it as a project
//! calculation: the same output columns, the same trace, the same automatic
//! recalculation as from the analysis window. The write is a
//! `Command::AddCalculation` of the script's write group: a single Ctrl+Z
//! (or `pyst.undo()`) undoes the calculation with its columns.
//!
//! # What is returned
//!
//! A dictionary: `columns` (output key -> handle of the written column;
//! `"peak.2"` for the second peak), `values` (`"area.total"`, `"param.tau"`,
//! `"peak.height.1"`...), `errors` (standard error of the values that have
//! one) and `warnings` (English sentences). The keys are those of the
//! computation crate.
//!
//! # Batches (#201)
//!
//! `y` accepts a handle **or a list** of handles: the batch is a single
//! multi-series calculation, as in the analysis window, undone by a single
//! Ctrl+Z. `x` and `sigma` apply to all the series (one handle) or one per
//! series (a list of the same length). A batch's result is
//! `{"series": [dict, ...]}`, one dictionary per series in the order of `y`;
//! `fit(shared=[names])` makes it a global fit.
//!
//! # Names of the written columns
//!
//! Long name, unit and comment are those of the analysis window, through the
//! single rule of `stokesforge-core` (`OutputName`, #256): "Intensity
//! (B-corr)", "Baseline of B"... The unit is the source's, the comment is
//! the family title. Only difference: the text is always in English (the
//! interface language does not go through scripts). The name is frozen at
//! creation; recalculation rewrites only the data.

use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyModule};
use pyo3::wrap_pyfunction;
use stokesforge_analysis::ops::Operation;
use stokesforge_core::PeakOutputs;

use crate::bridge::HostError;
use crate::engine;
use crate::host::analysis_ops::{
    self as shared, baseline_operation, correct_operation, deconvolve_operation, fit_operation,
    integrate_operation, peaks_operation, reconvolve_operation, smooth_operation, HandleList,
    Inputs, Raw,
};
use crate::surface::{to_py_error, Handle};

fn invalid(message: impl Into<String>) -> PyErr {
    to_py_error(HostError::InvalidValue(message.into()))
}

fn raw(handle: &Handle) -> Raw {
    (handle.id, handle.epoch)
}

/// `Handle` or list of `Handle`.
fn handles(name: &str, object: &Bound<'_, PyAny>) -> PyResult<HandleList> {
    if let Ok(one) = object.cast::<Handle>() {
        return Ok((vec![raw(one.get())], false));
    }
    let many: Vec<Bound<'_, PyAny>> = object
        .extract()
        .map_err(|_| invalid(format!("{name} must be a handle or a list of handles")))?;
    if many.is_empty() {
        return Err(invalid(format!("{name} is an empty list")));
    }
    let list = many
        .iter()
        .map(|item| {
            item.cast::<Handle>()
                .map(|h| raw(h.get()))
                .map_err(|_| invalid(format!("{name} must hold only handles")))
        })
        .collect::<PyResult<Vec<_>>>()?;
    Ok((list, true))
}

fn inputs(
    y: &Bound<'_, PyAny>,
    x: Option<&Bound<'_, PyAny>>,
    sigma: Option<&Bound<'_, PyAny>>,
    aux: Option<(&Handle, Option<&Handle>)>,
) -> PyResult<Inputs> {
    let y = handles("y", y)?;
    let x = x.map(|x| handles("x", x)).transpose()?;
    let sigma = sigma.map(|s| handles("sigma", s)).transpose()?;
    Inputs::assemble(y, x, sigma, aux.map(|(r, rx)| (raw(r), rx.map(raw)))).map_err(to_py_error)
}

/// A series' dictionary: `columns`, `values`, `errors`, `warnings`.
fn series_dict<'py>(
    py: Python<'py>,
    calc: &stokesforge_core::Calculation,
    series: usize,
    result: &stokesforge_core::SeriesResult,
    epoch: u64,
) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    let columns = PyDict::new(py);
    for out in calc.outputs.iter().filter(|o| o.series == series) {
        if let Some(id) = out.column {
            columns.set_item(
                shared::output_key(&out.key, out.index),
                Py::new(py, Handle { id, epoch })?,
            )?;
        }
    }
    let numbers = PyDict::new(py);
    let errors = PyDict::new(py);
    for v in &result.values {
        let key = shared::value_key(&v.key, v.index);
        numbers.set_item(&key, v.value)?;
        if let Some(e) = v.error {
            errors.set_item(&key, e)?;
        }
    }
    let warnings = PyList::empty(py);
    for w in &result.warnings {
        warnings.append(shared::warning_text(w))?;
    }
    dict.set_item("columns", columns)?;
    dict.set_item("values", numbers)?;
    dict.set_item("errors", errors)?;
    dict.set_item("warnings", warnings)?;
    Ok(dict)
}

/// Records the operation and returns the results dictionary: flat for a
/// single series, `{"series": [dict, ...]}` for a batch. The values are always
/// kept (#564): `_keep_results` is the old `keep_results=` parameter, accepted
/// and ignored.
fn run(
    py: Python<'_>,
    op: Operation,
    inputs: Inputs,
    _keep_results: bool,
    auto_recalc: bool,
    replace_original: bool,
    peaks: PeakOutputs,
) -> PyResult<Py<PyDict>> {
    let context = engine::current_context()?;
    context.check_interrupt()?;
    let batch = inputs.batch;
    let (calc, values, epoch) = py
        .detach(|| {
            shared::run_operation(&context, op, &inputs, auto_recalc, replace_original, peaks)
        })
        .map_err(to_py_error)?;
    if !batch {
        let one = values.first().cloned().unwrap_or_default();
        return Ok(series_dict(py, &calc, 0, &one, epoch)?.unbind());
    }
    let list = PyList::empty(py);
    for (i, result) in values.iter().enumerate() {
        list.append(series_dict(py, &calc, i, result, epoch)?)?;
    }
    let result = PyDict::new(py);
    result.set_item("series", list)?;
    Ok(result.unbind())
}

/// Baseline: `method` = `"anchors"` (with `points=[(x, y), ...]`),
/// `"constant"` (a point or a zone), `"line"` (two `points`) or
/// `"zones"` (with `zones=[(from, to), ...]` and
/// `degree`). `op`: `"subtract"` or `"divide"`.
#[pyfunction]
#[pyo3(signature = (y, x=None, *, method="anchors", points=None, zones=None, degree=1, interpolation="segments", op="subtract", keep_baseline=false, keep_results=false, auto_recalc=true, replace_original=false))]
#[allow(clippy::too_many_arguments)]
fn baseline(
    py: Python<'_>,
    y: &Bound<'_, PyAny>,
    x: Option<&Bound<'_, PyAny>>,
    method: &str,
    points: Option<Vec<(f64, f64)>>,
    zones: Option<Vec<(f64, f64)>>,
    degree: u32,
    interpolation: &str,
    op: &str,
    keep_baseline: bool,
    keep_results: bool,
    auto_recalc: bool,
    replace_original: bool,
) -> PyResult<Py<PyDict>> {
    let operation = baseline_operation(
        method,
        points.unwrap_or_default(),
        zones,
        degree,
        interpolation,
        op,
        keep_baseline,
    )
    .map_err(to_py_error)?;
    run(
        py,
        operation,
        inputs(y, x, None, None)?,
        keep_results,
        auto_recalc,
        replace_original,
        PeakOutputs::default(),
    )
}

/// Correction by a reference column: `op` = `"divide"`, `"multiply"`
/// or `"subtract"`. The reference is interpolated on the series' X values;
/// outside it, the cells stay empty.
#[pyfunction]
#[pyo3(signature = (y, reference, x=None, reference_x=None, *, op="divide", keep_results=false, auto_recalc=true, replace_original=false))]
#[allow(clippy::too_many_arguments)]
fn correct(
    py: Python<'_>,
    y: &Bound<'_, PyAny>,
    reference: &Handle,
    x: Option<&Bound<'_, PyAny>>,
    reference_x: Option<&Handle>,
    op: &str,
    keep_results: bool,
    auto_recalc: bool,
    replace_original: bool,
) -> PyResult<Py<PyDict>> {
    let operation = correct_operation(op).map_err(to_py_error)?;
    run(
        py,
        operation,
        inputs(y, x, None, Some((reference, reference_x)))?,
        keep_results,
        auto_recalc,
        replace_original,
        PeakOutputs::default(),
    )
}

/// Smoothing: `method` = `"adjacent"` (adjacent average), `"savitzky-golay"`
/// (`order`, 2 to 5) or `"median"` (moving median). `window` is an odd number
/// of points (`window_unit="points"`, default) or a width in X units
/// (`window_unit="x"`, converted through the median X step).
#[pyfunction]
#[pyo3(signature = (y, x=None, *, method="adjacent", window=5.0, window_unit="points", order=2, keep_results=false, auto_recalc=true, replace_original=false))]
#[allow(clippy::too_many_arguments)]
fn smooth(
    py: Python<'_>,
    y: &Bound<'_, PyAny>,
    x: Option<&Bound<'_, PyAny>>,
    method: &str,
    window: f64,
    window_unit: &str,
    order: usize,
    keep_results: bool,
    auto_recalc: bool,
    replace_original: bool,
) -> PyResult<Py<PyDict>> {
    let operation = smooth_operation(method, window, window_unit, order).map_err(to_py_error)?;
    run(
        py,
        operation,
        inputs(y, x, None, None)?,
        keep_results,
        auto_recalc,
        replace_original,
        PeakOutputs::default(),
    )
}

/// Integral: `ranges=[(from, to), ...]` (empty: the whole curve), `under` =
/// `"zero"` or `"line"`.
#[pyfunction]
#[pyo3(signature = (y, x=None, *, ranges=None, under="zero", cumulative=false, normalize=false, keep_results=false, auto_recalc=true))]
#[allow(clippy::too_many_arguments)]
fn integrate(
    py: Python<'_>,
    y: &Bound<'_, PyAny>,
    x: Option<&Bound<'_, PyAny>>,
    ranges: Option<Vec<(f64, f64)>>,
    under: &str,
    cumulative: bool,
    normalize: bool,
    keep_results: bool,
    auto_recalc: bool,
) -> PyResult<Py<PyDict>> {
    let operation =
        integrate_operation(ranges, under, cumulative, normalize).map_err(to_py_error)?;
    run(
        py,
        operation,
        inputs(y, x, None, None)?,
        keep_results,
        auto_recalc,
        false,
        PeakOutputs::default(),
    )
}

/// Fit: `model` = `"linear"`, `"polynomial"` (with `degree`),
/// `"exponential"` (`A·exp(−x/τ)`), `"exponential_offset"` (with `y0`),
/// `"exponential2"` (two components), `"logarithm"`, `"power"`, `"gaussian"`,
/// `"lorentzian"` or a formula (`model="a*exp(-x/b)+c"`). `initial`, `bounds`
/// (name → `(min, max)`) and `fixed` (names) set the parameters; `sigma`
/// weights.
#[pyfunction]
#[pyo3(signature = (y, x=None, *, model="linear", degree=3, initial=None, bounds=None, fixed=None, shared=None, fit_range=None, residuals=false, sigma=None, keep_results=false, auto_recalc=true))]
#[allow(clippy::too_many_arguments)]
fn fit(
    py: Python<'_>,
    y: &Bound<'_, PyAny>,
    x: Option<&Bound<'_, PyAny>>,
    model: &str,
    degree: u32,
    initial: Option<std::collections::HashMap<String, f64>>,
    bounds: Option<std::collections::HashMap<String, (f64, f64)>>,
    fixed: Option<Vec<String>>,
    shared: Option<Vec<String>>,
    fit_range: Option<(f64, f64)>,
    residuals: bool,
    sigma: Option<&Bound<'_, PyAny>>,
    keep_results: bool,
    auto_recalc: bool,
) -> PyResult<Py<PyDict>> {
    let operation = fit_operation(
        model, degree, initial, bounds, fixed, shared, fit_range, residuals, false,
    )
    .map_err(to_py_error)?;
    run(
        py,
        operation,
        inputs(y, x, sigma, None)?,
        keep_results,
        auto_recalc,
        false,
        PeakOutputs::default(),
    )
}

/// Peak decomposition: `centers=[...]` places the peaks, otherwise they are
/// detected (`prominence` as a fraction of the range, `max_peaks`).
/// `center_window` bounds each center to ± this distance from its starting
/// position. `peak_columns` writes one column per peak (`peak.N`) and the
/// background (`background`), `sum_column` the sum of the peaks (`peaks_sum`):
/// the two checkboxes of the window, checked by default.
#[pyfunction]
#[pyo3(signature = (y, x=None, *, shape="gaussian", background="constant", centers=None, link_widths=false, center_window=None, prominence=0.05, max_peaks=6, fit_range=None, residuals=false, peak_columns=true, sum_column=true, keep_results=false, auto_recalc=true))]
#[allow(clippy::too_many_arguments)]
fn peaks(
    py: Python<'_>,
    y: &Bound<'_, PyAny>,
    x: Option<&Bound<'_, PyAny>>,
    shape: &str,
    background: &str,
    centers: Option<Vec<f64>>,
    link_widths: bool,
    center_window: Option<f64>,
    prominence: f64,
    max_peaks: usize,
    fit_range: Option<(f64, f64)>,
    residuals: bool,
    peak_columns: bool,
    sum_column: bool,
    keep_results: bool,
    auto_recalc: bool,
) -> PyResult<Py<PyDict>> {
    let operation = peaks_operation(
        shape,
        background,
        centers,
        link_widths,
        center_window,
        prominence,
        max_peaks,
        fit_range,
        residuals,
    )
    .map_err(to_py_error)?;
    run(
        py,
        operation,
        inputs(y, x, None, None)?,
        keep_results,
        auto_recalc,
        false,
        PeakOutputs {
            peak_columns,
            sum_column,
        },
    )
}

/// Reconvolution: `components` exponentials (1 to 4) convolved with the
/// instrument response `response`.
#[pyfunction]
#[pyo3(signature = (y, response, x=None, response_x=None, *, components=1, shift=0.0, fit_shift=true, window=None, residuals=false, keep_results=false, auto_recalc=false))]
#[allow(clippy::too_many_arguments)]
fn reconvolve(
    py: Python<'_>,
    y: &Bound<'_, PyAny>,
    response: &Handle,
    x: Option<&Bound<'_, PyAny>>,
    response_x: Option<&Handle>,
    components: usize,
    shift: f64,
    fit_shift: bool,
    window: Option<(f64, f64)>,
    residuals: bool,
    keep_results: bool,
    auto_recalc: bool,
) -> PyResult<Py<PyDict>> {
    let operation = reconvolve_operation(components, shift, fit_shift, window, residuals)
        .map_err(to_py_error)?;
    run(
        py,
        operation,
        inputs(y, x, None, Some((response, response_x)))?,
        keep_results,
        auto_recalc,
        false,
        PeakOutputs::default(),
    )
}

/// Direct deconvolution: `method` = `"richardson-lucy"` (`iterations`) or
/// `"wiener"` (`noise`, estimated if absent).
#[pyfunction]
#[pyo3(signature = (y, response, x=None, response_x=None, *, method="richardson-lucy", iterations=50, noise=None, shift=0.0, keep_results=false, auto_recalc=false))]
#[allow(clippy::too_many_arguments)]
fn deconvolve(
    py: Python<'_>,
    y: &Bound<'_, PyAny>,
    response: &Handle,
    x: Option<&Bound<'_, PyAny>>,
    response_x: Option<&Handle>,
    method: &str,
    iterations: usize,
    noise: Option<f64>,
    shift: f64,
    keep_results: bool,
    auto_recalc: bool,
) -> PyResult<Py<PyDict>> {
    let operation = deconvolve_operation(method, iterations, noise, shift).map_err(to_py_error)?;
    run(
        py,
        operation,
        inputs(y, x, None, Some((response, response_x)))?,
        keep_results,
        auto_recalc,
        false,
        PeakOutputs::default(),
    )
}

/// What an analysis is missing before it can be started, **without reading any
/// data** and without writing anything: the same rule as the Apply button of
/// the analysis window (`Operation::readiness`).
///
/// `kind`: `"baseline"`, `"integrate"`, `"fit"` (with the same options as the
/// function of the same name: `method`, `points`, `zones`, `ranges`,
/// `model`..., a `nan` point or zone meaning "not set yet"), or `"correct"`,
/// `"smooth"`, `"peaks"`, `"reconvolve"`, `"deconvolve"` (no options, always
/// ready). Returns a dict `ready` (bool), `reason` (`None`, `"needs_points"`,
/// `"needs_zone"`, `"bad_expression"`, `"no_parameter"` or `"invalid"`) and
/// `message` (English, `None` if ready); `needs_points` adds `needed` and
/// `have`. An unknown or mistyped option raises `InvalidValueError`.
#[pyfunction]
#[pyo3(signature = (kind, **options))]
fn readiness(
    py: Python<'_>,
    kind: &str,
    options: Option<&Bound<'_, PyDict>>,
) -> PyResult<Py<PyDict>> {
    let context = engine::current_context()?;
    context.check_interrupt()?;
    let mut options = Options::new(options)?;
    let operation = match kind {
        "baseline" => baseline_operation(
            &options.take("method", "anchors".to_string())?,
            options.take("points", Vec::new())?,
            options.take_opt("zones")?,
            options.take("degree", 1)?,
            &options.take("interpolation", "segments".to_string())?,
            &options.take("op", "subtract".to_string())?,
            options.take("keep_baseline", false)?,
        )
        .map_err(to_py_error)?,
        "integrate" => integrate_operation(
            options.take_opt("ranges")?,
            &options.take("under", "zero".to_string())?,
            options.take("cumulative", false)?,
            options.take("normalize", false)?,
        )
        .map_err(to_py_error)?,
        "fit" => fit_operation(
            &options.take("model", "linear".to_string())?,
            options.take("degree", 3)?,
            options.take_opt("initial")?,
            options.take_opt("bounds")?,
            options.take_opt("fixed")?,
            options.take_opt("shared")?,
            options.take_opt("fit_range")?,
            options.take("residuals", false)?,
            true,
        )
        .map_err(to_py_error)?,
        "correct" | "smooth" | "peaks" | "reconvolve" | "deconvolve" => {
            options.expect_empty()?;
            let result = PyDict::new(py);
            result.set_item("ready", true)?;
            result.set_item("reason", py.None())?;
            result.set_item("message", py.None())?;
            return Ok(result.unbind());
        }
        other => return Err(to_py_error(shared::unknown_kind(other))),
    };
    options.expect_empty()?;
    let result = PyDict::new(py);
    let report = shared::readiness_report(&operation);
    if let Some((needed, have)) = report.points {
        result.set_item("needed", needed)?;
        result.set_item("have", have)?;
    }
    let (reason, message) = (report.reason, report.message);
    result.set_item("ready", reason.is_none())?;
    result.set_item("reason", reason)?;
    result.set_item("message", message)?;
    Ok(result.unbind())
}

/// The options of `readiness`: taken one by one, then nothing must be left
/// (a typo raises instead of being ignored).
struct Options<'a, 'py> {
    dict: Option<&'a Bound<'py, PyDict>>,
    seen: Vec<String>,
}

impl<'a, 'py> Options<'a, 'py> {
    fn new(dict: Option<&'a Bound<'py, PyDict>>) -> PyResult<Self> {
        Ok(Self {
            dict,
            seen: Vec::new(),
        })
    }

    fn take_opt<T: for<'x> FromPyObject<'x, 'py, Error = PyErr>>(
        &mut self,
        key: &str,
    ) -> PyResult<Option<T>> {
        self.seen.push(key.to_string());
        let Some(value) = self.dict.map(|d| d.get_item(key)).transpose()?.flatten() else {
            return Ok(None);
        };
        if value.is_none() {
            return Ok(None);
        }
        value
            .extract::<T>()
            .map(Some)
            .map_err(|_| invalid(format!("option \"{key}\" has the wrong type")))
    }

    fn take<T: for<'x> FromPyObject<'x, 'py, Error = PyErr>>(
        &mut self,
        key: &str,
        default: T,
    ) -> PyResult<T> {
        Ok(self.take_opt(key)?.unwrap_or(default))
    }

    fn expect_empty(&self) -> PyResult<()> {
        if let Some(dict) = self.dict {
            for key in dict.keys() {
                let key = key.extract::<String>()?;
                if !self.seen.contains(&key) {
                    return Err(invalid(format!("unknown option \"{key}\"")));
                }
            }
        }
        Ok(())
    }
}

/// Documentation of the `pyst.analysis` module.
const MODULE_DOC: &str = "\
StokesForge analysis calculations: one call, one project calculation. y can be a handle or a list
(batch: a single multi-series calculation, result {'series': [...]}), x and sigma a handle or a list.

    pyst.analysis.baseline(y, x=None, *, method='anchors', points=None, zones=None, degree=1,
                           interpolation='segments', op='subtract', keep_baseline=False)
    pyst.analysis.correct(y, reference, x=None, reference_x=None, *, op='divide')
    pyst.analysis.smooth(y, x=None, *, method='adjacent', window=5, window_unit='points', order=2)
    pyst.analysis.integrate(y, x=None, *, ranges=None, under='zero', cumulative=False, normalize=False)
    pyst.analysis.fit(y, x=None, *, model='linear', degree=3, initial=None, bounds=None, fixed=None,
                      shared=None, fit_range=None, residuals=False, sigma=None)
    pyst.analysis.peaks(y, x=None, *, shape='gaussian', background='constant', centers=None,
                        link_widths=False, center_window=None, prominence=0.05, max_peaks=6,
                        fit_range=None, residuals=False, peak_columns=True, sum_column=True)
    pyst.analysis.reconvolve(y, response, x=None, response_x=None, *, components=1, shift=0.0, ...)
    pyst.analysis.deconvolve(y, response, x=None, response_x=None, *, method='richardson-lucy', ...)

    pyst.analysis.readiness(kind, **options)   # what is missing before a calculation, without writing anything

Each function also accepts keep_results (ignored: the values are always kept) and
auto_recalc=True (False for
reconvolve and deconvolve). It returns a dict: columns (output key -> Handle),
values, errors and warnings.
";

/// Builds `pyst.analysis` and registers it in `sys.modules`.
pub(crate) fn install(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let module = PyModule::new(py, "pyst.analysis")?;
    module.add("__doc__", MODULE_DOC)?;
    module.add_function(wrap_pyfunction!(baseline, &module)?)?;
    module.add_function(wrap_pyfunction!(correct, &module)?)?;
    module.add_function(wrap_pyfunction!(smooth, &module)?)?;
    module.add_function(wrap_pyfunction!(integrate, &module)?)?;
    module.add_function(wrap_pyfunction!(fit, &module)?)?;
    module.add_function(wrap_pyfunction!(peaks, &module)?)?;
    module.add_function(wrap_pyfunction!(reconvolve, &module)?)?;
    module.add_function(wrap_pyfunction!(deconvolve, &module)?)?;
    module.add_function(wrap_pyfunction!(readiness, &module)?)?;
    parent.add("analysis", &module)?;
    py.import("sys")?
        .getattr("modules")?
        .set_item("pyst.analysis", &module)?;
    Ok(())
}
