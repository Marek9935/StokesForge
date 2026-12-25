//! The Graph Properties panel (#670): the properties of a graph (General, Axes,
//! Series, Legend and Theme tabs) and the body of the column note window.
//!
//! - `plot_settings`: the entry points [`plot_settings::plot_settings_contents`]
//!   and [`plot_settings::column_metadata_contents`], the tab strip, the pages
//!   and the editors per family, the Typst formula fields; its public types are
//!   what the shell hands in ([`plot_settings::BodyInputs`],
//!   [`plot_settings::PanelBounds`]) and what it takes back
//!   ([`plot_settings::BodyOutcome`]);
//! - `curve_settings`: the Series page (list and editor side by side);
//! - `color_bar_settings`: the color bar section of the Legend tab;
//! - `theme_manager`: the Theme tab.
//!
//! # Boundary
//!
//! The panel never touches the application's windows: the shell owns the modal
//! dialog, the memory between frames of what it reads (the layout and the axis
//! bounds the graph published, the formula help preference, the note draft) and
//! what it acts on (the Series list row, the written range). Everything crosses
//! as a parameter or a return value. Depends on `egui`, never on `eframe`,
//! `winit` or `stokesforge-app`, nor on another panel crate. The guards that read
//! the sources (the cap on the `pub` items `A5`, the egui memory keys, the panel
//! dependencies) live in `stokesforge-app/tests/guards.rs`; the allow list of
//! dependencies in `tests/dependencies.rs`.
//!
//! The state the panel keeps between frames (its own, never shared) reaches egui
//! memory only through `stokesforge-ui-memory`, one private key type per entry
//! (#715); the crate carries no `disallowed_methods` allow.

#![cfg_attr(
    not(test),
    warn(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

mod color_bar_settings;
mod curve_settings;
pub mod plot_settings;
mod theme_manager;
