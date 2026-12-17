//! Guard of #616: `stokesforge-extensions` runs a process and speaks a
//! protocol; it must **never** depend on a UI library, nor on Python (PyO3).
//! The Python half lives in `stokesforge-python`, the glue in `stokesforge-app`.
//! Any addition to `Cargo.toml` must be added here explicitly.

const ALLOWED_DEPENDENCIES: &[&str] = &[
    "stokesforge-id",      // `NodeId`, opaque
    "stokesforge-session", // the write of a result (`apply_extension_write`)
    "serde",
    "serde_json",
    "thiserror",
    "toml", // the `# /// script` block of an extension file (#638)
];

#[test]
fn only_allowed_dependencies_are_declared() {
    stokesforge_arch_guard::assert_only_allowed_dependencies(
        env!("CARGO_MANIFEST_DIR"),
        ALLOWED_DEPENDENCIES,
    );
}
