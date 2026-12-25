//! Allow list of the dependencies of `stokesforge-shared-pieces` (#670): the
//! pieces two surfaces draw use egui and read texts from `stokesforge-app-state`;
//! they never see `eframe`, `winit`, the session, the commands, nor a panel crate.
//! Any addition to `Cargo.toml` is added here on purpose, which forces a conscious
//! decision (same method as the widget kit, through `stokesforge-arch-guard`).

const ALLOWED_DEPENDENCIES: &[&str] = &[
    "stokesforge-app-state",   // texts, theme specimens, drag decisions
    "stokesforge-widgets",     // the kit the pieces are drawn with
    "stokesforge-core",        // model types (ids, tree)
    "stokesforge-analysis",    // the fit models of the Analysis menu
    "stokesforge-plot",        // plot specs the drag moves
    "stokesforge-render",      // the diagnosis of a typed legend template
    "stokesforge-render-egui", // the drawings of the theme thumbnails
    "stokesforge-ui-memory",   // typed access to egui memory (#702)
    "egui",                    // the drawing library (never eframe or winit)
    "i18n-embed-fl",           // `tr!` expands to `fl!`
];

#[test]
fn only_allowed_dependencies_are_declared() {
    stokesforge_arch_guard::assert_only_allowed_dependencies(
        env!("CARGO_MANIFEST_DIR"),
        ALLOWED_DEPENDENCIES,
    );
}
