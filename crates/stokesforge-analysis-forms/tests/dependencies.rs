//! Allow list of the dependencies of `stokesforge-analysis-forms` (#672): the
//! panel uses egui and the widget kit, reads texts and decisions from
//! `stokesforge-app-state`, computes through `stokesforge-analysis` and draws the
//! pieces it shares with the shell; it never sees `eframe`, `winit`, the session,
//! the commands, nor another panel crate. Any addition to `Cargo.toml` is added
//! here on purpose, which forces a conscious decision (same method as the widget
//! kit, through `stokesforge-arch-guard`).

const ALLOWED_DEPENDENCIES: &[&str] = &[
    "stokesforge-app-state",     // state, texts, the decisions of the forms
    "stokesforge-widgets",       // the kit the forms are drawn with
    "stokesforge-shared-pieces", // the table of computed values
    "stokesforge-core",          // model types (ids, tree, results)
    "stokesforge-plot",          // the axes of the source graph
    "stokesforge-render",        // the geometry and ticks of the preview
    "stokesforge-render-egui",   // the formula label
    "stokesforge-analysis",      // the operations the forms edit and compute
    "stokesforge-ui-memory",     // typed access to egui memory (#702)
    "egui",                      // the drawing library (never eframe or winit)
    "i18n-embed-fl",             // `tr!` expands to `fl!`
];

#[test]
fn only_allowed_dependencies_are_declared() {
    stokesforge_arch_guard::assert_only_allowed_dependencies(
        env!("CARGO_MANIFEST_DIR"),
        ALLOWED_DEPENDENCIES,
    );
}
