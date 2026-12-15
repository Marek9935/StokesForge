//! The Windows installer registers the class that `stokesforge-persistence`
//! froze (#579, lot L3). The Inno Setup script cannot be compiled on Linux, so
//! this reads it: the class, the ProgIDs and the user type must be the ones of
//! `ole_object`, in both registry views, and the scripts and the CI must carry
//! the executable. A real Windows build proves the rest (docs/tests.md).

use std::fs;
use std::path::PathBuf;

use stokesforge_persistence::ole_object::{CLSID, PROG_ID, USER_TYPE};

fn read(relative: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The class as the script defines it: `{{` is Inno's literal brace.
fn script_clsid(iss: &str) -> String {
    let line = iss
        .lines()
        .find(|l| l.starts_with("#define OleClsid "))
        .expect("the script defines OleClsid");
    line.split('"').nth(1).expect("quoted value").to_owned()
}

fn registry_rows(iss: &str) -> Vec<&str> {
    iss.lines().filter(|l| l.starts_with("Root: ")).collect()
}

#[test]
fn the_script_registers_the_frozen_class_and_names() {
    let iss = read("scripts/stokesforge.iss");
    let hex = format!("{CLSID:032X}");
    let expected = format!(
        "{{{{{}-{}-{}-{}-{}}}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    );
    assert_eq!(script_clsid(&iss), expected);
    assert!(iss.contains(&format!("ValueData: \"{PROG_ID}\"")));
    assert!(iss.contains(&format!("ValueData: \"{USER_TYPE}\"")));
    let version_independent = PROG_ID.strip_suffix(".1").expect("versioned ProgID");
    assert!(iss.contains(&format!("Classes\\{version_independent}\"")));
    assert!(iss.contains(&format!("Classes\\{PROG_ID}\"")));
}

#[test]
fn the_class_is_written_in_both_registry_views_with_the_same_keys() {
    let iss = read("scripts/stokesforge.iss");
    let rows = registry_rows(&iss);
    let keys = |root: &str| -> Vec<String> {
        rows.iter()
            .filter(|r| r.starts_with(&format!("Root: {root};")))
            .map(|r| {
                let after = r.split("Subkey: \"").nth(1).expect("subkey");
                let key = after.split('"').next().expect("closing quote");
                format!("{key} = {}", r.split("ValueData: ").nth(1).expect("data"))
            })
            .collect()
    };
    let (v64, v32) = (keys("HKA64"), keys("HKA32"));
    assert!(v64.len() >= 12, "the class keys: {v64:?}");
    assert_eq!(v64, v32);
    for needle in [
        "LocalServer32",
        "InprocHandler32",
        "VersionIndependentProgID",
        "verb\\0",
        "MiscStatus\\1",
        "DataFormats\\GetSet\\0",
        "AuxUserType\\2",
        "AuxUserType\\3",
        "DefaultIcon",
    ] {
        assert!(v64.iter().any(|k| k.contains(needle)), "{needle} missing");
    }
    assert!(
        v64.iter()
            .any(|k| k.contains("LocalServer32") && k.contains("{app}\\stokesforge-ole.exe")),
        "the server is the installed executable"
    );
}

#[test]
fn the_uninstaller_removes_the_class_and_never_lists_it_in_the_insert_dialog() {
    let iss = read("scripts/stokesforge.iss");
    let rows = registry_rows(&iss);
    let class_roots = rows
        .iter()
        .filter(|r| r.contains("Classes\\CLSID\\{#OleClsid}\"") && r.contains("ValueName: \"\""));
    for row in class_roots {
        assert!(row.contains("uninsdeletekey"), "{row}");
    }
    for name in ["StokesForge.Graph.1\"", "StokesForge.Graph\""] {
        let top = rows
            .iter()
            .find(|r| r.contains(&format!("Classes\\{name};")))
            .unwrap_or_else(|| panic!("{name} row"));
        assert!(top.contains("uninsdeletekey"), "{top}");
    }
    assert!(!rows.iter().any(|r| r.contains("Insertable")));
}

#[test]
fn the_uninstaller_asks_to_close_office_unless_silent() {
    let iss = read("scripts/stokesforge.iss");
    assert!(iss.contains("function InitializeUninstall"));
    assert!(iss.contains("UninstallSilent"));
    for class in ["OpusApp", "PPTFrameClass", "XLMAIN"] {
        assert!(iss.contains(&format!("'{class}'")), "{class}");
    }
    assert!(iss.contains("MB_RETRYCANCEL"));
}

#[test]
fn the_distribution_script_and_the_ci_carry_the_executable() {
    let dist = read("scripts/app-dist-windows.sh");
    assert!(dist.contains("cargo build --locked -p stokesforge-ole --release"));
    assert!(dist.contains("target/release/stokesforge-ole.exe"));
    assert!(dist.contains("selftest.exe stokesforge-ole.exe \"$DLL\""));
    assert!(dist.contains("/reg:64") && dist.contains("/reg:32"));
    // Registered after the installation, absent after the uninstallation.
    assert!(dist.contains("missing from the $view-bit registry view"));
    assert!(dist.contains("left in the $view-bit registry view after uninstallation"));
    let ci = read(".github/workflows/ci.yml");
    let windows_job = ci
        .split("  test-windows:")
        .nth(1)
        .and_then(|rest| rest.split("  test-python-windows:").next())
        .expect("test-windows job");
    assert!(windows_job.contains("-p stokesforge-ole"));
}
