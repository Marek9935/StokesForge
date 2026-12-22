//! The `it` integration test binary of this crate (#683): every file of `tests/` that
//! does not need its own process is a module below, so the crate links one test
//! binary instead of one per file. The files that keep their own process are
//! `[[test]]` targets in `Cargo.toml`, each with the reason. Run one file with
//! `cargo test -p stokesforge-session --test it <file>::`. Layout and guard:
//! `docs/tests.md` § Integration test layout.

mod analysis;
mod analysis_destination;
mod column_widths;
mod extension_write;
mod formula;
mod formula_structure;
mod formula_witness;
mod geometry;
mod no_ui_dependency;
mod raw_sheet;
mod recalc_targeted;
mod session;
