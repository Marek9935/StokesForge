//! The body of the Analysis window (#672): the settings forms, the clickable
//! live preview, the values panel and the warnings.
//!
//! - `analysis_body`: the entry point [`analysis_body::analysis_contents`] and the
//!   types the shell hands in ([`analysis_body::BodyInputs`]) and takes back
//!   ([`analysis_body::BodyOutcome`]); the values zone and the warning sentences;
//! - `analysis_forms`: the settings of every family, in a two-column grid;
//! - `analysis_preview`: the hand-painted preview, its gestures and the
//!   background calculation of the preview and of the values.
//!
//! # Boundary
//!
//! The panel never touches the application's windows: the shell owns the modal
//! dialog (title, footer, Accept and Cancel), the margins the graph published and
//! the height of the values zone, and acts on what the body returns (the
//! preview failed, the "Pick in Workbook" request). Everything crosses as a
//! parameter or a return value. Depends on `egui`, never on `eframe`, `winit` or
//! `stokesforge-app`, nor on another panel crate. The guards that read the
//! sources (the cap on the `pub` items `A5`, the egui memory keys, the panel
//! dependencies) live in `stokesforge-app/tests/guards.rs`; the allow list of
//! dependencies in `tests/dependencies.rs`.

#![allow(clippy::disallowed_methods)] // #714: not migrated to stokesforge-ui-memory yet
#![cfg_attr(
    not(test),
    warn(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

pub mod analysis_body;
mod analysis_forms;
mod analysis_preview;
