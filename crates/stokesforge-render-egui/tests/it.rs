//! The `it` integration test binary of this crate (#683): every file of `tests/` that
//! does not need its own process is a module below, so the crate links one test
//! binary instead of one per file. The files that keep their own process are
//! `[[test]]` targets in `Cargo.toml`, each with the reason. Run one file with
//! `cargo test -p stokesforge-render-egui --test it <file>::`. Layout and guard:
//! `docs/tests.md` § Integration test layout.

mod agreement;
mod analysis_curve;
mod annotations;
mod cache_session;
mod cell_handles;
mod cursor_lock_guard;
mod curve_bench;
mod data_preview;
mod feathering;
mod interaction;
mod jasco_zoom_out;
mod layout_mode;
mod screen_text_cost;
mod shapes;
mod typst;
