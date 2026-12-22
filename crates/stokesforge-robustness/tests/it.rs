//! The `it` integration test binary of this crate (#683): every file of `tests/` that
//! does not need its own process is a module below, so the crate links one test
//! binary instead of one per file. The files that keep their own process are
//! `[[test]]` targets in `Cargo.toml`, each with the reason. Run one file with
//! `cargo test -p stokesforge-robustness --test it <file>::`. Layout and guard:
//! `docs/tests.md` § Integration test layout.

mod common;
#[macro_use]
mod script_bench;
mod b10_version_counter;
mod b11_name_scope;
mod b12_no_op_commands;
mod b13_spec_bounds;
mod b14_sweep;
mod b15_cells_and_input;
mod b16_resolved_series;
mod b18_open_macro;
mod b19_format_compatibility;
mod b1_limits;
mod b20_shared_file;
mod b22_targeted_recalc;
mod b23_formula_structure_oracle;
mod b24_analysis_sweep;
mod b25_ole_file_contract;
mod b2_persistence;
mod b3_hostile_files;
mod b4_allocator;
mod b5_macros;
mod b6_concurrency;
mod b7_python_boundary;
mod b8_properties;
mod b9_script_under_stress;
