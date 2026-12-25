//! The worksheet grid (#700): the virtualized table of a sheet with its stacked
//! header, row-number gutter, cells, selection, entry row and menus, the
//! scroll bars mirrored into strips the workbook reserves, the column pick layer
//! and the "Send to Graph" entries.
//!
//! - `grid`: the entry points ([`grid::grid_area`], the menus the Workbook menu
//!   wraps) and the contract: what the grid receives ([`grid::GridInputs`], filled
//!   by the shell right before the call) and what it hands back;
//! - `send_to_graph`: the "Send to" entries for columns and rows, over the open
//!   graphs the shell hands in as [`grid::GraphTarget`]s;
//! - `column_formula_help` and `pick_overlay` (private): the "?" icon of the
//!   formula cell and the pick layer, drawn only by the grid.
//!
//! # Boundary
//!
//! The grid reads and writes no egui memory the shell shares with it: what it
//! needs comes in through [`grid::GridInputs`] (keyboard taken elsewhere, a
//! dialog blocking the main window, the open graphs, the system clipboard as a
//! closure), what it asks comes back from [`grid::grid_area`] (whether an entry was refused). A few keys stay
//! the grid's own, written by the grid alone and reached by the shell through
//! counted `pub` functions of this crate (the focus owner, the gutter width, the
//! per-workbook header-row choice, the "horizontal bar reserved" flag), and a column or row dragged to a graph
//! travels through egui drag and drop: `docs/application/grid.md`. Those
//! functions and that payload are named in `MEMORY_DOORS` and
//! `PANEL_DRAG_PAYLOADS`, the allow lists of two guards (#698). Depends on
//! `egui`, never on `eframe`, `winit` or the system clipboard, nor on another
//! panel crate. The guards that read the sources (the cap on the `pub` items
//! `A5`, the egui memory keys and doors, the drag payloads, the panel dependencies) live in
//! `stokesforge-app/tests/guards.rs`; the allow list of dependencies in
//! `tests/dependencies.rs`.

#![allow(clippy::disallowed_methods)] // #713: not migrated to stokesforge-ui-memory yet
#![cfg_attr(
    not(test),
    warn(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

mod column_formula_help;
pub mod grid;
mod pick_overlay;
pub mod send_to_graph;
