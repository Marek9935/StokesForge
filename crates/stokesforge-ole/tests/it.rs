//! The `it` integration test binary of this crate (#683): every file of `tests/` that
//! does not need its own process is a module below, so the crate links one test
//! binary instead of one per file. The files that keep their own process are
//! `[[test]]` targets in `Cargo.toml`, each with the reason. Run one file with
//! `cargo test -p stokesforge-ole --test it <file>::`. Layout and guard:
//! `docs/tests.md` § Integration test layout.

mod agile_guard;
mod installer;
mod link;
mod wmf;
