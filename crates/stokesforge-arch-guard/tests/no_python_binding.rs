//! Invariant 9 (#639): there is **no Python in the application process**.
//! Scripts and extensions run in a separate process; no crate that links or
//! binds CPython (`pyo3`, `numpy` and their helpers) may come into the
//! workspace resolution. `Cargo.lock` lists every package the resolution
//! contains, so a dependency that slips in (even a transitive one, even behind
//! an optional feature) shows up here.

use std::path::Path;

const FORBIDDEN: &[&str] = &[
    "pyo3",
    "pyo3-build-config",
    "pyo3-ffi",
    "pyo3-macros",
    "pyo3-macros-backend",
    "numpy",
    "rust-numpy",
    "ndarray-numpy",
    "cpython",
    "python3-sys",
    "inline-python",
    "rustpython",
    "stokesforge-python",
];

/// The package names of a `Cargo.lock` text.
fn locked_packages(lock: &str) -> Vec<String> {
    let parsed: toml::Value = lock.parse().expect("valid Cargo.lock");
    parsed
        .get("package")
        .and_then(toml::Value::as_array)
        .map(|packages| {
            packages
                .iter()
                .filter_map(|p| p.get("name").and_then(toml::Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn offending(lock: &str) -> Vec<String> {
    locked_packages(lock)
        .into_iter()
        .filter(|name| FORBIDDEN.contains(&name.as_str()))
        .collect()
}

#[test]
fn no_python_binding_is_in_the_workspace_resolution() {
    let lock = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock");
    let text = std::fs::read_to_string(&lock).expect("readable Cargo.lock");
    let found = offending(&text);
    assert!(
        found.is_empty(),
        "Python bindings in Cargo.lock: {found:?}. Invariant 9: no Python in the \
         application process; scripts run out of process (stokesforge-script::host)."
    );
}

/// Witness: the guard does see a binding when one is locked.
#[test]
fn the_guard_sees_a_locked_binding() {
    let lock = "version = 4\n\n[[package]]\nname = \"serde\"\nversion = \"1\"\n\n\
                [[package]]\nname = \"pyo3\"\nversion = \"0.29.2\"\n";
    assert_eq!(offending(lock), vec!["pyo3".to_string()]);
    assert!(
        offending("version = 4\n\n[[package]]\nname = \"serde\"\nversion = \"1\"\n").is_empty()
    );
}
