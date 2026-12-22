//! The `it` integration test binary of this crate (#683): every file of `tests/` that
//! does not need its own process is a module below, so the crate links one test
//! binary instead of one per file. The files that keep their own process are
//! `[[test]]` targets in `Cargo.toml`, each with the reason. Run one file with
//! `cargo test -p stokesforge-core --test it <file>::`. Layout and guard:
//! `docs/tests.md` § Integration test layout.

mod calculations;
mod copy_formula_columns;
mod formula_column_functions;
mod formula_evaluation;
mod no_ui_dependency;
mod project_model;
mod project_themes;
mod script_settings;
mod smoke;
mod transpose;
