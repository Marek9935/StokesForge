//! Scripts that run **out of process** (#639).
//!
//! [`ScriptEngine`] keeps the public shape of the embedded engine (`spawn`,
//! `run`, `run_file`, `interrupt`, `is_running`, `shutdown`, the `set_*`
//! methods), but the Python runs in a **child process**: the interpreter the
//! extensions use (uv-managed, see `stokesforge_extensions::environment`),
//! started as `<python> -I -B -X utf8 <runtime>/pyst/_runner.py`. A crash, an
//! infinite loop in native code or a memory blow-up in a script costs one
//! process, never the user's project.
//!
//! - `engine`: the host side. One engine thread owns the process and the
//!   channel, runs the jobs one after the other and serves the script's calls;
//!   a tiny interruption thread exists so that [`ScriptEngine::interrupt`] never
//!   blocks.
//! - `dispatch`: the operations a script can ask (`call{op, args}`).
//! - `analysis_ops` (`ops/analysis.rs`): the `pyst.analysis` operations.
//! - `error`: [`ScriptError`].
//! - the messages are [`crate::wire`]; the Python half is `python/pyst/`.

#[path = "ops/analysis.rs"]
pub(crate) mod analysis_ops;
mod dispatch;
mod engine;
mod error;

pub use engine::{ScriptEngine, ScriptPython};
pub use error::ScriptError;
