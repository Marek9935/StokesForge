//! Allow list of the dependencies of `stokesforge-grid` (#700): the worksheet grid
//! uses egui and its table builder, the widget kit and the shared pieces (the
//! Analysis menu), reads texts and decisions from `stokesforge-app-state` and the
//! model types from `stokesforge-core` and `stokesforge-plot`; it never sees
//! `eframe`, `winit`, the system clipboard (`arboard`: the shell reads it and
//! hands the text in), the session, the commands, nor another panel crate. Any
//! addition to `Cargo.toml` is added here on purpose, which forces a conscious
//! decision (same method as the widget kit, through `stokesforge-arch-guard`).

const ALLOWED_DEPENDENCIES: &[&str] = &[
    "stokesforge-app-state",     // state, texts, the decisions of the grid
    "stokesforge-widgets",       // the kit the grid is drawn with
    "stokesforge-shared-pieces", // the Analysis menu, drawn by the grid and the menu bar
    "stokesforge-core",          // model types (ids, columns, roles)
    "stokesforge-plot",          // the plot types of the Plot menu
    "stokesforge-ui-memory",     // typed access to egui memory (#713)
    "egui",                      // the drawing library (never eframe or winit)
    "egui_extras",               // the table builder
    "i18n-embed-fl",             // `tr!` expands to `fl!`
];

#[test]
fn only_allowed_dependencies_are_declared() {
    stokesforge_arch_guard::assert_only_allowed_dependencies(
        env!("CARGO_MANIFEST_DIR"),
        ALLOWED_DEPENDENCIES,
    );
}
