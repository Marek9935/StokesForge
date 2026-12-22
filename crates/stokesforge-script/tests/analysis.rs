//! `pyst.analysis` (#181): the same computations as the Analysis menu, from a
//! script: same columns, same trace, a single undo group.
//!
//! Runs on the out-of-process engine (#639, lot L3b): the real runner and a real
//! session actor; skipped without an interpreter (see `common`).

use crate::common;
use std::sync::Arc;

use stokesforge_analysis::ops::OperationKind;
use stokesforge_core::{Column, ColumnMeta, ColumnRole, NodeId, Project};
use stokesforge_script::ScriptOutcome;
use stokesforge_session::{Session, SessionHandle};

struct Bench {
    engine: Arc<common::HostEngine>,
    session: SessionHandle,
    _actor: Session,
    sheet: NodeId,
}

/// A sheet `[Book1]Sheet1`: X = 0..20, Y = 2x + 1, Ref = 2.
fn bench() -> Option<Bench> {
    bench_with(false)
}

/// Like [`bench`], plus (if `peak`) a column `G`: a Gaussian with
/// xc = 8, A = 5, fwhm = 3 (#281).
fn bench_with(peak: bool) -> Option<Bench> {
    let mut project = Project::new("Analysis").unwrap();
    project.add_workbook(project.root(), Some("Book1")).unwrap();
    let sheet = project.resolve_path("[Book1]Sheet1").unwrap();
    let xs: Vec<f64> = (0..21).map(f64::from).collect();
    let ys: Vec<f64> = xs.iter().map(|x| 2.0 * x + 1.0).collect();
    let x = project
        .add_column(sheet, None, Some("X"), Column::from_f64(&xs))
        .unwrap();
    project
        .add_column(sheet, None, Some("Y"), Column::from_f64(&ys))
        .unwrap();
    project
        .add_column(sheet, None, Some("Ref"), Column::from_f64(&[2.0; 21]))
        .unwrap();
    if peak {
        let g: Vec<f64> = xs
            .iter()
            .map(|v| 5.0 * (-0.5 * ((v - 8.0) / (3.0 / 2.354_820_045)).powi(2)).exp())
            .collect();
        project
            .add_column(sheet, None, Some("G"), Column::from_f64(&g))
            .unwrap();
    }
    project
        .set_column_meta(
            x,
            ColumnMeta {
                role: ColumnRole::X,
                ..ColumnMeta::default()
            },
        )
        .unwrap();
    let actor = Session::spawn(project, None).unwrap();
    let session = actor.handle();
    let engine = Arc::new(common::host_engine(session.clone()));
    Some(Bench {
        engine,
        session,
        _actor: actor,
        sheet,
    })
}

const SETUP: &str = "
x = pyst.resolve('[Book1]Sheet1!X')
y = pyst.resolve('[Book1]Sheet1!Y')
ref = pyst.resolve('[Book1]Sheet1!Ref')
";

fn run(bench: &Bench, source: &str) -> ScriptOutcome {
    let outcome = bench.engine.run(&format!("{SETUP}{source}")).unwrap();
    assert!(outcome.error.is_none(), "{:?}", outcome.error);
    outcome
}

fn columns(bench: &Bench) -> usize {
    let snapshot = bench.session.snapshot().unwrap();
    snapshot.tree.children(bench.sheet).unwrap().len()
}

#[test]
fn a_fit_returns_the_parameters_and_writes_an_undoable_column() {
    let Some(bench) = bench() else {
        return;
    };
    let before = columns(&bench);
    let outcome = run(
        &bench,
        r#"
r = pyst.analysis.fit(y, x, model='linear', residuals=True)
assert abs(r['values']['param.slope'] - 2.0) < 1e-6, r['values']
assert abs(r['values']['param.intercept'] - 1.0) < 1e-6, r['values']
assert 'param.slope' in r['errors']
assert set(r['columns']) == {'fit', 'residuals'}, r['columns']
assert abs(pyst.column(r['columns']['fit'])[3] - 7.0) < 1e-6
print('ok')
"#,
    );
    assert!(outcome.stdout.contains("ok"), "{}", outcome.stdout);
    assert_eq!(columns(&bench), before + 2);
    let snapshot = bench.session.snapshot().unwrap();
    let calc = snapshot.tree.calculations().values().next().unwrap();
    assert_eq!(calc.operation.kind(), OperationKind::Fit);
    assert!(calc.auto_recalc);
    // A single Ctrl+Z undoes the computation and its columns.
    bench.session.undo().unwrap();
    assert_eq!(columns(&bench), before);
    assert!(bench
        .session
        .snapshot()
        .unwrap()
        .tree
        .calculations()
        .is_empty());
}

/// #564: `keep_results=False` is accepted and ignored, the values are always
/// kept. Witness: honouring the parameter again.
#[test]
fn keep_results_false_is_accepted_and_the_values_are_kept_anyway() {
    let Some(bench) = bench() else {
        return;
    };
    run(
        &bench,
        "r = pyst.analysis.fit(y, x, model='linear', keep_results=False)\nassert abs(r['values']['param.slope'] - 2.0) < 1e-6\n",
    );
    let snapshot = bench.session.snapshot().unwrap();
    let calc = snapshot.tree.calculations().values().next().unwrap();
    assert!(!calc.results.is_empty() && !calc.results[0].values.is_empty());
}

#[test]
fn integral_correction_baseline_and_peaks_write_their_columns() {
    let Some(bench) = bench() else {
        return;
    };
    let outcome = run(
        &bench,
        r#"
i = pyst.analysis.integrate(y, x, cumulative=True)
assert abs(i['values']['area.total'] - 420.0) < 1e-6, i['values']
assert 'cumulative' in i['columns']
c = pyst.analysis.correct(y, ref, x, op='divide')
assert abs(pyst.column(c['columns']['corrected'])[4] - 4.5) < 1e-9
b = pyst.analysis.baseline(y, x, method='line', points=[(0, 1), (20, 41)], keep_baseline=True)
assert set(b['columns']) == {'corrected', 'baseline'}
assert max(abs(v) for v in pyst.column(b['columns']['corrected'])) < 1e-9
print('ok')
"#,
    );
    assert!(outcome.stdout.contains("ok"));
    let snapshot = bench.session.snapshot().unwrap();
    assert_eq!(snapshot.tree.calculations().len(), 3);
    // The long names state the source.
    let corrected = snapshot
        .tree
        .calculations()
        .values()
        .find(|c| c.operation.kind() == OperationKind::Correct)
        .unwrap()
        .outputs[0]
        .column
        .unwrap();
    let meta = snapshot
        .tree
        .node(corrected)
        .unwrap()
        .as_column()
        .unwrap()
        .meta()
        .clone();
    assert_eq!(meta.long_name, "Y (corrected)");
}

#[test]
fn an_invalid_argument_raises_invalid_value_error_without_writing_anything() {
    let Some(bench) = bench() else {
        return;
    };
    let before = columns(&bench);
    for bad in [
        "pyst.analysis.fit(y, x, model='a*')",
        "pyst.analysis.fit(y, x, model='a*x+1e400')",
        "pyst.analysis.fit(y, x, model='linear', initial={'zz': 1.0})",
        "pyst.analysis.baseline(y, x, method='line', points=[(0, 1)])",
        "pyst.analysis.baseline(y, x, op='nope')",
        "pyst.analysis.integrate(y, x, under='sideways')",
        "pyst.analysis.peaks(y, x, prominence=0.0)",
        "pyst.analysis.reconvolve(y, ref, x, components=9)",
        "pyst.analysis.smooth(y, x, window=4)",
        "pyst.analysis.smooth(y, x, window=2.5)",
        "pyst.analysis.smooth(y, x, method='savitzky-golay', window=5, order=7)",
        "pyst.analysis.smooth(y, x, method='nope')",
        "pyst.analysis.smooth(y, x, window=-1, window_unit='x')",
    ] {
        run(
            &bench,
            &format!(
                "
try:
    {bad}
except pyst.InvalidValueError:
    pass
else:
    raise AssertionError('call accepted')
"
            ),
        );
    }
    assert_eq!(columns(&bench), before);
    assert!(bench
        .session
        .snapshot()
        .unwrap()
        .tree
        .calculations()
        .is_empty());
}

#[test]
fn a_computed_column_refuses_direct_writing() {
    let Some(bench) = bench() else {
        return;
    };
    run(
        &bench,
        r#"
r = pyst.analysis.integrate(y, x, cumulative=True)
col = r['columns']['cumulative']
try:
    pyst.set_values(col, [1.0, 2.0])
except pyst.InvalidValueError as e:
    assert 'calculation' in str(e), e
else:
    raise AssertionError('write accepted')
"#,
    );
}

#[test]
fn the_computation_recomputes_when_the_source_changes() {
    let Some(bench) = bench() else {
        return;
    };
    run(
        &bench,
        r#"
r = pyst.analysis.correct(y, ref, x, op='divide')
out = r['columns']['corrected']
assert pyst.column(out)[2] == 2.5
# The reference is frozen as a copy (#248): changing the original changes nothing.
pyst.set_values(ref, [4.0] * 21)
assert pyst.column(out)[2] == 2.5, list(pyst.column(out))[:4]
# The source, however, is reread: y / 2 = 5 / 2.
pyst.set_values(y, [10.0] * 21)
assert pyst.column(out)[2] == 5.0, list(pyst.column(out))[:4]
"#,
    );
}

#[test]
fn the_peaks_are_detected_and_each_peak_has_its_column() {
    let Some(bench) = bench() else {
        return;
    };
    let outcome = run(
        &bench,
        r#"
import numpy as np
book = pyst.create_workbook('Spectrum')
sheet = pyst.create_worksheet(book, 'S')
sx = pyst.create_column(sheet, 'Lambda')
sy = pyst.create_column(sheet, 'Counts')
xs = np.linspace(0, 10, 201)
ys = 3 * np.exp(-0.5 * ((xs - 3) / 0.4) ** 2) + 2 * np.exp(-0.5 * ((xs - 7) / 0.4) ** 2) + 0.1
pyst.set_values(sx, xs)
pyst.set_values(sy, ys)
pyst.set_column_meta(sx, role='x')
r = pyst.analysis.peaks(sy, sx, shape='gaussian', background='constant', max_peaks=2)
assert set(r['columns']) >= {'peak.1', 'peak.2', 'peaks_sum', 'background'}, r['columns']
centers = sorted([r['values']['peak.center.1'], r['values']['peak.center.2']])
assert abs(centers[0] - 3) < 0.05 and abs(centers[1] - 7) < 0.05, centers
print('ok')
"#,
    );
    assert!(outcome.stdout.contains("ok"), "{}", outcome.stdout);
}

/// The columns written by the last computation: `(key, long name, unit, comment)`,
/// sorted by key (a peak's rank is not in the key: plain `peak`, the long
/// name gives the number).
fn outputs(bench: &Bench) -> Vec<(String, String, String, String)> {
    let snapshot = bench.session.snapshot().unwrap();
    let (_, calc) = snapshot.tree.calculations().iter().next_back().unwrap();
    let mut out: Vec<_> = calc
        .outputs
        .iter()
        .map(|o| {
            let meta = snapshot
                .tree
                .node(o.column.unwrap())
                .unwrap()
                .as_column()
                .unwrap()
                .meta()
                .clone();
            (o.key.clone(), meta.long_name, meta.unit, meta.comment)
        })
        .collect();
    out.sort();
    out
}

/// #256: the names, unit and comment are those of the analysis window (single
/// rule of `stokesforge-core`), with the same expectations as
/// `the_saved_batch_names_columns_after_their_source` on the interface side.
#[test]
fn the_baseline_carries_the_names_unit_and_comment_of_the_interface() {
    let Some(bench) = bench() else {
        return;
    };
    run(
        &bench,
        "
pyst.set_column_meta(y, long_name='Intensity', unit='counts')
pyst.analysis.baseline(y, x, method='line', points=[(0, 1), (20, 41)], keep_baseline=True)
",
    );
    let outputs = outputs(&bench);
    let column = |key: &str| outputs.iter().find(|s| s.0 == key).unwrap().clone();
    // The source is called "Y": the short name of the correction is "Y".
    assert_eq!(column("corrected").1, "Intensity (Y-corr)");
    assert_eq!(column("baseline").1, "Baseline of Y");
    for key in ["corrected", "baseline"] {
        assert_eq!(column(key).2, "counts", "{key}");
        assert_eq!(column(key).3, "Correction", "{key}");
    }
    assert_eq!(outputs.len(), 2);
}

#[test]
fn without_a_written_baseline_only_the_corrected_curve_is_added() {
    let Some(bench) = bench() else {
        return;
    };
    run(
        &bench,
        "pyst.analysis.baseline(y, x, method='line', points=[(0, 1), (20, 41)])",
    );
    let outputs = outputs(&bench);
    assert_eq!(outputs.len(), 1, "{outputs:?}");
    // Without a long name, the short name serves on both sides.
    assert_eq!(outputs[0].1, "Y (Y-corr)");
}

const TWO_PEAKS: &str = "
import numpy as np
book = pyst.create_workbook('Spectrum')
sheet = pyst.create_worksheet(book, 'S')
sx = pyst.create_column(sheet, 'Lambda')
sy = pyst.create_column(sheet, 'Counts')
xs = np.linspace(0, 10, 201)
ys = 3 * np.exp(-0.5 * ((xs - 3) / 0.4) ** 2) + 2 * np.exp(-0.5 * ((xs - 7) / 0.4) ** 2) + 0.1
pyst.set_values(sx, xs)
pyst.set_values(sy, ys)
pyst.set_column_meta(sx, role='x')
";

/// #256: `peaks` has the two options of the window, checked by default.
#[test]
fn peaks_write_by_default_the_peaks_the_background_and_the_sum() {
    let Some(bench) = bench() else {
        return;
    };
    run(
        &bench,
        &format!("{TWO_PEAKS}\nr = pyst.analysis.peaks(sy, sx, max_peaks=2)\nprint(sorted(r['columns']))"),
    );
    let outputs = outputs(&bench);
    let names: Vec<(&str, &str)> = outputs
        .iter()
        .map(|s| (s.0.as_str(), s.1.as_str()))
        .collect();
    assert_eq!(names.len(), 4, "{names:?}");
    for expected in [
        ("background", "Background of Counts"),
        ("peaks_sum", "Sum of peaks of Counts"),
    ] {
        assert!(names.contains(&expected), "{names:?}");
    }
    let peaks: Vec<&str> = outputs
        .iter()
        .filter(|s| s.0 == "peak")
        .map(|s| s.1.as_str())
        .collect();
    assert_eq!(peaks.len(), 2);
    assert!(peaks.contains(&"Peak 1 of Counts") && peaks.contains(&"Peak 2 of Counts"));
    assert!(outputs.iter().all(|s| s.3 == "Peak Decomposition"));
}

#[test]
fn the_peak_options_remove_the_columns_like_the_window_checkboxes() {
    if common::python().is_none() {
        return;
    }
    let keys = |options: &str| {
        // Each case starts from an empty sheet again.
        let bench = bench().unwrap();
        run(
            &bench,
            &format!("{TWO_PEAKS}\npyst.analysis.peaks(sy, sx, max_peaks=2{options})"),
        );
        let mut keys: Vec<String> = outputs(&bench).into_iter().map(|s| s.0).collect();
        keys.dedup();
        keys
    };
    assert_eq!(keys(", peak_columns=False"), ["peaks_sum"]);
    assert_eq!(keys(", sum_column=False"), ["background", "peak"], "no sum");
    assert!(keys(", peak_columns=False, sum_column=False").is_empty());
}

/// #204: `"exponential"` is the simple exponential (`A·exp(−x/τ)`), as in the
/// Fit menu; the one with a plateau and the double one have their own name; the
/// center window bounds the peaks.
#[test]
fn the_three_exponentials_and_the_center_window_have_their_name() {
    let Some(bench) = bench() else {
        return;
    };
    let outcome = run(
        &bench,
        r#"
import numpy as np
book = pyst.create_workbook('Decay')
sheet = pyst.create_worksheet(book, 'S')
t = pyst.create_column(sheet, 'T')
v = pyst.create_column(sheet, 'V')
ts = np.linspace(0, 10, 201)
pyst.set_values(t, ts)
pyst.set_column_meta(t, role='x')
pyst.set_values(v, 4.0 * np.exp(-ts / 2.5) + 1.0)
simple = pyst.analysis.fit(v, t, model='exponential', initial={'A': 4.0, 'tau': 2.5}, fixed=['A'])
assert sorted(k for k in simple['values'] if k.startswith('param.')) == ['param.A', 'param.tau'], simple['values']
offset = pyst.analysis.fit(v, t, model='exponential_offset')
assert abs(offset['values']['param.y0'] - 1.0) < 1e-4, offset['values']
assert abs(offset['values']['param.tau'] - 2.5) < 1e-4, offset['values']
double = pyst.analysis.fit(v, t, model='exponential2')
assert 'param.tau2' in double['values'], double['values']
ps = 3 * np.exp(-0.5 * ((ts - 3) / 0.4) ** 2) + 0.1
pyst.set_values(v, ps)
free = pyst.analysis.peaks(v, t, centers=[3.2], max_peaks=1)
bound = pyst.analysis.peaks(v, t, centers=[3.2], center_window=0.1, max_peaks=1)
assert abs(bound['values']['peak.center.1'] - 3.2) <= 0.1 + 1e-9, bound['values']
assert abs(free['values']['peak.center.1'] - 3.0) < 0.05, free['values']
print('ok')
"#,
    );
    assert!(outcome.stdout.contains("ok"), "{}", outcome.stdout);
}

/// #201: `y` can be a list: a single multi-series computation, returned series
/// by series, undone in one go; `shared=[…]` makes it a global fit.
#[test]
fn a_batch_is_a_single_multi_series_computation_undone_in_one_go() {
    let Some(bench) = bench() else {
        return;
    };
    let outcome = run(
        &bench,
        r#"
import numpy as np
book = pyst.create_workbook('Batch')
sheet = pyst.create_worksheet(book, 'S')
t = pyst.create_column(sheet, 'T')
pyst.set_values(t, np.linspace(0, 10, 101))
pyst.set_column_meta(t, role='x')
ts = np.linspace(0, 10, 101)
ys = []
for k, amp in enumerate([2.0, 5.0, 9.0]):
    c = pyst.create_column(sheet, 'Y%d' % k)
    pyst.set_values(c, amp * np.exp(-ts / 3.0))
    ys.append(c)
r = pyst.analysis.fit(ys, t, model='exponential')
assert len(r['series']) == 3, r
for item, amp in zip(r['series'], [2.0, 5.0, 9.0]):
    assert abs(item['values']['param.A'] - amp) < 1e-4, item['values']
    assert 'fit' in item['columns'], item['columns']
g = pyst.analysis.fit(ys, [t, t, t], model='exponential', shared=['tau'])
taus = [item['values']['param.tau'] for item in g['series']]
assert max(taus) - min(taus) < 1e-12, taus
assert abs(taus[0] - 3.0) < 1e-4, taus
print('ok')
"#,
    );
    assert!(outcome.stdout.contains("ok"), "{}", outcome.stdout);
    let snapshot = bench.session.snapshot().unwrap();
    let calcs: Vec<_> = snapshot.tree.calculations().values().collect();
    assert_eq!(calcs.len(), 2, "one computation per call, not per series");
    assert!(calcs.iter().all(|c| c.series.len() == 3));
    // The whole script is an undo group: a single Ctrl+Z undoes both batches
    // and their columns.
    bench.session.undo().unwrap();
    assert!(bench
        .session
        .snapshot()
        .unwrap()
        .tree
        .calculations()
        .is_empty());
}

#[test]
fn a_malformed_batch_is_refused_with_a_message() {
    let Some(bench) = bench() else {
        return;
    };
    for (source, needle) in [
        ("pyst.analysis.fit([], x)", "empty"),
        ("pyst.analysis.fit([y, y], [x])", "one per series"),
        ("pyst.analysis.fit([y, 3], x)", "only handles"),
        ("pyst.analysis.fit(3, x)", "handle or a list"),
    ] {
        let outcome = bench.engine.run(&format!("{SETUP}{source}")).unwrap();
        let error = format!("{:?}", outcome.error);
        assert!(outcome.error.is_some(), "{source} should have failed");
        assert!(error.contains(needle), "{source}: {error}");
    }
}

/// scipy is part of the embedded stack (#191): a `pyst` script fits an
/// exponential with `scipy.optimize.curve_fit` and recovers the parameters,
/// then writes them into an undoable column. The interface does not depend on
/// it; this is the witness that the wheel is indeed loaded from the embedded
/// prefix.
#[test]
fn scipy_fits_an_exponential_from_a_script() {
    let Some(bench) = bench() else {
        return;
    };
    let before = columns(&bench);
    let outcome = run(
        &bench,
        r#"
import numpy as np
import scipy
from scipy.optimize import curve_fit

assert 'site-packages' in scipy.__file__, scipy.__file__
t = np.linspace(0.0, 10.0, 80)
signal = 1.5 + 4.0 * np.exp(-t / 2.5)

def model(t, offset, amplitude, tau):
    return offset + amplitude * np.exp(-t / tau)

popt, _ = curve_fit(model, t, signal, p0=(1.0, 1.0, 1.0))
assert np.allclose(popt, (1.5, 4.0, 2.5), rtol=1e-6), popt

book = pyst.resolve('[Book1]Sheet1')
col = pyst.create_column(book, 'curve_fit')
pyst.set_values(col, model(np.arange(21.0), *popt))
assert abs(pyst.column(col)[0] - 5.5) < 1e-6
print('scipy', scipy.__version__)
"#,
    );
    assert!(outcome.stdout.contains("scipy 1."), "{}", outcome.stdout);
    assert_eq!(columns(&bench), before + 1);
    bench.session.undo().unwrap();
    assert_eq!(columns(&bench), before);
}

#[test]
fn constant_baseline_by_point_or_zone_mean() {
    let Some(bench) = bench() else {
        return;
    };
    let before = columns(&bench);
    run(
        &bench,
        r#"
p = pyst.analysis.baseline(y, x, method='constant', points=[(5., 4.)], keep_baseline=True)
z = pyst.analysis.baseline(y, x, method='constant', zones=[(1., 3.)])
assert p['values']['baseline.slope'] == 0.
assert p['values']['baseline.intercept'] == 4.
assert z['values']['baseline.intercept'] == 5.
assert pyst.column(p['columns']['corrected'])[0] == -3.
assert pyst.column(z['columns']['corrected'])[0] == -4.
for kwargs in [dict(points=[]), dict(points=[(0., 1.), (1., 2.)]), dict(points=[(0., 1.)], zones=[(1., 2.)]), dict(zones=[(1., 2.), (3., 4.)]), dict(points=[(0., float('nan'))])]:
    try:
        pyst.analysis.baseline(y, x, method='constant', **kwargs)
        assert False, kwargs
    except pyst.InvalidValueError:
        pass
"#,
    );
    assert_eq!(columns(&bench), before + 3);
    bench.session.undo().unwrap();
    assert_eq!(columns(&bench), before);
}

#[test]
fn python_replacement_uses_the_source_column_and_the_undoable_group() {
    let Some(b) = bench() else {
        return;
    };
    let before = b.session.snapshot().unwrap();
    run(
        &b,
        r#"
r = pyst.analysis.baseline(y, x, method='constant', points=[(0.0, 1.0)], replace_original=True)
assert repr(r['columns']['corrected']) == repr(y)
assert abs(pyst.column(y)[3] - 6.0) < 1e-10
r = pyst.analysis.correct(y, ref, x, op='divide', replace_original=True)
assert repr(r['columns']['corrected']) == repr(y)
assert abs(pyst.column(y)[3] - 3.0) < 1e-10
"#,
    );
    let after = b.session.snapshot().unwrap();
    assert_eq!(columns(&b), 3);
    assert!(after.tree.calculations().is_empty());
    assert_eq!(after.tree.correction_traces().len(), 2);
    b.session.undo().unwrap();
    assert_eq!(b.session.snapshot().unwrap().tree, before.tree);
    b.session.redo().unwrap();
    assert_eq!(b.session.snapshot().unwrap().tree, after.tree);
}

#[test]
fn a_fit_stopped_on_a_plateau_says_it_did_not_converge() {
    // #281: xc = 1000, far from the peak. The `warnings` messages are in English.
    let Some(b) = bench_with(true) else {
        return;
    };
    run(
        &b,
        r#"
g = pyst.resolve('[Book1]Sheet1!G')
r = pyst.analysis.fit(g, x, model='gaussian', initial={'xc': 1000.0, 'fwhm': 1.0})
assert r['warnings'] == [
    '3 parameter(s) are not determined by the data (no uncertainty)',
    'the fit did not converge: the model does not reach the data',
], r['warnings']
ok = pyst.analysis.fit(g, x, model='gaussian', initial={'xc': 7.0, 'fwhm': 2.0})
assert ok['warnings'] == [], ok['warnings']
"#,
    );
}

/// #324: `pyst.analysis.smooth` writes the smoothed column with the name, unit
/// and comment of the interface, and replaces the Y values on request. A line
/// stays a line under the three methods (away from the edges for the mean).
#[test]
fn smoothing_writes_its_named_column_and_replaces_the_y_values_on_request() {
    let Some(bench) = bench() else {
        return;
    };
    run(
        &bench,
        "
pyst.set_column_meta(y, long_name='Intensity', unit='counts')
for m in ('adjacent', 'savitzky-golay', 'median'):
    r = pyst.analysis.smooth(y, x, method=m, window=5)
    s = pyst.column(r['columns']['smoothed'])
    assert abs(s[10] - 21.0) < 1e-9, (m, s[10])
r = pyst.analysis.smooth(y, x, window=4.0, window_unit='x')
assert r['values']['count.window'] == 5.0
",
    );
    let outputs = outputs(&bench);
    assert_eq!(outputs.len(), 1, "{outputs:?}");
    assert_eq!(outputs[0].0, "smoothed");
    assert_eq!(outputs[0].1, "Intensity (smoothed)");
    assert_eq!(outputs[0].2, "counts");
    assert_eq!(outputs[0].3, "Smoothing");

    let Some(bench) = bench_with(false) else {
        return;
    };
    let before = bench.session.snapshot().unwrap();
    run(
        &bench,
        "
r = pyst.analysis.smooth(y, x, method='median', window=3, replace_original=True)
assert repr(r['columns']['smoothed']) == repr(y)
",
    );
    let after = bench.session.snapshot().unwrap();
    assert!(after.tree.calculations().is_empty());
    assert_eq!(after.tree.correction_traces().len(), 1);
    assert_eq!(columns(&bench), 3);
    bench.session.undo().unwrap();
    assert_eq!(bench.session.snapshot().unwrap().tree, before.tree);
}

fn reconvolution_bench() -> Option<Bench> {
    common::python()?;
    let mut project = Project::new("Analysis").unwrap();
    project.add_workbook(project.root(), Some("Book1")).unwrap();
    let sheet = project.resolve_path("[Book1]Sheet1").unwrap();
    let xs: Vec<f64> = (0..300).map(|i| f64::from(i) * 0.05).collect();
    let irf: Vec<f64> = xs
        .iter()
        .map(|t| (-(t - 1.0_f64).powi(2) / (2.0 * 0.1 * 0.1)).exp())
        .collect();
    let total: f64 = irf.iter().sum();
    let decay: Vec<f64> = (0..xs.len())
        .map(|k| {
            (0..=k)
                .map(|j| irf[j] / total * 50.0 * (-xs[k - j] / 1.5).exp())
                .sum::<f64>()
        })
        .collect();
    let x = project
        .add_column(sheet, None, Some("X"), Column::from_f64(&xs))
        .unwrap();
    project
        .add_column(sheet, None, Some("Y"), Column::from_f64(&decay))
        .unwrap();
    project
        .add_column(sheet, None, Some("Ref"), Column::from_f64(&irf))
        .unwrap();
    project
        .set_column_meta(
            x,
            ColumnMeta {
                role: ColumnRole::X,
                ..ColumnMeta::default()
            },
        )
        .unwrap();
    let actor = Session::spawn(project, None).unwrap();
    let session = actor.handle();
    let bench = Bench {
        engine: Arc::new(common::host_engine(session.clone())),
        session,
        _actor: actor,
        sheet,
    };
    Some(bench)
}

/// #631: the window can write one column per exponential and the background of
/// a reconvolution, but `pyst` has no option for them yet: the keys stay the
/// fit (and the residuals when asked). Witness: the `wants_output` fallback
/// (`_ => true`) answering for the new keys.
#[test]
fn a_scripted_reconvolution_still_writes_only_the_fit_and_the_residuals() {
    let Some(bench) = reconvolution_bench() else {
        return;
    };
    run(
        &bench,
        "pyst.analysis.reconvolve(y, ref, x, components=2, fit_shift=False, residuals=True)",
    );
    let keys: Vec<String> = outputs(&bench).into_iter().map(|s| s.0).collect();
    assert_eq!(keys, ["fit", "residuals"]);
}

/// A sheet with `X`, two reference bands `S1` and `S2` (the second on its own
/// X column `X2`, the same grid), an exact mix `Mix = 2*S1 + 3*S2` and
/// `Neg = 2*S1 - 1*S2` (a negative weight), for the linear combination (#644).
fn combination_bench() -> Option<Bench> {
    common::python()?;
    let mut project = Project::new("Analysis").unwrap();
    project.add_workbook(project.root(), Some("Book1")).unwrap();
    let sheet = project.resolve_path("[Book1]Sheet1").unwrap();
    let xs: Vec<f64> = (0..60).map(f64::from).collect();
    let band = |center: f64, width: f64| -> Vec<f64> {
        xs.iter()
            .map(|v| (-0.5 * ((v - center) / width).powi(2)).exp())
            .collect()
    };
    let s1 = band(15.0, 5.0);
    let s2 = band(38.0, 7.0);
    let mix: Vec<f64> = (0..xs.len()).map(|i| 2.0 * s1[i] + 3.0 * s2[i]).collect();
    let neg: Vec<f64> = (0..xs.len()).map(|i| 2.0 * s1[i] - s2[i]).collect();
    let mut add = |name: &str, values: &[f64]| {
        project
            .add_column(sheet, None, Some(name), Column::from_f64(values))
            .unwrap()
    };
    let x = add("X", &xs);
    add("Mix", &mix);
    add("Neg", &neg);
    add("S1", &s1);
    add("S2", &s2);
    let x2 = add("X2", &xs);
    for id in [x, x2] {
        project
            .set_column_meta(
                id,
                ColumnMeta {
                    role: ColumnRole::X,
                    ..ColumnMeta::default()
                },
            )
            .unwrap();
    }
    let actor = Session::spawn(project, None).unwrap();
    let session = actor.handle();
    Some(Bench {
        engine: Arc::new(common::host_engine(session.clone())),
        session,
        _actor: actor,
        sheet,
    })
}

/// Like `run`, without the `Y`/`Ref` setup of the other benches.
fn run_raw(bench: &Bench, source: &str) -> ScriptOutcome {
    let outcome = bench.engine.run(source).unwrap();
    assert!(outcome.error.is_none(), "{:?}", outcome.error);
    outcome
}

const COMBINATION_SETUP: &str = "
x = pyst.resolve('[Book1]Sheet1!X')
mix = pyst.resolve('[Book1]Sheet1!Mix')
neg = pyst.resolve('[Book1]Sheet1!Neg')
s1 = pyst.resolve('[Book1]Sheet1!S1')
s2 = pyst.resolve('[Book1]Sheet1!S2')
x2 = pyst.resolve('[Book1]Sheet1!X2')
";

/// #644: two references recover the weights of an exact mix, with errors and
/// R², and the fit (plus the residuals and one column per weighted reference
/// when asked) is written, linked to the calculation and undone in one go.
/// Witness: dropping the references from the computed inputs (empty list).
#[test]
fn a_combination_recovers_the_weights_and_writes_linked_columns() {
    let Some(bench) = combination_bench() else {
        return;
    };
    let before = columns(&bench);
    let outcome = run_raw(
        &bench,
        &format!(
            "{COMBINATION_SETUP}
r = pyst.analysis.combination(mix, [s1, s2], x, reference_x=[x, x2], residuals=True, reference_columns=True)
assert abs(r['values']['param.w1'] - 2.0) < 1e-6, r['values']
assert abs(r['values']['param.w2'] - 3.0) < 1e-6, r['values']
assert 'param.w1' in r['errors'] and 'param.w2' in r['errors'], r['errors']
assert r['values']['stat.r_squared'] > 0.999999, r['values']
assert set(r['columns']) == {{'fit', 'residuals', 'reference.1', 'reference.2'}}, r['columns']
print('ok')
"
        ),
    );
    assert!(outcome.stdout.contains("ok"), "{}", outcome.stdout);
    assert_eq!(columns(&bench), before + 4);
    let snapshot = bench.session.snapshot().unwrap();
    let calc = snapshot.tree.calculations().values().next().unwrap();
    assert_eq!(calc.operation.kind(), OperationKind::Combination);
    assert_eq!(calc.references.len(), 2);
    assert!(calc.references.iter().all(|r| r.x.is_some()));
    assert!(calc.auto_recalc);
    bench.session.undo().unwrap();
    assert_eq!(columns(&bench), before);
}

/// #644: by default only the fit is written (the weighted references and the
/// residuals are opt-in), as in the window.
#[test]
fn a_combination_writes_only_the_fit_by_default() {
    let Some(bench) = combination_bench() else {
        return;
    };
    run_raw(
        &bench,
        &format!("{COMBINATION_SETUP}\npyst.analysis.combination(mix, s1, x, reference_x=x)"),
    );
    let keys: Vec<String> = outputs(&bench).into_iter().map(|o| o.0).collect();
    assert_eq!(keys, ["fit"]);
}

/// #644: `non_negative` clamps a negative weight to 0 and gives it no error;
/// without it the weight is free (and negative). Witness: ignoring the flag.
#[test]
fn non_negative_holds_a_negative_weight_at_zero_without_an_error() {
    let Some(bench) = combination_bench() else {
        return;
    };
    run_raw(
        &bench,
        &format!(
            "{COMBINATION_SETUP}
free = pyst.analysis.combination(neg, [s1, s2], x, reference_x=x)
assert abs(free['values']['param.w2'] + 1.0) < 1e-6, free['values']
held = pyst.analysis.combination(neg, [s1, s2], x, reference_x=x, non_negative=True)
assert held['values']['param.w2'] == 0.0, held['values']
assert 'param.w2' not in held['errors'], held['errors']
assert 'param.w1' in held['errors'], held['errors']
"
        ),
    );
}

/// #644: no reference, more than 8, a reference picked twice or an analysed
/// column among them raise `InvalidValueError`, like the other methods, and
/// write nothing (the count is refused in the call and again by the core
/// validation: one layer alone is not a witness).
#[test]
fn a_combination_refuses_a_bad_list_of_references_and_writes_nothing() {
    let Some(bench) = combination_bench() else {
        return;
    };
    let before = columns(&bench);
    for bad in [
        "pyst.analysis.combination(mix, [], x)",
        "pyst.analysis.combination(mix, [s1] * 9, x)",
        "pyst.analysis.combination(mix, [s1, s1], x)",
        "pyst.analysis.combination(mix, [mix, s1], x)",
        "pyst.analysis.combination(mix, [s1, s2], x, reference_x=[x2])",
    ] {
        run_raw(
            &bench,
            &format!(
                "{COMBINATION_SETUP}
try:
    {bad}
except pyst.InvalidValueError:
    pass
else:
    raise AssertionError('call accepted')
"
            ),
        );
    }
    assert_eq!(columns(&bench), before);
    assert!(bench
        .session
        .snapshot()
        .unwrap()
        .tree
        .calculations()
        .is_empty());
    run_raw(
        &bench,
        "import pyst\nassert pyst.analysis.readiness('combination')['ready'] is True",
    );
}

/// #645: `pyst` reads the signal before the rise by default and says so when
/// there is none. Witness: the default left at "fitted"; the warning dropped.
#[test]
fn a_scripted_reconvolution_reads_the_background_before_the_rise_by_default() {
    let Some(bench) = reconvolution_bench() else {
        return;
    };
    run(
        &bench,
        "
r = pyst.analysis.reconvolve(y, ref, x, response_x=x, fit_shift=False)
assert r['values']['count.background_points'] == 14.0, r['values']
assert abs(r['values']['param.bkg']) < 0.1
assert 'param.bkg' not in r['errors'], r['errors']
r = pyst.analysis.reconvolve(y, ref, x, response_x=x, fit_shift=False, background='fitted')
assert 'count.background_points' not in r['values']
r = pyst.analysis.reconvolve(y, ref, x, response_x=x, fit_shift=False, background='none')
assert 'param.bkg' in r['values'], r['values']
assert r['values']['param.bkg'] == 0.0
r = pyst.analysis.reconvolve(y, ref, x, response_x=x, fit_shift=False, rise=-1.0)
assert r['values']['param.bkg'] == 0.0
assert r['values']['count.background_points'] == 0.0
assert any('before the rise' in w for w in r['warnings']), r['warnings']
try:
    pyst.analysis.reconvolve(y, ref, x, response_x=x, background='sometimes')
except pyst.InvalidValueError:
    pass
else:
    raise AssertionError('call accepted')
",
    );
}

/// #658: the response floor is on by default in `pyst`, the argument is
/// honoured for both methods, the results report it, and a response with no
/// point before its rise warns. Witness: the host ignoring the argument; the
/// default unticked; the warning dropped.
#[test]
fn a_scripted_response_floor_is_on_by_default_and_honoured_when_off() {
    let Some(bench) = reconvolution_bench() else {
        return;
    };
    run(
        &bench,
        "
floored = pyst.create_column(pyst.resolve('[Book1]Sheet1'))
pyst.set_values(floored, [v + 0.05 for v in pyst.values(ref)])
r = pyst.analysis.reconvolve(y, floored, x, response_x=x, fit_shift=False, subtract_response_floor=False)
assert 'stat.response_floor' not in r['values'], r['values']
r = pyst.analysis.reconvolve(y, floored, x, response_x=x, fit_shift=False)
assert abs(r['values']['stat.response_floor'] - 0.05) < 1e-3, r['values']
assert r['values']['count.response_floor_points'] > 10, r['values']
assert abs(r['values']['param.tau1'] - 1.5) < 0.05, r['values']
r = pyst.analysis.reconvolve(y, floored, x, response_x=x, fit_shift=False, subtract_response_floor=True, response_rise=0.5)
assert r['values']['count.response_floor_points'] == 10.0, r['values']
d = pyst.analysis.deconvolve(y, floored, x, response_x=x)
assert abs(d['values']['stat.response_floor'] - 0.05) < 1e-3, d['values']
d = pyst.analysis.deconvolve(y, floored, x, response_x=x, subtract_response_floor=False)
assert 'stat.response_floor' not in d['values'], d['values']
# A response that starts at its peak: nothing before its rise.
peak = pyst.create_column(pyst.resolve('[Book1]Sheet1'))
pyst.set_values(peak, [2.0 ** (-i / 4.0) for i in range(300)])
r = pyst.analysis.reconvolve(y, peak, x, response_x=x, fit_shift=False, subtract_response_floor=True)
assert r['values']['count.response_floor_points'] == 0.0, r['values']
assert any('response point before its rise' in w for w in r['warnings']), r['warnings']
",
    );
}
