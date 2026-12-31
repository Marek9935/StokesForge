//! The `it` integration test binary of this crate (#683): every file of `tests/` that
//! does not need its own process is a module below, so the crate links one test
//! binary instead of one per file. The files that keep their own process are
//! `[[test]]` targets in `Cargo.toml`, each with the reason. Run one file with
//! `cargo test -p stokesforge-persistence --test it <file>::`. Layout and guard:
//! `docs/tests.md` § Integration test layout.

mod calculations;
mod cell_budget;
mod clipboard;
mod common;
mod deterministic_views;
mod document_graph;
mod extension_notes;
mod formula_roundtrip;
mod graph_payload;
mod maximum_size;
mod no_ui_dependency;
mod office_document;
mod old_matrix;
mod ole_object;
mod raw_sheet_mark;
mod remote_formula;
mod roundtrip;
mod transposes;
mod witness_files;
