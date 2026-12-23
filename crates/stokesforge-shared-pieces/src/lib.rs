//! The pieces of the interface that two surfaces draw (#670): each is used by
//! the shell and by a panel, so it belongs to neither.
//!
//! - `theme_picker`: the picker of themes, used by Graph Properties (Theme tab)
//!   and by the Apply Theme window;
//! - `object_dnd`: the drag of series, groups and objects, used by the Object
//!   Manager and by the series window;
//! - `legend_template`: the legend template field (Graph Properties and the
//!   Preferences) and the Typst formula help.
//!
//! # Boundary
//!
//! Depends on `egui`, never on `eframe`, `winit` or `stokesforge-app`; the texts
//! come from `stokesforge-app-state`. The guards that read the sources (the cap
//! on the `pub` items, `A5`) live in `stokesforge-app/tests/guards.rs`; the allow
//! list of dependencies in `tests/dependencies.rs`.

#![cfg_attr(
    not(test),
    warn(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

pub mod legend_template;
pub mod object_dnd;
pub mod theme_picker;
