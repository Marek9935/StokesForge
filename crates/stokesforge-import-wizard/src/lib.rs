//! The body of the Import window and of the Origin chooser (#671): the one
//! screen that creates (file tabs, left panel, grid, result line), the footer
//! buttons, and the tree of the Origin chooser. The two screens share the
//! `To:` / `Folder:` menus (`import_to`, private).
//!
//! - `import_body`: the entry points [`import_body::escape_first`],
//!   [`import_body::import_contents`], [`import_body::import_footer_buttons`] and
//!   [`import_body::apply_requests`], and what the body asks of the application
//!   ([`import_body::ImportRequests`]) and how the window ended
//!   ([`import_body::ImportClose`]); the grid and its panels are below it;
//! - `origin_body`: the entry point [`origin_body::origin_import_contents`].
//!
//! # Boundary
//!
//! The panel never touches the application's windows: the shell owns the two
//! modal dialogs (title, footer, Accept and Cancel, Check All / None), the
//! windows of the templates and what the user answers, and calls the entry
//! points in a fixed order (see `import_body`). Everything crosses as a
//! parameter or a return value; the egui memory keys of the body are its own.
//! Depends on `egui`, never on `eframe`, `winit` or `stokesforge-app`, nor on
//! another panel crate. The guards that read the sources (the cap on the `pub`
//! items `A5`, the egui memory keys, the panel dependencies) live in
//! `stokesforge-app/tests/guards.rs`; the allow list of dependencies in
//! `tests/dependencies.rs`.

#![allow(clippy::disallowed_methods)] // #716: not migrated to stokesforge-ui-memory yet
#![cfg_attr(
    not(test),
    warn(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

pub mod import_body;
mod import_to;
pub mod origin_body;
