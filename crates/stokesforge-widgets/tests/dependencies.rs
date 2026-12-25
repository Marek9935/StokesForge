//! Allow list of the dependencies of `stokesforge-widgets` (#669): the widget kit
//! draws with egui and reads texts and field states from `stokesforge-app-state`;
//! it never sees `eframe`, `winit`, the session, the commands or the clipboard
//! (those stay in the shell). Any addition to `Cargo.toml` is added here on
//! purpose, which forces a conscious decision (same method as the foundation
//! crates, through `stokesforge-arch-guard`).

const ALLOWED_DEPENDENCIES: &[&str] = &[
    "stokesforge-app-state",   // texts, quantities, field states
    "stokesforge-core",        // model types shown by a few widgets
    "stokesforge-plot",        // plot enums the pickers offer
    "stokesforge-render-egui", // fonts and colors of the figure
    "stokesforge-ui-memory",   // typed access to egui memory (#702)
    "egui",                    // the drawing library (never eframe or winit)
    "egui_extras",             // SVG loader of the icons
    "i18n-embed-fl",           // `tr!` expands to `fl!`
];

#[test]
fn only_allowed_dependencies_are_declared() {
    stokesforge_arch_guard::assert_only_allowed_dependencies(
        env!("CARGO_MANIFEST_DIR"),
        ALLOWED_DEPENDENCIES,
    );
}
