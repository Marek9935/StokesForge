//! What to show at startup (#333): the decision, with no window or disk.
//!
//! The demo is not a permanent fixture. It is offered **once**, on the very
//! first launch: written to `demo.stf`, next to the preferences, then opened
//! from that file, which the user afterwards finds again through "Open". Later
//! launches start from an empty project, like File > New.
//!
//! Development keeps the demo on every launch through `STOKESFORGE_DEMO=1`
//! (screenshots, trials, measurements): the binary reads the environment and
//! passes the flag to [`plan`], which never touches it, so it can be tested
//! without `set_var`. Whether closing asks to save is decided by
//! [`quit_without_prompt`] from `STOKESFORGE_SAVE_PROMPT` (#682): `0` never
//! asks, `1` always asks, anything else keeps the default (only the forced
//! in-memory demo closes silently). The binary passes the result to
//! [`crate::state::AppState::set_quit_without_prompt`]; it affects Quit only
//! (New and Open… always ask).
//!
//! Rules, in order:
//! 1. an existing path is loaded, always;
//! 2. `STOKESFORGE_DEMO=1`: the in-memory demo, with no marker;
//! 3. a missing path is the target of a future save, on an empty project
//!    (it is not a "first launch");
//! 4. no argument: the demo if the first-launch marker is missing, otherwise
//!    an empty project.
//!
//! A `demo.stf` in the current folder is never read (#315): only the one in
//! the configuration folder counts.

use std::path::{Path, PathBuf};

use crate::preferences::Preferences;

/// Home of the project, shown in Help > About StokesForge (#382).
pub const REPOSITORY_URL: &str = "https://gitlab.com/askrzypczak/stokesforge";

/// License of the application, from the workspace manifest (#382).
pub const LICENSE: &str = env!("CARGO_PKG_LICENSE");

/// Version of the application, `X.Y.Z` (#382).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The line a bug report cites (#382): version, system, architecture, e.g.
/// `StokesForge 1.0.1 (Linux x86_64)`. The text of the About window's Copy
/// button.
pub fn version_line() -> String {
    let os = match std::env::consts::OS {
        "linux" => "Linux",
        "windows" => "Windows",
        "macos" => "macOS",
        other => other,
    };
    format!("StokesForge {VERSION} ({os} {})", std::env::consts::ARCH)
}

/// `--version` / `-V` (#382): the line to print instead of opening a window,
/// when the **first** argument asks for it. Decided before the preferences are
/// read, so that asking for the version never writes the first-launch demo.
pub fn version_request(args: &[String]) -> Option<String> {
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => Some(format!("stokesforge-app {VERSION}")),
        _ => None,
    }
}

/// The exit codes of the "edit this object" mode (#577), read by the program
/// that started it.
pub mod exit {
    /// At least one update was accepted.
    pub const MODIFIED: i32 = 0;
    /// Nothing was accepted: the document keeps its object.
    pub const UNCHANGED: i32 = 10;
    /// The object could not be read (the application said why in a window).
    pub const UNREADABLE: i32 = 11;
}

/// What `--edit-object <file> [--document <name>]` asks (#577): another program
/// started the application on the graph of one of its documents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditObjectRequest {
    /// The object: an OLE object or a bare graph payload, told by content.
    pub file: PathBuf,
    /// The name of the document it belongs to, for the title and the menu.
    pub document: Option<String>,
}

/// Reads the arguments (as the system gave them: a file name need not be
/// Unicode). `None` when the mode is not asked; `Some(Err)` with the sentence
/// when it is asked wrongly. The two flags may come in either order.
pub fn edit_object_request(
    args: &[std::ffi::OsString],
) -> Option<Result<EditObjectRequest, String>> {
    let mut file = None;
    let mut document = None;
    let mut asked = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--edit-object") => {
                asked = true;
                file = args.next().map(PathBuf::from);
            }
            Some("--document") => {
                document = args.next().map(|name| name.to_string_lossy().into_owned());
            }
            _ => {}
        }
    }
    if !asked {
        return None;
    }
    Some(match file {
        Some(file) => Ok(EditObjectRequest { file, document }),
        None => Err(crate::tr!("error-object-no-file")),
    })
}

/// What to build at startup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSource {
    /// Load this existing file.
    Load(PathBuf),
    /// Write the demo to this file, then open it from there. If writing or
    /// reading fails, the binary keeps the demo in memory, with no path.
    DemoFile(PathBuf),
    /// The in-memory demo; the path is the target of a future save (empty if
    /// there is none).
    DemoMemory(PathBuf),
    /// An empty project; same target path.
    Empty(PathBuf),
}

/// The startup plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Startup {
    /// The project to build.
    pub source: StartupSource,
    /// Pre-fill the script area with the example script: it reads
    /// `[Book1]Sheet1!A`, which exists only in the demo.
    pub example_script: bool,
    /// Set the "first launch done" marker once the window is built.
    pub mark_first_run: bool,
}

/// Decides what to open. `requested` is the command-line argument,
/// `requested_exists` says whether it names an existing file, `demo_forced`
/// comes from `STOKESFORGE_DEMO=1`.
pub fn plan(
    requested: Option<&Path>,
    requested_exists: bool,
    demo_forced: bool,
    preferences: &Preferences,
) -> Startup {
    let target = requested.map(Path::to_path_buf).unwrap_or_default();
    if let (Some(path), true) = (requested, requested_exists) {
        return Startup {
            source: StartupSource::Load(path.to_path_buf()),
            example_script: false,
            mark_first_run: false,
        };
    }
    if demo_forced {
        return Startup {
            source: StartupSource::DemoMemory(target),
            example_script: true,
            mark_first_run: false,
        };
    }
    if requested.is_some() || preferences.first_run_done() {
        return Startup {
            source: StartupSource::Empty(target),
            example_script: false,
            mark_first_run: false,
        };
    }
    // First launch: the file in the configuration folder, or, with no
    // configuration folder, the in-memory demo (the marker cannot be
    // written: it will come back).
    let source = match preferences.demo_file_path() {
        Some(file) => StartupSource::DemoFile(file),
        None => StartupSource::DemoMemory(PathBuf::new()),
    };
    Startup {
        source,
        example_script: true,
        mark_first_run: true,
    }
}

/// Name of the development variable that overrides the question asked when
/// closing with unsaved changes (#682): `0` never asks, `1` always asks.
pub const SAVE_PROMPT_VAR: &str = "STOKESFORGE_SAVE_PROMPT";

/// Whether closing skips the "unsaved project" question (#682). `raw` is the
/// value of [`SAVE_PROMPT_VAR`] as the system gave it. `0`: never asks, any
/// project. `1`: always asks, even the forced demo. Unset, empty, any other
/// value or non-Unicode: the default rule, where only the forced in-memory demo
/// closes without a question.
pub fn quit_without_prompt(
    raw: Option<&std::ffi::OsStr>,
    demo_forced: bool,
    source: &StartupSource,
) -> bool {
    match raw.and_then(std::ffi::OsStr::to_str) {
        Some("0") => true,
        Some("1") => false,
        _ => demo_forced && matches!(source, StartupSource::DemoMemory(_)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| arg.to_string()).collect()
    }

    fn os(list: &[&str]) -> Vec<std::ffi::OsString> {
        list.iter().map(std::ffi::OsString::from).collect()
    }

    /// #577: the two flags in either order; no flag, no mode; the file is
    /// required.
    #[test]
    fn the_edit_object_flags_come_in_either_order() {
        let expected = Some(Ok(EditObjectRequest {
            file: PathBuf::from("/t/object.bin"),
            document: Some("Slides.odp".into()),
        }));
        assert_eq!(
            edit_object_request(&os(&[
                "--edit-object",
                "/t/object.bin",
                "--document",
                "Slides.odp"
            ])),
            expected
        );
        assert_eq!(
            edit_object_request(&os(&[
                "--document",
                "Slides.odp",
                "--edit-object",
                "/t/object.bin"
            ])),
            expected
        );
        assert_eq!(
            edit_object_request(&os(&["--edit-object", "/t/object.bin"])),
            Some(Ok(EditObjectRequest {
                file: PathBuf::from("/t/object.bin"),
                document: None
            }))
        );
        assert_eq!(edit_object_request(&os(&["project.stf"])), None);
        assert!(matches!(
            edit_object_request(&os(&["--edit-object"])),
            Some(Err(_))
        ));
    }

    #[test]
    fn the_version_flags_give_the_version_line() {
        let expected = Some(format!("stokesforge-app {}", env!("CARGO_PKG_VERSION")));
        assert_eq!(version_request(&args(&["--version"])), expected);
        assert_eq!(version_request(&args(&["-V"])), expected);
    }

    #[test]
    fn anything_else_is_not_a_version_request() {
        assert_eq!(version_request(&args(&[])), None);
        assert_eq!(version_request(&args(&["project.stf"])), None);
        assert_eq!(version_request(&args(&["x", "--version"])), None);
    }

    #[test]
    fn the_copy_line_names_version_and_system() {
        let line = version_line();
        assert!(line.starts_with(&format!("StokesForge {} (", env!("CARGO_PKG_VERSION"))));
        assert!(line.contains(std::env::consts::ARCH), "{line}");
        assert!(line.ends_with(')'), "{line}");
        #[cfg(target_os = "linux")]
        assert!(line.contains("Linux"), "{line}");
    }

    fn prompt(raw: Option<&str>, forced: bool, source: &StartupSource) -> bool {
        quit_without_prompt(raw.map(std::ffi::OsStr::new), forced, source)
    }

    fn sources() -> [StartupSource; 4] {
        let p = PathBuf::from("p.stf");
        [
            StartupSource::Load(p.clone()),
            StartupSource::DemoFile(p.clone()),
            StartupSource::DemoMemory(p.clone()),
            StartupSource::Empty(p),
        ]
    }

    #[test]
    fn by_default_only_the_forced_memory_demo_closes_silently() {
        let memory = StartupSource::DemoMemory(PathBuf::new());
        assert!(prompt(None, true, &memory));
        assert!(!prompt(None, false, &memory));
    }

    #[test]
    fn by_default_a_normal_launch_still_asks() {
        for source in [
            StartupSource::Load("p.stf".into()),
            StartupSource::Empty(PathBuf::new()),
            StartupSource::DemoFile("demo.stf".into()),
        ] {
            assert!(!prompt(None, false, &source), "{source:?}");
        }
    }

    #[test]
    fn zero_never_asks_for_any_project() {
        for source in sources() {
            for forced in [false, true] {
                assert!(prompt(Some("0"), forced, &source), "{source:?}");
            }
        }
    }

    #[test]
    fn one_always_asks_even_for_the_forced_demo() {
        for source in sources() {
            assert!(!prompt(Some("1"), true, &source), "{source:?}");
        }
    }

    #[test]
    fn any_other_value_is_the_default_rule() {
        let memory = StartupSource::DemoMemory(PathBuf::new());
        let load = StartupSource::Load("p.stf".into());
        for raw in ["", "2", "yes", "01"] {
            assert!(prompt(Some(raw), true, &memory), "{raw:?}");
            assert!(!prompt(Some(raw), false, &memory), "{raw:?}");
            assert!(!prompt(Some(raw), false, &load), "{raw:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_non_unicode_value_is_the_default_rule() {
        use std::os::unix::ffi::OsStrExt;
        let raw = std::ffi::OsStr::from_bytes(b"\xff0");
        let memory = StartupSource::DemoMemory(PathBuf::new());
        assert!(quit_without_prompt(Some(raw), true, &memory));
        assert!(!quit_without_prompt(Some(raw), false, &memory));
    }

    fn preferences(done: bool) -> (tempfile::TempDir, Preferences) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        std::fs::write(
            &path,
            if done {
                r#"{"first_run_done":true}"#
            } else {
                "{}"
            },
        )
        .unwrap();
        (dir, Preferences::load_from(Some(path)))
    }

    #[test]
    fn without_argument_or_marker_the_demo_opens_from_its_file() {
        let (dir, prefs) = preferences(false);
        let startup = plan(None, false, false, &prefs);
        assert_eq!(
            startup.source,
            StartupSource::DemoFile(dir.path().join("demo.stf"))
        );
        assert!(startup.example_script);
        assert!(startup.mark_first_run);
    }

    #[test]
    fn with_the_marker_the_project_is_empty() {
        let (_dir, prefs) = preferences(true);
        let startup = plan(None, false, false, &prefs);
        assert_eq!(startup.source, StartupSource::Empty(PathBuf::new()));
        assert!(!startup.example_script);
        assert!(!startup.mark_first_run);
    }

    #[test]
    fn the_forced_demo_ignores_the_marker_and_sets_none() {
        let (_dir, prefs) = preferences(true);
        let startup = plan(None, false, true, &prefs);
        assert_eq!(startup.source, StartupSource::DemoMemory(PathBuf::new()));
        assert!(startup.example_script);
        assert!(!startup.mark_first_run);
    }

    #[test]
    fn without_a_configuration_folder_the_demo_stays_in_memory() {
        let prefs = Preferences::load_from(None);
        let startup = plan(None, false, false, &prefs);
        assert_eq!(startup.source, StartupSource::DemoMemory(PathBuf::new()));
        assert!(startup.example_script);
    }

    #[test]
    fn an_existing_path_is_always_loaded_even_if_the_demo_is_forced() {
        let (_dir, prefs) = preferences(false);
        let path = Path::new("project.stf");
        let startup = plan(Some(path), true, true, &prefs);
        assert_eq!(startup.source, StartupSource::Load(path.to_path_buf()));
        assert!(!startup.example_script);
        assert!(!startup.mark_first_run);
    }

    #[test]
    fn a_missing_path_gives_an_empty_project_targeting_it_with_no_marker() {
        let (_dir, prefs) = preferences(false);
        let path = Path::new("new.stf");
        let startup = plan(Some(path), false, false, &prefs);
        assert_eq!(startup.source, StartupSource::Empty(path.to_path_buf()));
        assert!(!startup.mark_first_run);
    }
}
