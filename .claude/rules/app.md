---
paths:
  - "crates/stokesforge-app/**"
  - "crates/stokesforge-widgets/**"
  - "crates/stokesforge-ui-memory/**"
  - "crates/stokesforge-shared-pieces/**"
  - "crates/stokesforge-graph-properties/**"
  - "crates/stokesforge-analysis-forms/**"
  - "crates/stokesforge-import-wizard/**"
  - "crates/stokesforge-grid/**"
  - "crates/stokesforge-ui-testkit/**"
  - "crates/stokesforge-app-state/**"
---

## Application (`stokesforge-app` and `stokesforge-app-state`): building blocks and guards

**One boundary held by the compiler (#263).** `stokesforge-app-state` holds everything the application decides without drawing it and has no UI dependency beyond the allowlist of `tests/no_ui_dependency.rs` (it adds wgpu); the UI crates hold what names an egui type (file lists: `docs/application/shell-and-code.md` § The UI crates: the state, the kit, the pieces, the panels and the shell (#263, #669)). Interface logic that is decided goes in `stokesforge-app-state` (never `use egui`: the compiler refuses), drawing or a gesture goes in the UI crate of its surface (kit, shared pieces, panel or shell). Imports are explicit (`use stokesforge_app_state::state::Action;`), with no re-export at the root, except `tr!` (`use stokesforge_app_state::tr;`). The system clipboard (`stokesforge-clipboard`) pulls in winit: the state keeps only neutral bytes (`state::FigureBytes`, an `ExportFormat` and its bytes), `app/figure_copy.rs` translates them to MIME types and phrases the error (`clipboard_error_message`). **`cfg(test)` pitfall**: `cfg(test)` applies only to the tests of the crate that carries it. What the state isolates under `cfg(test)` (preferences path `preferences::default_path`, starting language `i18n::startup_language`, `set_object_manager_open_for_test`) is therefore isolated under the `test-support` feature as well, which the dev-dependency of `stokesforge-app` enables: without it, the app tests (which build an `AppState` with `new`) would read and write the real `preferences.json` (locked by `stokesforge-app/tests/preferences_isolation.rs`). The integration tests of `app-state` do not see `cfg(test)` either: a dev-dependency of the crate on itself enables `test-support` (`tests/isolation_test_support.rs`, #329), without which `cargo test -p stokesforge-app-state` alone reads the real `preferences.json`. Never `test-support` in a normal build or in a `[dependencies]`. `fl!` reads the `i18n.toml` of the **calling** crate: every `i18n.toml` sets the same `domain = "stokesforge_app"` and points to the catalog of `stokesforge-app-state/i18n`.

The empty graph goes through `AddGraph`; `SessionHandle::new_project`, like
`load`, replaces the identity and empties the history after confirmation in the UI.
