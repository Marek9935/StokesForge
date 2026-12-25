//! Allow list of the dependencies of `stokesforge-ui-memory` (#702): the typed
//! door to egui's memory knows egui and nothing else (no workspace crate, no
//! eframe, no winit). Any addition to `Cargo.toml` is added here on purpose
//! (same method as the other crates, through `stokesforge-arch-guard`).

const ALLOWED_DEPENDENCIES: &[&str] = &[
    "egui", // the `Context` whose memory it wraps
];

#[test]
fn only_allowed_dependencies_are_declared() {
    stokesforge_arch_guard::assert_only_allowed_dependencies(
        env!("CARGO_MANIFEST_DIR"),
        ALLOWED_DEPENDENCIES,
    );
}
