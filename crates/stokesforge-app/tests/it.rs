//! The `it` integration test binary of this crate (#683): every file of `tests/` that
//! does not need its own process is a module below, so the crate links one test
//! binary instead of one per file. The files that keep their own process are
//! `[[test]]` targets in `Cargo.toml`, each with the reason. Run one file with
//! `cargo test -p stokesforge-app --test it <file>::`. Layout and guard:
//! `docs/tests.md` § Integration test layout.

#[cfg(target_os = "linux")]
#[path = "support/compositor.rs"]
mod compositor;
mod edit_object_flag;
mod extension_examples;
mod labels;
mod server_bench;
mod source_rules;
mod version_flag;
mod wayland_bridge;
mod wayland_covered_root;
mod wayland_uri;
