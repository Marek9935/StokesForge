//! Allow list of the dependencies of `stokesforge-import-wizard` (#671): the
//! panel uses egui and the widget kit, reads texts and decisions from
//! `stokesforge-app-state` and the import recipe types from `stokesforge-import`;
//! it never sees `eframe`, `winit`, the session, the commands, nor another panel
//! crate. Any addition to `Cargo.toml` is added here on purpose, which forces a
//! conscious decision (same method as the widget kit, through
//! `stokesforge-arch-guard`).

const ALLOWED_DEPENDENCIES: &[&str] = &[
    "stokesforge-app-state", // state, texts, the decisions of the import
    "stokesforge-widgets",   // the kit the screens are drawn with
    "stokesforge-import",    // the recipe, the sniffer and the Origin types
    "stokesforge-core",      // the columns of the result preview (#807)
    "stokesforge-ui-memory", // typed access to egui memory (#716)
    "egui",                  // the drawing library (never eframe or winit)
    "i18n-embed-fl",         // `tr!` expands to `fl!`
];

#[test]
fn only_allowed_dependencies_are_declared() {
    stokesforge_arch_guard::assert_only_allowed_dependencies(
        env!("CARGO_MANIFEST_DIR"),
        ALLOWED_DEPENDENCIES,
    );
}
