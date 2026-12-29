//! Architecture guards of `stokesforge-app` that read the code (#116, work
//! package #115).
//!
//! None of them names a file: all read the same recursive list of `src/`
//! (`support/sources.rs`), and look for a function **by its name**, wherever it
//! lives. Moving code from `app.rs` to `src/app/` takes no rule out of its
//! guard; an expected function that is no longer found makes the guard fail
//! instead of letting it pass silently.
//!
//! - `no_window_is_a_raw_egui_window`: every window goes through the common
//!   building block (`show_window_in_layer`, `modal_dialog_with`);
//! - `the_properties_window_is_built_like_the_others` (#13);
//! - `no_global_import_outside_tests`: explicit imports, no `use …::*` outside
//!   test code (decision 2 of #115), no exemption;
//! - `no_raw_separator_in_a_menu` (#155): a menu rule is placed only by the
//!   sections building block (`menu_sections.rs`), no exemption;
//! - `no_selectable_button_outside_a_menu` (#169): egui's selected button
//!   background is reserved for the exclusive choices of a menu, a combo box or
//!   the color picker; a list goes through `list_row`, a set of tabs through
//!   `tab_strip`;
//! - `no_hardcoded_color_outside_the_theme` (#169): an interface color comes
//!   from `theme.rs` (or the `Visuals` it sets), never from a
//!   `Color32::from_rgb` written in a surface;
//! - `no_numeric_field_outside_the_building_block` (#220): every typed number
//!   goes through `number_field::number_field` and the quantities table, never
//!   through an egui `DragValue` or `Slider`, no exemption;
//! - `no_separator_before_a_section_title` (#169): a section title
//!   (`theme::section_title`) separates its groups alone;
//! - `no_literal_add_space_outside_the_theme` (#227, S-L4): a gap is placed
//!   with the two constants of `theme.rs` (`SPACE_ITEM`, `SPACE_SECTION`),
//!   never with a number written in place, no exemption;
//! - `no_weak_outside_the_theme` (#392): a dimmed text is `theme::secondary_text`
//!   or `theme::dimmed_text`, never a `.weak()` written elsewhere, no exemption;
//! - `no_consume_key_outside_the_registry` (#231, S-K1): every consumed key is
//!   a constant of `keys.rs`, never a `consume_key` nor a
//!   `KeyboardShortcut::new` written elsewhere, no exemption;
//! - `no_cursor_outside_the_cursors_module` (#231, S-X2): a
//!   `CursorIcon::…` is written only in `cursors.rs`, no exemption;
//! - `no_rfd_picker_outside_the_module` (#192): an `rfd::…` is written only
//!   in `file_picker.rs`, which lives in `stokesforge-app-state` (#263);
//! - `no_tool_picker_outside_the_tools_bar` (#299, D1, D5): a choice
//!   whose arguments name a tool is not in a window; exception
//!   through `// TOOL-IN-WINDOW(#299): <justification>` written just before;
//! - `no_gesture_outside_the_matrix` (#299, D4): every file that reads a
//!   mouse wheel or a double click is cited by `docs/gestures.md`;
//! - `no_free_size_without_justification` (#300, S-F11): an interactive window
//!   takes a size class; a free size (`InteractiveSize::Free`) requires
//!   `// FREE-SIZE(#300): <justification>` just before;
//! - `no_viewport_without_identity` (#388): every `ViewportBuilder` comes from
//!   `app_logo::viewport()`, so every window has the application id; no
//!   exemption;
//! - `the_application_id_is_the_desktop_name` (#388): `APP_ID` is the name of
//!   the desktop entry and of the icon that `scripts/install-linux.sh` writes;
//! - `the_window_catalog_and_the_code_agree` (#300, S-F11): every
//!   `stokesforge_…` identifier passed to a `modal_*` function appears in
//!   `docs/windows.md`, and conversely; does not check the sizes.
//! - `no_panel_names_the_central_app` (#667): a panel file never names
//!   `StokesForgeApp` nor a handle to it, no exemption;
//! - `pub_items_stay_capped` (A5, #669): the number of `pub` items of each UI
//!   crate (the shell, `stokesforge-widgets`, `stokesforge-ui-testkit`) is fixed
//!   in `PUB_CAPS`; going over, or under, means changing the number, visibly in
//!   review. Cargo itself refuses a widget kit that names the shell;
//!
//! The old guard "the state modules do not name egui" (#255) is gone: since
//! #263 these modules live in `stokesforge-app-state`, which depends on no
//! interface crate, and the compiler refuses an `egui::` (as well as a
//! `crate::app` — #128 — in the state).
//!
//! The sources read are those of all the UI crates, listed with their path
//! prefixes in `support/sources.rs`.
//!
//! Each guard has its **witness**: the forbidden pattern, placed in a file
//! other than `app.rs`, is indeed refused — without it, a guard that sees
//! nothing would pass for green. The witnesses of the source reader itself are
//! at the end of the file.

#[path = "support/sources.rs"]
mod sources;

use sources::{
    body, closing, functions, functions_named, ident_at, is_ident, line_of, mask_source,
    short_name, starts_with_at, unique_function, word_at, SourceFile,
};

fn file(path: &str, text: &str) -> SourceFile {
    SourceFile {
        path: path.to_string(),
        text: text.to_string(),
        is_test: false,
    }
}

// ---------------------------------------------------------------------------
// No raw `egui::Window`
// ---------------------------------------------------------------------------

/// The `Window::new(` constructions of the production code, `path:line`.
/// Every form is seen: `egui::Window::new(`, and `Window::new(` after a
/// `use egui::Window`.
fn raw_windows(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        let source = file.production();
        for i in 0..source.mask.len() {
            if word_at(&source.mask, i, "Window")
                && starts_with_at(&source.mask, i + "Window".len(), "::new(")
            {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

/// Project rule: **every** window of the application goes through the common
/// building block (`show_window_in_layer`, via `modal_dialog_with` for a
/// dialog), never through a raw `egui::Window`. The import window once departed
/// from this rule: this guard prevents it from happening again.
#[test]
fn no_window_is_a_raw_egui_window() {
    let sources = sources::sources();
    let offenders = raw_windows(&sources);
    assert!(
        offenders.is_empty(),
        "a window is built by a raw `egui::Window`: go through \
         `show_window_in_layer` / `modal_dialog_with` (see `stokesforge-feature`): {offenders:?}"
    );
    let import = unique_function(&sources, "import_window");
    assert!(
        import.body.contains("modal_dialog_with("),
        "the import window ({}:{}) is a modal dialog",
        import.path,
        import.line
    );
}

/// The witness: a raw window written outside `app.rs`, in each of its forms,
/// is refused; what builds none passes.
#[test]
fn the_windows_guard_sees_a_raw_window_outside_app_rs() {
    for code in [
        "fn f(ctx: &Context) { egui::Window::new(title).show(ctx, |_| {}); }",
        "use egui::Window;\nfn f(ctx: &Context) { Window::new(title).show(ctx, |_| {}); }",
        "fn f() { eframe::egui::containers::Window::new(t); }",
        // Production code placed after a test module is still read.
        "#[cfg(test)]\nmod tests {}\nfn f() { egui::Window::new(t); }",
    ] {
        let found = raw_windows(&[file("app/import.rs", code)]);
        assert_eq!(found.len(), 1, "not seen: {code}");
        assert!(found[0].starts_with("src/app/import.rs:"), "{found:?}");
    }
    for code in [
        "// egui::Window::new(t)\nfn f() {}",
        "fn f() { let _ = \"egui::Window::new(\"; }",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g() { egui::Window::new(t); } }",
        "fn f(n: &Node) { if let ProjectTreeNode::Window { id, .. } = n {} }",
        "fn f() { MyWindow::new(t); }",
    ] {
        assert!(
            raw_windows(&[file("app/import.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
}

/// #13: the properties window does not write its own frame — it goes through
/// `modal_dialog`, which delegates to `modal_dialog_with`, which places the
/// window through the content windows building block (`show_window_in_layer`,
/// `window_header`). Each function is looked up by name, wherever it lives.
#[test]
fn the_properties_window_is_built_like_the_others() {
    let sources = sources::sources();
    let properties = unique_function(&sources, "plot_settings_window");
    assert!(
        !properties.body.contains("Window::new("),
        "no raw Window anymore"
    );
    assert!(properties.body.contains("modal_dialog("));
    let dialog = unique_function(&sources, "modal_dialog");
    assert!(dialog.body.contains("modal_dialog_with("));
    let building_block = unique_function(&sources, "modal_dialog_with");
    assert!(building_block.body.contains("modal_frame("));
    // The wizard and the read-only window (#228), the confirmations
    // and the serious failure (#229): the same body.
    for variante in [
        "modal_wizard",
        "modal_live_settings",
        "modal_read_only",
        "modal_read_only_with",
        "modal_confirm",
        "modal_save_changes",
        "modal_alert",
    ] {
        assert!(unique_function(&sources, variante)
            .body
            .contains("modal_frame("));
    }
    // `modal_frame` is `dialog_frame` with the click-capturing backdrop (#564:
    // the window of the Results of a column calls it without).
    assert!(unique_function(&sources, "floating_read_only_with")
        .body
        .contains("dialog_frame("));
    assert!(unique_function(&sources, "modal_frame")
        .body
        .contains("dialog_frame("));
    let body = unique_function(&sources, "dialog_frame");
    assert!(body.body.contains("show_window_in_layer("));
    assert!(body.body.contains("window_header("));
}

/// The witness of the search by name: a function moved into
/// `src/app/…` is found; a test copy does not count; a function that
/// became a method is still found; an array signature (`[u8; 4]`) is not
/// taken for a declaration without a body.
#[test]
fn a_function_is_found_outside_app_rs_by_name() {
    let sources = [
        file("app.rs", "impl App { fn other(&self) { modal_dialog_with(); } }"),
        file(
            "app/dialog.rs",
            "pub(crate) fn modal_dialog(ctx: &Context) {\n    modal_dialog_with(ctx); // window_header(\n}\n\
             #[cfg(test)]\nmod tests { fn modal_dialog() {} }",
        ),
    ];
    let found = unique_function(&sources, "modal_dialog");
    assert_eq!(found.path, "app/dialog.rs");
    assert_eq!(found.line, 1);
    assert!(found.body.contains("modal_dialog_with("));
    assert!(
        !found.body.contains("window_header("),
        "a comment is not a call"
    );
    let method = [file(
        "app/windows.rs",
        "impl StokesForgeApp {\n    fn import_window(&mut self, keys: [u8; 4]) -> [u8; 2] {\n        modal_dialog_with();\n    }\n}",
    )];
    let found = unique_function(&method, "import_window");
    assert_eq!(found.qualified, "StokesForgeApp::import_window");
    assert!(found.body.contains("modal_dialog_with("));
}

/// A missing function makes the guard fail: it does not leave the rule
/// silently.
#[test]
#[should_panic(expected = "found 0 times")]
fn a_missing_function_fails_the_guard() {
    unique_function(&[file("app/grid.rs", "fn other() {}")], "import_window");
}

/// Two free functions of the same name (two modules): the guard does not choose.
#[test]
#[should_panic(expected = "found 2 times")]
fn a_duplicate_function_fails_the_guard() {
    unique_function(
        &[
            file("app/a.rs", "fn import_window() {}"),
            file("app/b.rs", "fn import_window() {}"),
        ],
        "import_window",
    );
}

// ---------------------------------------------------------------------------
// No global import outside tests
// ---------------------------------------------------------------------------

/// A global import: its file, its line, its import tree without whitespace
/// (`super::*`, `super::{a,b::*}`).
#[derive(Debug, PartialEq, Eq)]
struct GlobalImport {
    path: String,
    line: usize,
    tree: String,
}

/// The `use …*` of the production code (`pub use` included).
fn global_imports(sources: &[SourceFile]) -> Vec<GlobalImport> {
    let mut found = Vec::new();
    for file in sources {
        let source = file.production();
        let mask = &source.mask;
        for i in 0..mask.len() {
            if !word_at(mask, i, "use") {
                continue;
            }
            let end = (i..mask.len())
                .find(|k| mask[*k] == ';')
                .unwrap_or(mask.len());
            let tree: String = mask[i + 3..end]
                .iter()
                .filter(|c| !c.is_whitespace())
                .collect();
            if tree.contains('*') {
                found.push(GlobalImport {
                    path: file.path.clone(),
                    line: line_of(&source.original, i),
                    tree,
                });
            }
        }
    }
    found
}

/// The deviations, one per global import; empty if everything is in order.
fn import_deviations(sources: &[SourceFile]) -> Vec<String> {
    global_imports(sources)
        .iter()
        .map(|t| {
            format!(
                "src/{}:{}: `use {};` — global import outside tests: name what \
                 you import (decision 2 of #115)",
                t.path, t.line, t.tree
            )
        })
        .collect()
}

/// Decision 2 of #115: real modules, with explicit imports. No
/// `use …::*` — `use super::*` at the top — outside `#[cfg(test)]` code, in
/// all of `src/` (not only `src/app/`): a `use super::*` in production
/// turns a module into a mere file split, which sees everything of its
/// parent without declaring anything. Absolute guard: the exemptions of the
/// `window_*.rs` files of #101 were lifted by #117.
#[test]
fn no_global_import_outside_tests() {
    let deviations = import_deviations(&sources::sources());
    assert!(
        deviations.is_empty(),
        "{} deviation(s):\n  {}",
        deviations.len(),
        deviations.join("\n  ")
    );
}

/// The witness: each form of global import, placed in a module of
/// `src/app/`, is refused.
#[test]
fn the_imports_guard_sees_every_form_of_global_import() {
    for (code, tree, line) in [
        ("use super::*;", "super::*", 1),
        ("pub(crate) use super::*;", "super::*", 1),
        ("use super::grid::*;", "super::grid::*", 1),
        ("use super::{Tab, grid::*};", "super::{Tab,grid::*}", 1),
        ("use crate::state::*;", "crate::state::*", 1),
        ("use egui::*;", "egui::*", 1),
        ("fn f() {\n    use LineStyle::*;\n}", "LineStyle::*", 2),
        // Code placed after a test module remains production code
        // (`errors.rs` alternates the two).
        (
            "mod a {\n    #[cfg(test)]\n    mod tests {\n        use super::*;\n    }\n}\nuse super::*;",
            "super::*",
            7,
        ),
    ] {
        let found = global_imports(&[file("app/import.rs", code)]);
        assert_eq!(found.len(), 1, "not seen: {code}");
        assert_eq!(found[0].path, "app/import.rs");
        assert_eq!(found[0].tree, tree);
        assert_eq!(found[0].line, line, "{code}");
    }
}

#[test]
fn the_imports_guard_lets_test_code_and_named_imports_pass() {
    for code in [
        "use super::{Tab, WindowKind};",
        "use std::ops::Mul;",
        "// use super::*;",
        "fn f() { let _ = \"use super::*;\"; }",
        "#[cfg(test)]\nmod tests {\n    use super::*;\n}",
        "#[cfg(test)]\nuse super::*;",
    ] {
        assert!(
            global_imports(&[file("app/import.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
    let mut test_files = file("app/import/tests.rs", "use super::*;");
    test_files.is_test = true;
    assert!(global_imports(&[test_files]).is_empty());
}

/// The report names each import, one deviation per import — two in the same
/// file make two deviations.
#[test]
fn the_imports_guard_reports_every_import() {
    let sources = [
        file(
            "app/window_chrome.rs",
            "use super::*;\nfn f() {}\nuse super::*;",
        ),
        file("app/grid.rs", "use crate::state::{Action, *};"),
    ];
    let deviations = import_deviations(&sources);
    assert_eq!(deviations.len(), 3, "{deviations:?}");
    assert!(
        deviations[0].starts_with("src/app/window_chrome.rs:1"),
        "{deviations:?}"
    );
    assert!(
        deviations[1].starts_with("src/app/window_chrome.rs:3"),
        "{deviations:?}"
    );
    assert!(
        deviations[2].starts_with("src/app/grid.rs:1")
            && deviations[2].contains("crate::state::{Action,*}"),
        "{deviations:?}"
    );
}

// ---------------------------------------------------------------------------
// The source reader
// ---------------------------------------------------------------------------

fn write_file(root: &std::path::Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().expect("directory")).expect("directory");
    std::fs::write(path, text).expect("write");
}

/// Reading descends into subdirectories, reads only the `.rs` files, and returns
/// sorted relative paths.
#[test]
fn reading_descends_into_subdirectories() {
    let dir = tempfile::tempdir().expect("temporary directory");
    write_file(dir.path(), "lib.rs", "mod app;");
    write_file(dir.path(), "app.rs", "mod grid;");
    write_file(dir.path(), "app/grid.rs", "");
    write_file(dir.path(), "app/grid/cell.rs", "");
    write_file(dir.path(), "app/notes.md", "");
    let paths: Vec<String> = sources::read_sources(dir.path())
        .into_iter()
        .map(|f| f.path)
        .collect();
    assert_eq!(
        paths,
        ["app.rs", "app/grid.rs", "app/grid/cell.rs", "lib.rs"]
    );
}

/// On the real repository: the subdirectories of `src/` are read (`i18n/pseudo.rs`
/// escaped `no_hardcoded_label` before #116), those of
/// `stokesforge-app-state/src/` too (prefix `app-state/`, #263), and no
/// production file is taken for test code.
#[test]
fn real_reading_sees_the_src_subdirectories() {
    let sources = sources::sources();
    for expected in [
        "app.rs",
        "lib.rs",
        "app/window_chrome.rs",
        // The state, in its neighbor crate (#263): prefix `app-state/`.
        "app-state/state.rs",
        "app-state/i18n/pseudo.rs",
        // The widget kit (#669): production code, prefix `widgets/`.
        "widgets/theme.rs",
        // The shared pieces (#670): production code, prefix `shared-pieces/`.
        "shared-pieces/theme_picker.rs",
        "shared-pieces/legend_template.rs",
        // The Graph Properties panel (#670): production code, prefix `graph-properties/`.
        "graph-properties/plot_settings.rs",
        "graph-properties/curve_settings.rs",
        // The result table, moved to the shared pieces (#672), and the Analysis
        // body panel: production code, prefix `analysis-forms/`.
        "shared-pieces/result_table.rs",
        "analysis-forms/analysis_body.rs",
        "analysis-forms/analysis_forms.rs",
        "analysis-forms/analysis_preview.rs",
        // The Import wizard and Origin chooser bodies (#671): production code,
        // prefix `import-wizard/`.
        "import-wizard/import_body.rs",
        "import-wizard/import_body/grid.rs",
        "import-wizard/origin_body.rs",
        // The worksheet grid (#700): production code, prefix `grid/`.
        "grid/grid.rs",
        "grid/send_to_graph.rs",
        "grid/pick_overlay.rs",
    ] {
        let file = sources
            .iter()
            .find(|f| f.path == expected)
            .unwrap_or_else(|| panic!("{expected} not read"));
        assert!(!file.is_test, "{expected} taken for test code");
    }
    // The test helpers (#669) are test code, never read as production.
    let helpers = sources
        .iter()
        .find(|f| f.path == "ui-testkit/lib.rs")
        .expect("ui-testkit/lib.rs not read");
    assert!(helpers.is_test, "the test helpers are test code");
}

/// A test module written in its own file (`#[cfg(test)] mod x;`,
/// with or without `#[path]`, attribute before or after) makes that whole file
/// test code, like the modules it declares in turn; the others stay
/// production.
#[test]
fn a_test_module_in_its_own_file_is_test_code() {
    let dir = tempfile::tempdir().expect("temporary directory");
    write_file(dir.path(), "lib.rs", "mod app;\n#[cfg(test)]\nmod tests;\n");
    write_file(
        dir.path(),
        "app.rs",
        "#[path = \"app_tests.rs\"]\n#[cfg(test)]\nmod t;\n#[cfg(test)] pub(crate) mod help;\nmod grid;\n",
    );
    write_file(dir.path(), "app/grid.rs", "use super::*;");
    write_file(dir.path(), "app/help.rs", "use super::*;");
    write_file(dir.path(), "app_tests.rs", "use super::*;");
    write_file(dir.path(), "tests.rs", "mod tools;\n");
    write_file(dir.path(), "tests/tools.rs", "use super::*;");
    let sources = sources::read_sources(dir.path());
    let test_files: Vec<&str> = sources
        .iter()
        .filter(|f| f.is_test)
        .map(|f| f.path.as_str())
        .collect();
    assert_eq!(
        test_files,
        ["app/help.rs", "app_tests.rs", "tests.rs", "tests/tools.rs"]
    );
    // And the imports guard sees only the production module.
    let found = global_imports(&sources);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].path, "app/grid.rs");
}

/// The production view blanks **every** `#[cfg(test)]` item — module,
/// function, `use` — and keeps the code that follows them as well as the line
/// numbers.
#[test]
fn production_blanks_every_test_item_and_keeps_the_rest() {
    let text = "fn avant() {}\n\
                 #[cfg(test)]\n\
                 mod tests {\n    fn TEST_ONE() {}\n}\n\
                 fn milieu() {}\n\
                 #[cfg(test)]\n#[test]\nfn TEST_TWO() { let _ = [0u8; 2]; }\n\
                 #[cfg(test)] use TEST_THREE;\n\
                 fn apres() {}\n";
    let production = file("app/a.rs", text).production();
    let code = production.code_as_text();
    for needle in ["fn avant", "fn milieu", "fn apres"] {
        assert!(code.contains(needle), "{needle} lost:\n{code}");
    }
    assert!(!code.contains("TEST_"), "test code remains:\n{code}");
    assert_eq!(code.lines().count(), text.lines().count());
    let line_after = code.lines().position(|l| l.contains("fn apres"));
    assert_eq!(
        line_after,
        text.lines().position(|l| l.contains("fn apres"))
    );
}

/// A `#[cfg(test)]` on a field, a `match` arm or an argument blanks only that
/// element: the production code that follows it is still read.
#[test]
fn a_cfg_test_outside_an_item_does_not_swallow_the_rest() {
    for text in [
        "pub struct S {\n    a: u8,\n    #[cfg(test)]\n    pub TEST_FIELD: u8,\n}\nfn PRODUCTION() {}\n",
        "pub struct S {\n    #[cfg(test)]\n    TEST_LAST: HashMap<u8, u8>\n}\nfn PRODUCTION() {}\n",
        "fn f(x: u8) -> u8 {\n    match x {\n        #[cfg(test)]\n        0 => TEST_ARM,\n        _ => { PRODUCTION }\n    }\n}\n",
        "fn f() -> S {\n    S {\n        #[cfg(test)]\n        hook: TEST_INIT,\n        a: PRODUCTION,\n    }\n}\n",
        "fn f() {\n    appel(\n        #[cfg(test)]\n        TEST_ARG,\n    );\n    PRODUCTION();\n}\n",
    ] {
        let code = file("app/a.rs", text).production().code_as_text();
        assert!(code.contains("PRODUCTION"), "production swallowed:\n{code}");
        assert!(!code.contains("TEST_"), "test code remains:\n{code}");
    }
}

/// A `#![cfg(test)]` at the top of a file makes it entirely test code, and the
/// modules it declares with it; a `#[path]` that leaves `src/` designates no
/// source read.
#[test]
fn an_inner_attribute_and_a_path_outside_src_are_understood() {
    let dir = tempfile::tempdir().expect("temporary directory");
    write_file(
        dir.path(),
        "lib.rs",
        "mod tools;\nmod trials;\n#[cfg(test)]\n#[path = \"../tools.rs\"]\nmod h;\n",
    );
    write_file(dir.path(), "tools.rs", "use super::*;");
    write_file(
        dir.path(),
        "trials.rs",
        "//! Trials.\n#![allow(dead_code)]\n#![cfg(test)]\nuse super::*;\nmod help;\n",
    );
    write_file(dir.path(), "trials/help.rs", "use super::*;");
    let sources = sources::read_sources(dir.path());
    let test_files: Vec<&str> = sources
        .iter()
        .filter(|f| f.is_test)
        .map(|f| f.path.as_str())
        .collect();
    assert_eq!(test_files, ["trials.rs", "trials/help.rs"]);
    let found = global_imports(&sources);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].path, "tools.rs");
}

// ---------------------------------------------------------------------------
// No raw separator in a menu (#155)
// ---------------------------------------------------------------------------

/// The code ranges that paint a menu: the body of every function whose name
/// contains "menu", and the arguments of `context_menu(`, `menu_button(` and
/// `SubMenuButton…::ui(`.
fn menu_zones(mask: &[char]) -> Vec<(usize, usize)> {
    let mut zones = Vec::new();
    for (position, name) in functions(mask) {
        if short_name(&name).contains("menu") {
            zones.extend(body(mask, position));
        }
    }
    for pattern in ["context_menu(", "menu_button(", "SubMenuButton"] {
        for i in 0..mask.len() {
            if starts_with_at(mask, i, pattern) {
                let opening = (i..mask.len()).find(|k| mask[*k] == '(');
                if let Some((opening, closing)) = opening.and_then(|o| Some((o, closing(mask, o)?)))
                {
                    zones.push((opening, closing));
                }
            }
        }
    }
    zones
}

/// The `.separator()` placed by hand in a menu, `path:line`. The sections
/// building block (`section_separator`, `menu_sections.rs`) is the only one to
/// place any: its name does not contain "menu", and its tests are test code.
fn raw_separators_in_menu(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        let source = file.production();
        let zones = menu_zones(&source.mask);
        for i in 0..source.mask.len() {
            if starts_with_at(&source.mask, i, ".separator()")
                && zones.iter().any(|(start, end)| *start < i && i < *end)
            {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

/// Rule of `docs/menus.md`: the rules of a menu are placed **only** through
/// `MenuSections::section`, which puts them only between two present sections.
/// A hand-written `ui.separator()` leaves an orphan rule as soon as a section
/// disappears. No exemption.
#[test]
fn no_raw_separator_in_a_menu() {
    let sources = sources::sources();
    let offenders = raw_separators_in_menu(&sources);
    assert!(
        offenders.is_empty(),
        "a menu places a separator by hand: go through `MenuSections::section` \
         (`menu_sections.rs`, `docs/menus.md`): {offenders:?}"
    );
    // The building block exists, and it is what draws the rule.
    let building_block = unique_function(&sources, "section_separator");
    assert!(building_block.body.contains("Separator"));
}

/// The witness: a hand-written rule is seen in a "menu" function, in a
/// right-click closure and in a submenu; a rule outside any menu, a comment and
/// a text do not count.
#[test]
fn the_separators_guard_sees_a_hand_written_rule_in_a_menu() {
    for code in [
        "fn file_menu(ui: &mut Ui) { ui.separator(); }",
        "impl App { fn edit_menu(&self, ui: &mut Ui) { ui.separator(); } }",
        "fn f(r: Response) { r.context_menu(|ui| { ui.button(a); ui.separator(); }); }",
        "fn f(ui: &mut Ui) { ui.menu_button(t, |ui| { ui.separator(); }); }",
    ] {
        assert_eq!(
            raw_separators_in_menu(&[file("app/m.rs", code)]).len(),
            1,
            "not seen: {code}"
        );
    }
    for code in [
        "fn bar(ui: &mut Ui) { ui.separator(); }",
        "fn section_separator(ui: &mut Ui) { ui.add(Separator::default()); }",
        "fn f_menu(ui: &mut Ui) { // ui.separator();\n let _ = \"ui.separator()\"; }",
        "fn f_menu() {}\n#[cfg(test)]\nmod tests { fn g_menu(ui: &mut Ui) { ui.separator(); } }",
    ] {
        assert!(
            raw_separators_in_menu(&[file("app/m.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
}

// ---------------------------------------------------------------------------
// Menus go through the helper (#764)
// ---------------------------------------------------------------------------

/// The menus built by hand, `path:line`: a raw egui menu keeps the gaps
/// between its entries and closes on a click that hit none. The helper itself
/// (`widgets/menu_sections.rs`) is the only one to build them. A
/// `MenuBar::new()` is accepted only with `.config(menu_config())` before its
/// `.ui(`. An egui button in a menu highlights its whole click zone: the entry
/// is a `MenuEntry`.
///
/// A raw button counts in the menu zones ([`menu_zones`]) and in every function
/// that calls `ui.close()`: only the entry of a menu closes one.
fn menus_built_by_hand(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        if file.path == "widgets/menu_sections.rs" {
            continue;
        }
        let source = file.production();
        let zones: Vec<(usize, usize)> = if file.path == IMPORT_TEMPLATE_MENU {
            Vec::new()
        } else {
            let mut zones = menu_zones(&source.mask);
            zones.extend(
                functions(&source.mask)
                    .into_iter()
                    .filter_map(|(position, _)| body(&source.mask, position))
                    .filter(|(start, end)| {
                        (*start..*end).any(|i| starts_with_at(&source.mask, i, "ui.close()"))
                    }),
            );
            zones
        };
        for i in 0..source.mask.len() {
            let raw_button = starts_with_at(&source.mask, i, ".button(")
                || (starts_with_at(&source.mask, i, "Button::new(")
                    // Not `MenuButton::new(`, seen below.
                    && (i == 0 || !source.mask[i - 1].is_alphanumeric()));
            let raw_entry = raw_button && zones.iter().any(|(start, end)| *start < i && i < *end);
            let matched = [
                ".menu_button(",
                ".context_menu(",
                "Response::context_menu(",
                "Popup::context_menu(",
                "Popup::menu(",
                "MenuConfig::new(",
                "MenuConfig::default(",
                // Also `SubMenuButton::`.
                "MenuButton::",
            ]
            .iter()
            .any(|pattern| starts_with_at(&source.mask, i, pattern));
            if raw_entry || matched || unconfigured_menu_bar(&source.mask, i) {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

/// The template drop-down of the import window, whose menus are not on the
/// helper yet (#770).
const IMPORT_TEMPLATE_MENU: &str = "import-wizard/import_body/grid/screen.rs";

/// Is there at `i` a menu bar built without the configuration of the helper?
fn unconfigured_menu_bar(mask: &[char], i: usize) -> bool {
    if !starts_with_at(mask, i, "MenuBar::new()") {
        return false;
    }
    let end = (i..mask.len())
        .find(|k| mask[*k] == ';' || starts_with_at(mask, *k, ".ui("))
        .unwrap_or(mask.len());
    let chain: String = mask[i..end].iter().filter(|c| !c.is_whitespace()).collect();
    !chain.contains(".config(menu_config())")
}

/// Rule of `docs/menus.md` § Rules: right-click menus go through
/// `menu_sections::context_menu`, submenus and menu buttons through
/// `menu_button`, entries through `MenuEntry`, the menu bar through
/// `menu_config`. One exemption, [`IMPORT_TEMPLATE_MENU`], for its buttons.
#[test]
fn menus_go_through_the_helper() {
    let sources = sources::sources();
    let offenders = menus_built_by_hand(&sources);
    assert!(
        offenders.is_empty(),
        "a menu is built by hand: go through `menu_sections.rs` (`context_menu`, \
         `menu_button`, `MenuEntry`, `menu_config`; `docs/menus.md`): {offenders:?}"
    );
    unique_function(&sources, "style_of_a_menu");
}

/// The witness: each form is seen; the helper call, a comment, a text and test
/// code are not.
#[test]
fn the_menu_helper_guard_sees_a_menu_built_by_hand() {
    for code in [
        "fn f(r: Response) { r.context_menu(|ui| {}); }",
        "fn f(r: Response) { egui::Popup::context_menu(&r).show(c); }",
        "fn f(r: Response) { egui::Popup::menu(&r).show(c); }",
        "fn f() { let c = MenuConfig::new(); }",
        "fn f() { let c = MenuConfig::default(); }",
        "fn f(r: Response) { egui::Response::context_menu(&r, c); }",
        "fn f(ui: &mut Ui) { egui::containers::menu::MenuButton::new(t).ui(ui, c); }",
        "fn f(ui: &mut Ui) { SubMenuButton::new(t).ui(ui, c); }",
        "fn f(ui: &mut Ui) { ui.menu_button(t, c); }",
        "fn f_menu(ui: &mut Ui) { if ui.button(t).clicked() {} }",
        "fn f_section(ui: &mut Ui) { if ui.button(t).clicked() { ui.close(); } }",
        "fn f(r: Response) { context_menu(&r, |ui| { ui.add(egui::Button::new(t)); }); }",
        "fn f(ui: &mut Ui) { egui::MenuBar::new().ui(ui, |ui| {}); }",
        "fn f(ui: &mut Ui) { MenuBar::new().style(s).ui(ui, c); let x = menu_config(); }",
    ] {
        assert_eq!(
            menus_built_by_hand(&[file("app/m.rs", code)]).len(),
            1,
            "not seen: {code}"
        );
    }
    for code in [
        "fn f(r: Response) { context_menu(&r, |ui| {}); menu_sections::context_menu(&r, c); }",
        "fn f() { // r.context_menu(c)\n let _ = \"Popup::menu(\"; }",
        "fn f(ui: &mut Ui) { egui::MenuBar::new()\n .config(menu_config())\n .ui(ui, c); }",
        "fn f(ui: &mut Ui) { menu_button(ui, t, |ui| { ui.add(MenuEntry::new(t)); }); ui.button(t); }",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g(r: Response) { r.context_menu(|ui| {}); } }",
    ] {
        assert!(
            menus_built_by_hand(&[file("app/m.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
}

// ---------------------------------------------------------------------------
// Selected button background: reserved for exclusive choices (#169)
// ---------------------------------------------------------------------------

/// The ranges where an egui selectable button is in its place: the menus
/// ([`menu_zones`]), the content of a combo box (arguments of
/// `.show_ui(`) and the body of a popup window function (name that
/// contains "popup" or "picker": the color picker).
fn choice_zones(mask: &[char]) -> Vec<(usize, usize)> {
    let mut zones = menu_zones(mask);
    for (position, name) in functions(mask) {
        let name = short_name(&name);
        if name.contains("popup") || name.contains("picker") {
            zones.extend(body(mask, position));
        }
    }
    for i in 0..mask.len() {
        if starts_with_at(mask, i, ".show_ui(") {
            let opening = i + ".show_ui".len();
            if let Some(end) = closing(mask, opening) {
                zones.push((opening, end));
            }
        }
    }
    zones
}

/// The selectable buttons (`selectable_label(`, `selectable_value(`,
/// `Button::selectable(`) placed outside a menu, a combo box or the color
/// picker, `path:line`.
fn selectable_buttons_outside_choice(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        let source = file.production();
        let zones = choice_zones(&source.mask);
        for i in 0..source.mask.len() {
            let matched = [
                ".selectable_label(",
                ".selectable_value(",
                "Button::selectable(",
            ]
            .iter()
            .any(|pattern| starts_with_at(&source.mask, i, pattern));
            if matched && !zones.iter().any(|(start, end)| *start < i && i < *end) {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

/// Rule #169 (`docs/application/windows-and-panels.md`, § Tabs, lists and
/// selection): the
/// rounded green background of an egui selected button marks only an
/// **exclusive choice** in a menu, a combo box or the color picker.
/// A list or tree entry is a list row (`list_row`,
/// `ListRowBackground`); a set of tabs, the `tab_strip` band. No
/// exemption.
#[test]
fn no_selectable_button_outside_a_menu() {
    let sources = sources::sources();
    let offenders = selectable_buttons_outside_choice(&sources);
    assert!(
        offenders.is_empty(),
        "selectable button outside a menu or a combo box: a list \
         goes through `list_row` (`list_row.rs`), a set of tabs through `tab_strip`: \
         {offenders:?}"
    );
    // The building blocks exist.
    unique_function(&sources, "list_row");
    assert!(unique_function(&sources, "list_row_sensed")
        .body
        .contains("allocate_exact_size"));
    unique_function(&sources, "tab_strip_with");
}

/// The witness: a row of selectable buttons (hand-made tabs)
/// and a list of `selectable_label` are seen; a choice in a combo box, a menu
/// or the color picker passes.
#[test]
fn the_selectable_buttons_guard_sees_a_hand_written_row() {
    for code in [
        "fn page(ui: &mut Ui) { ui.horizontal(|ui| { for a in axes { ui.selectable_label(a == b, t); } }); }",
        "fn list(ui: &mut Ui) { ui.selectable_value(&mut x, 1, t); }",
        "fn row(ui: &mut Ui) { ui.add(egui::Button::selectable(s, t)); }",
    ] {
        assert_eq!(
            selectable_buttons_outside_choice(&[file("app/p.rs", code)]).len(),
            1,
            "not seen: {code}"
        );
    }
    for code in [
        "fn f(ui: &mut Ui) { ComboBox::new(a, b).show_ui(ui, |ui| { ui.selectable_value(&mut x, 1, t); }); }",
        "fn type_menu(ui: &mut Ui) { ui.selectable_label(a, t); }",
        "fn f(r: Response) { r.context_menu(|ui| { ui.selectable_label(a, t); }); }",
        "fn picker_contents(ui: &mut Ui) { ui.selectable_value(&mut s, A, t); }",
        "fn f(ui: &mut Ui) { // ui.selectable_label(a, t)\n let _ = \".selectable_label(\"; }",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g(ui: &mut Ui) { ui.selectable_label(a, t); } }",
    ] {
        assert!(
            selectable_buttons_outside_choice(&[file("app/p.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
}

// ---------------------------------------------------------------------------
// Colors: only through `theme.rs` (#169)
// ---------------------------------------------------------------------------

/// The `Color32` constants that carry no palette choice: white, black,
/// transparent and egui's "no color" witness.
const NEUTRAL_COLORS: [&str; 4] = ["WHITE", "BLACK", "TRANSPARENT", "PLACEHOLDER"];

/// The files that make colors for a living: the palette
/// (`theme.rs`) and the color picker, which paints the colors chosen
/// by the user (gradient, wheel, opacity checkerboard).
const COLOR_FACTORIES: [&str; 2] = ["widgets/theme.rs", "widgets/color_picker.rs"];

/// The colors hardcoded outside the palette, `path:line`:
/// `Color32::from_…(` and every named `Color32` constant other than
/// [`NEUTRAL_COLORS`].
fn hardcoded_colors(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        if COLOR_FACTORIES.contains(&file.path.as_str()) {
            continue;
        }
        let source = file.production();
        for i in 0..source.mask.len() {
            if !word_at(&source.mask, i, "Color32")
                || !starts_with_at(&source.mask, i + "Color32".len(), "::")
            {
                continue;
            }
            let name = ident_at(&source.mask, i + "Color32::".len());
            let constant = !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
            if name.starts_with("from_") || (constant && !NEUTRAL_COLORS.contains(&name.as_str())) {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

/// Rule #169: a state or chrome color (accent, hover, rule,
/// error, drop…) comes from a `theme.rs` function or from the `Visuals` that
/// `theme::install` sets (`error_fg_color`, `warn_fg_color`,
/// `selection`…), never from a tint written in a surface: changing the
/// palette is then done in one place. No exemption outside the two
/// factories of [`COLOR_FACTORIES`].
#[test]
fn no_hardcoded_color_outside_the_theme() {
    let offenders = hardcoded_colors(&sources::sources());
    assert!(
        offenders.is_empty(),
        "color hardcoded outside theme.rs: add a palette function \
         in `theme.rs` or read the `Visuals`: {offenders:?}"
    );
}

/// The witness: a `from_rgb`, `from_gray` or named tint is seen, in
/// all its forms; the neutrals, a comment, test code and the
/// two factories pass.
#[test]
fn the_colors_guard_sees_a_hardcoded_tint() {
    for code in [
        "fn f() -> Color32 { egui::Color32::from_rgb(1, 2, 3) }",
        "fn f() -> Color32 { Color32::from_gray(0xEC) }",
        "fn f() -> Color32 { Color32::from_rgba_unmultiplied(1, 2, 3, 4) }",
        "fn f(ui: &Ui) { ui.colored_label(egui::Color32::RED, t); }",
        "fn f() -> Color32 { Color32::LIGHT_BLUE }",
    ] {
        assert_eq!(
            hardcoded_colors(&[file("app/c.rs", code)]).len(),
            1,
            "not seen: {code}"
        );
    }
    for code in [
        "fn f() -> Color32 { Color32::WHITE }",
        "fn f(c: Color32) -> bool { c == egui::Color32::PLACEHOLDER }",
        "fn f() -> Color32 { theme::accent() } // Color32::from_rgb(1, 2, 3)",
        "fn f() -> MyColor32 { MyColor32::from_rgb(1, 2, 3) }",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g() { Color32::from_rgb(1, 2, 3); } }",
    ] {
        assert!(
            hardcoded_colors(&[file("app/c.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
    for path in COLOR_FACTORIES {
        assert!(
            hardcoded_colors(&[file(path, "fn f() { Color32::from_rgb(1, 2, 3); }")]).is_empty()
        );
    }
}

// ---------------------------------------------------------------------------
// Section titles: without a redundant separator (#169)
// ---------------------------------------------------------------------------

/// The `.separator()` directly followed by a section title
/// (`section_title(` or a label in `theme::bold`), `path:line`.
fn separators_before_title(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        let source = file.production();
        let mask = &source.mask;
        for i in 0..mask.len() {
            if !starts_with_at(mask, i, ".separator();") {
                continue;
            }
            let mut k = i + ".separator();".len();
            while k < mask.len() && mask[k].is_whitespace() {
                k += 1;
            }
            // The possible path (`stokesforge_widgets::theme::`, `theme::`) before the name.
            let mut name_start = k;
            while name_start < mask.len() && (is_ident(mask[name_start]) || mask[name_start] == ':')
            {
                name_start += 1;
            }
            let call: String = mask[k..name_start].iter().collect();
            let title = short_name(&call) == "section_title"
                || ["section_heading(", "table_header(", "bold("]
                    .iter()
                    .any(|level| {
                        starts_with_at(mask, k, "ui.label(")
                            && ["stokesforge_widgets::theme::", "theme::", ""]
                                .iter()
                                .any(|path| {
                                    starts_with_at(
                                        mask,
                                        k + "ui.label(".len(),
                                        &format!("{path}{level}"),
                                    )
                                })
                    });
            if title {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

/// Rule #169: a form section title goes through
/// `theme::section_title` (space + bold) and separates its groups alone; a
/// rule right before it doubles the separation and makes the page heavier
/// than the mockup. No exemption.
#[test]
fn no_separator_before_a_section_title() {
    let sources = sources::sources();
    let offenders = separators_before_title(&sources);
    assert!(
        offenders.is_empty(),
        "separator right before a section title: the title is enough \
         (`theme::section_title`): {offenders:?}"
    );
    assert!(unique_function(&sources, "section_title")
        .body
        .contains("section_heading("));
}

/// The witness: a rule followed by a title, in all its forms, is seen;
/// a rule followed by something else or a lone title pass.
#[test]
fn the_titles_guard_sees_a_rule_before_a_title() {
    for code in [
        "fn f(ui: &mut Ui) { ui.separator();\n    section_title(ui, t); }",
        "fn f(ui: &mut Ui) { ui.separator(); stokesforge_widgets::theme::section_title(ui, t); }",
        "fn f(ui: &mut Ui) { ui.separator(); ui.label(stokesforge_widgets::theme::bold(t)); }",
        "fn f(ui: &mut Ui) { ui.separator(); ui.label(theme::bold(t)); }",
        "fn f(ui: &mut Ui) { ui.separator(); ui.label(theme::section_heading(t)); }",
        "fn f(ui: &mut Ui) { ui.separator(); ui.label(stokesforge_widgets::theme::table_header(t)); }",
    ] {
        assert_eq!(
            separators_before_title(&[file("app/s.rs", code)]).len(),
            1,
            "not seen: {code}"
        );
    }
    for code in [
        "fn f(ui: &mut Ui) { section_title(ui, t); }",
        "fn f(ui: &mut Ui) { ui.separator(); ui.label(t); }",
        "fn f(ui: &mut Ui) { ui.separator(); // section_title(ui, t)\n ui.checkbox(a, b); }",
    ] {
        assert!(
            separators_before_title(&[file("app/s.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
}

// ---------------------------------------------------------------------------
// Three text levels: no hand-written bold in small text (#170)
// ---------------------------------------------------------------------------

/// The `bold(…)` whose method chain contains `.small()`, outside
/// `theme.rs` (which defines the levels), `path:line`.
fn bold_in_small_text(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        if file.path == "widgets/theme.rs" {
            continue;
        }
        let source = file.production();
        let mask = &source.mask;
        for i in 0..mask.len() {
            if !word_at(mask, i, "bold") || mask.get(i + 4) != Some(&'(') {
                continue;
            }
            let Some(mut k) = closing(mask, i + 4) else {
                continue;
            };
            k += 1;
            // The `.method(…)` chain that follows the call.
            loop {
                while k < mask.len() && mask[k].is_whitespace() {
                    k += 1;
                }
                if mask.get(k) != Some(&'.') {
                    break;
                }
                k += 1;
                while k < mask.len() && mask[k].is_whitespace() {
                    k += 1;
                }
                let name = ident_at(mask, k);
                if name.is_empty() {
                    break;
                }
                if name == "small" {
                    found.push(format!(
                        "src/{}:{}",
                        file.path,
                        line_of(&source.original, i)
                    ));
                    break;
                }
                k += name.chars().count();
                if mask.get(k) != Some(&'(') {
                    break;
                }
                match closing(mask, k) {
                    Some(end) => k = end + 1,
                    None => break,
                }
            }
        }
    }
    found
}

/// Rule #170 (point 10): a bold in small text is the "table header" level
/// (`theme::table_header`), never a `bold(…).small()` written in
/// place. No exemption.
#[test]
fn no_small_bold_outside_the_theme() {
    let offenders = bold_in_small_text(&sources::sources());
    assert!(
        offenders.is_empty(),
        "`bold(…).small()` outside theme.rs — use theme::table_header          (table header) or theme::section_heading (title): {offenders:?}"
    );
}

/// The witness: `bold(…).small()`, alone or followed by other methods, is seen;
/// bold alone, small text alone, `theme.rs` and test code pass.
#[test]
fn the_small_bold_guard_sees_a_bold_small() {
    for code in [
        "fn f(ui: &mut Ui) { ui.label(stokesforge_widgets::theme::bold(t).small()); }",
        "fn f(ui: &mut Ui) { ui.label(theme::bold(t).color(c).small()); }",
        "fn f(ui: &mut Ui) { ui.label(bold(format!(\"{}\", (a))).small()); }",
    ] {
        assert_eq!(
            bold_in_small_text(&[file("app/g.rs", code)]).len(),
            1,
            "not seen: {code}"
        );
    }
    for code in [
        "fn f(ui: &mut Ui) { ui.label(theme::bold(t)); }",
        "fn f(ui: &mut Ui) { ui.label(RichText::new(t).small()); }",
        "fn f(ui: &mut Ui) { ui.label(theme::bold(t).color(c)); ui.label(x.small()); }",
        "fn f() {}
#[cfg(test)]
mod tests { fn g() { bold(t).small(); } }",
        "fn f(ui: &mut Ui) { ui.label(my_bold(t).small()); }",
    ] {
        assert!(
            bold_in_small_text(&[file("app/g.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
    assert!(bold_in_small_text(&[file(
        "widgets/theme.rs",
        "fn table_header(t: &str) -> RichText { bold(t).small() }"
    )])
    .is_empty());
}

// ---------------------------------------------------------------------------
// No `DragValue` nor `Slider`: the "number" building block (#220)
// ---------------------------------------------------------------------------

/// The only file allowed to name the egui `Slider` (#617, exception to S-N12).
const SLIDER_BLOCK: &str = "widgets/slider_field.rs";

/// The egui numeric fields (`DragValue`, `Slider`) written in the production
/// code, `path:line`. The building block (`number_field.rs`) is itself a text
/// field. The one exemption: the `Slider` of `slider_field.rs` (#617), the
/// slider of the extensions, always drawn beside a `number_field`.
fn egui_numeric_fields(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        let source = file.production();
        let slider_allowed = file.path == SLIDER_BLOCK;
        for i in 0..source.mask.len() {
            if word_at(&source.mask, i, "DragValue")
                || (!slider_allowed && word_at(&source.mask, i, "Slider"))
            {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

/// Rule #220 (`docs/interface-standard.md`, § Numeric fields): a number
/// is typed through `number_field::number_field`, with its quantity from
/// `quantities.rs`; bounds, step and decimals are not written in place.
#[test]
fn no_numeric_field_outside_the_building_block() {
    let sources = sources::sources();
    let offenders = egui_numeric_fields(&sources);
    assert!(
        offenders.is_empty(),
        "egui `DragValue`/`Slider`: use `number_field::number_field` and a quantity of \
         `quantities.rs`: {offenders:?}"
    );
    // The building block exists.
    assert!(unique_function(&sources, "number_field_core")
        .body
        .contains("edit_text"));
    // The slider of the extensions is never alone: its number field is beside it.
    assert!(unique_function(&sources, "slider_field")
        .body
        .contains("number_events("));
    assert!(unique_function(&sources, "number_events")
        .body
        .contains("number_field("));
}

/// The witness of the exemption (#617): a `Slider` outside `slider_field.rs`
/// is seen, in any form; the same code inside the block passes, a
/// `DragValue` does not, in the block or outside.
#[test]
fn the_slider_guard_sees_a_slider_outside_the_block() {
    let slider = "fn f(ui: &mut Ui) { ui.add(egui::Slider::new(&mut x, 0.0..=1.0)); }";
    assert_eq!(egui_numeric_fields(&[file("app/n.rs", slider)]).len(), 1);
    assert_eq!(
        egui_numeric_fields(&[file("app/extension_panel.rs", slider)]).len(),
        1,
        "the panel draws through the block, never a slider of its own"
    );
    assert!(
        egui_numeric_fields(&[file(SLIDER_BLOCK, slider)]).is_empty(),
        "the block is the exemption"
    );
    let drag = "fn f(ui: &mut Ui) { ui.add(egui::DragValue::new(&mut x)); }";
    assert_eq!(egui_numeric_fields(&[file(SLIDER_BLOCK, drag)]).len(), 1);
}

/// #554: the three font lists (Format bar, General and Legend of Graph
/// Properties) are the one typed field of `font_list.rs`; no `ComboBox` and no
/// `font_options` copy of the families stays behind, and the group titles live
/// only in the block.
#[test]
fn every_font_list_goes_through_the_font_field_block() {
    let sources = sources::sources();
    assert!(unique_function(&sources, "text_format_contents")
        .body
        .contains("page.font_field("));
    assert!(unique_function(&sources, "font_row")
        .body
        .contains("font_list::font_field("));
    for caller in ["global_text_rows", "legend_font_section", "layout_section"] {
        assert!(
            unique_function(&sources, caller).body.contains("font_row("),
            "{caller} places the font through `font_row`"
        );
    }
    assert!(
        functions_named(&sources, "font_options").is_empty(),
        "`font_options` cloned every family every frame: the block reads them itself"
    );
    for file in &sources {
        if file.path == "widgets/font_list.rs" {
            continue;
        }
        let production = file.production().code_as_text();
        assert!(
            !production.contains("format-font-embedded")
                && !production.contains("format-font-system"),
            "{}: the group titles of the font list belong to `font_list.rs`",
            file.path
        );
        assert!(
            !production.contains("stokesforge_format_font\")")
                && !production.contains("stokesforge_render_egui::available_families"),
            "{}: a font list is drawn by `font_list::font_field`",
            file.path
        );
    }
}

/// The witness: a `DragValue` or a `Slider`, in any form, is seen; a
/// comment, a string, a name that contains them and test code pass.
#[test]
fn the_numeric_fields_guard_sees_a_drag_value() {
    for code in [
        "fn f(ui: &mut Ui) { ui.add(egui::DragValue::new(&mut x)); }",
        "fn f(ui: &mut Ui) { ui.add(DragValue::new(&mut x).range(0..=9)); }",
        "fn f(ui: &mut Ui) { ui.add(egui::Slider::new(&mut x, 0.0..=1.0)); }",
    ] {
        assert_eq!(
            egui_numeric_fields(&[file("app/n.rs", code)]).len(),
            1,
            "not seen: {code}"
        );
    }
    for code in [
        "fn f() {} // egui::DragValue::new(&mut x)",
        "fn f() -> &'static str { \"DragValue\" }",
        "fn f(x: MySlider) {}",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g(ui: &mut Ui) { ui.add(DragValue::new(&mut x)); } }",
    ] {
        assert!(
            egui_numeric_fields(&[file("app/n.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
}

// ---------------------------------------------------------------------------
// No bare tooltip on a form field (#225, S-M2)
// ---------------------------------------------------------------------------

/// The constructions that designate a form field in the chain of a
/// tooltip: checkbox, radio button, text field, number field, and the
/// translated label of a field (`label(tr!(…))`).
const FIELDS: [&str; 6] = [
    ".checkbox(",
    ".radio_value(",
    "text_edit_singleline",
    "TextEdit::",
    "number_field",
    ".label(tr!(",
];

/// The start of the statement that contains `position`: after the last
/// top-level `;`, `{` or `}` before it.
fn statement_start(mask: &[char], position: usize) -> usize {
    let mut depth = 0usize;
    for k in (0..position).rev() {
        match mask[k] {
            ')' | ']' => depth += 1,
            '(' | '[' => {
                if depth == 0 {
                    return k + 1;
                }
                depth -= 1;
            }
            ';' | '{' | '}' if depth == 0 => return k + 1,
            _ => {}
        }
    }
    0
}

/// The tooltips (`on_hover_text`, `on_hover_ui`) placed on a form field
/// outside a menu, `path:line`. A tooltip on a button, an icon, a tab
/// or a menu is still allowed (S-M1); the reminder of a field goes through the
/// "?" icon (`hover_help`).
fn tooltips_on_field(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        let source = file.production();
        let mut zones = menu_zones(&source.mask);
        // The content of a menu painted by a shared function (`…_contents`,
        // `docs/menus.md`) is a menu.
        for (position, name) in functions(&source.mask) {
            if short_name(&name).ends_with("_contents") {
                zones.extend(body(&source.mask, position));
            }
        }
        for i in 0..source.mask.len() {
            if !(starts_with_at(&source.mask, i, ".on_hover_text(")
                || starts_with_at(&source.mask, i, ".on_hover_ui("))
                || zones.iter().any(|(start, end)| *start < i && i < *end)
            {
                continue;
            }
            let start = statement_start(&source.mask, i);
            let chain: String = source.mask[start..i].iter().collect();
            if FIELDS.iter().any(|field| chain.contains(field)) {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

/// Rule #225 (`docs/interface-standard.md`, § Messages and help, S-M2): a
/// form field never has a bare tooltip; its reminder is the "?" icon
/// (`hover_help.rs`), its effect or scope a plain text.
#[test]
fn no_bare_tooltip_on_a_form_field() {
    let sources = sources::sources();
    let offenders = tooltips_on_field(&sources);
    assert!(
        offenders.is_empty(),
        "bare tooltip on a form field: place the \"?\" icon (`hover_help`, \
         `help_beside`) or a plain text: {offenders:?}"
    );
    unique_function(&sources, "hover_help");
}

/// The witness: a tooltip on a checkbox, a radio, a text field, a number
/// field or a field label is seen; a tooltip on a button, an icon or a
/// menu, a comment and test code pass.
#[test]
fn the_tooltips_guard_sees_a_tooltip_on_a_field() {
    for code in [
        "fn f(ui: &mut Ui) { ui.checkbox(&mut a, t).on_hover_text(h); }",
        "fn f(ui: &mut Ui) { ui.radio_value(&mut a, 1, t)\n.on_hover_text(h); }",
        "fn f(ui: &mut Ui) { ui.add(TextEdit::singleline(&mut s)).on_hover_text(h); }",
        "fn f(ui: &mut Ui) { ui.text_edit_singleline(&mut s).on_hover_ui(|ui| {}); }",
        "fn f(ui: &mut Ui) { number_field(ui, &mut x).response.on_hover_text(h); }",
        "fn f(ui: &mut Ui) { ui.label(tr!(\"key\")).on_hover_text(h); }",
        "fn f(ui: &mut Ui) { if ui.checkbox(&mut a, t).on_hover_text(h).clicked() {} }",
    ] {
        assert_eq!(
            tooltips_on_field(&[file("app/b.rs", code)]).len(),
            1,
            "not seen: {code}"
        );
    }
    for code in [
        "fn f(ui: &mut Ui) { ui.button(t).on_hover_text(h); }",
        "fn f(ui: &mut Ui) { ui.checkbox(&mut a, t); ui.button(t).on_hover_text(h); }",
        "fn f(ui: &mut Ui) { ui.add(icon_image(i)).on_hover_text(h); }",
        "fn f(ui: &mut Ui) { ui.label(shown).on_hover_text(exact); }",
        "fn view_menu(ui: &mut Ui) { ui.checkbox(&mut a, t).on_hover_text(h); }",
        "fn settings_contents(ui: &mut Ui) { ui.checkbox(&mut a, t).on_hover_text(h); }",
        "fn f(ui: &mut Ui) { // ui.checkbox(a, t).on_hover_text(h)\n }",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g(ui: &mut Ui) { ui.checkbox(a, t).on_hover_text(h); } }",
    ] {
        assert!(
            tooltips_on_field(&[file("app/b.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
}

/// The `.add_enabled(…)` calls whose method chain does not carry
/// `.on_disabled_hover_text(…)`, `path:line` (#226, S-G1/S-G2). An
/// `add_enabled_ui`, which disables a group, is not read: the reason is placed
/// on the element, never on the group.
fn disabled_without_reason(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        let source = file.production();
        let mask = &source.mask;
        for i in 1..mask.len() {
            if mask[i - 1] != '.' || !starts_with_at(mask, i, "add_enabled(") {
                continue;
            }
            let Some(mut j) = closing(mask, i + "add_enabled".len()).map(|k| k + 1) else {
                continue;
            };
            let mut reason = false;
            loop {
                while mask.get(j).is_some_and(|c| c.is_whitespace()) {
                    j += 1;
                }
                if mask.get(j) != Some(&'.') {
                    break;
                }
                let name = ident_at(mask, j + 1);
                j += 1 + name.chars().count();
                if name == "on_disabled_hover_text" {
                    reason = true;
                }
                if mask.get(j) == Some(&'(') {
                    match closing(mask, j) {
                        Some(k) => j = k + 1,
                        None => break,
                    }
                }
            }
            if !reason {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

/// Rule #226 (`docs/interface-standard.md`, § Disabled, S-G1/S-G2): an element
/// disabled through `add_enabled` says why and what to do, in the
/// `.on_disabled_hover_text` tooltip of the element itself.
#[test]
fn no_disabled_element_without_its_reason() {
    let offenders = disabled_without_reason(&sources::sources());
    assert!(
        offenders.is_empty(),
        "`add_enabled` without `.on_disabled_hover_text(tr!(…))`: say why the element is \
         disabled and what to do (`disabled-*` keys): {offenders:?}"
    );
}

/// The witness: an `add_enabled` without a reason, in any form, is seen; with
/// its reason (placed anywhere in the chain), an `add_enabled_ui`, a
/// comment and test code pass.
#[test]
fn the_disabling_guard_sees_an_add_enabled_without_reason() {
    for code in [
        "fn f(ui: &mut Ui) { ui.add_enabled(ok, Button::new(t)); }",
        "fn f(ui: &mut Ui) { if ui.add_enabled(ok, Button::new(t)).clicked() {} }",
        "fn f(ui: &mut Ui) { ui\n.add_enabled(ok, Button::new(t))\n.on_hover_text(h)\n.clicked(); }",
    ] {
        assert_eq!(
            disabled_without_reason(&[file("app/g.rs", code)]).len(),
            1,
            "not seen: {code}"
        );
    }
    for code in [
        "fn f(ui: &mut Ui) { ui.add_enabled(ok, Button::new(t)).on_disabled_hover_text(r); }",
        "fn f(ui: &mut Ui) { if ui.add_enabled(ok, b).on_hover_text(h).on_disabled_hover_text(tr!(\"k\")).clicked() {} }",
        "fn f(ui: &mut Ui) { ui.add_enabled_ui(ok, |ui| { ui.label(t); }); }",
        "fn f(ui: &mut Ui) { // ui.add_enabled(ok, b);\n }",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g(ui: &mut Ui) { ui.add_enabled(ok, b); } }",
    ] {
        assert!(
            disabled_without_reason(&[file("app/g.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
}

// ---------------------------------------------------------------------------
// No literal `add_space` outside `theme.rs` (#227, S-L4)
// ---------------------------------------------------------------------------

/// The `add_space(<number>)` of the production code outside `theme.rs`,
/// `path:line`. A computed gap (`add_space(indent)`, a difference of
/// widths) passes: only a number written in place is an invented
/// spacing.
fn literal_add_space(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        if file.path == "widgets/theme.rs" {
            continue;
        }
        let source = file.production();
        for i in 0..source.mask.len() {
            if !starts_with_at(&source.mask, i, "add_space(") {
                continue;
            }
            let argument: String = source.mask[i + "add_space(".len()..]
                .iter()
                .take_while(|c| **c != ')')
                .filter(|c| !c.is_whitespace())
                .collect();
            if argument
                .trim_start_matches('-')
                .starts_with(|c: char| c.is_ascii_digit() || c == '.')
            {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

/// The `consume_key(` and `KeyboardShortcut::new(` of the production code outside
/// `keys.rs`, `path:line` (S-K1, #231).
fn keys_outside_registry(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        if file.path == "widgets/keys.rs" {
            continue;
        }
        let source = file.production();
        for i in 0..source.mask.len() {
            if starts_with_at(&source.mask, i, "consume_key(")
                || starts_with_at(&source.mask, i, "KeyboardShortcut::new(")
            {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

/// Rule #231 (`docs/interface-standard.md`, § Keyboard and mouse, S-K1): a
/// single registry of keys, `keys.rs`.
#[test]
fn no_consume_key_outside_the_registry() {
    let sources = sources::sources();
    let offenders = keys_outside_registry(&sources);
    assert!(
        offenders.is_empty(),
        "every consumed key is a constant of `keys.rs` \
         (`input.consume_shortcut(&KEY_…)`): {offenders:?}"
    );
}

/// The witness: both forms are seen outside the registry; the registry, a
/// comment and test code pass.
#[test]
fn the_key_registry_guard_sees_a_key_written_in_place() {
    for code in [
        "fn f(i: &mut InputState) { i.consume_key(Modifiers::NONE, Key::Delete); }",
        "const S: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::F5);",
    ] {
        assert_eq!(
            keys_outside_registry(&[file("app/e.rs", code)]).len(),
            1,
            "not seen: {code}"
        );
    }
    for code in [
        "fn f(i: &mut InputState) { i.consume_shortcut(&KEY_DELETE); }",
        "fn f() {} // i.consume_key(Modifiers::NONE, Key::Delete)",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g(i: &mut InputState) { i.consume_key(M, K); } }",
    ] {
        assert!(
            keys_outside_registry(&[file("app/e.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
    assert!(keys_outside_registry(&[file(
        "widgets/keys.rs",
        "const S: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::F5);"
    )])
    .is_empty());
}

/// The `CursorIcon::` of the production code outside `cursors.rs`,
/// `path:line` (S-X2, #231). The type alone (`egui::CursorIcon,`) passes.
fn cursors_outside_module(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        if file.path == "widgets/cursors.rs" {
            continue;
        }
        let source = file.production();
        for i in 0..source.mask.len() {
            if starts_with_at(&source.mask, i, "CursorIcon::") {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

/// Rule #231 (`docs/interface-standard.md`, § Keyboard and mouse, S-X2): a
/// single module names the cursors.
#[test]
fn no_cursor_outside_the_cursors_module() {
    let sources = sources::sources();
    let offenders = cursors_outside_module(&sources);
    assert!(
        offenders.is_empty(),
        "a cursor is chosen through `cursors.rs` (`grab`, `clickable`, `RESIZE_*`): {offenders:?}"
    );
}

/// The witness: a cursor written in place is seen; the module, the type alone,
/// a comment and test code pass.
#[test]
fn the_cursors_guard_sees_a_cursor_written_in_place() {
    assert_eq!(
        cursors_outside_module(&[file(
            "app/e.rs",
            "fn f(c: &Context) { c.set_cursor_icon(egui::CursorIcon::Grab); }"
        )])
        .len(),
        1
    );
    for code in [
        "fn f(z: Vec<(egui::CursorIcon, u8)>) {}",
        "fn f() {} // egui::CursorIcon::Grab",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g() { let _ = egui::CursorIcon::Grab; } }",
    ] {
        assert!(
            cursors_outside_module(&[file("app/e.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
    assert!(cursors_outside_module(&[file(
        "widgets/cursors.rs",
        "const R: egui::CursorIcon = egui::CursorIcon::ResizeNorth;"
    )])
    .is_empty());
}

/// The commands that hand a pointer gesture to the OS, outside
/// `app/os_gesture.rs`, `path:line` (#457). A plain send leaves the button
/// down in egui when the compositor keeps the release.
fn os_gesture_commands_outside_module(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        if file.path == "app/os_gesture.rs" {
            continue;
        }
        let source = file.production();
        for i in 0..source.mask.len() {
            if starts_with_at(&source.mask, i, "ViewportCommand::StartDrag")
                || starts_with_at(&source.mask, i, "ViewportCommand::BeginResize")
            {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

/// Rule #457: `StartDrag` and `BeginResize` are sent only by
/// `app/os_gesture.rs`, which also releases the pointer in egui.
#[test]
fn no_os_gesture_command_outside_the_helper() {
    let sources = sources::sources();
    let offenders = os_gesture_commands_outside_module(&sources);
    assert!(
        offenders.is_empty(),
        "hand a gesture to the OS through `os_gesture::start_drag` / `begin_resize`: {offenders:?}"
    );
}

/// The witness: both commands written in place are seen; the helper, a
/// comment and test code pass.
#[test]
fn the_os_gesture_guard_sees_a_plain_send() {
    for code in [
        "fn f(c: &Context) { c.send_viewport_cmd(egui::ViewportCommand::StartDrag); }",
        "fn f(c: &Context) { c.send_viewport_cmd(ViewportCommand::BeginResize(d)); }",
    ] {
        assert_eq!(
            os_gesture_commands_outside_module(&[file("app/e.rs", code)]).len(),
            1,
            "not seen: {code}"
        );
    }
    for code in [
        "fn f() {} // ViewportCommand::StartDrag",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g() { let _ = ViewportCommand::StartDrag; } }",
    ] {
        assert!(
            os_gesture_commands_outside_module(&[file("app/e.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
    assert!(os_gesture_commands_outside_module(&[file(
        "app/os_gesture.rs",
        "fn f(c: &Context) { c.send_viewport_cmd(ViewportCommand::StartDrag); }"
    )])
    .is_empty());
}

/// Rule #227 (`docs/interface-standard.md`, § Choices, layout, S-L4): two
/// spacing constants in `theme.rs`, no numeric `add_space`
/// elsewhere.
#[test]
fn no_literal_add_space_outside_the_theme() {
    let sources = sources::sources();
    let offenders = literal_add_space(&sources);
    assert!(
        offenders.is_empty(),
        "`add_space(<number>)`: use `theme::SPACE_ITEM` or `theme::SPACE_SECTION`: \
         {offenders:?}"
    );
}

/// The witness: a number, integer or decimal, is seen; a constant, a computed
/// gap, `theme.rs`, a comment and test code pass.
#[test]
fn the_spacing_guard_sees_a_number_written_in_place() {
    for code in [
        "fn f(ui: &mut Ui) { ui.add_space(6.0); }",
        "fn f(ui: &mut Ui) { ui.add_space( 12 ); }",
        "fn f(ui: &mut Ui) { ui.add_space(.5); }",
        "fn f(ui: &mut Ui) { ui.add_space(-2.0); }",
    ] {
        assert_eq!(
            literal_add_space(&[file("app/e.rs", code)]).len(),
            1,
            "not seen: {code}"
        );
    }
    for code in [
        "fn f(ui: &mut Ui) { ui.add_space(theme::SPACE_ITEM); }",
        "fn f(ui: &mut Ui) { ui.add_space(width - text); }",
        "fn f(ui: &mut Ui) { ui.add_space(ui.spacing().item_spacing.y); }",
        "fn f(ui: &mut Ui) {} // ui.add_space(6.0)",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g(ui: &mut Ui) { ui.add_space(80.0); } }",
    ] {
        assert!(
            literal_add_space(&[file("app/e.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
    assert!(literal_add_space(&[file(
        "widgets/theme.rs",
        "fn f(ui: &mut Ui) { ui.add_space(6.0); }"
    )])
    .is_empty());
}

/// The `.weak()` method calls of the production code outside `theme.rs`,
/// `path:line` (#392). Whitespace inside the call and a call on its own line
/// are seen; `weak_text_color()` and `my.weakest()` are not calls of `weak`.
fn weak_outside_theme(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        if file.path == "widgets/theme.rs" {
            continue;
        }
        let source = file.production();
        let mask = &source.mask;
        for i in 0..mask.len() {
            if !starts_with_at(mask, i, ".weak") {
                continue;
            }
            let mut rest = mask[i + ".weak".len()..]
                .iter()
                .skip_while(|c| c.is_whitespace());
            if rest.next() != Some(&'(') {
                continue;
            }
            if rest.find(|c| !c.is_whitespace()) == Some(&')') {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

/// Rule #392 (`docs/interface-standard.md`, "Dimmed text"): the muted text is
/// written by two functions of `theme.rs`, never by a `.weak()` in place.
#[test]
fn no_weak_outside_the_theme() {
    let sources = sources::sources();
    let offenders = weak_outside_theme(&sources);
    assert!(
        offenders.is_empty(),
        "`.weak()`: use `theme::secondary_text` or `theme::dimmed_text`: {offenders:?}"
    );
}

/// The witness: a `.weak()` is seen however it is written; the colour helper,
/// a comment, test code, `theme.rs` and a longer method name pass.
#[test]
fn the_weak_guard_sees_a_weak_written_in_place() {
    for code in [
        "fn f() { let t = RichText::new(t).weak(); }",
        "fn f() { let t = RichText::new(t).weak (); }",
        "fn f() { let t = RichText::new(t)\n    .weak(); }",
    ] {
        assert_eq!(
            weak_outside_theme(&[file("app/e.rs", code)]).len(),
            1,
            "not seen: {code}"
        );
    }
    for code in [
        "fn f() { let c = weak_text_color(); }",
        "fn f() {} // RichText::new(t).weak()",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g() { RichText::new(t).weak(); } }",
        "fn f() { my.weakest(); }",
    ] {
        assert!(
            weak_outside_theme(&[file("app/e.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
    assert!(weak_outside_theme(&[file(
        "widgets/theme.rs",
        "fn f() { RichText::new(t).weak(); }"
    )])
    .is_empty());
}

// ---------------------------------------------------------------------------
// Tests do not write to the real preferences (#250)
// ---------------------------------------------------------------------------

/// `AppState::new` loads `~/.config/stokesforge/preferences.json`: an
/// integration test goes through `new_with_preferences`. The integration tests
/// of the state live in `stokesforge-app-state/tests/` (#263): both `tests/`
/// directories are read. (The unit tests of `src/`, for their part, build their
/// `AppState` through `new`: `tests/preferences_isolation.rs` holds that
/// this does not reach the real file.) Only `preferences_isolation.rs` calls
/// `AppState::new`: it is the test that proves the call is harmless,
/// `STOKESFORGE_CONFIG_DIR` redirected to a temporary directory.
#[test]
fn no_integration_test_uses_appstate_new() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let dirs = [
        manifest.join("tests"),
        manifest.join("../stokesforge-app-state/tests"),
    ];
    let mut offenders = Vec::new();
    for dir in dirs {
        for entry in std::fs::read_dir(&dir).expect("tests directory") {
            let path = entry.expect("entry").path();
            if path.extension().is_some_and(|e| e == "rs")
                && path
                    .file_name()
                    .is_some_and(|n| n != "guards.rs" && n != "preferences_isolation.rs")
                && std::fs::read_to_string(&path)
                    .expect("read")
                    .contains("AppState::new(")
            {
                offenders.push(path.display().to_string());
            }
        }
    }
    assert!(offenders.is_empty(), "AppState::new in {offenders:?}");
}

// ---------------------------------------------------------------------------
// A single native file picker (#192)
// ---------------------------------------------------------------------------

/// The only file where `rfd::` may be written: the path of `file_picker.rs`
/// in the list of sources (state crate, #263).
const PICKER_MODULE: &str = "app-state/file_picker.rs";

/// The `rfd::` written outside [`PICKER_MODULE`] in the code (comments
/// excluded, tests included), `path:line`.
fn rfd_pickers_outside_module(sources: &[SourceFile]) -> Vec<String> {
    sources
        .iter()
        .filter(|file| file.path != PICKER_MODULE)
        .flat_map(|file| {
            file.code()
                .lines()
                .enumerate()
                .filter(|(_, line)| line.contains("rfd::"))
                .map(|(index, _)| format!("src/{}:{}", file.path, index + 1))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Guard (#192): an `rfd::FileDialog` called outside `file_picker.rs` would be
/// synchronous on the interface thread — the portal freeze.
#[test]
fn no_rfd_picker_outside_the_module() {
    let sources = sources::sources();
    assert!(
        sources.iter().any(|f| f.path == PICKER_MODULE),
        "{PICKER_MODULE} not read: the guard would no longer see the module"
    );
    let offenders = rfd_pickers_outside_module(&sources);
    assert!(
        offenders.is_empty(),
        "file picker outside file_picker.rs — use \
         Action::PickFile(PickRequest): {offenders:?}"
    );
}

/// The witness: an `rfd::` written in a surface is seen; the picker module
/// (at the path of the real list) and a comment pass.
#[test]
fn the_picker_guard_sees_an_rfd_outside_the_module() {
    let code = "fn f() { let _ = rfd::FileDialog::new(); }";
    assert_eq!(
        rfd_pickers_outside_module(&[file("app/menus.rs", code)]).len(),
        1
    );
    assert_eq!(
        rfd_pickers_outside_module(&[file("app-state/state.rs", code)]).len(),
        1
    );
    assert!(rfd_pickers_outside_module(&[file(PICKER_MODULE, code)]).is_empty());
    assert!(
        rfd_pickers_outside_module(&[file("app/menus.rs", "fn f() {} // rfd::FileDialog")])
            .is_empty()
    );
}

// ---------------------------------------------------------------------------
// No tool picker outside the Tools bar (#299, D1, D5)
// ---------------------------------------------------------------------------

/// The exception marker of a tool picker placed in a window:
/// `// TOOL-IN-WINDOW(#299): <why this window departs>`.
const TOOL_MARKER: &str = "TOOL-IN-WINDOW(#299):";

/// The lines before the call where the marker is looked for.
const MARKER_SCOPE: usize = 12;

/// Minimum length (in characters) of a justification: "ok" is not one.
const MINIMUM_JUSTIFICATION: usize = 15;

/// The forms that paint an exclusive choice or a toggle: egui's
/// selectable buttons and radios (the `choice` building block is seen separately).
const CHOICE_FORMS: [&str; 7] = [
    ".selectable_label(",
    ".selectable_value(",
    "Button::selectable(",
    "RadioButton::new(",
    ".radio(",
    ".radio_value(",
    ".toggle_value(",
];

/// The position of the opening parenthesis of a choice written at `i`, if there
/// is one: the form's `choice` / `choice_by` building block or an egui form.
fn choice_opening(mask: &[char], i: usize) -> Option<usize> {
    for building_block in ["choice", "choice_by", "toggle_texts"] {
        if word_at(mask, i, building_block) && mask.get(i + building_block.len()) == Some(&'(') {
            return Some(i + building_block.len());
        }
    }
    CHOICE_FORMS
        .iter()
        .find(|form| starts_with_at(mask, i, form))
        .map(|form| i + form.len() - 1)
}

/// Do the arguments of a choice name a tool (`form.tool`, `PreviewTool`,
/// `tr!("analysis-tool-…")`)? "toolbar" and "tooltip" do not.
fn names_a_tool(arguments: &str) -> bool {
    arguments
        .to_lowercase()
        .replace("toolbar", "")
        .replace("tooltip", "")
        .contains("tool")
}

/// The justification of `marker` (here [`TOOL_MARKER`], further down
/// [`SIZE_MARKER`]) in the [`MARKER_SCOPE`] lines before the line `line`
/// (1-based) or on it, `None` if there is no marker.
fn marker_justification(original: &[char], line: usize, marker: &str) -> Option<String> {
    let text: String = original.iter().collect();
    let lines: Vec<&str> = text.lines().collect();
    let end = line.min(lines.len());
    let start = end.saturating_sub(MARKER_SCOPE + 1);
    lines[start..end].iter().rev().find_map(|line| {
        let (_, rest) = line.split_once(marker)?;
        Some(rest.trim().to_string())
    })
}

/// The tool pickers of the production code outside `toolbar.rs` (the Tools
/// bar, the only home of tools) that have no justified exception,
/// `path:line: reason`.
fn tool_pickers_without_exception(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        if file.path == "toolbar.rs" {
            continue;
        }
        let source = file.production();
        for i in 0..source.mask.len() {
            let Some(opening) = choice_opening(&source.mask, i) else {
                continue;
            };
            let Some(end) = closing(&source.mask, opening) else {
                continue;
            };
            let arguments: String = source.code[opening..=end].iter().collect();
            if !names_a_tool(&arguments) {
                continue;
            }
            let line = line_of(&source.original, i);
            let place = format!("src/{}:{line}", file.path);
            match marker_justification(&source.original, line, TOOL_MARKER) {
                None => found.push(format!("{place}: no marker")),
                Some(text) if text.chars().count() < MINIMUM_JUSTIFICATION => {
                    found.push(format!("{place}: empty or too short justification"));
                }
                Some(_) => {}
            }
        }
    }
    found
}

/// Rule #299 (D1, D5): a tool picker (an exclusive choice whose
/// arguments name a tool) is not in a window; tools stay
/// in the Tools bar. One may leave it — the analysis tools, for example —
/// provided it is written in the code: `// TOOL-IN-WINDOW(#299): <why>`
/// in the twelve lines before, non-empty justification. Gesture matrix:
/// `docs/gestures.md`.
#[test]
fn no_tool_picker_outside_the_tools_bar() {
    let sources = sources::sources();
    assert!(
        sources.iter().any(|f| f.path == "toolbar.rs"),
        "toolbar.rs not read: the guard would no longer see the Tools bar"
    );
    let offenders = tool_pickers_without_exception(&sources);
    assert!(
        offenders.is_empty(),
        "tool picker outside the Tools bar — place it in the bar, or \
         write `// {TOOL_MARKER} <justification>` right before (docs/gestures.md): \
         {offenders:?}"
    );
}

/// The witness: a bare tool picker is seen, in each choice form; an
/// exception without justification or without the right marker is seen too; a
/// justified exception, the Tools bar, a choice of another nature, a comment
/// and test code pass.
#[test]
fn the_tools_guard_sees_a_bare_tool_picker() {
    for code in [
        "fn f(ui: &mut Ui, form: &mut F) { choice(ui, id, &mut form.tool, &[]); }",
        "fn f(ui: &mut Ui) { choice_by(ui, id, &mut t, &[Opt::new(Tool::Zoom, tr!(\"x\"))]); }",
        "fn f(ui: &mut Ui) { ui.selectable_value(&mut tool, Tool::Zone, t); }",
        "fn f(ui: &mut Ui) { ui.radio_value(&mut mode, 1, tr!(\"analysis-tool-zone\")); }",
        "fn f(ui: &mut Ui) { ui.add(egui::RadioButton::new(tool == Pointer, \"tool\")); }",
        "fn f(ui: &mut Ui) { ui.selectable_label(tool == Tool::Zoom, t); }",
        "fn f(ui: &mut Ui, form: &mut F) { toggle_texts(ui, id, &mut form.tool, &[]); }",
    ] {
        assert_eq!(
            tool_pickers_without_exception(&[file("app/w.rs", code)]).len(),
            1,
            "not seen: {code}"
        );
    }
    // Badly written exception: empty, too short, other marker, too far.
    let far = "\n".repeat(MARKER_SCOPE + 2);
    for before in [
        "// TOOL-IN-WINDOW(#299):\n".to_string(),
        "// TOOL-IN-WINDOW(#299): ok\n".to_string(),
        "// TOOL-IN-WINDOW: the analysis tools are numerous\n".to_string(),
        "// TOOL-IN-WINDOW(#298): the analysis tools are numerous\n".to_string(),
        format!("// TOOL-IN-WINDOW(#299): the analysis tools are numerous{far}"),
    ] {
        let code =
            format!("fn f(ui: &mut Ui) {{\n{before}choice(ui, id, &mut form.tool, &[]);\n}}");
        assert_eq!(
            tool_pickers_without_exception(&[file("app/w.rs", &code)]).len(),
            1,
            "exception wrongly accepted: {code}"
        );
    }
    for code in [
        "fn f(ui: &mut Ui) {\n// TOOL-IN-WINDOW(#299): the analysis tools need gestures of their own\nchoice(ui, id, &mut form.tool, &[]);\n}",
        "fn f(ui: &mut Ui) {\n// TOOL-IN-WINDOW(#299): the analysis tools need gestures of their own\n// (rest of the justification)\nui.radio_value(&mut tool, 1, t);\n}",
        "fn f(ui: &mut Ui) { choice(ui, id, &mut form.layout, &[]); }",
        "fn f(ui: &mut Ui) { ui.selectable_label(a, tr!(\"toolbar-text\")); }",
        "fn f(ui: &mut Ui) { ui.selectable_label(a, t).on_hover_text(tooltip); }",
        "fn f(ui: &mut Ui) { // choice(ui, id, &mut form.tool, &[]);\n let _ = \"ui.radio_value(tool)\"; }",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g(ui: &mut Ui) { choice(ui, id, &mut tool, &[]); } }",
    ] {
        assert!(
            tool_pickers_without_exception(&[file("app/w.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
    let bar = "fn f(ui: &mut Ui) { ui.selectable_value(&mut tool, Tool::Zone, t); }";
    assert!(tool_pickers_without_exception(&[file("toolbar.rs", bar)]).is_empty());
}

// ---------------------------------------------------------------------------
// Every wheel or double-click gesture is in the matrix (#299, D4)
// ---------------------------------------------------------------------------

/// The prefix of the `stokesforge-render-egui` paths in the list of sources
/// read by the gestures guard: `render-egui/lib.rs`.
const RENDER_EGUI_PREFIX: &str = "render-egui/";

/// What reads a wheel or a double click: the gestures whose meaning
/// must be the same from one surface to the next (Ctrl + wheel, double click).
const GESTURE_READS: [&str; 4] = ["scroll_delta", "zoom_delta", "MouseWheel", "double_clicked"];

/// The gesture matrix.
fn gesture_matrix() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("docs")
        .join("gestures.md");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{} unreadable: {e}", path.display()))
}

/// The sources of the application **and** of the egui rendering (the graph lives there).
fn gesture_sources() -> Vec<SourceFile> {
    let render = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("stokesforge-render-egui")
        .join("src");
    let mut tout = sources::sources();
    tout.extend(sources::read_dirs(&[(
        render.as_path(),
        RENDER_EGUI_PREFIX,
    )]));
    tout
}

/// The `….rs` paths cited between backticks in `matrix`.
fn cited_files(matrix: &str) -> Vec<String> {
    matrix
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|token| {
            token.ends_with(".rs") && !token.contains(' ') && !token.starts_with("crates/")
        })
        .map(str::to_string)
        .collect()
}

/// Deviations between the code and the matrix: a production file that reads a
/// wheel or a double click without being cited, a cited file that no longer exists.
fn matrix_deviations(sources: &[SourceFile], matrix: &str) -> Vec<String> {
    let cited = cited_files(matrix);
    let mut deviations = Vec::new();
    for file in sources {
        let source = file.production();
        let lit = (0..source.mask.len()).find(|&i| {
            GESTURE_READS
                .iter()
                .any(|pattern| starts_with_at(&source.mask, i, pattern))
        });
        if let Some(i) = lit {
            if !cited.contains(&file.path) {
                deviations.push(format!(
                    "src/{}:{} reads a gesture absent from docs/gestures.md",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    for citation in cited {
        if !sources.iter().any(|f| f.path == citation) {
            deviations.push(format!(
                "`{citation}` cited by docs/gestures.md does not exist"
            ));
        }
    }
    deviations
}

/// Rule #299 (D4): the `docs/gestures.md` matrix names each surface that reads
/// a wheel or a double click. A new surface, or a new wheel gesture
/// in a file that read none, is entered in the matrix — where
/// one sees whether the same gesture does something else elsewhere. The guard does not judge the
/// gesture; it prevents it from being born outside the page.
#[test]
fn no_gesture_outside_the_matrix() {
    let sources = gesture_sources();
    assert!(
        sources.iter().any(|f| f.path == "render-egui/lib.rs"),
        "render-egui/lib.rs not read: the guard would no longer see the graph"
    );
    let deviations = matrix_deviations(&sources, &gesture_matrix());
    assert!(deviations.is_empty(), "{deviations:?}");
}

/// The witness: a wheel or a double click in an uncited file is seen,
/// in each form; a cited file, a comment, a string and test code
/// pass; a stale citation is seen.
#[test]
fn the_gestures_guard_sees_a_gesture_outside_the_matrix() {
    let matrix = "Surfaces: `app/grid.rs`, `app/old.rs`.";
    let existing = |code: &str, path: &str| {
        let mut all = vec![file(path, code), file("app/old.rs", "fn v() {}")];
        if path != "app/grid.rs" {
            all.push(file("app/grid.rs", "fn g() {}"));
        }
        all
    };
    for code in [
        "fn f(ui: &mut Ui) { let s = ui.input(|i| i.smooth_scroll_delta.y); }",
        "fn f(c: &Context) { let z = c.input(|i| i.zoom_delta()); }",
        "fn f(e: Event) { if let Event::MouseWheel { .. } = e {} }",
        "fn f(r: Response) { if r.double_clicked() {} }",
    ] {
        assert_eq!(
            matrix_deviations(&existing(code, "app/new.rs"), matrix).len(),
            1,
            "not seen: {code}"
        );
        // Cited in the matrix: passes.
        assert!(
            matrix_deviations(&existing(code, "app/grid.rs"), matrix).is_empty(),
            "false positive: {code}"
        );
    }
    for code in [
        "fn f() { // r.double_clicked()\n let _ = \"scroll_delta\"; }",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g(r: Response) { r.double_clicked(); } }",
    ] {
        assert!(
            matrix_deviations(&existing(code, "app/new.rs"), matrix).is_empty(),
            "false positive: {code}"
        );
    }
    // A stale citation: `app/old.rs` no longer exists.
    let deviations = matrix_deviations(&[file("app/grid.rs", "fn g() {}")], matrix);
    assert_eq!(deviations.len(), 1, "{deviations:?}");
}

// ---------------------------------------------------------------------------
// A free size is justified (#300, S-F11)
// ---------------------------------------------------------------------------

/// The marker of an interactive window outside the size classes:
/// `// FREE-SIZE(#300): <why no class fits>`.
const SIZE_MARKER: &str = "FREE-SIZE(#300):";

/// The form that asks for a free size: the window **without** rich interaction
/// takes the size of its content through `PlainSize::Content`, without a marker.
const FREE_SIZE_CALL: &str = "InteractiveSize::Free(";

/// The free sizes of the production code without their justified exception,
/// `path:line: reason`.
fn free_sizes_without_justification(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        let source = file.production();
        for i in 0..source.mask.len() {
            if !starts_with_at(&source.mask, i, FREE_SIZE_CALL) {
                continue;
            }
            let line = line_of(&source.original, i);
            let place = format!("src/{}:{line}", file.path);
            match marker_justification(&source.original, line, SIZE_MARKER) {
                None => found.push(format!("{place}: no marker")),
                Some(text) if text.chars().count() < MINIMUM_JUSTIFICATION => {
                    found.push(format!("{place}: empty or too short justification"));
                }
                Some(_) => {}
            }
        }
    }
    found
}

/// Rule #300 (S-F11): an interactive window (settings, draft,
/// wizard) takes one of the three size classes of `app/dialogs.rs`
/// (Small, Medium, Large); outside the classes, `InteractiveSize::Free` requires
/// `// FREE-SIZE(#300): <justification>` in the twelve lines
/// before, justification of at least 15 characters. Windows without
/// rich interaction (confirmation, alert, read-only, choice) take the
/// size of their content without a marker: the type does not let the
/// interactive window do the same.
#[test]
fn no_free_size_without_justification() {
    let sources = sources::sources();
    assert!(
        sources.iter().any(|f| f.path == "app/dialogs.rs"),
        "app/dialogs.rs not read: the guard would no longer see the dialogs building block"
    );
    let offenders = free_sizes_without_justification(&sources);
    assert!(
        offenders.is_empty(),
        "free size without justification — take a class (SizeClass) or write \
         `// {SIZE_MARKER} <justification>` right before (docs/windows.md): {offenders:?}"
    );
}

/// The witness: a bare free size is seen; an empty or too short exception,
/// with another number, without a number or too far is seen too; a
/// justified exception, a comment, a string and test code pass.
#[test]
fn the_sizes_guard_sees_a_bare_free_size() {
    let bare = "fn f() { let _ = DialogNature::Draft(InteractiveSize::Free(vec2(1.0, 2.0))); }";
    assert_eq!(
        free_sizes_without_justification(&[file("app/w.rs", bare)]).len(),
        1
    );
    let far = "\n".repeat(MARKER_SCOPE + 2);
    for before in [
        "// FREE-SIZE(#300):\n".to_string(),
        "// FREE-SIZE(#300): ok\n".to_string(),
        "// FREE-SIZE: the preview needs a lot of room\n".to_string(),
        "// FREE-SIZE(#299): the preview needs a lot of room\n".to_string(),
        format!("// FREE-SIZE(#300): the preview needs a lot of room{far}"),
    ] {
        let code = format!(
            "fn f() {{\n{before}let _ = DialogNature::Draft(InteractiveSize::Free(vec2(1.0, 2.0)));\n}}"
        );
        assert_eq!(
            free_sizes_without_justification(&[file("app/w.rs", &code)]).len(),
            1,
            "exception wrongly accepted: {code}"
        );
    }
    for code in [
        "fn f() {\n// FREE-SIZE(#300): the preview needs a lot of room\nlet _ = InteractiveSize::Free(v);\n}",
        "fn f() {\n// FREE-SIZE(#300): the preview needs a lot of room\n// (rest)\nlet _ = InteractiveSize::Free(v);\n}",
        "fn f() { // InteractiveSize::Free(v)\n let _ = \"InteractiveSize::Free(v)\"; }",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g() { let _ = InteractiveSize::Free(v); } }",
        "fn f() { let _ = PlainSize::Content(v); let _ = InteractiveSize::Class(c); }",
    ] {
        assert!(
            free_sizes_without_justification(&[file("app/w.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
}

// ---------------------------------------------------------------------------
// A scroll area has an end margin or a justified exception (#347)
// ---------------------------------------------------------------------------

/// The marker of a scroll area left raw:
/// `// RAW-SCROLL(#347): <why no end margin>`.
const SCROLL_MARKER: &str = "RAW-SCROLL(#347):";

/// The raw constructors of a vertical scroll area.
const RAW_SCROLL_CALLS: [&str; 2] = ["ScrollArea::vertical(", "ScrollArea::both("];

/// The raw vertical scroll areas of the production code outside `theme.rs`
/// without their justified exception, `path:line: reason`.
fn raw_scroll_areas_without_justification(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        if file.path == "widgets/theme.rs" {
            continue;
        }
        let source = file.production();
        for i in 0..source.mask.len() {
            if !RAW_SCROLL_CALLS
                .iter()
                .any(|call| starts_with_at(&source.mask, i, call))
            {
                continue;
            }
            let line = line_of(&source.original, i);
            let place = format!("src/{}:{line}", file.path);
            match marker_justification(&source.original, line, SCROLL_MARKER) {
                None => found.push(format!("{place}: no marker")),
                Some(text) if text.chars().count() < MINIMUM_JUSTIFICATION => {
                    found.push(format!("{place}: empty or too short justification"));
                }
                Some(_) => {}
            }
        }
    }
    found
}

/// Rule #347: a page that scrolls uses `theme::page_scroll_area()` (end
/// margin under the last control). A raw `ScrollArea::vertical()` /
/// `::both()` (tree, table, canvas, computed height) requires
/// `// RAW-SCROLL(#347): <justification>` in the twelve lines before.
#[test]
fn no_raw_scroll_area_without_justification() {
    let sources = sources::sources();
    assert!(
        sources.iter().any(|f| f.path == "widgets/theme.rs"),
        "theme.rs not read: the guard would no longer see the page_scroll_area helper"
    );
    let offenders = raw_scroll_areas_without_justification(&sources);
    assert!(
        offenders.is_empty(),
        "raw scroll area without justification — use `theme::page_scroll_area()` or write \
         `// {SCROLL_MARKER} <justification>` right before (docs/ui-principles.md): {offenders:?}"
    );
}

/// The witness: a bare area (vertical or both) is seen; an empty, too short,
/// wrong-number or too distant exception is seen too; a justified exception,
/// a comment, a string, test code and `theme.rs` pass.
#[test]
fn the_scroll_area_guard_sees_a_bare_area() {
    for bare in [
        "fn f() { egui::ScrollArea::vertical().show(ui, |ui| {}); }",
        "fn f() { egui::ScrollArea::both().show(ui, |ui| {}); }",
    ] {
        assert_eq!(
            raw_scroll_areas_without_justification(&[file("app/w.rs", bare)]).len(),
            1,
            "bare area missed: {bare}"
        );
    }
    let far = "\n".repeat(MARKER_SCOPE + 2);
    for before in [
        "// RAW-SCROLL(#347):\n".to_string(),
        "// RAW-SCROLL(#347): ok\n".to_string(),
        "// RAW-SCROLL: the tree owns its drop area\n".to_string(),
        "// RAW-SCROLL(#346): the tree owns its drop area\n".to_string(),
        format!("// RAW-SCROLL(#347): the tree owns its drop area{far}"),
    ] {
        let code =
            format!("fn f() {{\n{before}egui::ScrollArea::vertical().show(ui, |ui| {{}});\n}}");
        assert_eq!(
            raw_scroll_areas_without_justification(&[file("app/w.rs", &code)]).len(),
            1,
            "exception wrongly accepted: {code}"
        );
    }
    for code in [
        "fn f() {\n// RAW-SCROLL(#347): the tree owns its drop area\negui::ScrollArea::both().show(ui, |ui| {});\n}",
        "fn f() { // ScrollArea::vertical()\n let _ = \"ScrollArea::vertical()\"; }",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g() { egui::ScrollArea::vertical(); } }",
        "fn f() { theme::page_scroll_area().show(ui, |ui| {}); egui::ScrollArea::horizontal(); }",
    ] {
        assert!(
            raw_scroll_areas_without_justification(&[file("app/w.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
    let in_theme = "fn page_scroll_area() { egui::ScrollArea::vertical(); }";
    assert!(
        raw_scroll_areas_without_justification(&[file("widgets/theme.rs", in_theme)]).is_empty()
    );
}

// ---------------------------------------------------------------------------
// A multi-line edit in a scroll area keeps its edit on the bar (#675, S-T7)
// ---------------------------------------------------------------------------

/// The marker of a multi-line field that needs no bar protection:
/// `// SCROLL-BAR-EDIT(#675): <why>`.
const BAR_EDIT_MARKER: &str = "SCROLL-BAR-EDIT(#675):";

/// The end of the block opened by the first `{` at or after `from`, by brace
/// matching on the mask (comments and strings are blanked there).
fn block_end(mask: &[char], from: usize) -> usize {
    let mut depth = 0usize;
    for (i, c) in mask.iter().enumerate().skip(from) {
        match c {
            '{' => depth += 1,
            '}' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
    }
    mask.len()
}

/// The production `TextEdit::multiline(` whose enclosing `fn` also holds a
/// scroll area and a `lost_focus(`, and that neither calls
/// `keeps_edit_on_scroll_bar_press(` and adds the edit through
/// `text_in_view::add(` (the view follows the caret with the
/// smallest scroll), nor carries a justified marker, `path:line: reason`. The enclosing `fn` is the nearest `fn ` before the
/// call whose body spans it.
fn multiline_edits_without_bar_protection(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        let source = file.production();
        let text: String = source.mask.iter().collect();
        for (at, _) in text.match_indices("TextEdit::multiline(") {
            let i = text[..at].chars().count();
            let Some(start) = text[..at].rfind("fn ") else {
                continue;
            };
            let end = block_end(&source.mask, text[..start].chars().count());
            let body: String = source.mask
                [text[..start].chars().count()..end.min(source.mask.len())]
                .iter()
                .collect();
            let scrolls = body.contains("page_scroll_area(") || body.contains("ScrollArea::");
            let bar = body.contains("keeps_edit_on_scroll_bar_press(");
            let caret = body.contains("text_in_view::add(") || body.contains("text_in_view::show(");
            if !scrolls || !body.contains("lost_focus(") || (bar && caret) {
                continue;
            }
            let missing = match (bar, caret) {
                (false, false) => "keeps_edit_on_scroll_bar_press and text_in_view::add",
                (false, true) => "keeps_edit_on_scroll_bar_press",
                _ => "text_in_view::add",
            };
            let line = line_of(&source.original, i);
            let place = format!("src/{}:{line}", file.path);
            match marker_justification(&source.original, line, BAR_EDIT_MARKER) {
                None => found.push(format!("{place}: no {missing}, no marker")),
                Some(text) if text.chars().count() < MINIMUM_JUSTIFICATION => {
                    found.push(format!("{place}: empty or too short justification"));
                }
                Some(_) => {}
            }
        }
    }
    found
}

/// S-T7 (#675): an editable multi-line field in a scroll area keeps its edit on
/// a press of the scroll bar, through `keeps_edit_on_scroll_bar_press`, and is
/// added through `text_in_view::add` (the caret follow, S-T8).
#[test]
fn multiline_edit_in_a_scroll_area_keeps_its_edit_on_the_bar() {
    let sources = sources::sources();
    let offenders = multiline_edits_without_bar_protection(&sources);
    assert!(
        offenders.is_empty(),
        "multi-line edit in a scroll area without `keeps_edit_on_scroll_bar_press` and \
         `text_in_view::add` — call them or write `// {BAR_EDIT_MARKER} <justification>` right before \
         (docs/interface-standard.md S-T7): {offenders:?}"
    );
}

/// The witness: a missing helper (either) without marker is seen, an empty
/// marker too; both helpers, a justified marker, no scroll area, no `lost_focus` and test
/// code pass.
#[test]
fn the_scroll_bar_edit_guard_sees_a_missing_helper() {
    let body = |extra: &str, edit: &str| {
        format!(
            "fn f() {{\n{edit}let s = theme::page_scroll_area().show(ui, |ui| {{ \
             ui.add(egui::TextEdit::multiline(&mut b)); }});\n{extra}\n}}"
        )
    };
    let seen = |code: String| multiline_edits_without_bar_protection(&[file("app/w.rs", &code)]);
    assert_eq!(
        seen(body("if r.lost_focus() {}", "")).len(),
        1,
        "missing helper"
    );
    assert_eq!(
        seen(body(
            "if r.lost_focus() {}",
            "// SCROLL-BAR-EDIT(#675): ok\n"
        ))
        .len(),
        1,
        "short justification"
    );
    assert_eq!(
        seen(body("if r.lost_focus() {}", "// SCROLL-BAR-EDIT(#675):\n")).len(),
        1,
        "empty marker"
    );
    assert_eq!(
        seen(body(
            "if r.lost_focus() { keeps_edit_on_scroll_bar_press(a); }",
            ""
        ))
        .len(),
        1,
        "missing caret helper"
    );
    assert_eq!(
        seen(body("if r.lost_focus() {}", "text_in_view::add(a);\n")).len(),
        1,
        "missing bar helper"
    );
    assert!(seen(body(
        "if r.lost_focus() { keeps_edit_on_scroll_bar_press(a); }",
        "text_in_view::add(a);\n"
    ))
    .is_empty());
    assert!(seen(body(
        "if r.lost_focus() {}",
        "// SCROLL-BAR-EDIT(#675): read-only metadata, the bar is not its own\n"
    ))
    .is_empty());
    assert!(seen(body("", "")).is_empty(), "no lost_focus");
    let no_scroll = "fn f() { ui.add(egui::TextEdit::multiline(&mut b)); r.lost_focus(); }";
    assert!(seen(no_scroll.to_string()).is_empty(), "no scroll area");
    let in_test = "fn f() {}\n#[cfg(test)]\nmod tests { fn g() { page_scroll_area(); \
                   TextEdit::multiline(&mut b); r.lost_focus(); } }";
    assert!(seen(in_test.to_string()).is_empty(), "test code");
}

// ---------------------------------------------------------------------------
// Every text edit keeps its caret in view (#681, S-T8)
// ---------------------------------------------------------------------------

/// The marker of a text edit that needs no caret follow:
/// `// CARET-IN-VIEW(#681): <why>`.
const CARET_MARKER: &str = "CARET-IN-VIEW(#681):";

/// The calls whose argument a text edit must be: the helper of the widget kit
/// (`text_in_view`) and the in-place edit block, which goes through it.
const CARET_HELPERS: [&str; 4] = [
    "inplace_edit::show_pinned",
    "text_in_view::add",
    "text_in_view::show",
    "inplace_edit::show",
];

/// The name of the call whose argument list holds the position `at` of
/// `mask`, `None` outside a call (a statement or a block comes first).
fn enclosing_call(mask: &[char], at: usize) -> Option<String> {
    let mut depth = 0usize;
    for i in (0..at).rev() {
        match mask[i] {
            ')' | ']' => depth += 1,
            '(' | '[' if depth > 0 => depth -= 1,
            '(' => {
                let mut start = i;
                while start > 0 && (is_ident(mask[start - 1]) || mask[start - 1] == ':') {
                    start -= 1;
                }
                return Some(mask[start..i].iter().collect());
            }
            ';' | '{' | '}' if depth == 0 => return None,
            _ => {}
        }
    }
    None
}

/// The production `TextEdit::singleline(` / `::multiline(` that is neither an
/// argument of a [`CARET_HELPERS`] call nor justified by a [`CARET_MARKER`],
/// `path:line: reason`.
fn text_edits_outside_the_in_view_helper(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        let source = file.production();
        let text: String = source.mask.iter().collect();
        for call in ["TextEdit::singleline(", "TextEdit::multiline("] {
            for (byte, _) in text.match_indices(call) {
                let at = text[..byte].chars().count();
                let through = enclosing_call(&source.mask, at)
                    .is_some_and(|name| CARET_HELPERS.iter().any(|helper| name.ends_with(helper)));
                if through {
                    continue;
                }
                let line = line_of(&source.original, at);
                let place = format!("src/{}:{line}", file.path);
                match marker_justification(&source.original, line, CARET_MARKER) {
                    None => found.push(format!("{place}: no helper, no marker")),
                    Some(text) if text.chars().count() < MINIMUM_JUSTIFICATION => {
                        found.push(format!("{place}: empty or too short justification"));
                    }
                    Some(_) => {}
                }
            }
        }
    }
    found
}

/// #681: a text edit is added through `text_in_view::add` / `::show` (or
/// `inplace_edit::show`, which calls it), so that a page scrolled away follows
/// the caret; one outside any scrolling page carries
/// `// CARET-IN-VIEW(#681): <why>`.
#[test]
fn every_text_edit_goes_through_the_in_view_helper() {
    let sources = sources::sources();
    for needed in [
        "widgets/text_in_view.rs",
        "graph-properties/plot_settings/fields.rs",
    ] {
        assert!(
            sources.iter().any(|f| f.path == needed),
            "{needed} not read: the guard would see nothing"
        );
    }
    let offenders = text_edits_outside_the_in_view_helper(&sources);
    assert!(
        offenders.is_empty(),
        "a TextEdit outside `text_in_view::add` / `text_in_view::show` / `inplace_edit::show` — add it through \
         the helper or write `// {CARET_MARKER} <why>` right before (docs/interface-standard.md S-T8): {offenders:?}"
    );
}

/// The witnesses: a bare `ui.add(TextEdit)`, a short marker and a marker of
/// another rule are seen; the helpers, the in-place block, a justified marker
/// and test code pass.
#[test]
fn the_in_view_guard_sees_a_bare_text_edit() {
    let seen = |code: &str| text_edits_outside_the_in_view_helper(&[file("app/w.rs", code)]);
    let bare = "fn f() { ui.add(egui::TextEdit::singleline(&mut a)); }";
    assert_eq!(seen(bare).len(), 1, "bare ui.add");
    let multiline = "fn f() { ui.add(TextEdit::multiline(&mut a)); }";
    assert_eq!(seen(multiline).len(), 1, "bare multiline");
    let short = "fn f() {\n// CARET-IN-VIEW(#681): ok\nui.add(TextEdit::singleline(&mut a)); }";
    assert_eq!(seen(short).len(), 1, "short marker");
    let other = "fn f() {\n// SCROLL-BAR-EDIT(#675): another rule entirely\nui.add(TextEdit::singleline(&mut a)); }";
    assert_eq!(seen(other).len(), 1, "marker of another rule");
    let statement = "fn f() { text_in_view::add(ui, a); ui.add(TextEdit::singleline(&mut a)); }";
    assert_eq!(seen(statement).len(), 1, "the helper is another statement");
    let via = "fn f() { stokesforge_widgets::text_in_view::add(ui, egui::TextEdit::singleline(&mut a).id(x)); }";
    assert!(seen(via).is_empty(), "through the helper");
    let shown = "fn f() { crate::text_in_view::show(ui, TextEdit::multiline(&mut a)); }";
    assert!(seen(shown).is_empty(), "through show");
    let inplace =
        "fn f() { inplace_edit::show(\nui,\nid,\negui::TextEdit::singleline(&mut a),\nx); }";
    assert!(seen(inplace).is_empty(), "through the in-place block");
    let pinned = "fn f() { inplace_edit::show_pinned(ui, id, egui::TextEdit::singleline(&mut a), o, l, None, (None, false)); }";
    assert!(seen(pinned).is_empty(), "through the pinned in-place block");
    let marked = "fn f() {\n// CARET-IN-VIEW(#681): a popup, no scrolling page\nui.add(TextEdit::singleline(&mut a)); }";
    assert!(seen(marked).is_empty(), "justified marker");
    let in_test =
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g() { ui.add(TextEdit::singleline(&mut a)); } }";
    assert!(seen(in_test).is_empty(), "test code");
}

// ---------------------------------------------------------------------------
// The window catalog and the code agree (#300, S-F11)
// ---------------------------------------------------------------------------

/// The modal dialog functions: a `stokesforge_…` identifier passed to
/// one of them is that of a window of the catalog.
const MODAL_CALLS: [&str; 10] = [
    "modal_dialog_with",
    "modal_dialog",
    "modal_wizard",
    "modal_live_settings",
    "modal_read_only_with",
    "floating_read_only_with",
    "modal_read_only",
    "modal_confirm",
    "modal_save_changes",
    "modal_alert",
];

/// The identifiers that the code **builds** (a `&str` chosen before the call,
/// not a literal in its arguments): the guard does not see them in a call
/// and just looks for them as literals, then in the catalog.
const BUILT_IDENTIFIERS: [&str; 3] = [
    "stokesforge_plot_settings",
    "stokesforge_curve_settings",
    "stokesforge_analysis",
];

/// The `"stokesforge_…"` literals written in the arguments of a modal call
/// of `file`, `(identifier, line)`.
fn identifiers_passed_to_dialogs(file: &SourceFile) -> Vec<(String, usize)> {
    let source = file.production();
    let mut found = Vec::new();
    for i in 0..source.mask.len() {
        let Some(name) = MODAL_CALLS
            .iter()
            .find(|name| word_at(&source.mask, i, name))
        else {
            continue;
        };
        let after = i + name.len();
        let definition = i >= 3 && starts_with_at(&source.mask, i - 3, "fn ");
        if source.mask.get(after) != Some(&'(') || definition {
            continue;
        }
        let Some(end) = closing(&source.mask, after) else {
            continue;
        };
        // The identifier precedes the content closures: a `"stokesforge_…"`
        // of a grid or a scroll area placed there is not a window.
        let arguments: String = source.code[after..=end].iter().collect();
        let arguments = arguments.split('|').next().unwrap_or_default();
        for (k, _) in arguments.match_indices("\"stokesforge_") {
            let identifier: String = arguments[k + 1..]
                .chars()
                .take_while(|c| is_ident(*c))
                .collect();
            found.push((identifier, line_of(&source.original, i)));
        }
    }
    found
}

/// The `stokesforge_…` identifiers written between backticks in the
/// catalog.
fn catalog_identifiers(catalog: &str) -> Vec<String> {
    catalog
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|token| token.starts_with("stokesforge_") && token.chars().all(is_ident))
        .map(str::to_string)
        .collect()
}

/// The deviations between the modal calls of the code and the catalog: an
/// identifier passed to a dialog and absent from the catalog, a catalog line without a call.
fn catalog_deviations(sources: &[SourceFile], catalog: &str, built_ids: &[&str]) -> Vec<String> {
    let in_catalog = catalog_identifiers(catalog);
    let mut deviations = Vec::new();
    let mut called = Vec::new();
    let mut literals = String::new();
    for file in sources {
        literals.push_str(&file.production().code_as_text());
        for (identifier, line) in identifiers_passed_to_dialogs(file) {
            if !in_catalog.contains(&identifier) {
                deviations.push(format!(
                    "src/{}:{line}: `{identifier}` passed to a dialog, absent from docs/windows.md",
                    file.path
                ));
            }
            called.push(identifier);
        }
    }
    for identifier in &in_catalog {
        let built_id = built_ids.contains(&identifier.as_str())
            && literals.contains(&format!("\"{identifier}\""));
        if !called.contains(identifier) && !built_id {
            deviations.push(format!(
                "docs/windows.md: `{identifier}` without a dialog call in the code"
            ));
        }
    }
    for built_id in built_ids {
        if !in_catalog.iter().any(|id| id == built_id) {
            deviations.push(format!(
                "`{built_id}` (built identifier) absent from docs/windows.md"
            ));
        }
    }
    deviations
}

/// The window catalog.
fn window_catalog() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("docs")
        .join("windows.md");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{} unreadable: {e}", path.display()))
}

/// Rule #300 (S-F11): `docs/windows.md` is the window catalog. Every
/// `stokesforge_…` identifier passed to a `modal_*` function appears in it, and
/// every catalog line has its call: a new window enters the catalog
/// in the same commit, a removed window leaves it. The identifiers built
/// before the call (`BUILT_IDENTIFIERS`) are checked as literals.
/// **Does not check** the sizes, the types nor the pages: they are left to
/// review.
#[test]
fn the_window_catalog_and_the_code_agree() {
    let sources = sources::sources();
    assert!(
        sources.iter().any(|f| f.path == "app/confirmations.rs"),
        "app/confirmations.rs not read: the guard would no longer see the blocking dialogs"
    );
    let deviations = catalog_deviations(&sources, &window_catalog(), &BUILT_IDENTIFIERS);
    assert!(deviations.is_empty(), "{deviations:?}");
}

/// The witness: an identifier passed to a dialog but absent from the catalog is
/// seen, under each modal function; a catalog line without a call is seen
/// too; a built identifier without a literal is seen too; a cataloged call,
/// a present built identifier, a definition, a comment
/// and test code pass.
#[test]
fn the_catalog_guard_sees_a_deviation() {
    let catalog = "| Window | `stokesforge_known` | `stokesforge_built` |";
    let built_id = ["stokesforge_built"];
    let base = "fn g() { let _ = \"stokesforge_built\"; }";
    let call = "fn h() { modal_dialog(egui::Id::new(\"stokesforge_known\")); }";
    let with_code = |code: &str| {
        vec![
            file("app/w.rs", code),
            file("app/c.rs", base),
            file("app/d.rs", call),
        ]
    };
    assert!(catalog_deviations(&with_code("fn f() {}"), catalog, &built_id).is_empty());
    for name in MODAL_CALLS {
        let code = format!("fn f() {{ {name}(ctx, egui::Id::new(\"stokesforge_unknown\"), t); }}");
        assert_eq!(
            catalog_deviations(&with_code(&code), catalog, &built_id).len(),
            1,
            "not seen: {name}"
        );
    }
    // A catalog line without a call.
    let alone = [file("app/c.rs", base)];
    assert_eq!(catalog_deviations(&alone, catalog, &built_id).len(), 1);
    // A built identifier without a literal in the code.
    let without_literal = [file("app/d.rs", call)];
    assert_eq!(
        catalog_deviations(&without_literal, catalog, &built_id).len(),
        1
    );
    for code in [
        "fn modal_dialog(ctx: &Context, id: Id) {}",
        "fn f() { // modal_alert(ctx, Id::new(\"stokesforge_unknown\"))\n }",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g() { modal_alert(Id::new(\"stokesforge_unknown\")); } }",
        "fn f() { modal_dialog_with(ctx, id, t, n); }",
    ] {
        assert!(
            catalog_deviations(&with_code(code), catalog, &built_id).is_empty(),
            "false positive: {code}"
        );
    }
}

/// The `ViewportBuilder::default()` of the production code outside
/// `app_logo.rs`, `path:line` (#388). A window built from it has no
/// application id: the desktop would not match it to its entry and icon.
fn bare_viewports(sources: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources {
        if file.path == "app_logo.rs" {
            continue;
        }
        let source = file.production();
        for i in 0..source.mask.len() {
            if starts_with_at(&source.mask, i, "ViewportBuilder::default") {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

#[test]
fn no_viewport_without_identity() {
    let offenders = bare_viewports(&sources::sources());
    assert!(
        offenders.is_empty(),
        "start a window from `app_logo::viewport()`, which sets the application id: {offenders:?}"
    );
}

/// The witness: a bare builder is seen, in any file; `app_logo.rs`, a comment
/// and test code pass.
#[test]
fn the_viewports_guard_sees_a_bare_builder() {
    for path in ["app/window_detach.rs", "main.rs"] {
        assert_eq!(
            bare_viewports(&[file(
                path,
                "fn f() { let v = egui::ViewportBuilder::default().with_title(t); }"
            )])
            .len(),
            1,
            "not seen in {path}"
        );
    }
    for (path, code) in [
        (
            "app_logo.rs",
            "fn f() { egui::ViewportBuilder::default(); }",
        ),
        ("app/a.rs", "fn f() {} // egui::ViewportBuilder::default()"),
        (
            "app/a.rs",
            "fn f() {}\n#[cfg(test)]\nmod tests { fn g() { ViewportBuilder::default(); } }",
        ),
    ] {
        assert!(
            bare_viewports(&[file(path, code)]).is_empty(),
            "false positive: {code}"
        );
    }
}

/// What a detached panel once used to work on a copy and to reach the root
/// (#475, L3): the request structs and their drains, the copies of the tree, the
/// selection and the console, the `queued_by` test accessor. `path:line` of each
/// use anywhere in `src/`, tests included (a comment or a string is blanked).
fn panel_copy_and_queue_names(sources: &[SourceFile]) -> Vec<String> {
    const FORBIDDEN: [&str; 13] = [
        "pm_requests",
        "pm_view_model",
        "om_view",
        "script_view",
        "queued_by",
        "DetachedProjectManagerRequests",
        "ObjectManagerRequests",
        "ScriptConsoleRequests",
        "ProjectManagerViewModel",
        "ObjectManagerModel",
        "ScriptConsoleModel",
        "drain_object_manager",
        "drain_script_console",
    ];
    let mut found = Vec::new();
    for file in sources {
        let source = mask_source(&file.text);
        for i in 0..source.mask.len() {
            if (i == 0 || !is_ident(source.mask[i - 1]))
                && FORBIDDEN.iter().any(|name| word_at(&source.mask, i, name))
            {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

#[test]
fn no_detached_panel_has_a_copy_or_a_queue() {
    let offenders = panel_copy_and_queue_names(&sources::sources());
    assert!(
        offenders.is_empty(),
        "a detached panel paints the shared state and applies its actions in its own \
         pass: no request struct, no drain, no copy of the tree, the selection or the \
         console, no `queued_by` (#475, L3): {offenders:?}"
    );
}

/// The witness: each name is seen; a comment, a string and a longer name pass.
#[test]
fn the_panel_guard_sees_every_name_of_the_queue() {
    for name in [
        "pm_requests",
        "pm_view_model",
        "om_view",
        "script_view",
        "queued_by",
        "DetachedProjectManagerRequests",
        "ObjectManagerRequests",
        "ScriptConsoleRequests",
        "ProjectManagerViewModel",
        "ObjectManagerModel",
        "ScriptConsoleModel",
        "drain_object_manager",
        "drain_script_console",
    ] {
        assert_eq!(
            panel_copy_and_queue_names(&[file(
                "app/a.rs",
                &format!("fn f(a: &A) {{ a.{name}(); }}")
            )])
            .len(),
            1,
            "not seen: {name}"
        );
    }
    for code in [
        "fn f() {} // pm_requests",
        "fn f() { let a = \"queued_by\"; }",
        "fn f() { om_viewport(); script_viewport(); }",
    ] {
        assert!(
            panel_copy_and_queue_names(&[file("app/a.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
}

// ---------------------------------------------------------------------------
// A panel or widget never names the central application (#667)
// ---------------------------------------------------------------------------

/// The panel files of `stokesforge-app` (paths relative to `src/`). Each takes
/// `&mut AppState` and what the shell passes, never the central struct. The
/// widget kit and the panel crates are covered by Cargo: `stokesforge-widgets`
/// (#669), `stokesforge-graph-properties` (#670, `curve_settings.rs`,
/// `color_bar_settings.rs` and the body of `plot_settings.rs` left this list
/// with it) and `stokesforge-analysis-forms` (#672, `analysis_forms.rs` left
/// this list) and `stokesforge-import-wizard` (#671: the body of the wizard and
/// of the Origin chooser, `import_to` and the grid left this list) cannot depend
/// on the shell. `app/plot_settings.rs`, `app/analysis_dialog.rs`,
/// `app/import_wizard.rs` and `app/origin_import.rs` stay: they are the windows
/// around the panels (`app/import_wizard/` holds their template windows).
/// `stokesforge-grid` (#700: the worksheet grid, its pick layer and its "Send to
/// Graph" entries left this list) is covered by Cargo too. Its only caller
/// `app/workbook.rs` is listed: it fills the grid's inputs record and names no
/// central struct.
const PANEL_FILES: [&str; 6] = [
    "app/workbook.rs",
    "app/plot_settings.rs",
    "app/import_wizard.rs",
    "app/origin_import.rs",
    "app/analysis_dialog.rs",
    "toolbar.rs",
];

/// Folders whose every file is a panel file (prefixes).
const PANEL_DIRS: [&str; 1] = ["app/import_wizard/"];

/// The central struct and the names that give access to it.
const CENTRAL_APP_NAMES: [&str; 7] = [
    "StokesForgeApp",
    "AppSlot",
    "WindowIdentity",
    "SharedApp",
    "AppGuard",
    "ServedApp",
    "lock_app_from_viewport",
];

/// `(missing, offenders)`: the listed entries that match no source (moved or
/// renamed: the list is stale), and `path:line` of each production use of a
/// central name in a panel file.
fn central_app_in_panels(sources: &[SourceFile]) -> (Vec<String>, Vec<String>) {
    let sources: Vec<&SourceFile> = sources
        .iter()
        .filter(|f| !f.path.starts_with("app-state/"))
        .collect();
    let mut missing = Vec::new();
    for path in PANEL_FILES {
        if !sources.iter().any(|f| f.path == path) {
            missing.push(path.to_string());
        }
    }
    for dir in PANEL_DIRS {
        if !sources.iter().any(|f| f.path.starts_with(dir)) {
            missing.push(dir.to_string());
        }
    }
    let mut offenders = Vec::new();
    for file in sources {
        if !PANEL_FILES.contains(&file.path.as_str())
            && !PANEL_DIRS.iter().any(|dir| file.path.starts_with(dir))
        {
            continue;
        }
        let source = file.production();
        for i in 0..source.mask.len() {
            if CENTRAL_APP_NAMES
                .iter()
                .any(|name| word_at(&source.mask, i, name))
            {
                offenders.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    (missing, offenders)
}

#[test]
fn no_panel_names_the_central_app() {
    let (missing, offenders) = central_app_in_panels(&sources::sources());
    assert!(
        missing.is_empty(),
        "listed panel files or folders match no source (moved or renamed? update the \
         list): {missing:?}"
    );
    assert!(
        offenders.is_empty(),
        "a panel or widget takes `&mut AppState` and what the shell passes, never \
         `StokesForgeApp` nor a handle to it (#667): {offenders:?}"
    );
}

/// The witness: a name in a listed file or folder is seen; the same code
/// elsewhere, in test code, a comment, a string or a longer name passes.
#[test]
fn the_central_app_guard_sees_a_panel_naming_it() {
    for (path, code) in [
        ("app/plot_settings.rs", "fn f(a: &mut StokesForgeApp) {}"),
        (
            "app/import_wizard/templates.rs",
            "impl StokesForgeApp { fn f(&self) {} }",
        ),
        ("toolbar.rs", "use crate::app::StokesForgeApp;"),
        ("toolbar.rs", "fn f(s: &SharedApp) {}"),
    ] {
        let (_, offenders) = central_app_in_panels(&[file(path, code)]);
        assert_eq!(offenders.len(), 1, "not seen: {path}: {code}");
        assert!(offenders[0].starts_with(&format!("src/{path}:1")));
    }
    for (path, code) in [
        ("app/menus.rs", "fn f(a: &mut StokesForgeApp) {}"),
        (
            "toolbar.rs",
            "#[cfg(test)] mod tests { use super::StokesForgeApp; }",
        ),
        ("toolbar.rs", "/// [`StokesForgeApp::ui`]\nfn f() {}"),
        ("toolbar.rs", "fn f() { let s = \"StokesForgeApp\"; }"),
        ("toolbar.rs", "fn f(a: StokesForgeAppState) {}"),
        ("app-state/toolbar.rs", "fn f(a: &StokesForgeApp) {}"),
    ] {
        let (_, offenders) = central_app_in_panels(&[file(path, code)]);
        assert!(offenders.is_empty(), "false positive: {path}: {code}");
    }
    let test_file = SourceFile {
        path: "toolbar.rs".to_string(),
        text: "fn f(a: &StokesForgeApp) {}".to_string(),
        is_test: true,
    };
    assert!(central_app_in_panels(&[test_file]).1.is_empty());
}

/// A stale list fails the guard: an entry that matches no source is reported.
#[test]
fn the_central_app_guard_reports_a_stale_list() {
    let sources: Vec<SourceFile> = PANEL_FILES
        .iter()
        .filter(|p| **p != "app/analysis_dialog.rs")
        .map(|p| file(p, "fn f() {}"))
        .chain([file("app/import_wizard/a.rs", "fn f() {}")])
        .collect();
    let (missing, _) = central_app_in_panels(&sources);
    assert_eq!(missing, vec!["app/analysis_dialog.rs".to_string()]);
    let sources: Vec<SourceFile> = PANEL_FILES.iter().map(|p| file(p, "fn f() {}")).collect();
    let (missing, _) = central_app_in_panels(&sources);
    assert_eq!(missing, vec!["app/import_wizard/".to_string()]);
}

// ---------------------------------------------------------------------------
// Standards moved from the widget kit's own tests (#669)
// ---------------------------------------------------------------------------

/// The lines that load an icon outside `widgets/icons.rs`, `src/path:line`
/// (comments excluded, tests included). `app/manual_pages.rs` is the one other
/// file allowed to name the icon folder: the test that keeps the manual's
/// copies identical (#367) reads the files themselves, it loads no icon.
fn icons_outside_component(sources: &[SourceFile]) -> Vec<String> {
    let mut offenders = Vec::new();
    for file in sources {
        if file.path == "widgets/icons.rs" || file.path == "app/manual_pages.rs" {
            continue;
        }
        for (index, line) in file.code().lines().enumerate() {
            if line.contains("assets/icons") || line.contains("stokesforge-icons") {
                offenders.push(format!("src/{}:{}", file.path, index + 1));
            }
        }
    }
    offenders
}

/// Guard of the standard: no icon is loaded outside the `icons` module of the
/// widget kit. All the sources are read, subdirectories included (#116).
#[test]
fn no_icon_outside_the_component() {
    let offenders = icons_outside_component(&sources::sources());
    assert!(
        offenders.is_empty(),
        "icon loaded outside icons.rs — use icons::icon_image / \
         icons::icon_button: {offenders:?}"
    );
}

/// The witness: an icon loaded in a module of `src/app/` is seen; a comment,
/// `icons.rs` itself and the exempt `manual_pages.rs` pass.
#[test]
fn the_icons_guard_sees_a_load_outside_the_component() {
    let sources = [
        file(
            "app/bar.rs",
            "// assets/icons\nconst X: &[u8] = include_bytes!(\"../../assets/icons/x.svg\");",
        ),
        file(
            "app/other.rs",
            "fn f() { image(\"stokesforge-icons://x\"); }",
        ),
        file("widgets/icons.rs", "const Y: &str = \"assets/icons\";"),
        file(
            "app/manual_pages.rs",
            "fn f() { let _ = \"../stokesforge-widgets/assets/icons\"; }",
        ),
    ];
    assert_eq!(
        icons_outside_component(&sources),
        ["src/app/bar.rs:2", "src/app/other.rs:1"]
    );
}

/// The lines that touch a `ScrollStyle` outside `widgets/theme.rs`,
/// `src/path:line` (comments excluded, tests included).
fn scroll_styles_outside_the_theme(sources: &[SourceFile]) -> Vec<String> {
    let mut offenders = Vec::new();
    for file in sources {
        if file.path == "widgets/theme.rs" {
            continue;
        }
        for (index, line) in file.code().lines().enumerate() {
            if line.contains("ScrollStyle") || line.contains(".scroll =") {
                offenders.push(format!("src/{}:{}", file.path, index + 1));
            }
        }
    }
    offenders
}

/// Guard of the standard: no file outside the theme builds or modifies a
/// `ScrollStyle`. A bar with a local style would escape the single setting of
/// the `SCROLL_BAR_*` constants.
#[test]
fn no_scroll_style_outside_the_theme() {
    let offenders = scroll_styles_outside_the_theme(&sources::sources());
    assert!(
        offenders.is_empty(),
        "scroll bar style built outside theme.rs — use \
         theme::scroll_style / theme::scroll_bar_allocated_width: {offenders:?}"
    );
}

/// The witness: a scroll style placed in a module of `src/app/` is seen; a
/// comment and `theme.rs` itself pass.
#[test]
fn the_scroll_guard_sees_a_style_outside_the_theme() {
    let sources = [
        file(
            "app/grid.rs",
            "// ScrollStyle\nfn f(s: &mut Style) {\n    s.spacing.scroll = ScrollStyle::thin();\n}",
        ),
        file("app/notes.rs", "fn f(s: &mut Spacing) { s.scroll = x; }"),
        file(
            "widgets/theme.rs",
            "fn scroll_style() -> ScrollStyle { todo!() }",
        ),
    ];
    assert_eq!(
        scroll_styles_outside_the_theme(&sources),
        ["src/app/grid.rs:3", "src/app/notes.rs:1"]
    );
}

/// The lines that call `.strong()` outside `widgets/theme.rs`.
fn egui_strong(sources: &[SourceFile]) -> Vec<String> {
    let mut offenders = Vec::new();
    for file in sources {
        if file.path == "widgets/theme.rs" {
            continue;
        }
        for (index, line) in file.code().lines().enumerate() {
            if line.contains(".strong()") || line.contains("ui.strong(") {
                offenders.push(format!("src/{}:{}", file.path, index + 1));
            }
        }
    }
    offenders
}

/// Guard of the bold: egui's `RichText::strong` / `Ui::strong` embolden
/// nothing (another color only); every bold goes through `theme::bold`.
#[test]
fn no_egui_strong_outside_the_theme() {
    let offenders = egui_strong(&sources::sources());
    assert!(
        offenders.is_empty(),
        "egui's `strong()` does not embolden — use theme::bold: {offenders:?}"
    );
}

/// The witness: a `.strong()` outside `theme.rs` is seen, `bold` is not.
#[test]
fn the_bold_guard_sees_a_strong() {
    let code = |code: &str| file("app/x.rs", code);
    assert_eq!(
        egui_strong(&[code("let t = RichText::new(a).strong();")]),
        ["src/app/x.rs:1"]
    );
    assert_eq!(egui_strong(&[code("ui.strong(a);")]), ["src/app/x.rs:1"]);
    assert!(egui_strong(&[code("ui.label(theme::bold(a));")]).is_empty());
}

/// #614: every text size field passes the size Auto stands for, so its list
/// opens on it. The calls of `auto_number_field` that name `TEXT_FORMAT_SIZE`
/// (production code), `src/path:line`; the import and `auto_number_field_effective`
/// are not calls.
fn text_size_fields_without_effective_size(sources: &[SourceFile]) -> Vec<String> {
    const NAME: &str = "auto_number_field";
    let mut found = Vec::new();
    for file in sources {
        let source = file.production();
        let mask = &source.mask;
        for i in 0..mask.len() {
            if !starts_with_at(mask, i, NAME) || (i > 0 && is_ident(mask[i - 1])) {
                continue;
            }
            let call: String = mask[i..].iter().take_while(|c| **c != ';').collect();
            let is_import = call.starts_with("auto_number_field,")
                || call.starts_with("auto_number_field}")
                || call.starts_with("auto_number_field_effective");
            let end = call.find(");").unwrap_or(call.len());
            if !is_import && call[..end].contains("TEXT_FORMAT_SIZE") {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

/// #614: a text size field without its effective size is refused, wherever it
/// is written. Witness: a field going back to `auto_number_field`.
#[test]
fn every_text_size_field_knows_its_effective_size() {
    let offenders = text_size_fields_without_effective_size(&sources::sources());
    assert!(
        offenders.is_empty(),
        "a text size field without its effective size \
         (use `auto_number_field_effective`): {offenders:?}"
    );
}

#[test]
fn the_text_size_guard_sees_a_field_without_its_effective_size() {
    let sources = [
        file(
            "app/x.rs",
            "fn f() { auto_number_field(ui, id, &quantities::TEXT_FORMAT_SIZE, &mut v); }",
        ),
        file(
            "app/y.rs",
            "use number_field::{auto_number_field, quantities::TEXT_FORMAT_SIZE};\n\
             fn f() { auto_number_field_effective(ui, id, &quantities::TEXT_FORMAT_SIZE, 11.0); }\n\
             fn g() { auto_number_field(ui, id, &quantities::LINE_WIDTH, &mut v); }\n\
             #[cfg(test)]\nmod tests { fn h() { auto_number_field(ui, &quantities::TEXT_FORMAT_SIZE); } }",
        ),
    ];
    assert_eq!(
        text_size_fields_without_effective_size(&sources),
        ["src/app/x.rs:1"]
    );
}

// ---------------------------------------------------------------------------
// No ordinary draft field in a function that holds a target page (#706)
// ---------------------------------------------------------------------------

/// The draft fields a target page draws through its own methods
/// (`stokesforge_widgets::target_page::DraftFields`): called as a free function
/// they would give the field an identifier without the target (#498).
/// `slider_field` is absent on purpose: it is the extension parameter slider,
/// whose number field is `number_field` (listed) and which no target page draws.
const ORDINARY_DRAFT_FIELDS: [&str; 7] = [
    "number_field",
    "number_field_checked",
    "auto_number_field",
    "auto_number_field_effective",
    "font_field",
    "edit_text",
    "edit_text_hinted",
];

/// The names that make a function a **holder** when its signature carries them:
/// the page, or the kit trait a helper shared with ordinary pages is generic over.
const PAGE_NAMES: [&str; 2] = ["TargetPage", "DraftFields"];

/// The unit type an ordinary page hands to such a shared helper.
const PLAIN_PAGE: &str = "Plain";

fn names_word(text: &str, word: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    (0..chars.len()).any(|i| word_at(&chars, i, word))
}

/// The ordinary draft fields called as free functions in `text` (a body of the
/// mask): `name(` or `path::name(`, a turbofish allowed. A method call
/// (`page.number_field(`) and a module segment (`number_field::format_value(`)
/// are not.
fn ordinary_draft_calls(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !is_ident(chars[i]) || (i > 0 && is_ident(chars[i - 1])) {
            i += 1;
            continue;
        }
        let word = ident_at(&chars, i);
        let start = i;
        i += word.chars().count();
        if !ORDINARY_DRAFT_FIELDS.contains(&word.as_str()) {
            continue;
        }
        let mut after = i;
        while chars.get(after).is_some_and(|c| c.is_whitespace()) {
            after += 1;
        }
        if starts_with_at(&chars, after, "::<") {
            if let Some(close) = chars[after..].iter().position(|c| *c == '>') {
                after += close + 1;
                while chars.get(after).is_some_and(|c| c.is_whitespace()) {
                    after += 1;
                }
            }
        }
        if chars.get(after) == Some(&'(') && !matches!(before_kind(&chars, start), Before::Dot) {
            found.push(word);
        }
    }
    found
}

/// One production function of a crate, for the target page guard.
struct PageFunction {
    name: String,
    at: String,
    /// The signature names the page or the kit trait.
    page_in_signature: bool,
    holder: bool,
    plain: bool,
    ordinary: Vec<String>,
    text: String,
}

/// The crate a source belongs to, for "same-crate": the longest prefix, the shell
/// has none.
fn crate_of(path: &str) -> &'static str {
    [
        sources::WIDGETS_PREFIX,
        sources::UI_MEMORY_PREFIX,
        sources::SHARED_PIECES_PREFIX,
        sources::GRAPH_PROPERTIES_PREFIX,
        sources::ANALYSIS_FORMS_PREFIX,
        sources::IMPORT_WIZARD_PREFIX,
        sources::GRID_PREFIX,
        sources::STATE_PREFIX,
    ]
    .into_iter()
    .find(|prefix| path.starts_with(prefix))
    .unwrap_or("")
}

/// #706: a function that **holds a target page** draws every draft field through
/// it. A holder is a production function whose signature names `TargetPage` or
/// `DraftFields`, or whose body holds `TargetPage::`. Rule 1: a holder calls no
/// ordinary draft field as a free function and names no `Plain`. Rule 2: a
/// holder calls no function of its crate that has no page in its signature and
/// whose call closure reaches an ordinary draft field (a helper `rows(form)`
/// that draws a field would hand the target page a field without its target).
/// `src/path:line (fn name)` with the reason; short-name matches may overreach,
/// never miss. Not seen: a page that never creates its `TargetPage`, a raw
/// `TextEdit`, a closure handed to another crate, and a holder calling a
/// function of another crate (the kit, the shared pieces) that draws an
/// ordinary draft field: rule 2 stops at the crate boundary.
fn ordinary_fields_in_target_pages(sources: &[SourceFile]) -> Vec<String> {
    let mut by_crate: std::collections::BTreeMap<&'static str, Vec<PageFunction>> =
        Default::default();
    for file in sources {
        let source = file.production();
        for (position, qualified) in functions(&source.mask) {
            let Some((start, end)) = body(&source.mask, position) else {
                continue;
            };
            let signature: String = source.mask[position..start].iter().collect();
            let text: String = source.mask[start..=end].iter().collect();
            let page_in_signature = PAGE_NAMES.iter().any(|name| names_word(&signature, name));
            by_crate
                .entry(crate_of(&file.path))
                .or_default()
                .push(PageFunction {
                    name: short_name(&qualified).to_string(),
                    at: format!("src/{}:{}", file.path, line_of(&source.original, position)),
                    page_in_signature,
                    holder: page_in_signature || text.contains("TargetPage::"),
                    plain: names_word(&signature, PLAIN_PAGE) || names_word(&text, PLAIN_PAGE),
                    ordinary: ordinary_draft_calls(&text),
                    text,
                });
        }
    }
    let mut found = Vec::new();
    for functions in by_crate.values() {
        let names: std::collections::BTreeSet<String> =
            functions.iter().map(|f| f.name.clone()).collect();
        // Name -> names it mentions, then the names whose closure reaches an
        // ordinary draft field (merged by name, as the door guard does).
        let mut mentions: std::collections::BTreeMap<&str, std::collections::BTreeSet<String>> =
            Default::default();
        let mut reaches: std::collections::BTreeSet<&str> = Default::default();
        for function in functions {
            let entry = mentions.entry(&function.name).or_default();
            for (word, _, _) in door_mentions(&function.text, &names) {
                if word != function.name {
                    entry.insert(word);
                }
            }
            if !function.ordinary.is_empty() {
                reaches.insert(&function.name);
            }
        }
        loop {
            let before = reaches.len();
            for (name, called) in &mentions {
                if called.iter().any(|word| reaches.contains(word.as_str())) {
                    reaches.insert(*name);
                }
            }
            if reaches.len() == before {
                break;
            }
        }
        // A name is "pageless" when some definition of it has no page in its
        // signature: a holder that calls it hands it no page.
        let pageless: std::collections::BTreeSet<&str> = functions
            .iter()
            .filter(|f| !f.page_in_signature)
            .map(|f| f.name.as_str())
            .collect();
        for function in functions.iter().filter(|f| f.holder) {
            if let Some(call) = function.ordinary.first() {
                found.push(format!(
                    "{} (`{}`): free call to `{call}` in a function that holds a target page",
                    function.at, function.name
                ));
            }
            if function.plain {
                found.push(format!(
                    "{} (`{}`): `{PLAIN_PAGE}` in a function that holds a target page",
                    function.at, function.name
                ));
            }
            let called = &mentions[function.name.as_str()];
            for word in called {
                if pageless.contains(word.as_str()) && reaches.contains(word.as_str()) {
                    found.push(format!(
                        "{} (`{}`): calls `{word}`, which has no page and reaches an ordinary draft field",
                        function.at, function.name
                    ));
                }
            }
        }
    }
    found
}

/// #706: no function that holds a target page draws an ordinary draft field.
/// The page's methods have the free functions' names and arguments, so the fix
/// is `page.number_field(…)`. Witness: one `page.number_field_checked` of
/// `axis_scale_rows` written back as the free function.
#[test]
fn no_ordinary_draft_field_in_a_function_that_holds_a_target_page() {
    let sources = sources::sources();
    let offenders = ordinary_fields_in_target_pages(&sources);
    assert!(
        offenders.is_empty(),
        "a target page draws its draft fields through its `TargetPage` \
         (`stokesforge_widgets::target_page::DraftFields`), never through the free \
         function: {offenders:#?}"
    );
    // The guard has something to hold: the pages of Graph Properties, the bar
    // and the Page Layout box are holders.
    for (holder, call) in [
        ("axis_scale_rows", "page.number_field_checked("),
        ("series_style_editor", "page.number_field("),
        ("box_controls", "page.number_field("),
        ("text_format_contents", "page.font_field("),
    ] {
        assert!(
            unique_function(&sources, holder).body.contains(call),
            "{holder}: expected to draw through its page (`{call}`)"
        );
    }
}

#[test]
fn the_target_page_guard_sees_an_ordinary_field_in_a_holder() {
    let holder =
        |body: &str| format!("fn page_rows(page: &TargetPage<'_>, ui: &mut Ui) {{ {body} }}");
    for (what, code) in [
        ("a free call", holder("number_field(ui, \"a\", &mut v, &q);")),
        (
            "a free text field",
            holder("edit_text(ui, \"a\", 80.0, \"1\", read);"),
        ),
        (
            "a free hinted text field",
            holder("edit_text_hinted(ui, \"a\", 80.0, \"1\", \"\", read);"),
        ),
        (
            "a free call to the checked field",
            holder("number_field_checked(ui, \"a\", &mut v, &q, &c);"),
        ),
        (
            "a full path",
            holder("stokesforge_widgets::number_field::number_field(ui, \"a\", &mut v, &q);"),
        ),
        ("a turbofish", holder("number_field::<f64>(ui, \"a\", &mut v, &q);")),
        (
            "the font field",
            holder("stokesforge_widgets::font_list::font_field(ui, \"a\", 1.0, None, None);"),
        ),
        (
            "a page made in the body, field in a closure",
            "fn bar(ui: &mut Ui) { let page = TargetPage::keyed(1); \
             row(|ui| { auto_number_field(ui, \"a\", &mut v, &q, \"\"); }); }"
                .to_string(),
        ),
        (
            "the trait, generic",
            "fn shared(kit: &impl DraftFields, ui: &mut Ui) { auto_number_field(ui, \"a\", &mut v, &q, \"\"); }"
                .to_string(),
        ),
        (
            "Plain in a holder",
            holder("shared(&Plain, ui);"),
        ),
    ] {
        assert_eq!(
            ordinary_fields_in_target_pages(&[file("app/a.rs", &code)]).len(),
            1,
            "not seen: {what}"
        );
    }
}

#[test]
fn the_target_page_guard_sees_a_pageless_helper_that_draws_a_field() {
    let sources = [
        file(
            "app/a.rs",
            "fn page_rows(page: &TargetPage<'_>, ui: &mut Ui) { rows(ui); }\n\
             fn rows(ui: &mut Ui) { number_field(ui, \"a\", &mut v, &q); }",
        ),
        file(
            "app/b.rs",
            "fn deep(ui: &mut Ui) { let page = TargetPage::keyed(1); outer(ui); }\n\
             fn outer(ui: &mut Ui) { inner(ui); }\n\
             fn inner(ui: &mut Ui) { auto_number_field(ui, \"a\", &mut v, &q, \"\"); }",
        ),
    ];
    let offenders = ordinary_fields_in_target_pages(&sources);
    assert_eq!(offenders.len(), 2, "{offenders:?}");
    assert!(offenders[0].contains("calls `rows`"), "{offenders:?}");
    assert!(offenders[1].contains("calls `outer`"), "{offenders:?}");
}

#[test]
fn the_target_page_guard_lets_a_page_method_and_other_code_pass() {
    for code in [
        // the page's own methods, in a closure too
        "fn page_rows(page: &TargetPage<'_>, ui: &mut Ui) { row(|ui| { page.number_field(ui, \"a\", &mut v, &q); }); }",
        "fn shared(kit: &impl DraftFields, ui: &mut Ui) { kit.auto_number_field_effective(ui, \"a\", &mut v, &q, \"\", None); }",
        // no page: an ordinary page draws the free function, and hands `Plain` on
        "fn ordinary(ui: &mut Ui) { number_field(ui, \"a\", &mut v, &q); shared(&Plain, ui); }",
        // a holder that formats, or names a module segment
        "fn page_rows(page: &TargetPage<'_>) { format_value(1.0, 2); \
         stokesforge_widgets::number_field::format_value(1.0, 2); }",
        // a helper with the page in its signature may draw (it is a holder, judged itself)
        "fn page_rows(page: &TargetPage<'_>, ui: &mut Ui) { rows(page, ui); }\n\
         fn rows(page: &TargetPage<'_>, ui: &mut Ui) { page.number_field(ui, \"a\", &mut v, &q); }",
        // test code is not production
        "fn page_rows(page: &TargetPage<'_>) {}\n#[cfg(test)]\nmod tests { fn t(page: &TargetPage<'_>) { number_field(ui, \"a\", &mut v, &q); } }",
    ] {
        let offenders = ordinary_fields_in_target_pages(&[file("app/a.rs", code)]);
        assert!(offenders.is_empty(), "false positive: {code}: {offenders:?}");
    }
    // Same name in another crate is not a same-crate call.
    let sources = [
        file(
            "app/a.rs",
            "fn page_rows(page: &TargetPage<'_>, ui: &mut Ui) { rows(ui); }",
        ),
        file(
            "widgets/b.rs",
            "fn rows(ui: &mut Ui) { number_field(ui, \"a\", &mut v, &q); }",
        ),
    ];
    assert!(ordinary_fields_in_target_pages(&sources).is_empty());
}

// ---------------------------------------------------------------------------
// A5: the `pub` items of each UI crate stay capped (#669)
// ---------------------------------------------------------------------------

/// The maximum number of `pub` items of each UI crate, by source prefix: the
/// shell (no prefix), the widget kit, the shared pieces, the Graph Properties
/// panel, the Analysis body panel, the Import wizard panel, the worksheet grid and the test helpers. An exact number, so a
/// crate that grows **or shrinks** changes it, visibly in review: going over
/// means a new door into the crate. A later UI crate adds its line here.
const PUB_CAPS: [(&str, usize); 9] = [
    ("", 136),
    ("widgets/", 310),
    ("shared-pieces/", 50),
    ("graph-properties/", 20),
    ("analysis-forms/", 11),
    ("import-wizard/", 9),
    ("grid/", 25),
    ("ui-testkit/", 25),
    ("ui-memory/", 19),
];

/// The number of `pub` items (a `pub` not followed by `(`: `pub(crate)`,
/// `pub(super)` and `pub(in …)` do not count) of the production code of each
/// prefix of [`PUB_CAPS`]. The test helpers are test code by nature: they are
/// read whole, only their comments blanked.
fn pub_items_by_prefix(sources: &[SourceFile]) -> Vec<(&'static str, usize)> {
    let mut counts: Vec<(&'static str, usize)> = PUB_CAPS.iter().map(|(p, _)| (*p, 0)).collect();
    for file in sources {
        if file.path.starts_with(sources::STATE_PREFIX) {
            continue;
        }
        let source = if file.path.starts_with(sources::TESTKIT_PREFIX) {
            mask_source(&file.text)
        } else {
            file.production()
        };
        let mask = &source.mask;
        let found = (0..mask.len())
            .filter(|i| word_at(mask, *i, "pub"))
            .filter(|i| {
                let mut j = i + 3;
                while mask.get(j).is_some_and(|c| c.is_whitespace()) {
                    j += 1;
                }
                mask.get(j) != Some(&'(')
            })
            .count();
        // The longest prefix that matches; the shell has none.
        let owner = counts
            .iter()
            .enumerate()
            .filter(|(_, (prefix, _))| file.path.starts_with(prefix))
            .max_by_key(|(_, (prefix, _))| prefix.len())
            .map(|(index, _)| index)
            .expect("the shell prefix matches everything");
        counts[owner].1 += found;
    }
    counts
}

/// A5 (#660, #669): the `pub` surface of each UI crate is fixed. A new `pub`
/// item raises the number in `PUB_CAPS`, which a reviewer sees; a kit item that
/// only a test needs stays `pub(crate)` and its assertion moves into its own
/// crate.
#[test]
fn pub_items_stay_capped() {
    let counts = pub_items_by_prefix(&sources::sources());
    let wrong: Vec<String> = counts
        .iter()
        .zip(PUB_CAPS)
        .filter(|((_, count), (_, cap))| count != cap)
        .map(|((prefix, count), (_, cap))| format!("`{prefix}`: {count} `pub` items, cap {cap}"))
        .collect();
    assert!(
        wrong.is_empty(),
        "the number of `pub` items changed: set the new number in PUB_CAPS, \
         and say in review why the crate opens (or closes) a door: {wrong:?}"
    );
}

/// The witnesses of A5: a `pub fn` counts, `pub(crate)` does not, a `pub` under
/// `#[cfg(test)]` does not, and the test helpers are counted whole.
#[test]
fn the_pub_cap_counts_pub_items_only() {
    let counts = |files: &[SourceFile]| {
        pub_items_by_prefix(files)
            .into_iter()
            .map(|(_, n)| n)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        counts(&[file("app/a.rs", "pub fn f() {}")]),
        [1, 0, 0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(
        counts(&[file(
            "app/a.rs",
            "pub(crate) fn f() {}\npub(super) fn g() {}\npub(in crate::app) struct S;\n// pub fn h()\nconst T: &str = \"pub fn\";"
        )]),
        [0, 0, 0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(
        counts(&[file(
            "widgets/a.rs",
            "#[cfg(test)]\nmod tests { pub fn f() {} }\npub struct S { pub x: u8, y: u8 }"
        )]),
        [0, 2, 0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(
        counts(&[file(
            "shared-pieces/a.rs",
            "pub struct S { pub x: u8 }\npub(super) fn f() {}"
        )]),
        [0, 0, 2, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(
        counts(&[file(
            "graph-properties/a.rs",
            "pub fn f() {}\nfn g() {}\npub(super) fn h() {}"
        )]),
        [0, 0, 0, 1, 0, 0, 0, 0, 0]
    );
    assert_eq!(
        counts(&[file(
            "analysis-forms/a.rs",
            "pub fn f() {}\npub(crate) struct S { pub(crate) x: u8 }\nfn g() {}"
        )]),
        [0, 0, 0, 0, 1, 0, 0, 0, 0]
    );
    assert_eq!(
        counts(&[file(
            "import-wizard/a.rs",
            "pub fn f() {}\npub(crate) struct S { pub(crate) x: u8 }\nfn g() {}"
        )]),
        [0, 0, 0, 0, 0, 1, 0, 0, 0]
    );
    assert_eq!(
        counts(&[file(
            "grid/a.rs",
            "pub struct S { pub x: u8 }\npub(super) fn f() {}\nfn g() {}"
        )]),
        [0, 0, 0, 0, 0, 0, 2, 0, 0]
    );
    assert_eq!(
        counts(&[
            file("ui-testkit/lib.rs", "pub fn context() {}"),
            file("app-state/state.rs", "pub fn not_a_ui_crate() {}"),
        ]),
        [0, 0, 0, 0, 0, 0, 0, 1, 0]
    );
    assert_eq!(
        counts(&[file("ui-memory/lib.rs", "pub struct Slot;")]),
        [0, 0, 0, 0, 0, 0, 0, 0, 1]
    );
}

// ---------------------------------------------------------------------------
// A panel crate and the shell share no egui memory key, no panel crate names
// another (#670)
// ---------------------------------------------------------------------------

/// The source prefixes of the panel crates (as in [`PUB_CAPS`]): their code
/// exchanges nothing with the rest of the application through egui memory.
const PANEL_PREFIXES: [&str; 4] = [
    "graph-properties/",
    "analysis-forms/",
    "import-wizard/",
    "grid/",
];

/// The panel crates, by package name. A new panel crate is added here (and its
/// prefix to [`PANEL_PREFIXES`] and [`PUB_CAPS`]).
const PANEL_CRATES: [&str; 4] = [
    "stokesforge-graph-properties",
    "stokesforge-analysis-forms",
    "stokesforge-import-wizard",
    "stokesforge-grid",
];

/// The crates below the panels that never name one: the widget kit and the
/// shared pieces (a piece two surfaces draw belongs to none of them).
const BELOW_PANEL_CRATES: [&str; 2] = ["stokesforge-widgets", "stokesforge-shared-pieces"];

/// The string a `const NAME: &str = "…";` of `code` holds, by name.
fn str_consts(code: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for line in code.lines() {
        let line = line.trim_start();
        let line = line.strip_prefix("pub(super) ").unwrap_or(line);
        let line = line.strip_prefix("pub(crate) ").unwrap_or(line);
        let Some(rest) = line.strip_prefix("const ") else {
            continue;
        };
        let Some((name, value)) = rest.split_once(": &str =") else {
            continue;
        };
        let value = value.trim();
        if let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix("\";")) {
            found.push((name.trim().to_string(), inner.to_string()));
        }
    }
    found
}

/// The keys written in the `Id::new(…)` calls of one production source: the
/// string literals inside the parentheses, and the value of a `&str` constant
/// of the same file named there. `(key, line)`.
fn id_new_keys(file: &SourceFile) -> Vec<(String, usize)> {
    let source = file.production();
    let code: String = source.code.iter().collect();
    let consts = str_consts(&code);
    let mut keys = Vec::new();
    for i in 0..source.mask.len() {
        if !starts_with_at(&source.mask, i, "Id::new(") || (i > 0 && is_ident(source.mask[i - 1])) {
            continue;
        }
        let open = i + "Id::new".len();
        let Some(close) = closing(&source.mask, open) else {
            continue;
        };
        let line = line_of(&source.original, i);
        let span: String = source.code[open..=close].iter().collect();
        // The literals, then the names of the constants.
        let mut rest = span.as_str();
        while let Some(start) = rest.find('"') {
            let tail = &rest[start + 1..];
            let mut end = None;
            let mut escaped = false;
            for (offset, c) in tail.char_indices() {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    end = Some(offset);
                    break;
                }
            }
            let Some(end) = end else { break };
            keys.push((tail[..end].to_string(), line));
            rest = &tail[end + 1..];
        }
        let outside: String = {
            // The span without its literals, to read the identifiers.
            let mut out = String::new();
            let mut in_string = false;
            let mut escaped = false;
            for c in span.chars() {
                if in_string {
                    if escaped {
                        escaped = false;
                    } else if c == '\\' {
                        escaped = true;
                    } else if c == '"' {
                        in_string = false;
                    }
                } else if c == '"' {
                    in_string = true;
                } else {
                    out.push(c);
                }
            }
            out
        };
        for word in outside
            .split(|c: char| !is_ident(c))
            .filter(|w| !w.is_empty())
        {
            if let Some((_, value)) = consts.iter().find(|(name, _)| name == word) {
                keys.push((value.clone(), line));
            }
        }
    }
    keys
}

/// `path:line` of every key of an `Id::new(…)` of a panel crate that another
/// source (the shell, the kit, a shared piece, another panel) also writes in an
/// `Id::new(…)`: the two sides would exchange through egui memory.
fn shared_memory_keys(sources: &[SourceFile]) -> Vec<String> {
    let is_panel = |path: &str| PANEL_PREFIXES.iter().any(|prefix| path.starts_with(prefix));
    let mut written: Vec<(&str, String, usize)> = Vec::new();
    for file in sources {
        if file.path.starts_with(sources::STATE_PREFIX)
            || file.path.starts_with(sources::TESTKIT_PREFIX)
        {
            continue;
        }
        for (key, line) in id_new_keys(file) {
            written.push((file.path.as_str(), key, line));
        }
    }
    let mut offenders = Vec::new();
    for (path, key, line) in &written {
        if !is_panel(path) {
            continue;
        }
        let other = written.iter().find(|(other_path, other_key, _)| {
            other_key == key
                && (!is_panel(other_path)
                    || PANEL_PREFIXES
                        .iter()
                        .any(|prefix| other_path.starts_with(prefix) != path.starts_with(prefix)))
        });
        if let Some((other_path, _, other_line)) = other {
            offenders.push(format!(
                "src/{path}:{line} (\"{key}\", also in src/{other_path}:{other_line})"
            ));
        }
    }
    offenders
}

/// A3 (#670): what a panel crate keeps in egui memory is its own. A key that
/// the shell, the kit or another panel also writes is a channel between the two
/// sides, and a panel and the shell exchange through parameters and returns
/// only. Not seen here: a key reached through a function (`MEMORY_DOORS`,
/// `every_memory_door_of_a_panel_crate_is_listed`) or a drag payload
/// (`PANEL_DRAG_PAYLOADS`).
#[test]
fn no_egui_memory_key_is_shared_with_a_panel_crate() {
    let offenders = shared_memory_keys(&sources::sources());
    assert!(
        offenders.is_empty(),
        "a panel crate and another source write the same egui memory key: pass it \
         as a parameter or a return value instead (#670): {offenders:?}"
    );
    for prefix in PANEL_PREFIXES {
        assert!(
            sources::sources()
                .iter()
                .any(|f| f.path.starts_with(prefix) && !id_new_keys(f).is_empty()),
            "the panel crate `{prefix}` has no `Id::new` key: the reader sees nothing"
        );
    }
}

/// The witness: the same literal in `Id::new` in a panel file and in a shell
/// file is one offender, whether written as a literal, inside a tuple or through
/// a constant; the same key in two shell files, a different key, test code and
/// a comment are not.
#[test]
fn the_memory_key_guard_sees_a_key_shared_with_a_panel_crate() {
    let panel = |code: &str| file("graph-properties/a.rs", code);
    let shell = |code: &str| file("app/b.rs", code);
    for (panel_code, shell_code) in [
        (
            "fn f() { Id::new(\"k\"); }",
            "fn g() { egui::Id::new(\"k\"); }",
        ),
        (
            "fn f() { Id::new(\"k\"); }",
            "fn g() { egui::Id::new((\"k\", 1)); }",
        ),
        (
            "const KEY: &str = \"k\";\nfn f() { Id::new(KEY); }",
            "fn g() { Id::new(\"k\"); }",
        ),
    ] {
        let offenders = shared_memory_keys(&[panel(panel_code), shell(shell_code)]);
        assert_eq!(offenders.len(), 1, "not seen: {panel_code} / {shell_code}");
        assert!(offenders[0].starts_with("src/graph-properties/a.rs:"));
    }
    for (panel_code, shell_code) in [
        (
            "fn f() { Id::new(\"k\"); }",
            "fn g() { Id::new(\"other\"); }",
        ),
        (
            "fn f() { Id::new(\"k\"); }",
            "#[cfg(test)]\nmod tests { fn g() { Id::new(\"k\"); } }",
        ),
        ("fn f() { Id::new(\"k\"); }", "// Id::new(\"k\")\nfn g() {}"),
        (
            "fn f() { Id::new(\"k\"); }",
            "fn g() { let s = \"Id::new(k)\"; }",
        ),
        ("fn f() { MyId::new(\"k\"); }", "fn g() { Id::new(\"k\"); }"),
    ] {
        let offenders = shared_memory_keys(&[panel(panel_code), shell(shell_code)]);
        assert!(
            offenders.is_empty(),
            "false positive: {panel_code} / {shell_code}"
        );
    }
    // Two panel crates sharing a key are offenders too, one per side.
    let offenders = shared_memory_keys(&[
        file("graph-properties/a.rs", "fn f() { Id::new(\"k\"); }"),
        file("analysis-forms/b.rs", "fn g() { Id::new(\"k\"); }"),
    ]);
    assert_eq!(offenders.len(), 2, "{offenders:?}");
    // Two shell files sharing a key is the shell's own business.
    assert!(shared_memory_keys(&[
        file("app/a.rs", "fn f() { Id::new(\"k\"); }"),
        file("app/b.rs", "fn g() { Id::new(\"k\"); }"),
    ])
    .is_empty());
    // The string a constant holds, whatever its visibility.
    assert_eq!(
        str_consts("pub(super) const A: &str = \"a\";\nconst B: &str = \"b\";\nconst C: u8 = 1;"),
        [
            ("A".to_string(), "a".to_string()),
            ("B".to_string(), "b".to_string())
        ]
    );
}

/// The egui memory keys the shared pieces may hold. `theme_group_open` is the
/// fold state of a group in the theme picker, read and written by the picker
/// alone. The drag state of `object_dnd` is not here: the shell owns it and
/// lends it as a parameter (#698).
const SHARED_PIECES_KEYS: [&str; 1] = ["theme_group_open"];

/// `(offenders, stale)`: `path:line` of every egui memory key (as the A3 guard
/// reads them) in a `shared-pieces/` production source that `allowed` does not
/// list, and the allowed keys no source holds any more.
fn shared_pieces_keys(sources: &[SourceFile], allowed: &[&str]) -> (Vec<String>, Vec<String>) {
    let mut offenders = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for file in sources {
        if !file.path.starts_with(sources::SHARED_PIECES_PREFIX) {
            continue;
        }
        for (key, line) in id_new_keys(file) {
            if allowed.contains(&key.as_str()) {
                seen.push(key);
            } else {
                offenders.push(format!("src/{}:{line} (\"{key}\")", file.path));
            }
        }
    }
    let stale = allowed
        .iter()
        .filter(|key| !seen.iter().any(|s| s == *key))
        .map(|key| key.to_string())
        .collect();
    (offenders, stale)
}

/// A3, the blind spot (#670): a shared piece keeps no egui memory key, because
/// the A3 guard cannot see who else writes it through the piece's functions.
/// The listed exceptions are [`SHARED_PIECES_KEYS`].
#[test]
fn no_egui_memory_key_lives_in_a_shared_piece() {
    let (offenders, stale) = shared_pieces_keys(&sources::sources(), &SHARED_PIECES_KEYS);
    assert!(
        offenders.is_empty(),
        "a shared piece keeps an egui memory key not in SHARED_PIECES_KEYS: pass the \
         state as a parameter or a return value: {offenders:?}"
    );
    assert!(
        stale.is_empty(),
        "SHARED_PIECES_KEYS lists a key no shared piece holds any more (remove \
         the entry): {stale:?}"
    );
}

/// The witness: a key in a planted shared-pieces file is an offender, an allowed
/// one is not, an allowed key nobody holds is stale; keys elsewhere, in test
/// code and in comments are not this guard's business.
#[test]
fn the_shared_piece_key_guard_sees_a_key_and_a_stale_entry() {
    let piece = |code: &str| file("shared-pieces/a.rs", code);
    let (offenders, stale) = shared_pieces_keys(&[piece("fn f() { Id::new(\"x\"); }")], &[]);
    assert_eq!(offenders.len(), 1);
    assert!(stale.is_empty());
    let allowed = ["x"];
    let (offenders, stale) = shared_pieces_keys(
        &[piece("const K: &str = \"x\";\nfn f() { Id::new(K); }")],
        &allowed,
    );
    assert!(offenders.is_empty() && stale.is_empty());
    let (offenders, stale) = shared_pieces_keys(&[piece("fn f() {}")], &allowed);
    assert!(offenders.is_empty());
    assert_eq!(stale, ["x"]);
    let (offenders, _) = shared_pieces_keys(
        &[
            file("app/a.rs", "fn f() { Id::new(\"x\"); }"),
            piece("#[cfg(test)]\nmod t { fn f() { Id::new(\"y\"); } }\n// Id::new(\"z\")"),
        ],
        &[],
    );
    assert!(offenders.is_empty());
}

// ---------------------------------------------------------------------------
// The doors of a panel crate into egui memory, the drag payloads it sets (#698)
// ---------------------------------------------------------------------------

/// The source prefixes the door guards cover (#698, D3; #702): the panel crates,
/// the shared pieces and the widget kit.
fn door_prefixes() -> Vec<&'static str> {
    let mut prefixes = PANEL_PREFIXES.to_vec();
    prefixes.push(sources::SHARED_PIECES_PREFIX);
    prefixes.push(sources::WIDGETS_PREFIX);
    prefixes
}

/// What a listed door is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DoorKind {
    /// A drawing entry or body of a panel, a shared piece or the widget kit:
    /// reaches the crate's own state, keyed privately or derived from the id the
    /// caller gives, which nothing else reads. Listed in [`OWN_STATE_DOORS`].
    Entry,
    /// Reads a key the crate owns, for another crate. Listed in [`MEMORY_DOORS`].
    Read,
    /// Writes a key the crate owns, for another crate. Listed in [`MEMORY_DOORS`].
    Write,
    /// Removes a key the crate owns, for another crate. Listed in [`MEMORY_DOORS`].
    Clear,
}

/// The egui-memory calls the door guard looks for in a function body, as text:
/// the direct accesses of the crates not migrated yet (#702). The egui
/// drag-and-drop state (#710) is read by `MEMORY_WORDS` and `has_drag_call`.
const MEMORY_MARKERS: [&str; 9] = [
    "get_temp",
    "insert_temp",
    "remove_temp",
    "get_persisted",
    "insert_persisted",
    "data_mut(",
    ".data(",
    ".data.",
    "remove::<",
];

/// What reaches egui memory through `stokesforge-ui-memory` (#702): the three
/// storage types written with their turbofish (`Slot::<K>::get`, every call site
/// of the repo does; a bare `Slot` is also the name of a foreign enum, as in
/// `analysis_preview::Slot`) and the two functions on egui's own state as whole
/// identifiers. `SlotKey` or `slot` alone is no marker. A file never renames them
/// (`every_ui_memory_import_keeps_its_names`).
const MEMORY_TURBOFISH: [&str; 3] = ["Slot", "Mailbox", "PassLocal"];
const MEMORY_WORDS: [&str; 3] = ["forget_scroll_areas", "set_panel_state", "DragAndDrop"];

/// Does `text` call an egui drag-and-drop function (#710): an identifier that
/// starts with `dnd_` (`dnd_hover_payload`, `dnd_set_drag_payload`; the start of
/// the identifier only, `object_dnd` and `project_dnd` are module names) or
/// `dragged_id`, followed by `(` or `::<`? A variable of that name is no call.
fn has_drag_call(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if !is_ident(chars[i]) || (i > 0 && is_ident(chars[i - 1])) {
            i += 1;
            continue;
        }
        let word = ident_at(&chars, i);
        let mut after = i + word.chars().count();
        i = after;
        if !(word.starts_with("dnd_") || word == "dragged_id") {
            continue;
        }
        while chars.get(after).is_some_and(|c| c.is_whitespace()) {
            after += 1;
        }
        if chars.get(after) == Some(&'(') || starts_with_at(&chars, after, "::<") {
            return true;
        }
    }
    false
}

/// Does `text` hold `word` as a whole identifier?
fn has_word(text: &str, word: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    (0..chars.len()).any(|i| word_at(&chars, i, word))
}

/// Does `text` hold `word` as a whole identifier followed by `::<`?
fn has_turbofish(text: &str, word: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    (0..chars.len())
        .any(|i| word_at(&chars, i, word) && starts_with_at(&chars, i + word.len(), "::<"))
}

/// Does the text of a function reach egui memory or drag-and-drop state directly?
fn reaches_memory(text: &str) -> bool {
    MEMORY_MARKERS.iter().any(|m| text.contains(m))
        || MEMORY_TURBOFISH.iter().any(|w| has_turbofish(text, w))
        || MEMORY_WORDS.iter().any(|w| has_word(text, w))
        || has_drag_call(text)
}

/// A function of a covered crate, merged by name within the crate.
#[derive(Default)]
struct DoorFunction {
    is_pub: bool,
    memory: bool,
    /// Some function of this name is in an `impl` block (reached by `.name(`).
    method: bool,
    /// Some function of this name is outside any `impl` block (reached by `name(`).
    free: bool,
    mentions: std::collections::BTreeSet<String>,
    at: String,
}

/// The names a function binds itself: the parameters of its `signature`
/// (`name:`), and in its body the `let` bindings and the closure parameters
/// (`|a, b|`). Over-approximate on purpose (a type in a pattern is collected
/// too); a bare `name(` of a bound name is no mention of a same-crate fn.
fn bound_names(signature: &str, body: &str) -> std::collections::BTreeSet<String> {
    let mut bound = std::collections::BTreeSet::new();
    let sig: Vec<char> = signature.chars().collect();
    let mut i = 0;
    while i < sig.len() {
        if is_ident(sig[i]) && (i == 0 || !is_ident(sig[i - 1])) {
            let word = ident_at(&sig, i);
            let mut after = i + word.chars().count();
            while sig.get(after).is_some_and(|c| c.is_whitespace()) {
                after += 1;
            }
            if sig.get(after) == Some(&':') && sig.get(after + 1) != Some(&':') {
                bound.insert(word.clone());
            }
            i += word.chars().count();
        } else {
            i += 1;
        }
    }
    let chars: Vec<char> = body.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if word_at(&chars, i, "let") {
            let mut j = i + 3;
            while j < chars.len() && !matches!(chars[j], '=' | ':' | ';') {
                if is_ident(chars[j]) && !is_ident(chars[j - 1]) {
                    let word = ident_at(&chars, j);
                    j += word.chars().count();
                    bound.insert(word);
                } else {
                    j += 1;
                }
            }
            i = j;
        } else if chars[i] == '|' && chars.get(i + 1) != Some(&'|') {
            let mut k = i;
            while k > 0 && chars[k - 1].is_whitespace() {
                k -= 1;
            }
            let opens = k == 0
                || matches!(chars[k - 1], '(' | ',' | '=' | '{' | ';')
                || (k >= 4 && word_at(&chars, k - 4, "move"));
            if opens {
                let mut j = i + 1;
                while j < chars.len() && chars[j] != '|' {
                    if is_ident(chars[j]) && !is_ident(chars[j - 1]) {
                        let word = ident_at(&chars, j);
                        j += word.chars().count();
                        bound.insert(word);
                    } else {
                        j += 1;
                    }
                }
                i = j + 1;
            } else {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    bound
}

/// How a function name is written in a body: `.name(` reaches methods, `name(`
/// free functions, `X::name` (call or value) both; `.name` without `(` is a
/// field and a bare `name` is a variable or a value: neither reaches anything.
fn door_mentions(
    text: &str,
    known: &std::collections::BTreeSet<String>,
) -> Vec<(String, bool, bool)> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !is_ident(chars[i]) || (i > 0 && is_ident(chars[i - 1])) {
            i += 1;
            continue;
        }
        let word = ident_at(&chars, i);
        let start = i;
        let end = i + word.chars().count();
        i = end;
        if !known.contains(&word) {
            continue;
        }
        let mut after = end;
        while chars.get(after).is_some_and(|c| c.is_whitespace()) {
            after += 1;
        }
        if starts_with_at(&chars, after, "::<") {
            // Skip a balanced `<…>`: `hop::<Vec<u8>>(ctx)` closes at the second `>`.
            let mut depth = 0usize;
            let close = chars[after + 3..].iter().position(|c| {
                match c {
                    '<' => depth += 1,
                    '>' if depth == 0 => return true,
                    '>' => depth -= 1,
                    _ => {}
                }
                false
            });
            if let Some(close) = close {
                after += 3 + close + 1;
                while chars.get(after).is_some_and(|c| c.is_whitespace()) {
                    after += 1;
                }
            }
        }
        let called = chars.get(after) == Some(&'(');
        let (methods, free) = match before_kind(&chars, start) {
            Before::Path => (true, true),
            Before::Dot => (called, false),
            Before::Plain => (false, called),
        };
        if methods || free {
            found.push((word, methods, free));
        }
    }
    found
}

enum Before {
    Dot,
    Path,
    Plain,
}

/// What precedes the word at `start`, whitespace skipped: `.`, `::`, or neither.
fn before_kind(chars: &[char], start: usize) -> Before {
    let mut k = start;
    while k > 0 && chars[k - 1].is_whitespace() {
        k -= 1;
    }
    match (
        k.checked_sub(1).map(|j| chars[j]),
        k.checked_sub(2).map(|j| chars[j]),
    ) {
        (Some(':'), Some(':')) => Before::Path,
        (Some('.'), Some('.')) => Before::Plain,
        (Some('.'), _) => Before::Dot,
        _ => Before::Plain,
    }
}

/// Is the `fn` at `position` a bare `pub fn` (`pub const fn`, `pub async fn`,
/// `pub unsafe fn` too), not `pub(crate)` nor private?
fn is_bare_pub_fn(mask: &[char], position: usize) -> bool {
    let before: String = mask[position.saturating_sub(40)..position].iter().collect();
    let mut rest = before.trim_end();
    loop {
        let mut stripped = false;
        for word in ["const", "async", "unsafe"] {
            if let Some(head) = rest.strip_suffix(word) {
                if !head.ends_with(is_ident) {
                    rest = head.trim_end();
                    stripped = true;
                }
            }
        }
        if !stripped {
            break;
        }
    }
    rest.strip_suffix("pub")
        .is_some_and(|head| !head.ends_with(is_ident))
}

/// `(crate prefix, function, line)` of every bare `pub fn` of a covered crate
/// (`prefixes`, production code only) whose same-crate call closure reaches
/// egui memory. A function is its short name: a method counts under its own
/// name, and two functions of one crate with the same name merge (a mention of
/// one is a mention of both, and either being `pub` makes both a door). A
/// mention follows the way the name is written: `.name(` reaches the functions
/// of an `impl` block only, `name(` the ones outside, `X::name` both (called or
/// passed as a value); `.name` without a call (a field) and a bare `name` (a
/// variable) reach nothing. Sorted, one per name.
fn memory_doors(
    sources: &[SourceFile],
    prefixes: &[&'static str],
) -> Vec<(&'static str, String, String)> {
    let mut doors = Vec::new();
    for prefix in prefixes {
        let mut table: std::collections::BTreeMap<String, DoorFunction> = Default::default();
        let mut bodies: Vec<(String, String, std::collections::BTreeSet<String>)> = Vec::new();
        for file in sources.iter().filter(|f| f.path.starts_with(prefix)) {
            let source = file.production();
            for (position, qualified) in functions(&source.mask) {
                let Some((start, end)) = body(&source.mask, position) else {
                    continue;
                };
                let name = short_name(&qualified).to_string();
                let text: String = source.mask[start..=end].iter().collect();
                let signature: String = source.mask[position..start].iter().collect();
                let bound = bound_names(&signature, &text);
                let entry = table.entry(name.clone()).or_default();
                if entry.at.is_empty() {
                    entry.at = format!("src/{}:{}", file.path, line_of(&source.original, position));
                }
                entry.is_pub |= is_bare_pub_fn(&source.mask, position);
                if qualified.contains("::") {
                    entry.method = true;
                } else {
                    entry.free = true;
                }
                entry.memory |= reaches_memory(&text);
                bodies.push((name, text, bound));
            }
        }
        let names: std::collections::BTreeSet<String> = table.keys().cloned().collect();
        for (name, text, bound) in &bodies {
            let mentions: Vec<String> = door_mentions(text, &names)
                .into_iter()
                .filter(|(word, methods, free)| {
                    // A bare `word(` of a name the function binds itself (a parameter,
                    // a `let`, a closure parameter) is that local, not the free fn.
                    let shadowed = !*methods && *free && bound.contains(word);
                    !shadowed
                        && word != name
                        && table
                            .get(word)
                            .is_some_and(|f| (*methods && f.method) || (*free && f.free))
                })
                .map(|(word, _, _)| word)
                .collect();
            if let Some(entry) = table.get_mut(name) {
                entry.mentions.extend(mentions);
            }
        }
        for (name, function) in &table {
            if !function.is_pub {
                continue;
            }
            let mut seen = std::collections::BTreeSet::from([name.clone()]);
            let mut todo = vec![name.clone()];
            let mut reaches = false;
            while let Some(current) = todo.pop() {
                let Some(current) = table.get(&current) else {
                    continue;
                };
                reaches |= current.memory;
                for next in &current.mentions {
                    if seen.insert(next.clone()) {
                        todo.push(next.clone());
                    }
                }
            }
            if reaches {
                doors.push((*prefix, name.clone(), function.at.clone()));
            }
        }
    }
    doors
}

/// `(offenders, stale)`: the doors of `prefixes` that `allowed` (crate prefix,
/// function) does not list, as `src/path:line (fn name)`, and the listed ones no
/// covered source has as a door any more.
fn door_offenders(
    sources: &[SourceFile],
    prefixes: &[&'static str],
    allowed: &[(&str, &str)],
) -> (Vec<String>, Vec<String>) {
    let doors = memory_doors(sources, prefixes);
    let offenders = doors
        .iter()
        .filter(|(prefix, name, _)| !allowed.contains(&(*prefix, name.as_str())))
        .map(|(_, name, at)| format!("{at} (`{name}`)"))
        .collect();
    let stale = allowed
        .iter()
        .filter(|(prefix, name)| {
            !doors
                .iter()
                .any(|(p, n, _)| p == prefix && n.as_str() == *name)
        })
        .map(|(prefix, name)| format!("{prefix}{name}"))
        .collect();
    (offenders, stale)
}

/// The exceptions to the rule of #702 "state crossing crates goes through the
/// signature of a `pub fn`" (#698): `(crate prefix, function, kind, reason)`, each
/// a `Read`, `Write` or `Clear` of a key the crate owns for another crate, or a
/// function that hands the caller's id to such a key. A door is a bare `pub fn`
/// of a panel crate, a shared piece or the widget kit whose call closure reaches
/// egui memory or drag-and-drop state. The A3 guards read the keys (`Id::new`); this one sees a key
/// reached through a function another crate can call. Each entry names what is
/// kept, who writes it, who reads it, and the issue that removes it when there is
/// one. The functions that keep only their own state are in [`OWN_STATE_DOORS`].
const MEMORY_DOORS: &[(&str, &str, DoorKind, &str)] = &[
    (
        "import-wizard/",
        "escape_first",
        DoorKind::Write,
        "the shell triggers it before the dialog sees Escape; it clears the body's own selection, which nothing else reads",
    ),
    (
        "grid/",
        "keyboard_focus_outside_grid",
        DoorKind::Read,
        "focus owner (S1): written by the grid alone, read by the shell at several places (dialogs, figure copy, graph window, page layout, app) to know whether a text field outside the grid owns the keyboard",
    ),
    (
        "grid/",
        "forget_gutter_width",
        DoorKind::Clear,
        "gutter width (S3): written by the grid alone; the shell removes it when it closes or resets a workbook (workbook.rs)",
    ),
    (
        "grid/",
        "reset_sheet_widths_entry",
        DoorKind::Clear,
        "the Reset Column Widths menu entry: it calls `forget_gutter_width` for its own sheet, the shell only draws the entry and pushes nothing through memory",
    ),
    (
        "grid/",
        "toggle_header_row_menu",
        DoorKind::Write,
        "per-workbook header-row choice: the grid reads and writes it (`header_rows` / `set_header_rows`); the shell only draws the menu entry for a workbook",
    ),
    (
        "grid/",
        "horizontal_bar_reserved",
        DoorKind::Read,
        "\"horizontal bar reserved\" flag: written by the grid, read by the workbook to size the strip of the bar",
    ),
    (
        "shared-pieces/",
        "result_table",
        DoorKind::Write,
        "writes the width of the grid under a key derived from the id the caller gives; `table_title_row` reads it, and the caller hands both the same id",
    ),
    (
        "shared-pieces/",
        "table_title_row",
        DoorKind::Read,
        "reads the grid width `result_table` wrote under the id the caller gives, to size the title row above the table",
    ),
    (
        "widgets/",
        "flag",
        DoorKind::Write,
        "#711: writes the remembered issue of a field under the field's id; only graph-properties writes it (its own refusals), the kit reads it",
    ),
    (
        "widgets/",
        "dragging",
        DoorKind::Read,
        "#710: reads the kit's `RowDrag` drag payload (egui drag-and-drop state, not memory) for shared-pieces `object_dnd::live`, to know a row drag is under way; the payload is set by `reorder_row_with` (also called directly by the Object Manager and the series window); `object_dnd::set_item` and `end_of_frame` reach it through `object_dnd::live` and are not listed, because the door closure stops at the crate boundary",
    ),
    (
        "widgets/",
        "reorder_move",
        DoorKind::Read,
        "#710: reads the kit's `RowDrag` drag payload to turn the hovered row into a `(from, to)` move; called by the shell (`preferences_window.rs`, `preferences_proto.rs`) on every frame of the drag, while a dragged row hovers another",
    ),
];

/// The functions that keep only the state of their own crate (#702): `(crate
/// prefix, function, kind, reason)`, every kind `Entry`. A drawing entry or a
/// widget that stores its own state under a key private to the crate, or derived
/// from the id the caller gives, and that nobody else reads. By text, such a
/// function cannot be told from an exchange: the list says which are which, and
/// the kind check of the test keeps the two lists apart.
const OWN_STATE_DOORS: &[(&str, &str, DoorKind, &str)] = &[
    (
        "graph-properties/",
        "plot_settings_contents",
        DoorKind::Entry,
        "the panel's own state, never read elsewhere: tab, page and editor state under keys private to the crate",
    ),
    (
        "analysis-forms/",
        "analysis_contents",
        DoorKind::Entry,
        "the panel's own state, never read elsewhere: form, preview and values-zone state under keys private to the crate",
    ),
    (
        "import-wizard/",
        "import_contents",
        DoorKind::Entry,
        "the panel's own state, never read elsewhere: grid, panels and screen state under keys private to the crate",
    ),
    (
        "import-wizard/",
        "import_footer_buttons",
        DoorKind::Entry,
        "the panel's own state, never read elsewhere: the footer reads the body's private state",
    ),
    (
        "import-wizard/",
        "origin_import_contents",
        DoorKind::Entry,
        "the panel's own state, never read elsewhere: tree and chooser state under keys private to the crate",
    ),
    (
        "grid/",
        "grid_area",
        DoorKind::Entry,
        "the panel's own state, never read elsewhere: scroll, selection follow, entry row and mirrored bars under keys private to the crate; it also sets and clears the column and row drag payloads (`ColumnDragPayload`, `RowDragPayload`, listed in PANEL_DRAG_PAYLOADS for the shell that takes them) and reads `dragged_id` to follow a drag, which nothing else reads",
    ),
    (
        "shared-pieces/",
        "theme_picker",
        DoorKind::Entry,
        "the piece's own state, never read elsewhere: the fold state of a group (`theme_group_open`)",
    ),
    (
        "widgets/",
        "auto_number_field",
        DoorKind::Entry,
        "a number field with an Auto: the kit's own draft state; its presets under a key private to the kit derived from the caller's id",
    ),
    (
        "widgets/",
        "auto_number_field_effective",
        DoorKind::Entry,
        "`auto_number_field` with the effective value shown: the kit's own draft state",
    ),
    (
        "widgets/",
        "color",
        DoorKind::Entry,
        "the form row of a colour, which opens the picker: the picker's open, custom, HSV and hex state live under keys private to the kit, derived from the caller's id",
    ),
    (
        "widgets/",
        "color_button",
        DoorKind::Entry,
        "a colour swatch and its picker: the picker's open, custom, HSV and hex state live under keys private to the kit, derived from the caller's id",
    ),
    (
        "widgets/",
        "color_field",
        DoorKind::Entry,
        "label and colour swatch: the picker's open, custom, HSV and hex state live under keys private to the kit, derived from the caller's id",
    ),
    (
        "widgets/",
        "color_icon_button",
        DoorKind::Entry,
        "icon and colour swatch of a toolbar: the picker's open, custom, HSV and hex state live under keys private to the kit, derived from the caller's id",
    ),
    (
        "widgets/",
        "edit_text",
        DoorKind::Entry,
        "a text field with a draft: the draft and refocus state under the id `field_id` gives, private to the kit",
    ),
    (
        "widgets/",
        "edit_text_hinted",
        DoorKind::Entry,
        "`edit_text` with a hint: the same draft and refocus state",
    ),
    (
        "widgets/",
        "font_field",
        DoorKind::Entry,
        "the kit's own state, never read elsewhere: the font list: its open state, draft and cursor under a key private to the kit derived from the caller's id; the focus hand-back is returned to the caller (`FontField::hand_back`, #707), the shell keeps it",
    ),
    (
        "widgets/",
        "form",
        DoorKind::Entry,
        "the kit's own state, never read elsewhere: a two-column form: the width of the labels column under a key private to the kit, derived from the caller's id",
    ),
    (
        "widgets/",
        "number_events",
        DoorKind::Entry,
        "the number field of a range with the slider's commit rule: the pending-preview flag under a key private to the kit, derived from the caller's id",
    ),
    (
        "widgets/",
        "number_field",
        DoorKind::Entry,
        "a number field: the list of values (presets) under a key private to the kit derived from the caller's id, and the draft state of `field_state`",
    ),
    (
        "widgets/",
        "number_field_checked",
        DoorKind::Entry,
        "`number_field` with a check: the same private state",
    ),
    (
        "widgets/",
        "reorder_row",
        DoorKind::Entry,
        "the kit's own state, never read elsewhere: a row of a reorderable list: the grabbed point of the dragged row under one key private to the kit; it sets the `RowDrag` drag payload and reads it while hovering, which only `dragging` and `reorder_move` (listed doors) expose to other crates",
    ),
    (
        "widgets/",
        "reorder_row_with",
        DoorKind::Entry,
        "the kit's own state, never read elsewhere: `reorder_row` with a handle: the same private grab key and the same `RowDrag` payload, exposed only through `dragging` and `reorder_move`",
    ),
    (
        "widgets/",
        "reorder_row_badged",
        DoorKind::Entry,
        "the kit's own state, never read elsewhere: `reorder_row_with` whose floating row carries a badge (#705): the same private grab key and the same `RowDrag` payload, exposed only through `dragging` and `reorder_move`",
    ),
    (
        "widgets/",
        "slider_field",
        DoorKind::Entry,
        "a slider and its number field: the gesture state under a key private to the kit, derived from the caller's id",
    ),
    (
        "widgets/",
        "tab_strip",
        DoorKind::Entry,
        "a tab strip: the last selected tab, the overflow measure and the rename buffer under keys private to the kit, derived from the strip's id; the rename field is an in-place edit (`inplace_edit::show`)",
    ),
    (
        "widgets/",
        "tab_strip_with",
        DoorKind::Entry,
        "`tab_strip` with its operations: the last selected tab, the overflow measure and the rename buffer under keys private to the kit, derived from the strip's id; the rename field is an in-place edit (`inplace_edit::show`)",
    ),
    (
        "widgets/",
        "show",
        DoorKind::Entry,
        "own state, two functions merged under this name: `inplace_edit::show` draws an in-place edit field (the 'seen' stamp under the id the caller gives, through `begin` and `finish`) and `text_in_view::show` adds a text edit that keeps its caret in view (its memory under the field's own id plus \"caret_in_view\")",
    ),
    (
        "widgets/",
        "show_pinned",
        DoorKind::Entry,
        "own state: `inplace_edit::show` for a field whose scrolling parent follows its own editors (the grid, #681): the same 'seen' stamp through `begin` and `finish`; the kept end and the hold come in as parameters",
    ),
    (
        "widgets/",
        "show_at",
        DoorKind::Entry,
        "own state: `inplace_edit::show` for a field placed at a fixed rect (the shell's graph free text editor): the same 'seen' stamp under the id the caller gives, through `begin` and `finish`",
    ),
    (
        "widgets/",
        "add",
        DoorKind::Entry,
        "own state: `text_in_view::add` adds a `TextEdit` and keeps the page on its caret: the caret-in-view memory under the field's id plus \"caret_in_view\", a key private to the kit, read by nothing else",
    ),
];

/// A3, the doors (#698): every bare `pub fn` of a panel crate or of the shared
/// pieces that reaches egui memory or drag-and-drop state is listed in [`MEMORY_DOORS`] with a kind
/// and a reason; an unlisted door and a listed function that is no longer a door
/// both fail.
///
/// What it reads: the production functions of [`door_prefixes`] (panel crates, shared pieces and the widget kit), each by its short name; a function reaches memory when its body, or
/// the body of a same-crate function it mentions, holds `get_temp`,
/// `insert_temp`, `remove_temp`, `get_persisted`, `insert_persisted`,
/// `data_mut(` or `.data(`, `memory.data.`, `remove::<`, or, for the egui
/// drag-and-drop state (#710), the word `DragAndDrop`, a call to an identifier
/// that starts with `dnd_`, or a call to `dragged_id`.
///
/// Its limits, on purpose: the closure goes by name and by the way the name is
/// written (`.name(` a method, `name(` a free function, `X::name` either, a
/// field or a bare variable nothing), so two same-name methods of one crate
/// merge, and a function passed as a value is seen only through a path
/// (`Self::hop`, never bare `hop`); a call through
/// a trait object or a closure stored in a field is not followed; and it is a
/// named allow list, not a proof that an `Entry` reaches nothing the shell reads.
#[test]
fn every_memory_door_of_a_panel_crate_is_listed() {
    let allowed: Vec<(&str, &str)> = MEMORY_DOORS
        .iter()
        .chain(OWN_STATE_DOORS)
        .map(|(p, n, _, _)| (*p, *n))
        .collect();
    let (offenders, stale) = door_offenders(&sources::sources(), &door_prefixes(), &allowed);
    assert!(
        offenders.is_empty(),
        "a `pub fn` of a panel crate, a shared piece or the widget kit reaches egui memory \
         or drag-and-drop state and is in neither list: put it in OWN_STATE_DOORS if it keeps only its own state, \
         in MEMORY_DOORS if another crate reads or writes what it keeps (with the kind and \
         the reason), or pass the state as a parameter or a return value: {offenders:?}"
    );
    assert!(
        stale.is_empty(),
        "MEMORY_DOORS or OWN_STATE_DOORS lists a function that is no longer a door (remove the entry from the list that holds it): {stale:?}"
    );
    for (_, name, kind, reason) in MEMORY_DOORS {
        assert!(!reason.trim().is_empty(), "a door needs its reason");
        assert!(
            *kind != DoorKind::Entry,
            "`{name}` keeps only its own state: it belongs in OWN_STATE_DOORS, not in the exceptions"
        );
    }
    for (_, name, kind, reason) in OWN_STATE_DOORS {
        assert!(!reason.trim().is_empty(), "a door needs its reason");
        assert!(
            *kind == DoorKind::Entry,
            "`{name}` is a Read, Write or Clear exchange: it belongs in MEMORY_DOORS, not in OWN_STATE_DOORS"
        );
    }
    for (prefix, name, _, _) in MEMORY_DOORS {
        assert!(
            !OWN_STATE_DOORS
                .iter()
                .any(|(p, n, _, _)| p == prefix && n == name),
            "`{name}` is in both lists"
        );
    }
}

/// The witness: a `pub fn` reaching `insert_temp` through one private hop is an
/// offender, an allowed one is not, a listed function no source has is stale; a
/// `pub(crate)` or private function, test code, a comment and a function of an
/// uncovered crate are not doors.
#[test]
fn the_memory_door_guard_sees_a_door_and_a_stale_entry() {
    const HOP: &str = "pub fn open(ctx: &Context) { hop(ctx); }\n\
                       fn hop(ctx: &Context) { ctx.data_mut(|d| d.insert_temp(Id::NULL, 1u8)); }";
    let grid = |code: &str| file("grid/a.rs", code);
    let doors = |sources: &[SourceFile]| door_offenders(sources, &door_prefixes(), &[]).0;
    let offenders = doors(&[grid(HOP)]);
    assert_eq!(offenders.len(), 1, "{offenders:?}");
    assert!(offenders[0].contains("`open`") && offenders[0].starts_with("src/grid/a.rs:"));
    // A direct read is a door too, in a shared piece as well.
    assert_eq!(
        doors(&[file(
            "shared-pieces/b.rs",
            "pub fn peek(ctx: &Context) -> Option<u8> { ctx.data(|d| d.get_temp(Id::NULL)) }"
        )])
        .len(),
        1
    );
    // A removal through the memory's data field is a door too.
    assert_eq!(
        doors(&[grid(
            "pub fn forget(ctx: &Context) { ctx.memory_mut(|memory| memory.data.remove::<u8>(Id::NULL)); }"
        )])
        .len(),
        1
    );
    // Allowed, and stale.
    let (offenders, stale) = door_offenders(&[grid(HOP)], &door_prefixes(), &[("grid/", "open")]);
    assert!(offenders.is_empty() && stale.is_empty());
    let (offenders, stale) = door_offenders(
        &[grid("pub fn open() {}")],
        &door_prefixes(),
        &[("grid/", "open")],
    );
    assert!(offenders.is_empty());
    assert_eq!(stale, ["grid/open"]);
    // Not doors.
    for code in [
        "pub(crate) fn open(ctx: &Context) { ctx.data_mut(|d| d.insert_temp(Id::NULL, 1u8)); }",
        "fn open(ctx: &Context) { ctx.data_mut(|d| d.insert_temp(Id::NULL, 1u8)); }",
        "pub fn open() { hop(); }\nfn hop() {}\nfn unrelated(ctx: &Context) { ctx.data(|d| d.get_temp::<u8>(Id::NULL)); }",
        "pub fn open() { /* ctx.data_mut(|d| d.insert_temp(Id::NULL, 1u8)); */ }",
        "// pub fn open(ctx: &Context) { ctx.data(|d| d.get_temp::<u8>(Id::NULL)); }\nfn x() {}",
        "#[cfg(test)]\nmod tests { pub fn open(ctx: &Context) { ctx.data_mut(|d| d.insert_temp(Id::NULL, 1u8)); } }",
    ] {
        assert!(doors(&[grid(code)]).is_empty(), "false positive: {code}");
    }
    assert_eq!(doors(&[file("widgets/a.rs", HOP)]).len(), 1);
    assert!(doors(&[file("app/a.rs", HOP)]).is_empty());
    // A name is reached the way it is written: a method call does not reach a
    // free function of that name, a field reaches nothing.
    const MEMORY_BODY: &str = "ctx.data(|d| d.get_temp::<u8>(Id::NULL));";
    for code in [
        format!("pub fn f(ui: &Ui) {{ ui.visuals(); }}\nfn visuals(ctx: &Context) {{ {MEMORY_BODY} }}"),
        format!("pub fn f(s: S) {{ let _ = s.active; }}\nimpl S {{ fn active(&self, ctx: &Context) {{ {MEMORY_BODY} }} }}"),
        format!("pub fn f(s: S) {{ let _ = s.active; }}\nfn active(ctx: &Context) {{ {MEMORY_BODY} }}"),
        format!("pub fn f(v: &mut Vec<u8>) {{ v.clear(); }}\nfn clear(ctx: &Context) {{ {MEMORY_BODY} }}"),
        format!("pub fn f(g: u8) {{ let _ = g; }}\nfn g(ctx: &Context) {{ {MEMORY_BODY} }}"),
    ] {
        assert!(doors(&[grid(&code)]).is_empty(), "false positive: {code}");
    }
    // `.clear(` reaches the method only: the free `pub fn clear` is its own door.
    let offenders = doors(&[grid(&format!(
        "pub fn f(v: &mut Vec<u8>) {{ v.clear(); }}\npub fn clear(ctx: &Context) {{ {MEMORY_BODY} }}"
    ))]);
    assert_eq!(offenders.len(), 1, "{offenders:?}");
    assert!(offenders[0].contains("`clear`"), "{offenders:?}");
    // Still seen: a method call on a method, a path call, a path as a value.
    for code in [
        format!("struct T;\nimpl T {{ pub fn f(&self, ctx: &Context) {{ self.hop(ctx) }}\nfn hop(&self, ctx: &Context) {{ {MEMORY_BODY} }} }}"),
        format!("pub fn f(ctx: &Context) {{ m::hop(ctx) }}\nfn hop(ctx: &Context) {{ {MEMORY_BODY} }}"),
        format!("pub fn f(ctx: &Context) {{ hop::<u8>(ctx) }}\nfn hop<T>(ctx: &Context) {{ {MEMORY_BODY} }}"),
        format!("pub fn f(ctx: &Context) {{ hop::<Vec<u8>>(ctx) }}\nfn hop<T>(ctx: &Context) {{ {MEMORY_BODY} }}"),
        format!("struct T;\nimpl T {{ pub fn f(&self, ctx: &Context) {{ self.hop::<Vec<u8>>(ctx) }}\nfn hop<U>(&self, ctx: &Context) {{ {MEMORY_BODY} }} }}"),
        format!("struct T;\nimpl T {{ pub fn f(&self, xs: &[u8]) {{ xs.iter().map(Self::hop); }}\nfn hop(b: &u8) {{ ctx().{MEMORY_BODY} }} }}"),
    ] {
        assert_eq!(doors(&[grid(&code)]).len(), 1, "door missed: {code}");
    }
    // A name the function binds itself shadows a same-crate fn: a parameter, a
    // `let`, a closure parameter. A free call of an unbound name, and a path call
    // even of a bound name, are still doors.
    let free_add = format!("fn add(ctx: &Context) {{ {MEMORY_BODY} }}");
    for code in [
        format!("pub fn f(add: impl FnOnce()) {{ add(); }}\n{free_add}"),
        format!("pub fn f() {{ let add = || {{}}; add(); }}\n{free_add}"),
        format!("pub fn f(xs: &[u8]) {{ xs.iter().for_each(|add| {{ add(); }}); }}\n{free_add}"),
        format!("pub fn f() {{ let add = 1; run(move |x, add| add(x)); }}\n{free_add}"),
    ] {
        assert!(doors(&[grid(&code)]).is_empty(), "false door: {code}");
    }
    for code in [
        format!("pub fn g() {{ add(); }}\n{free_add}"),
        format!("pub fn h(add: u8) {{ m::add(); }}\n{free_add}"),
        format!("pub fn h(other: u8) {{ let x = 1; add(x); }}\n{free_add}"),
    ] {
        assert_eq!(doors(&[grid(&code)]).len(), 1, "door missed: {code}");
    }
    // The same name in two crates is two functions.
    assert!(doors(&[
        file("grid/a.rs", "pub fn f() { g(); }\nfn g() {}"),
        file(
            "shared-pieces/a.rs",
            "fn g(ctx: &Context) { ctx.data(|d| d.get_temp::<u8>(Id::NULL)); }"
        ),
    ])
    .is_empty());
}

/// The names of the types that implement `stokesforge_ui_memory::Key` in the
/// sources (the head of `impl Key for T`, `impl<K> Key for T<K>`, with or without
/// the crate path), `(type, file index)`. Only the files that name the crate are
/// read, so another trait called `Key` is no key.
fn memory_key_types(sources: &[SourceFile]) -> Vec<String> {
    let mut names = Vec::new();
    for file in sources {
        if !file.text.contains("stokesforge_ui_memory") {
            continue;
        }
        let mask = mask_source(&file.text).mask;
        for i in 0..mask.len() {
            if !word_at(&mask, i, "Key") {
                continue;
            }
            let mut after = i + 3;
            while mask.get(after).is_some_and(|c| c.is_whitespace()) {
                after += 1;
            }
            if !word_at(&mask, after, "for") {
                continue;
            }
            after += 3;
            while mask.get(after).is_some_and(|c| c.is_whitespace()) {
                after += 1;
            }
            // The last segment of the path (`crate::keys::K<…>` is `K`).
            let mut name = ident_at(&mask, after);
            let mut end = after + name.chars().count();
            while starts_with_at(&mask, end, "::") {
                let next = ident_at(&mask, end + 2);
                if next.is_empty() {
                    break;
                }
                end += 2 + next.chars().count();
                name = next;
            }
            if !name.is_empty() {
                names.push(name);
            }
        }
    }
    names.sort();
    names.dedup();
    names
}

/// `src/path:line (Type)` of every bare `pub struct` or `pub enum` of the read
/// sources whose type implements `stokesforge_ui_memory::Key` (#702): a key is
/// private to its crate (`pub(crate)` or no `pub`), which is what keeps another
/// crate from naming the entry.
fn bare_pub_key_offenders(sources: &[SourceFile]) -> Vec<String> {
    let keys = memory_key_types(sources);
    let mut offenders = Vec::new();
    for file in sources {
        let source = mask_source(&file.text);
        let mask = &source.mask;
        for i in 0..mask.len() {
            let keyword = ["struct", "enum"].into_iter().find(|k| word_at(mask, i, k));
            let Some(keyword) = keyword else {
                continue;
            };
            let mut after = i + keyword.len();
            while mask.get(after).is_some_and(|c| c.is_whitespace()) {
                after += 1;
            }
            let name = ident_at(mask, after);
            if !keys.contains(&name) {
                continue;
            }
            let mut before = i;
            while before > 0 && mask[before - 1].is_whitespace() {
                before -= 1;
            }
            if before >= 3 && word_at(mask, before - 3, "pub") {
                offenders.push(format!(
                    "src/{}:{} ({name})",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    offenders
}

/// `src/path:line` of every `use stokesforge_ui_memory::…` or `use egui::DragAndDrop`
/// that renames something with `as`, and of every `type` alias over `Slot`, `Mailbox` or `PassLocal`
/// (in a file that names the crate): the door guard looks for those and for
/// `forget_scroll_areas` and `set_panel_state` by their names.
///
/// What it does not see, on purpose: a private wrapper `fn` that takes or
/// returns a storage type by value and is called under another name (the
/// wrapper's own body is a door, but a caller of it in another crate is not
/// followed).
fn memory_rename_offenders(sources: &[SourceFile]) -> Vec<String> {
    let mut offenders = Vec::new();
    for file in sources {
        let source = mask_source(&file.text);
        let mask = &source.mask;
        for i in 0..mask.len() {
            if !word_at(mask, i, "use") {
                continue;
            }
            let end = mask[i..]
                .iter()
                .position(|c| *c == ';')
                .map_or(mask.len(), |e| i + e);
            let statement: String = mask[i..end].iter().collect();
            let renames = statement
                .split(|c: char| !is_ident(c))
                .any(|word| word == "as");
            // `use egui::DragAndDrop as D;` hides the word the door guard reads (#710).
            let drag_rename = renames && has_word(&statement, "DragAndDrop");
            if (statement.contains("stokesforge_ui_memory") && renames) || drag_rename {
                offenders.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
        // A `type` alias over a storage type renames it as well.
        let names_memory = file.text.contains("stokesforge_ui_memory");
        for i in 0..mask.len() {
            if !word_at(mask, i, "type") {
                continue;
            }
            let end = mask[i..]
                .iter()
                .position(|c| *c == ';')
                .map_or(mask.len(), |e| i + e);
            let statement: String = mask[i..end].iter().collect();
            let aliases = statement.split_once('=').is_some_and(|(_, rhs)| {
                rhs.split(|c: char| !is_ident(c)).any(|word| {
                    word == "DragAndDrop"
                        || (names_memory && matches!(word, "Slot" | "Mailbox" | "PassLocal"))
                })
            });
            if aliases {
                offenders.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    offenders
}

/// #702, the keys of `stokesforge-ui-memory` stay private: no bare `pub` type
/// implements `Key` in any read source.
#[test]
fn no_memory_key_type_is_bare_pub() {
    let offenders = bare_pub_key_offenders(&sources::sources());
    assert!(
        offenders.is_empty(),
        "a type that implements stokesforge_ui_memory::Key is bare `pub`: make it private or \
         `pub(crate)`, so no other crate can name the entry: {offenders:?}"
    );
}

/// #702, the door guard looks for the storage types by name: nobody renames them.
#[test]
fn every_ui_memory_import_keeps_its_names() {
    let offenders = memory_rename_offenders(&sources::sources());
    assert!(
        offenders.is_empty(),
        "a `use stokesforge_ui_memory::…` renames an item with `as`, or a `type` alias \
         names `Slot`, `Mailbox` or `PassLocal`, or `DragAndDrop` is renamed; the door guard reads \
         `Slot`, `Mailbox`, `PassLocal`, `forget_scroll_areas`, `set_panel_state` and \
         `DragAndDrop` by their names: {offenders:?}"
    );
}

/// The witnesses: a bare `pub` key is an offender, a private or `pub(crate)` one
/// and a type that implements another trait are not; a rename is an offender, an
/// import without `as` and a rename of another crate are not; the storage words
/// are whole identifiers.
#[test]
fn the_key_and_import_guards_see_a_pub_key_and_a_rename() {
    let widget = |code: &str| file("widgets/a.rs", code);
    let key = "use stokesforge_ui_memory::Key;\n";
    let offenders = bare_pub_key_offenders(&[widget(&format!(
        "{key}pub struct K;\nimpl Key for K {{ type Value = u8; }}"
    ))]);
    assert_eq!(offenders.len(), 1, "{offenders:?}");
    assert!(offenders[0].contains("(K)") && offenders[0].starts_with("src/widgets/a.rs:"));
    // The impl may sit in another file, with generics or the crate path.
    let offenders = bare_pub_key_offenders(&[
        widget("pub enum K { A }"),
        file(
            "grid/b.rs",
            "impl<T> stokesforge_ui_memory::Key for K { type Value = u8; }",
        ),
    ]);
    assert_eq!(offenders.len(), 1, "{offenders:?}");
    // A path in front of the type: the key is the last segment, not `crate`.
    let offenders = bare_pub_key_offenders(&[
        widget("pub struct K;"),
        file(
            "grid/b.rs",
            "impl stokesforge_ui_memory::Key for crate::keys::K<u8> { type Value = u8; }",
        ),
    ]);
    assert_eq!(offenders.len(), 1, "{offenders:?}");
    for code in [
        format!("{key}struct K;\nimpl Key for K {{ type Value = u8; }}"),
        format!("{key}pub(crate) struct K;\nimpl Key for K {{ type Value = u8; }}"),
        "use stokesforge_ui_memory::Key;\npub struct Other;\nstruct K;\nimpl Key for K { type Value = u8; }".to_string(),
        // Another trait called `Key` in a file that does not name the crate.
        "pub struct K;\nimpl Key for K {}".to_string(),
        format!("{key}// pub struct K;\nstruct K;\nimpl Key for K {{ type Value = u8; }}"),
    ] {
        assert!(
            bare_pub_key_offenders(&[widget(&code)]).is_empty(),
            "false positive: {code}"
        );
    }
    // Renames.
    let offenders = memory_rename_offenders(&[widget(
        "use stokesforge_ui_memory::{Key, Slot as Cell};\nfn f() {}",
    )]);
    assert_eq!(offenders.len(), 1, "{offenders:?}");
    for code in [
        "use stokesforge_ui_memory::Slot;\ntype Cell<K> = Slot<K>;",
        "use stokesforge_ui_memory::*;\npub type Box2 = Mailbox<K>;",
        "use stokesforge_ui_memory::PassLocal;\ntype P = (u8, PassLocal<K>);",
    ] {
        assert_eq!(
            memory_rename_offenders(&[widget(code)]).len(),
            1,
            "alias missed: {code}"
        );
    }
    assert_eq!(
        memory_rename_offenders(&[widget("use egui::DragAndDrop as D;")]).len(),
        1
    );
    assert!(memory_rename_offenders(&[widget("use egui::DragAndDrop;")]).is_empty());
    assert_eq!(
        memory_rename_offenders(&[widget("type D = egui::DragAndDrop;")]).len(),
        1
    );
    for code in [
        "use stokesforge_ui_memory::{Key, Slot};",
        "use std::collections::HashMap as Map;",
        "// use stokesforge_ui_memory::Slot as Cell;\nfn f() {}",
        "use stokesforge_ui_memory::{Mailbox, PassLocal}; fn alias() {}",
        "use stokesforge_ui_memory::Slot;\ntype Other = Vec<u8>;\ntrait T { type Value = u8; }",
    ] {
        assert!(
            memory_rename_offenders(&[widget(code)]).is_empty(),
            "false positive: {code}"
        );
    }
    // The words are whole identifiers: `SlotKey` and `slot` reach nothing.
    let door = |body: &str| {
        door_offenders(
            &[widget(&format!("pub fn f(ctx: &Context) {{ {body} }}"))],
            &door_prefixes(),
            &[],
        )
        .0
        .len()
    };
    assert_eq!(door("Slot::<K>::get(ctx, Id::NULL);"), 1);
    assert_eq!(door("Mailbox::<K>::post(ctx, Id::NULL, 1);"), 1);
    assert_eq!(door("PassLocal::<K>::set(ctx, Id::NULL, 1);"), 1);
    assert_eq!(door("stokesforge_ui_memory::forget_scroll_areas(ctx);"), 1);
    assert_eq!(door("set_panel_state(ctx, Id::NULL, state);"), 1);
    assert_eq!(door("SlotKey::new(); let slot = 1; MailboxId::get();"), 0);
    // A foreign type called `Slot` (an enum of another module) is no storage.
    assert_eq!(
        door("let s = Slot::Ready; match s { Slot::Empty => {} }"),
        0
    );
    assert_eq!(door("Slot::<K>::set(ctx, Id::NULL, 1);"), 1);
}

/// The witness of #710: the door guard sees egui drag-and-drop state. A `pub fn`
/// of the kit that calls `DragAndDrop`, directly or through one private hop, or a
/// `dnd_*` or `dragged_id` call, is a door; a module path `object_dnd::`, a
/// variable of those names, a comment, test code and a `pub(crate)` function are
/// not.
#[test]
fn the_door_guard_sees_drag_state() {
    let doors = |code: &str| {
        door_offenders(&[file("widgets/a.rs", code)], &door_prefixes(), &[])
            .0
            .len()
    };
    let body = |body: &str| format!("pub fn f(r: &Response, ctx: &Context) {{ {body} }}");
    assert_eq!(
        doors(&body("egui::DragAndDrop::has_payload_of_type::<P>(ctx);")),
        1
    );
    assert_eq!(
        doors("pub fn f(ctx: &Context) { hop(ctx); }\nfn hop(ctx: &Context) { egui::DragAndDrop::has_payload_of_type::<P>(ctx); }"),
        1
    );
    assert_eq!(doors(&body("r.dnd_hover_payload::<P>();")), 1);
    // `DragAndDrop` is a whole identifier.
    assert_eq!(doors(&body("MyDragAndDropState::new();")), 0);
    assert_eq!(doors(&body("r.dnd_set_drag_payload(P {});")), 1);
    assert_eq!(doors(&body("ctx.dragged_id();")), 1);
    for code in [
        body("object_dnd::begin(slot);"),
        body("project_dnd::end(slot);"),
        body("let dnd_state = 1;"),
        // `dnd_` inside an identifier is no drag call: the start only counts.
        body("pre_dnd_hover(r); r.my_dnd_set(1);"),
        body("let dragged_id = x;"),
        body("// ctx.dragged_id(); egui::DragAndDrop::clear_payload(ctx);"),
        "#[cfg(test)]\nmod tests { pub fn f(ctx: &Context) { ctx.dragged_id(); } }".to_string(),
        "pub(crate) fn f(ctx: &Context) { ctx.dragged_id(); }".to_string(),
    ] {
        assert_eq!(doors(&code), 0, "false positive: {code}");
    }
}

/// The egui drag-and-drop calls the payload guard reads, with the position of
/// the payload argument when it has one (`None`: the type is in the turbofish).
const PAYLOAD_SETTERS: [(&str, usize); 3] = [
    ("dnd_set_drag_payload", 0),
    ("dnd_drag_source", 1),
    ("set_payload", 1),
];

/// The payload types of the drag-and-drop calls of one production source, and
/// the number of set sites whose type is not readable. A type is read from:
/// the turbofish of `DragAndDrop::payload::<T>` (and `take_payload`,
/// `has_payload_of_type`, `set_payload`), of `dnd_hover_payload::<T>` and
/// `dnd_release_payload::<T>`; and, at a `dnd_set_drag_payload(x)`,
/// `dnd_drag_source(id, x, …)` or `set_payload(ctx, x)`, the head of `x` when it
/// is a struct literal or a path (`T { … }`, `T::new(…)`). A bare variable
/// (`payload.clone()`) is not readable: the set site is then counted, and the
/// file's count must equal its entry in `UNREADABLE_PAYLOAD_SETS`.
fn drag_payload_types(file: &SourceFile) -> (Vec<(String, usize)>, Vec<usize>) {
    let source = file.production();
    let mask = &source.mask;
    let mut types = Vec::new();
    let mut opaque = Vec::new();
    for i in 0..mask.len() {
        if i > 0 && is_ident(mask[i - 1]) {
            continue;
        }
        let name = ident_at(mask, i);
        let reads_turbofish = (name.starts_with("dnd_") && name.ends_with("_payload"))
            || (name.ends_with("payload")
                || name == "has_payload_of_type"
                || name == "take_payload")
                && i >= "DragAndDrop::".len()
                && starts_with_at(mask, i - "DragAndDrop::".len(), "DragAndDrop::");
        let after = i + name.chars().count();
        if reads_turbofish && starts_with_at(mask, after, "::<") {
            let tail: String = mask[after + 3..]
                .iter()
                .take_while(|c| **c != '>')
                .collect();
            let ty: String = tail
                .rsplit("::")
                .next()
                .unwrap_or("")
                .chars()
                .filter(|c| is_ident(*c))
                .collect();
            if !ty.is_empty() {
                types.push((ty, line_of(&source.original, i)));
            }
        }
        let Some((_, index)) = PAYLOAD_SETTERS.iter().find(|(n, _)| *n == name) else {
            continue;
        };
        if !mask.get(after).is_some_and(|c| *c == '(') {
            continue;
        }
        let Some(close) = closing(mask, after) else {
            continue;
        };
        let args: String = mask[after + 1..close].iter().collect();
        let mut depth = 0i32;
        let mut parts = vec![String::new()];
        for c in args.chars() {
            match c {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth -= 1,
                ',' if depth == 0 => {
                    parts.push(String::new());
                    continue;
                }
                _ => {}
            }
            parts.last_mut().expect("one part").push(c);
        }
        let line = line_of(&source.original, i);
        let arg = parts
            .get(*index)
            .map_or("", |a| a.trim())
            .trim_start_matches('&');
        let path: String = arg
            .chars()
            .take_while(|c| is_ident(*c) || *c == ':')
            .collect();
        let head = path
            .split("::")
            .find(|s| s.starts_with(|c: char| c.is_uppercase()));
        match head {
            Some(ty) => types.push((ty.to_string(), line)),
            None => opaque.push(line),
        }
    }
    (types, opaque)
}

/// `(offenders, stale)`: the payload types of the covered production sources
/// that `allowed` does not list (`path:line (type)`), the files whose number of
/// set sites with an unreadable type differs from `unreadable` (`(path, count)`,
/// 0 when not listed), and, as stale, the listed types no covered source names
/// and the listed files with no unreadable set site left.
fn drag_payload_offenders(
    sources: &[SourceFile],
    prefixes: &[&str],
    allowed: &[&str],
    unreadable: &[(&str, usize)],
) -> (Vec<String>, Vec<String>) {
    let mut offenders = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut counted: Vec<&str> = Vec::new();
    for file in sources
        .iter()
        .filter(|f| prefixes.iter().any(|p| f.path.starts_with(p)))
    {
        let (types, opaque) = drag_payload_types(file);
        for (ty, line) in &types {
            if allowed.contains(&ty.as_str()) {
                seen.push(ty.clone());
            } else {
                offenders.push(format!("src/{}:{line} ({ty})", file.path));
            }
        }
        let expected = unreadable
            .iter()
            .find(|(path, _)| *path == file.path)
            .map_or(0, |(_, n)| *n);
        if !opaque.is_empty() {
            counted.push(file.path.as_str());
        }
        if opaque.len() != expected && !opaque.is_empty() {
            offenders.push(format!(
                "src/{}: {} payload set site(s) of unreadable type at lines {opaque:?}, \
                 UNREADABLE_PAYLOAD_SETS says {expected}",
                file.path,
                opaque.len()
            ));
        }
    }
    let mut stale: Vec<String> = allowed
        .iter()
        .filter(|ty| !seen.iter().any(|s| s == *ty))
        .map(|ty| ty.to_string())
        .collect();
    stale.extend(
        unreadable
            .iter()
            .filter(|(path, _)| !counted.contains(path))
            .map(|(path, _)| path.to_string()),
    );
    (offenders, stale)
}

/// The files that set a drag payload whose type the guard cannot read (a bare
/// variable, `payload.clone()`), with the exact number of such set sites: the
/// type is then only named by a turbofish read elsewhere, and a new unreadable
/// site must be seen. `(path, count, reason)`.
const UNREADABLE_PAYLOAD_SETS: [(&str, usize, &str); 1] = [(
    "grid/grid.rs",
    2,
    "S5: the column grips and the row grips (`dnd_set_drag_payload(payload.clone())`) set \
     the payload the state built, a `ColumnDragPayload` and a `RowDragPayload`",
)];

/// The drag-and-drop payloads a panel crate, a shared piece or the widget kit sets or reads,
/// which cross to the shell (#698): `(type, reason)`. A drag payload is an exchange through
/// egui's own memory, with no key for the A3 guards to read.
const PANEL_DRAG_PAYLOADS: [(&str, &str); 3] = [
    (
        "ColumnDragPayload",
        "S5: the grid sets it on the column grips; the shell takes it on a graph window \
         (app/graph_window.rs) to plot the dragged columns",
    ),
    (
        "RowDragPayload",
        "S5: the grid sets it on the row grips; the shell takes it on a graph window \
         (app/graph_window.rs) to plot the dragged rows",
    ),
    (
        "RowDrag",
        "#702: the kit's row drag (`reorder_list.rs` sets it); two listed doors let others read it: \
         `dragging` (shared-pieces `object_dnd` knows a row drag is under way) and \
         `reorder_move` (the shell turns the hovered row into a move)",
    ),
];

/// A3, the drag payloads (#698, #702): every egui drag-and-drop payload type a panel
/// crate, a shared piece or the widget kit sets or reads is listed in [`PANEL_DRAG_PAYLOADS`]
/// with the reason it crosses a crate boundary; an unlisted type and a listed
/// type no covered source names both fail. How the type is read: see
/// [`drag_payload_types`].
#[test]
fn every_drag_payload_of_a_panel_crate_is_listed() {
    let allowed: Vec<&str> = PANEL_DRAG_PAYLOADS.iter().map(|(t, _)| *t).collect();
    let unreadable: Vec<(&str, usize)> = UNREADABLE_PAYLOAD_SETS
        .iter()
        .map(|(path, n, _)| (*path, *n))
        .collect();
    let (offenders, stale) =
        drag_payload_offenders(&sources::sources(), &door_prefixes(), &allowed, &unreadable);
    assert!(
        offenders.is_empty(),
        "a panel crate or a shared piece uses a drag payload not in PANEL_DRAG_PAYLOADS: \
         list it with its reason, or keep the drag inside the crate: {offenders:?}"
    );
    assert!(
        stale.is_empty(),
        "PANEL_DRAG_PAYLOADS lists a type, or UNREADABLE_PAYLOAD_SETS a file, that no \
         covered source has any more (remove the entry): {stale:?}"
    );
    for (_, reason) in PANEL_DRAG_PAYLOADS {
        assert!(!reason.trim().is_empty(), "a payload needs its reason");
    }
}

/// The witness: an unlisted payload type in a planted `grid/` file is an
/// offender, whether read from a turbofish or from a struct literal at a set
/// site; a listed one is not, a listed one nobody names is stale; test code, a
/// comment and an uncovered crate are not this guard's business.
#[test]
fn the_drag_payload_guard_sees_a_payload_and_a_stale_entry() {
    let grid = |code: &str| file("grid/a.rs", code);
    let check = |files: &[SourceFile], allowed: &[&str]| {
        drag_payload_offenders(files, &door_prefixes(), allowed, &[])
    };
    let (offenders, stale) = check(
        &[grid(
            "fn f(c: &Context) { egui::DragAndDrop::payload::<Foo>(c); }",
        )],
        &[],
    );
    assert_eq!(offenders.len(), 1, "{offenders:?}");
    assert!(offenders[0].starts_with("src/grid/a.rs:") && offenders[0].contains("(Foo)"));
    assert!(stale.is_empty());
    for code in [
        "fn f(r: Response) { r.dnd_set_drag_payload(Foo { a: 1 }); }",
        "fn f(r: Response) { r.dnd_set_drag_payload(Foo::new(1)); }",
        "fn f(ui: &mut Ui) { ui.dnd_drag_source(id, Foo { a: 1 }, |ui| {}); }",
        "fn f(ui: &mut Ui) { ui.dnd_hover_payload::<Foo>(); }",
        "fn f(c: &Context) { egui::DragAndDrop::has_payload_of_type::<crate::Foo>(c); }",
    ] {
        let (offenders, _) = check(&[grid(code)], &[]);
        assert_eq!(offenders.len(), 1, "not seen: {code}");
    }
    // Listed, stale.
    let (offenders, stale) = check(
        &[grid(
            "fn f(c: &Context) { egui::DragAndDrop::payload::<Foo>(c); }",
        )],
        &["Foo"],
    );
    assert!(offenders.is_empty() && stale.is_empty());
    let (offenders, stale) = check(&[grid("fn f() {}")], &["Foo"]);
    assert!(offenders.is_empty());
    assert_eq!(stale, ["Foo"]);
    // Unreadable set sites are counted per file, exactly.
    let site = "fn f(r: Response, p: Foo) { r.dnd_set_drag_payload(p.clone()); }\n";
    let read = "fn g(c: &Context) { egui::DragAndDrop::payload::<Foo>(c); }\n";
    let counted = |text: &str, n: usize| {
        drag_payload_offenders(
            &[grid(text)],
            &door_prefixes(),
            &["Foo"],
            &[("grid/a.rs", n)],
        )
    };
    let two = format!("{site}{read}{}", site.replace("fn f", "fn h"));
    let (offenders, stale) = counted(&two, 2);
    assert!(offenders.is_empty() && stale.is_empty(), "{offenders:?}");
    let three = format!("{two}{}", site.replace("fn f", "fn i"));
    assert_eq!(counted(&three, 2).0.len(), 1, "a third site goes unseen");
    assert_eq!(counted(&two, 3).0.len(), 1, "a missing site goes unseen");
    assert_eq!(
        check(&[grid(&format!("{site}{read}"))], &["Foo"]).0.len(),
        1
    );
    let (_, stale) = counted(read, 2);
    assert_eq!(stale, ["grid/a.rs"]);
    // Not this guard's business.
    for text in [
        "#[cfg(test)]\nmod t { fn f(c: &Context) { egui::DragAndDrop::payload::<Foo>(c); } }",
        "// egui::DragAndDrop::payload::<Foo>(c)\nfn f() {}",
    ] {
        assert!(
            check(&[grid(text)], &[]).0.is_empty(),
            "false positive: {text}"
        );
    }
    // The widget kit is covered since #702; the shell is not.
    let payload = "fn f(c: &Context) { egui::DragAndDrop::payload::<Foo>(c); }";
    assert_eq!(check(&[file("widgets/a.rs", payload)], &[]).0.len(), 1);
    assert!(check(&[file("app/a.rs", payload)], &[]).0.is_empty());
}

/// `crate -> dependency` of every manifest in `manifests` (name, text) that
/// names a panel crate other than itself, when the crate is a panel or sits
/// below the panels. The key of a `[dependencies]`-style line is read, comments
/// and values are not.
fn panel_dependency_offenders(
    manifests: &[(String, String)],
    panels: &[&str],
    below: &[&str],
) -> Vec<String> {
    let mut offenders = Vec::new();
    for (name, text) in manifests {
        if !panels.contains(&name.as_str()) && !below.contains(&name.as_str()) {
            continue;
        }
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') {
                continue;
            }
            // The dependency a line names: a `[dependencies.<crate>]` header,
            // the key of an entry, or the `package = "<crate>"` of a renamed one
            // (inline or on its own line).
            let mut named: Vec<String> = Vec::new();
            if let Some(header) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                if let Some((table, dependency)) = header.rsplit_once('.') {
                    if table.trim_start_matches('[').ends_with("dependencies") {
                        named.push(dependency.trim().trim_matches('"').to_string());
                    }
                }
            } else if let Some((key, value)) = line.split_once('=') {
                named.push(key.trim().trim_matches('"').to_string());
                if let Some(at) = value.find("package") {
                    let rest = &value[at + "package".len()..];
                    if let Some(rest) = rest.trim_start().strip_prefix('=') {
                        if let Some(quoted) = rest.trim_start().strip_prefix('"') {
                            if let Some((package, _)) = quoted.split_once('"') {
                                named.push(package.to_string());
                            }
                        }
                    }
                }
                if key.trim() == "package" {
                    named.push(value.trim().trim_matches('"').to_string());
                }
            }
            for key in named {
                if panels.contains(&key.as_str()) && key != *name {
                    offenders.push(format!("{name} -> {key}"));
                }
            }
        }
    }
    offenders
}

/// A3 (#670): a panel crate depends on no other panel crate, and neither the
/// widget kit nor the shared pieces depend on a panel (they are below the
/// panels: what two panels draw goes in a shared piece, never in one of them).
#[test]
fn no_panel_crate_depends_on_another_panel() {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let manifests: Vec<(String, String)> = PANEL_CRATES
        .iter()
        .chain(BELOW_PANEL_CRATES.iter())
        .map(|name| {
            let manifest = crates.join(name).join("Cargo.toml");
            let text = std::fs::read_to_string(&manifest)
                .unwrap_or_else(|e| panic!("manifest of {name}: {e}"));
            (name.to_string(), text)
        })
        .collect();
    let offenders = panel_dependency_offenders(&manifests, &PANEL_CRATES, &BELOW_PANEL_CRATES);
    assert!(
        offenders.is_empty(),
        "a panel crate depends on another panel, or a crate below the panels on one: \
         move what they share into `stokesforge-shared-pieces` (#670): {offenders:?}"
    );
}

/// The witness: two planted manifests, one naming the other, are one offender;
/// a panel naming itself in its own `[[test]]`, a comment, a value and a crate
/// that is neither a panel nor below the panels are not.
#[test]
fn the_panel_dependency_guard_sees_a_panel_naming_another() {
    let manifest = |name: &str, text: &str| (name.to_string(), text.to_string());
    let panels = ["panel-a", "panel-b"];
    let below = ["kit"];
    let offenders = panel_dependency_offenders(
        &[
            manifest(
                "panel-a",
                "[dependencies]\npanel-b = { path = \"../panel-b\" }\n",
            ),
            manifest("panel-b", "[dependencies]\nserde = \"1\"\n"),
        ],
        &panels,
        &below,
    );
    assert_eq!(offenders, ["panel-a -> panel-b"]);
    let offenders = panel_dependency_offenders(
        &[manifest(
            "kit",
            "[dev-dependencies]\npanel-a = { path = \"../panel-a\" }\n",
        )],
        &panels,
        &below,
    );
    assert_eq!(offenders, ["kit -> panel-a"]);
    for text in [
        "[dependencies]\n# panel-b = { path = \"../panel-b\" }\npanel-a = \"x\"\n",
        "[package]\ndescription = \"panel-b\"\n",
    ] {
        assert!(
            panel_dependency_offenders(&[manifest("panel-a", text)], &panels, &below).is_empty(),
            "false positive: {text}"
        );
    }
    // A table header, a renamed dependency (inline or in a table) and a
    // dev-dependency are all read.
    for (text, expected) in [
        (
            "[dependencies.panel-b]\npath = \"../panel-b\"\n",
            "panel-a -> panel-b",
        ),
        (
            "[dev-dependencies.panel-b]\nversion = \"1\"\n",
            "panel-a -> panel-b",
        ),
        (
            "[dependencies]\nx = { package = \"panel-b\", path = \"../b\" }\n",
            "panel-a -> panel-b",
        ),
        (
            "[dependencies.x]\npackage = \"panel-b\"\n",
            "panel-a -> panel-b",
        ),
        (
            "[dev-dependencies]\npanel-b = { path = \"../b\" }\n",
            "panel-a -> panel-b",
        ),
    ] {
        assert_eq!(
            panel_dependency_offenders(&[manifest("panel-a", text)], &panels, &below),
            [expected],
            "not seen: {text}"
        );
    }
    // The shell is not below the panels: it depends on them.
    assert!(panel_dependency_offenders(
        &[manifest("shell", "[dependencies]\npanel-a = \"x\"\n")],
        &panels,
        &below
    )
    .is_empty());
}

/// The names of the fork of the application state that a detached workbook once
/// used (#475, L2): `path:line` of each use in production code. One shared
/// state serves every window; a copy of it that is synchronised and "adopted"
/// back is the mechanism the step removed.
fn state_fork_names(sources: &[SourceFile]) -> Vec<String> {
    const FORBIDDEN: [&str; 4] = [
        "fork_for_detached_view",
        "sync_detached_",
        "adopt_detached_",
        "return_selection_to_detached",
    ];
    let mut found = Vec::new();
    for file in sources {
        let source = file.production();
        for i in 0..source.mask.len() {
            if (i == 0 || !is_ident(source.mask[i - 1]))
                && FORBIDDEN
                    .iter()
                    .any(|name| starts_with_at(&source.mask, i, name))
            {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

#[test]
fn no_detached_window_has_a_fork_of_the_state() {
    let offenders = state_fork_names(&sources::sources());
    assert!(
        offenders.is_empty(),
        "a detached window paints and writes the shared state under the application lock; \
         no fork, no `sync_detached_*`, no `adopt_detached_*` (#475): {offenders:?}"
    );
}

/// The witness: each name is seen, in any file of either crate; a comment, test
/// code and a longer unrelated name pass.
#[test]
fn the_fork_guard_sees_every_name_of_the_fork() {
    for code in [
        "fn f(s: &AppState) { s.fork_for_detached_view(); }",
        "fn f(v: &mut AppState) { v.sync_detached_snapshot(s); }",
        "fn f(v: &mut AppState) { v.sync_detached_sheet_editor(r); }",
        "fn f(v: &mut AppState) { v.adopt_detached_book_view(s, b); }",
        "fn f(s: &AppState) { s.return_selection_to_detached_view(v, b); }",
    ] {
        for path in ["app/window_detach.rs", "app-state/state.rs"] {
            assert_eq!(
                state_fork_names(&[file(path, code)]).len(),
                1,
                "not seen in {path}: {code}"
            );
        }
    }
    for (path, code) in [
        ("app/a.rs", "fn f() {} // fork_for_detached_view()"),
        (
            "app/a.rs",
            "fn f() {}\n#[cfg(test)]\nmod tests { fn g() { s.fork_for_detached_view(); } }",
        ),
        (
            "app/a.rs",
            "fn f() { s.adopt_next(); s.adopt_joined_lines(); }",
        ),
    ] {
        assert!(
            state_fork_names(&[file(path, code)]).is_empty(),
            "false positive: {code}"
        );
    }
}

/// The patch of #457 (winit reporting the root occluded, so that a covered root
/// kept running) in production code: `path:line` of each use. A detached window
/// serves itself since #475 and nothing needs the root to run while it is covered.
fn covered_root_patch_names(sources: &[SourceFile]) -> Vec<String> {
    const FORBIDDEN: [&str; 2] = ["set_reports_occlusion", "frame_starvation"];
    let mut found = Vec::new();
    for file in sources {
        let source = file.production();
        for i in 0..source.mask.len() {
            if (i == 0 || !is_ident(source.mask[i - 1]))
                && FORBIDDEN
                    .iter()
                    .any(|name| starts_with_at(&source.mask, i, name))
            {
                found.push(format!(
                    "src/{}:{}",
                    file.path,
                    line_of(&source.original, i)
                ));
            }
        }
    }
    found
}

#[test]
fn nothing_keeps_the_root_running_for_a_covering_window() {
    let offenders = covered_root_patch_names(&sources::sources());
    assert!(
        offenders.is_empty(),
        "a detached window serves itself in its own passes; the occlusion opt-in and the \
         frame-starvation patch of #457 are gone (#475): {offenders:?}"
    );
}

/// The witness: both names are seen; a comment, test code and a longer name pass.
#[test]
fn the_covered_root_guard_sees_both_names() {
    for code in [
        "fn f(w: &W) { w.set_reports_occlusion(true); }",
        "use winit::platform::wayland::frame_starvation;",
    ] {
        assert_eq!(
            covered_root_patch_names(&[file("app/a.rs", code)]).len(),
            1,
            "not seen: {code}"
        );
    }
    for code in [
        "fn f() {} // set_reports_occlusion(true)",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g() { w.set_reports_occlusion(true); } }",
        "fn f() { my_frame_starvation_free(); }",
    ] {
        assert!(
            covered_root_patch_names(&[file("app/a.rs", code)]).is_empty(),
            "false positive: {code}"
        );
    }
}

/// `APP_ID` is what ties a window to `stokesforge.desktop` and to its icon.
#[test]
fn the_application_id_is_the_desktop_name() {
    let script = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/install-linux.sh"),
    )
    .expect("scripts/install-linux.sh");
    let id = stokesforge_app::app_logo::APP_ID;
    for expected in [format!("applications/{id}.desktop"), format!("Icon={id}")] {
        assert!(
            script.contains(&expected),
            "install-linux.sh writes no `{expected}`: the window id and the desktop entry diverged"
        );
    }
}

// -- The server thread's lock discipline (#475) --

const SERVER_MODULE: &str = "app/server.rs";

/// The calls of `needles` in the production code of the application crate
/// outside [`SERVER_MODULE`].
fn calls_outside_server(sources: &[SourceFile], needles: &[&str]) -> Vec<String> {
    sources
        .iter()
        .filter(|file| file.path != SERVER_MODULE && !file.path.starts_with("app-state/"))
        .flat_map(|file| {
            file.production()
                .code_as_text()
                .lines()
                .enumerate()
                .filter(|(_, line)| needles.iter().any(|needle| line.contains(needle)))
                .map(|(index, _)| format!("src/{}:{}", file.path, index + 1))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The background follow-up (autosave, script, recalculation) is the server
/// thread's; the paint pass reaches it only through the fallback of
/// `app/server.rs`. And the thread wakes the windows through `wake()` alone.
#[test]
fn the_background_polls_and_the_wake_live_only_in_the_server_module() {
    let sources = sources::sources();
    assert!(
        sources.iter().any(|f| f.path == SERVER_MODULE),
        "{SERVER_MODULE} not read: the guard would no longer see the module"
    );
    let offenders = calls_outside_server(
        &sources,
        &[
            ".poll_autosave(",
            ".poll_script(",
            ".poll_recalc(",
            ".poll_extensions(",
        ],
    );
    assert!(
        offenders.is_empty(),
        "poll_autosave / poll_script / poll_recalc / poll_extensions outside app/server.rs \
         (#475, lock discipline in .claude/rules/app-server.md): {offenders:?}"
    );
    // The thread wakes the windows in one place, and `logic` asks for no wake.
    let server = sources
        .iter()
        .find(|f| f.path == SERVER_MODULE)
        .expect("server module");
    assert_eq!(
        server
            .production()
            .code_as_text()
            .matches("request_repaint_of(")
            .count(),
        1,
        "the thread wakes the windows only in wake() (one request_repaint_of)"
    );
    let shell = sources.iter().find(|f| f.path == "app.rs").expect("app.rs");
    let text = shell.production().code_as_text();
    let start = text.find("fn logic(").expect("logic");
    let end = text[start..]
        .find("\n    }\n")
        .map_or(text.len(), |e| start + e);
    assert!(
        !text[start..end].contains("request_repaint"),
        "logic() schedules no wake: the server thread owns it (#475)"
    );
}

#[test]
fn the_server_guard_sees_a_call_outside_the_module() {
    let sources = vec![
        file("app/server.rs", "fn a(s: &mut S) { s.poll_script(); }"),
        file("app.rs", "fn b(s: &mut S) { s.poll_recalc(); }"),
    ];
    assert_eq!(
        calls_outside_server(&sources, &[".poll_recalc(", ".poll_script("]),
        vec!["src/app.rs:1".to_string()]
    );
}

/// The thread only ever `try_lock`s: a blocking `.lock()` or `lock_arc()` of
/// the shared application is the UI side's (`AppSlot`), never the thread's.
#[test]
fn the_server_thread_never_blocks_on_the_lock() {
    let sources = sources::sources();
    let server = sources
        .iter()
        .find(|f| f.path == SERVER_MODULE)
        .expect("server module");
    let text = server.production().code_as_text();
    for name in ["serve_once", "with_lock_retry"] {
        let start = text.find(&format!("fn {name}")).expect("function");
        let end = text[start..]
            .find("\n}\n")
            .map_or(text.len(), |e| start + e);
        let body = &text[start..end];
        assert!(body.contains("try_lock"), "{name} must use try_lock");
        assert!(
            !body.contains(".lock()") && !body.contains("lock_arc"),
            "{name} blocks on the lock"
        );
    }
}

const PUBLISH_MODULE: &str = "app/window_detach.rs";

/// Every `show_viewport_deferred(` call of the production code that is not in
/// `fn publish_viewports` of [`PUBLISH_MODULE`] (#475, step 2: the windows are
/// published after the application lock is released, in one place).
fn publications_outside_the_publish_function(sources: &[SourceFile]) -> Vec<String> {
    let mut offenders = Vec::new();
    for file in sources {
        let text = file.production().code_as_text();
        let allowed = (file.path == PUBLISH_MODULE)
            .then(|| text.find("fn publish_viewports"))
            .flatten()
            .map(|start| {
                let end = text[start..]
                    .find("\n}\n")
                    .map_or(text.len(), |e| start + e);
                start..end
            });
        for (position, _) in text.match_indices(".show_viewport_deferred(") {
            if allowed
                .as_ref()
                .is_some_and(|range| range.contains(&position))
            {
                continue;
            }
            let line = text[..position].matches('\n').count() + 1;
            offenders.push(format!("src/{}:{line}", file.path));
        }
    }
    offenders
}

#[test]
fn show_viewport_deferred_lives_only_in_the_publish_function() {
    let sources = sources::sources();
    assert!(
        sources.iter().any(|f| f.path == PUBLISH_MODULE),
        "{PUBLISH_MODULE} not read: the guard would no longer see the module"
    );
    let offenders = publications_outside_the_publish_function(&sources);
    assert!(
        offenders.is_empty(),
        "show_viewport_deferred outside publish_viewports (#475: the windows are \
         published after the application lock is released): {offenders:?}"
    );
}

#[test]
fn the_publication_guard_sees_a_call_elsewhere() {
    let sources = vec![
        file(
            PUBLISH_MODULE,
            "fn publish_viewports(c: &C) {\n    c.show_viewport_deferred(a);\n}\n\nfn other(c: &C) {\n    c.show_viewport_deferred(b);\n}\n",
        ),
        file("app.rs", "fn ui(c: &C) { c.show_viewport_deferred(x); }"),
    ];
    assert_eq!(
        publications_outside_the_publish_function(&sources),
        vec![
            "src/app/window_detach.rs:6".to_string(),
            "src/app.rs:1".to_string()
        ]
    );
}

/// A viewport closure takes the application lock through
/// `lock_app_from_viewport` alone (#475): it waits for the lock, and panics
/// instead of hanging if its own thread holds the UI guard. A `lock_arc(` of
/// the shared application elsewhere would skip that check.
#[test]
fn the_application_lock_is_taken_only_by_the_server_module() {
    let sources = sources::sources();
    let offenders = calls_outside_server(&sources, &[".lock_arc(", ".try_lock_arc("]);
    assert!(
        offenders.is_empty(),
        "lock_arc outside app/server.rs (#475: a window locks through \
         lock_app_from_viewport): {offenders:?}"
    );
    // The detached graph window does use the door.
    let window = sources
        .iter()
        .find(|f| f.path == "app/detached_graph.rs")
        .expect("detached_graph.rs");
    assert!(
        window
            .production()
            .code_as_text()
            .contains("lock_app_from_viewport("),
        "the detached graph window locks through lock_app_from_viewport"
    );
}

#[test]
fn the_lock_guard_sees_a_call_elsewhere() {
    let sources = vec![
        file("app/server.rs", "fn a(s: &S) { s.lock_arc(); }"),
        file("app/window_detach.rs", "fn b(s: &S) { s.lock_arc(); }"),
    ];
    assert_eq!(
        calls_outside_server(&sources, &[".lock_arc("]),
        vec!["src/app/window_detach.rs:1".to_string()]
    );
}

// ---------------------------------------------------------------------------
// The preview of an extension is drawn by the graph and nowhere else (#617)
// ---------------------------------------------------------------------------

/// The lines of the production code outside `allowed` that contain `needle`,
/// `path:line`.
fn lines_with_outside(sources: &[SourceFile], needle: &str, allowed: &[&str]) -> Vec<String> {
    sources
        .iter()
        .filter(|file| {
            !allowed.contains(&file.path.as_str()) && !file.path.starts_with("app-state/")
        })
        .flat_map(|file| {
            file.production()
                .code_as_text()
                .lines()
                .enumerate()
                .filter(|(_, line)| line.contains(needle))
                .map(|(index, _)| format!("src/{}:{}", file.path, index + 1))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// A preview replaces the snapshot's tree for **drawing a graph** only: the grid,
/// the export, the save and the freezing of the axes read the snapshot. The
/// preview is read (`AppState::data_previews`) in one place, the module of the
/// panel, which publishes it; and only the graph window reads what is published.
#[test]
fn the_preview_of_an_extension_is_read_by_the_graph_window_alone() {
    let sources = sources::sources();
    for path in ["app/extension_panel.rs", "app/graph_window.rs"] {
        assert!(
            sources.iter().any(|f| f.path == path),
            "{path} not read: the guard would no longer see it"
        );
    }
    assert!(
        lines_with_outside(&sources, ".data_previews(", &["app/extension_panel.rs"]).is_empty()
    );
    let offenders = lines_with_outside(
        &sources,
        "extension_panel::published(",
        &["app/graph_window.rs"],
    );
    assert!(
        offenders.is_empty(),
        "the published preview is read outside the graph window (the grid, the export and \
         the axes read the snapshot): {offenders:?}"
    );
}

/// The extent of the workspace (#621): every floating window, tab or free
/// extension window, feeds it through the one call of `show_floating`; the
/// module of the extension panel only keeps its own rectangles. Witness: a
/// second call (in the panel, say) is seen.
#[test]
fn the_workspace_extent_is_computed_in_one_place() {
    let sources = sources::sources();
    let offenders = lines_with_outside(
        &sources,
        "workspace_extent(",
        &["app/window_placement.rs", "app/window_stack.rs"],
    );
    assert!(
        offenders.is_empty(),
        "a second computation of the workspace extent: {offenders:?}"
    );
    let stack = sources
        .iter()
        .find(|f| f.path == "app/window_stack.rs")
        .expect("window_stack.rs read");
    let calls = stack
        .production()
        .code_as_text()
        .matches("workspace_extent(")
        .count();
    assert_eq!(calls, 1, "show_floating is the one place of the extent");
    let panel = file(
        "app/extension_panel.rs",
        "fn f() { let e = workspace_extent(v, r); }",
    );
    assert_eq!(
        lines_with_outside(
            &[panel],
            "workspace_extent(",
            &["app/window_placement.rs", "app/window_stack.rs"]
        )
        .len(),
        1,
        "the witness: a call in the panel is seen"
    );
}

/// The witness: a read of the published preview in the grid is seen, in the
/// graph window it passes.
#[test]
fn the_preview_guard_sees_a_read_in_the_grid() {
    let read = "fn f(ui: &Ui) { let p = extension_panel::published(ui.ctx()); }";
    assert_eq!(
        lines_with_outside(
            &[file("app/grid.rs", read)],
            "extension_panel::published(",
            &["app/graph_window.rs"]
        )
        .len(),
        1
    );
    assert!(lines_with_outside(
        &[file("app/graph_window.rs", read)],
        "extension_panel::published(",
        &["app/graph_window.rs"]
    )
    .is_empty());
}
