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
//!
//! # Memory
//!
//! The state a widget keeps between two frames lives in egui memory through the
//! crate `stokesforge-ui-memory` (`Slot`, `Mailbox`, `PassLocal`), under a key type
//! private to this crate (#702). A bare `pub fn` of the kit that reaches it is a
//! door: the guard `every_memory_door_of_a_panel_crate_is_listed`
//! (`stokesforge-app/tests/guards.rs`) lists the exchanges with another crate
//! (`MEMORY_DOORS`) apart from the functions that keep only their own state
//! (`OWN_STATE_DOORS`).
//!
//! Two functions still reach egui memory directly, each under an item-level
//! `#[allow(clippy::disallowed_methods)]` listed in `stokesforge-arch-guard/tests/memory_allow.rs`:
//! `inplace_edit::{defer_end, take_deferred}` (#708) and `keys::held_paste_modifiers` (#709).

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
pub mod text_in_view;
pub mod theme;
pub mod tree_lines;
