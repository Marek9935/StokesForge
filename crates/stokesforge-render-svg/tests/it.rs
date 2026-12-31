//! The `it` integration test binary of this crate (#683): every file of `tests/` that
//! does not need its own process is a module below, so the crate links one test
//! binary instead of one per file. The files that keep their own process are
//! `[[test]]` targets in `Cargo.toml`, each with the reason. Run one file with
//! `cargo test -p stokesforge-render-svg --test it <file>::`. Layout and guard:
//! `docs/tests.md` § Integration test layout.

mod axis_target;
mod clip_outside;
mod color_bar;
mod colors;
mod derived_top;
mod edge_labels;
mod emf;
mod export;
mod figure_size;
mod free_layers;
mod freeze;
mod freeze_base;
mod hit_area;
mod layers;
mod legend_box;
mod mirrors;
mod no_ui_dependency;
mod objects;
mod pdf;
mod theme_apply;
mod tick_density;
mod tick_font;
mod tick_notation;
mod typst;
