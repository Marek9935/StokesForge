//! The `it` integration test binary of this crate (#683): every file of `tests/` that
//! does not need its own process is a module below, so the crate links one test
//! binary instead of one per file. The files that keep their own process are
//! `[[test]]` targets in `Cargo.toml`, each with the reason. Run one file with
//! `cargo test -p stokesforge-app-state --test it <file>::`. Layout and guard:
//! `docs/tests.md` § Integration test layout.

mod analysis;
mod analysis_columns;
mod analysis_combination;
mod analysis_points_plural;
mod analysis_state;
mod analysis_warning_text;
mod analysis_workbook;
mod base_ui;
mod column_metadata;
mod column_move;
mod column_results;
mod column_use;
mod column_width;
mod copy_object;
mod creation_folder;
mod extensions;
mod formula_gestures;
mod formula_sheets;
mod freeze_at_load;
mod frozen_base;
mod frozen_ranges;
mod graph_themes;
mod hidden_points;
mod history_text;
mod hit_area;
mod isolation_test_support;
mod low_r2_project;
mod no_ui_dependency;
mod object_edit;
mod object_files;
mod office_module;
mod open_dialog;
mod output_names;
mod paste_new_columns;
mod paste_transposed;
mod perf_write_under_snapshot;
mod plot_edit_resync;
mod project_objects;
mod python_environments;
mod row_analysis;
mod row_shift;
mod theme_apply;
mod theme_gestures;
mod themes;
mod widen_on_add;
