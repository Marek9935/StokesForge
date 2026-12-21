"""StokesForge analysis calculations: one call, one project calculation. y can be a handle or a list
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
    pyst.analysis.combination(y, references, x=None, reference_x=None, *, non_negative=False,
                              fit_range=None, residuals=False, reference_columns=False, sigma=None)

    pyst.analysis.readiness(kind, **options)   # what is missing before a calculation, without writing anything

Each function also accepts keep_results (ignored: the values are always kept) and
auto_recalc=True (False for
reconvolve and deconvolve). It returns a dict: columns (output key -> Handle),
values, errors and warnings.

Every function here is a stub of ``pyst``: it encodes its arguments, sends one ``call`` to the host
(``host/ops/analysis.rs``) and builds the dictionaries of the answer (#639).
"""

import math as _math

from ._client import call as _call
from ._values import Handle as _Handle
from ._values import handle_json as _handle_json
from ._values import make_handle as _make_handle


def _encode(value):
    """A JSON value for an argument: handles as ``{id, epoch}``, numbers JSON cannot hold as text.

    A value of a type the host does not know becomes an object it refuses ("wrong type").
    """
    if value is None or isinstance(value, (bool, str)):
        return value
    if isinstance(value, _Handle):
        return _handle_json(value)
    if isinstance(value, int):
        return int(value)
    if isinstance(value, float):
        if _math.isfinite(value):
            return float(value)
        return "nan" if _math.isnan(value) else ("inf" if value > 0 else "-inf")
    if isinstance(value, (list, tuple)):
        return [_encode(item) for item in value]
    if isinstance(value, dict):
        return {str(key): _encode(item) for key, item in value.items()}
    if hasattr(value, "__index__"):
        return int(value.__index__())
    if hasattr(value, "__float__"):
        return _encode(float(value))
    return {"unsupported": type(value).__name__}


def _decode_number(value):
    return float(value) if isinstance(value, str) else value


def _decode_series(answer):
    return {
        "columns": {key: _make_handle(h) for key, h in answer["columns"]},
        "values": {key: _decode_number(v) for key, v in answer["values"]},
        "errors": {key: _decode_number(v) for key, v in answer["errors"]},
        "warnings": list(answer["warnings"]),
    }


def _run(op, args):
    answer = _call("analysis." + op, _encode(args))[0]
    if "series" in answer:
        return {"series": [_decode_series(one) for one in answer["series"]]}
    return _decode_series(answer)


def baseline(
    y,
    x=None,
    *,
    method="anchors",
    points=None,
    zones=None,
    degree=1,
    interpolation="segments",
    op="subtract",
    keep_baseline=False,
    keep_results=False,
    auto_recalc=True,
    replace_original=False,
):
    """Baseline: ``method`` = ``"anchors"`` (with ``points=[(x, y), ...]``),
    ``"constant"`` (a point or a zone), ``"line"`` (two ``points``) or
    ``"zones"`` (with ``zones=[(from, to), ...]`` and ``degree``).
    ``op``: ``"subtract"`` or ``"divide"``."""
    return _run(
        "baseline",
        {
            "y": y,
            "x": x,
            "method": method,
            "points": points,
            "zones": zones,
            "degree": degree,
            "interpolation": interpolation,
            "op": op,
            "keep_baseline": keep_baseline,
            "auto_recalc": auto_recalc,
            "replace_original": replace_original,
        },
    )


def combination(
    y,
    references,
    x=None,
    reference_x=None,
    *,
    non_negative=False,
    fit_range=None,
    residuals=False,
    reference_columns=False,
    sigma=None,
    keep_results=False,
    auto_recalc=True,
):
    """Linear Combination Fit: ``y`` fitted as ``w1*S1 + ... + wN*SN``, the weights
    being fitted, ``references`` the 1 to 8 distinct reference columns (a handle or
    a list of handles), no background term. ``reference_x`` is one X handle per
    reference (``None`` entries mean the row numbers, as elsewhere) or a single one for all; a reference is
    interpolated on the X of ``y`` and the points outside it are left out and
    counted. ``non_negative`` holds every weight at 0 or above (a weight held at 0
    has no error). ``fit_range`` limits the fit, ``residuals`` writes the residuals,
    ``reference_columns`` one column per weighted reference (``reference.N``), and
    ``sigma`` weights. The values are ``param.w1`` ... ``param.wN`` (``errors``
    holds their uncertainties) and the statistics."""
    return _run(
        "combination",
        {
            "y": y,
            "references": references,
            "x": x,
            "reference_x": reference_x,
            "non_negative": non_negative,
            "fit_range": fit_range,
            "residuals": residuals,
            "reference_columns": reference_columns,
            "sigma": sigma,
            "auto_recalc": auto_recalc,
        },
    )


def correct(
    y,
    reference,
    x=None,
    reference_x=None,
    *,
    op="divide",
    keep_results=False,
    auto_recalc=True,
    replace_original=False,
):
    """Correction by a reference column: ``op`` = ``"divide"``, ``"multiply"``
    or ``"subtract"``. The reference is interpolated on the series' X values;
    outside it, the cells stay empty."""
    return _run(
        "correct",
        {
            "y": y,
            "reference": reference,
            "x": x,
            "reference_x": reference_x,
            "op": op,
            "auto_recalc": auto_recalc,
            "replace_original": replace_original,
        },
    )


def deconvolve(
    y,
    response,
    x=None,
    response_x=None,
    *,
    method="richardson-lucy",
    iterations=50,
    noise=None,
    shift=0.0,
    subtract_response_floor=True,
    response_rise=None,
    keep_results=False,
    auto_recalc=False,
):
    """Direct deconvolution: ``method`` = ``"richardson-lucy"`` (``iterations``) or
    ``"wiener"`` (``noise``, estimated if absent).

    ``subtract_response_floor=True`` subtracts the constant floor of the response
    (the mean of its points before its own rise, found by reading back from its peak to where
    it leaves its floor by 1 % of its height, or at ``response_rise`` typed in the response's X) before it is
    normalized; the values ``stat.response_floor`` and ``count.response_floor_points``
    report it. With no response point before its rise, nothing is subtracted and
    the result carries a warning."""
    return _run(
        "deconvolve",
        {
            "y": y,
            "response": response,
            "x": x,
            "response_x": response_x,
            "method": method,
            "iterations": iterations,
            "noise": noise,
            "shift": shift,
            "subtract_response_floor": subtract_response_floor,
            "response_rise": response_rise,
            "auto_recalc": auto_recalc,
        },
    )


def fit(
    y,
    x=None,
    *,
    model="linear",
    degree=3,
    initial=None,
    bounds=None,
    fixed=None,
    shared=None,
    fit_range=None,
    residuals=False,
    sigma=None,
    keep_results=False,
    auto_recalc=True,
):
    """Fit: ``model`` = ``"linear"``, ``"polynomial"`` (with ``degree``),
    ``"exponential"`` (``A*exp(-x/tau)``), ``"exponential_offset"`` (with ``y0``),
    ``"exponential2"`` (two components), ``"logarithm"``, ``"power"``, ``"gaussian"``,
    ``"lorentzian"`` or a formula (``model="a*exp(-x/b)+c"``). ``initial``, ``bounds``
    (name -> ``(min, max)``) and ``fixed`` (names) set the parameters; ``sigma``
    weights."""
    return _run(
        "fit",
        {
            "y": y,
            "x": x,
            "model": model,
            "degree": degree,
            "initial": initial,
            "bounds": bounds,
            "fixed": fixed,
            "shared": shared,
            "fit_range": fit_range,
            "residuals": residuals,
            "sigma": sigma,
            "auto_recalc": auto_recalc,
        },
    )


def integrate(
    y,
    x=None,
    *,
    ranges=None,
    under="zero",
    cumulative=False,
    normalize=False,
    keep_results=False,
    auto_recalc=True,
):
    """Integral: ``ranges=[(from, to), ...]`` (empty: the whole curve), ``under`` =
    ``"zero"`` or ``"line"``."""
    return _run(
        "integrate",
        {
            "y": y,
            "x": x,
            "ranges": ranges,
            "under": under,
            "cumulative": cumulative,
            "normalize": normalize,
            "auto_recalc": auto_recalc,
        },
    )


def peaks(
    y,
    x=None,
    *,
    shape="gaussian",
    background="constant",
    centers=None,
    link_widths=False,
    center_window=None,
    prominence=0.05,
    max_peaks=6,
    fit_range=None,
    residuals=False,
    peak_columns=True,
    sum_column=True,
    keep_results=False,
    auto_recalc=True,
):
    """Peak decomposition: ``centers=[...]`` places the peaks, otherwise they are
    detected (``prominence`` as a fraction of the range, ``max_peaks``).
    ``center_window`` bounds each center to +/- this distance from its starting
    position. ``peak_columns`` writes one column per peak (``peak.N``) and the
    background (``background``), ``sum_column`` the sum of the peaks (``peaks_sum``):
    the two checkboxes of the window, checked by default."""
    return _run(
        "peaks",
        {
            "y": y,
            "x": x,
            "shape": shape,
            "background": background,
            "centers": centers,
            "link_widths": link_widths,
            "center_window": center_window,
            "prominence": prominence,
            "max_peaks": max_peaks,
            "fit_range": fit_range,
            "residuals": residuals,
            "peak_columns": peak_columns,
            "sum_column": sum_column,
            "auto_recalc": auto_recalc,
        },
    )


def readiness(kind, **options):
    """What an analysis is missing before it can be started, **without reading any
    data** and without writing anything: the same rule as the Apply button of
    the analysis window.

    ``kind``: ``"baseline"``, ``"integrate"``, ``"fit"`` (with the same options as the
    function of the same name: ``method``, ``points``, ``zones``, ``ranges``,
    ``model``..., a ``nan`` point or zone meaning "not set yet"), or ``"correct"``,
    ``"smooth"``, ``"peaks"``, ``"reconvolve"``, ``"deconvolve"``, ``"combination"`` (no options, always
    ready). Returns a dict ``ready`` (bool), ``reason`` (``None``, ``"needs_points"``,
    ``"needs_zone"``, ``"bad_expression"``, ``"no_parameter"`` or ``"invalid"``) and
    ``message`` (English, ``None`` if ready); ``needs_points`` adds ``needed`` and
    ``have``. An unknown or mistyped option raises ``InvalidValueError``."""
    answer = _call("analysis.readiness", {"kind": _encode(kind), "options": _encode(options)})[0]
    result = {}
    for key in ("needed", "have", "ready", "reason", "message"):
        if key in answer:
            result[key] = answer[key]
    return result


def reconvolve(
    y,
    response,
    x=None,
    response_x=None,
    *,
    components=1,
    shift=0.0,
    fit_shift=True,
    window=None,
    background="before_rise",
    rise=None,
    subtract_response_floor=True,
    response_rise=None,
    residuals=False,
    keep_results=False,
    auto_recalc=False,
):
    """Reconvolution: ``components`` exponentials (1 to 4) convolved with the
    instrument response ``response``.

    ``background``: ``"before_rise"`` (default) fixes the background at the mean
    of the signal before the rise of the response (over the whole curve; ``rise``
    types that limit in X, ``None`` finds it from the response); ``"none"`` fixes
    it at 0; ``"fitted"`` fits it. With no signal point before the rise, the
    background is 0 and the result carries a warning.

    ``subtract_response_floor=True`` subtracts the constant floor of the response
    (the mean of its points before its own rise, found by reading back from its peak to where
    it leaves its floor by 1 % of its height, or at ``response_rise`` typed in the response's X) before it is
    normalized; ``stat.response_floor`` and ``count.response_floor_points`` report
    it. With no response point before its rise, nothing is subtracted and the
    result carries a warning."""
    return _run(
        "reconvolve",
        {
            "y": y,
            "response": response,
            "x": x,
            "response_x": response_x,
            "components": components,
            "shift": shift,
            "fit_shift": fit_shift,
            "window": window,
            "background": background,
            "rise": rise,
            "subtract_response_floor": subtract_response_floor,
            "response_rise": response_rise,
            "residuals": residuals,
            "auto_recalc": auto_recalc,
        },
    )


def smooth(
    y,
    x=None,
    *,
    method="adjacent",
    window=5.0,
    window_unit="points",
    order=2,
    keep_results=False,
    auto_recalc=True,
    replace_original=False,
):
    """Smoothing: ``method`` = ``"adjacent"`` (adjacent average), ``"savitzky-golay"``
    (``order``, 2 to 5) or ``"median"`` (moving median). ``window`` is an odd number
    of points (``window_unit="points"``, default) or a width in X units
    (``window_unit="x"``, converted through the median X step)."""
    return _run(
        "smooth",
        {
            "y": y,
            "x": x,
            "method": method,
            "window": window,
            "window_unit": window_unit,
            "order": order,
            "auto_recalc": auto_recalc,
            "replace_original": replace_original,
        },
    )
