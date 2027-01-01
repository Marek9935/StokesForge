//! The `it` integration test binary of this crate (#683): every file of `tests/` that
//! does not need its own process is a module below, so the crate links one test
//! binary instead of one per file. The files that keep their own process are
//! `[[test]]` targets in `Cargo.toml`, each with the reason. Run one file with
//! `cargo test -p stokesforge-script --test it <file>::`. Layout and guard:
//! `docs/tests.md` § Integration test layout.

#[macro_use]
mod common;
mod analysis;
mod api_v1_calls;
mod child_protocol;
mod formulas;
mod graphs;
mod host_engine;
mod host_surface;
mod mutations;
mod navigation;
mod no_ui_dependency;
mod raw_sheet;
mod script_files;
mod set_graph;
mod settings;
mod themes;
mod transpose_rows;
mod workbook_editing;
