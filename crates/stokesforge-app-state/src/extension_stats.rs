//! Latency of an extension preview, from the input event to the frame that
//! shows it (#617, lot D): the number behind the stop threshold of the work
//! package (p95 <= 33 ms on 64 k points).
//!
//! Off unless `STOKESFORGE_EXTENSION_STATS=<file>` is set when the application
//! starts: every call below is then a single load of a `OnceLock` and no clock
//! is read. When on, a sample is made like this:
//!
//! 1. **event**: the preview job of a drag is built (`ExtensionsState::drag`,
//!    in the pass that applies the slider's action);
//! 2. **posted**: the job is in the mailbox of the process;
//! 3. **result**: the answer was drained and became a preview entry;
//! 4. **painted**: the end of the paint pass in which a graph drew the
//!    generation of the preview tree that holds it (`drawn`, then
//!    `end_of_frame`). The GPU submit and the compositor come after this
//!    point and are not included.
//!
//! A drag that the process never computes (a later one replaced it in the
//! single slot of the mailbox) gives no sample: only a request that was painted
//! does. The `drags` line of the file counts every preview job posted, so the
//! share that was painted is readable.
//!
//! The file, written by [`flush`] (at exit), is tab separated: one line per
//! sample `sample`, `event_to_painted_us`, `event_to_posted_us`,
//! `posted_to_result_us`, `result_to_painted_us`, `generation`; then
//! `drags`, the number of preview jobs posted.

use std::io::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

/// Samples kept at most; the rest is counted out.
const CAP: usize = 200_000;

/// The marks of one preview request, up to its result.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    event: Instant,
    posted: Instant,
}

#[derive(Debug, Clone, Copy)]
struct Resulted {
    timing: Timing,
    result: Instant,
}

#[derive(Debug, Clone, Copy)]
struct Awaiting {
    resulted: Resulted,
    generation: u64,
}

/// One finished sample, in microseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    /// Event to painted.
    pub total: u64,
    /// Event to posted.
    pub to_posted: u64,
    /// Posted to result.
    pub to_result: u64,
    /// Result to painted.
    pub to_painted: u64,
    /// The preview generation that was painted.
    pub generation: u64,
}

#[derive(Default)]
struct Inner {
    resulted: Vec<Resulted>,
    awaiting: Vec<Awaiting>,
    samples: Vec<Sample>,
    drawn: Option<u64>,
}

struct Stats {
    path: String,
    drags: AtomicU64,
    inner: Mutex<Inner>,
}

static STATS: OnceLock<Option<Stats>> = OnceLock::new();

fn new_stats(path: String) -> Stats {
    Stats {
        path,
        drags: AtomicU64::new(0),
        inner: Mutex::new(Inner::default()),
    }
}

fn stats() -> Option<&'static Stats> {
    STATS
        .get_or_init(|| {
            std::env::var("STOKESFORGE_EXTENSION_STATS")
                .ok()
                .filter(|path| !path.is_empty())
                .map(new_stats)
        })
        .as_ref()
}

/// Turns the measurements on, writing to `path`, for a test that cannot set
/// the environment. `false` if they were already decided (on or off).
#[doc(hidden)]
pub fn enable_for_test(path: &str) -> bool {
    STATS.set(Some(new_stats(path.to_string()))).is_ok()
}

fn with_inner<T>(f: impl FnOnce(&mut Inner) -> T) -> Option<T> {
    let stats = stats()?;
    let mut inner = stats.inner.lock().unwrap_or_else(PoisonError::into_inner);
    Some(f(&mut inner))
}

/// Are the measurements on?
#[must_use]
pub fn enabled() -> bool {
    stats().is_some()
}

/// The clock, `None` when the measurements are off.
#[must_use]
pub(crate) fn now() -> Option<Instant> {
    stats().map(|_| Instant::now())
}

/// A preview job was posted: `event` is the mark of [`now`] taken when the
/// input was handled.
pub(crate) fn posted(event: Option<Instant>) -> Option<Timing> {
    let stats = stats()?;
    stats.drags.fetch_add(1, Ordering::Relaxed);
    Some(Timing {
        event: event?,
        posted: Instant::now(),
    })
}

/// The answer of a posted request became a preview.
pub(crate) fn resulted(timing: Option<Timing>) {
    let Some(timing) = timing else { return };
    let result = Instant::now();
    with_inner(|inner| inner.resulted.push(Resulted { timing, result }));
}

/// The preview tree got a new `generation`: the results waiting for one are
/// now waiting to be painted.
pub(crate) fn generation_ready(generation: u64) {
    with_inner(|inner| {
        let ready = std::mem::take(&mut inner.resulted);
        inner
            .awaiting
            .extend(ready.into_iter().map(|resulted| Awaiting {
                resulted,
                generation,
            }));
    });
}

/// A graph drew the preview tree of `generation` in this pass.
pub fn drawn(generation: u64) {
    with_inner(|inner| {
        inner.drawn = Some(inner.drawn.map_or(generation, |g| g.max(generation)));
    });
}

/// The end of a paint pass: every request whose generation was drawn since
/// the last call is painted now.
pub fn end_of_frame() {
    let Some(stats) = stats() else { return };
    let painted = Instant::now();
    let mut inner = stats.inner.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(drawn) = inner.drawn.take() else {
        return;
    };
    let mut kept = Vec::new();
    for waiting in std::mem::take(&mut inner.awaiting) {
        if waiting.generation > drawn {
            kept.push(waiting);
            continue;
        }
        let Resulted { timing, result } = waiting.resulted;
        let us = |from: Instant, to: Instant| to.saturating_duration_since(from).as_micros() as u64;
        if inner.samples.len() < CAP {
            // Cumulative, so that the three parts add up to the whole.
            let to_posted = us(timing.event, timing.posted);
            let at_result = us(timing.event, result).max(to_posted);
            let total = us(timing.event, painted).max(at_result);
            inner.samples.push(Sample {
                total,
                to_posted,
                to_result: at_result - to_posted,
                to_painted: total - at_result,
                generation: waiting.generation,
            });
        }
    }
    inner.awaiting = kept;
}

/// The samples so far (for a test).
#[doc(hidden)]
#[must_use]
pub fn samples() -> Vec<Sample> {
    with_inner(|inner| inner.samples.clone()).unwrap_or_default()
}

/// Forgets what was measured so far (a bench's warm-up).
#[doc(hidden)]
pub fn reset() {
    let Some(stats) = stats() else { return };
    stats.drags.store(0, Ordering::Relaxed);
    let mut inner = stats.inner.lock().unwrap_or_else(PoisonError::into_inner);
    *inner = Inner::default();
}

/// Writes the file. At exit, and for a bench that ends by itself.
pub fn flush() {
    let Some(stats) = stats() else { return };
    let inner = stats.inner.lock().unwrap_or_else(PoisonError::into_inner);
    let mut text = String::with_capacity(inner.samples.len() * 40);
    for s in &inner.samples {
        text.push_str(&format!(
            "sample\t{}\t{}\t{}\t{}\t{}\n",
            s.total, s.to_posted, s.to_result, s.to_painted, s.generation
        ));
    }
    text.push_str(&format!("drags\t{}\n", stats.drags.load(Ordering::Relaxed)));
    if let Ok(mut file) = std::fs::File::create(&stats.path) {
        let _ = file.write_all(text.as_bytes());
    }
}
