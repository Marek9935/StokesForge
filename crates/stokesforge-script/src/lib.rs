//! The StokesForge **script host**: runs Python scripts in a separate process
//! (the uv-managed Python of the extensions) and serves the `pyst` operations
//! they ask for.
//!
//! - [`host`]: the [`host::ScriptEngine`]. It starts the runner process
//!   (`python/pyst/_runner.py`, written by [`runtime::install`]) and serves the
//!   `pyst` operations over the framed channel of [`wire`]. No Python object
//!   ever lives in the application process (invariant 9).
//! - the host-side logic (write group, read-version table, bridge operations)
//!   never names a Python object.
//!
//! # Grouped writes (#67)
//!
//! Creations, renames, deletions, metadata and values go through the existing
//! commands. A successful run is undone in a single Ctrl+Z; an uncaught error
//! and an interruption cancel the current group. The reservation stays lazy:
//! a read run does not open it.

#![cfg_attr(
    not(test),
    warn(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

mod bridge;
mod context;
mod graph;
mod graph_size;
mod groups;
pub mod host;
mod outcome;
pub mod runtime;
mod set_graph;
mod settings;
mod sheet_edit;
mod themes;
pub mod wire;

pub use outcome::ScriptOutcome;
pub use themes::{ThemeLibrary, ThemeLibraryEntry, ThemeSource};
