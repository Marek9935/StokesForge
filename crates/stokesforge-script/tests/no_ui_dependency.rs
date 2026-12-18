//! Same guard as `stokesforge-core` and `stokesforge-session`, applied to the
//! script thread: this crate serves Python scripts (that is its reason to exist) but
//! **never** links Python and never knows the interface. Rather than guess what "a UI dependency" is, this
//! test lists the only allowed dependencies: any addition to `Cargo.toml` must
//! be added here explicitly, which forces a conscious decision instead of an
//! import that slips in.

const ALLOWED_DEPENDENCIES: &[&str] = &[
    "stokesforge-analysis", // pure analysis computations: `pyst.analysis`, no interface
    "stokesforge-core",     // the model
    "stokesforge-commands", // the command bus: everything goes through it
    "stokesforge-plot", // native description of graphs and graphic objects, no rendering or interface
    "stokesforge-session", // the actor, sole holder of the `&mut Project`
    "stokesforge-import", // recipes and template choices, no interface
    "stokesforge-importer", // file → column conversion shared by the CLI and the application
    "stokesforge-render-svg", // figure export (`pyst.export_graph`): SVG/PDF/PNG, neither egui nor winit
    "thiserror",              // typed errors, no UI surface
    "stokesforge-extensions", // the Python process the scripts run in (#639): launcher, frames, uv environment
    "serde",                  // the messages of the runner channel (`wire.rs`)
    "serde_json",             // their JSON headers
];

#[test]
fn only_allowed_dependencies_are_declared() {
    // Shared reading (`stokesforge-arch-guard`): normal, build, conditional
    // (`target`) and renamed (`package`) dependencies (issue #24).
    stokesforge_arch_guard::assert_only_allowed_dependencies(
        env!("CARGO_MANIFEST_DIR"),
        ALLOWED_DEPENDENCIES,
    );
}
