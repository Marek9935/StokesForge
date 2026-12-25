//! The widget kit of StokesForge (#668, #669): everything the windows of the
//! shell draw with, and nothing they decide.
//!
//! The theme (palette, bold, scroll bars), the number, slider and text fields
//! and their states, the lists and their rows, the tab strip, the icons, the
//! keyboard shortcuts, the cursors, the menu sections. Each module is the single
//! place of its standard (`docs/ui-principles.md`).
//!
//! # Boundary
//!
//! This crate depends on `egui`, never on `eframe` or `winit`, and never on
//! `stokesforge-app`: Cargo refuses the cycle. It sees the application state only
//! through `stokesforge-app-state` (texts, quantities, field states). The guards
//! that read the sources of the whole interface (`no_icon_outside_the_component`,
//! `no_weak_outside_the_theme`…) and the cap on the `pub` items (`A5`) live in
//! `stokesforge-app/tests/guards.rs`; the allow list of dependencies in
//! `tests/dependencies.rs`.

#![allow(clippy::disallowed_methods)] // #708 (inplace_edit::Deferred), #709 (keys::Held): the two entries left
#![cfg_attr(
    not(test),
    warn(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

pub mod busy;
pub mod color_picker;
pub mod cursors;
pub mod empty_state;
pub mod field_state;
pub mod font_list;
pub mod form;
pub mod hover_help;
pub mod icons;
pub mod inplace_edit;
pub mod keys;
pub(crate) mod list_frame;
pub mod list_row;
pub mod menu_sections;
pub mod number_field;
pub mod reorder_list;
pub mod slider_field;
pub mod state_toggle;
pub mod tab_strip;
pub mod target_page;
pub mod theme;
pub mod tree_lines;
