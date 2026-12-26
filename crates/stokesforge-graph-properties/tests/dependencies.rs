//! Allow list of the dependencies of `stokesforge-graph-properties` (#670): the
//! panel uses egui and the widget kit, reads texts from `stokesforge-app-state`
//! and draws the pieces it shares with the shell; it never sees `eframe`,
//! `winit`, the commands, nor another panel crate. Any addition to `Cargo.toml`
//! is added here on purpose, which forces a conscious decision (same method as
//! the widget kit, through `stokesforge-arch-guard`).

const ALLOWED_DEPENDENCIES: &[&str] = &[
    "stokesforge-app-state",     // state, texts, the decisions of the pages
    "stokesforge-widgets",       // the kit the pages are drawn with
    "stokesforge-shared-pieces", // the theme picker, the legend template field
    "stokesforge-core",          // model types (ids, tree)
    "stokesforge-plot",          // the graph description the pages edit
    "stokesforge-render",        // the diagnosis of typed texts, drawn bounds
    "stokesforge-render-egui",   // the figure layout the shell hands in
    "stokesforge-session",       // `Revision`, one type name, never re-exported
    "stokesforge-ui-memory",     // typed access to egui memory (#715)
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
