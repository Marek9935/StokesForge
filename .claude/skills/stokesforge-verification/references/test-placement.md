# Where a test goes, and what makes it prove something

Read at step 1 of `stokesforge-verification`. Families and guards: `docs/tests.md` § Three families ; `docs/tests.md` § Guards not to break ; before writing: `docs/tests.md` § What to know before writing a test.

## Placement

| What is tested | Where |
|---|---|
| local behaviour | `#[cfg(test)]` in `src/`, next to its code |
| crate property: public contract, boundary, agreement between paths | `crates/*/tests/` |
| the core at its limits | the `bN` batteries of `stokesforge-robustness/tests/` (index in its `src/lib.rs`) |
| an `AppState` decision | `crates/stokesforge-app-state/tests/shell.rs` (`cargo test -p stokesforge-app-state`, no egui to compile) |
| a painted gesture (click, key, layout read from shapes) | the `tests` module of the surface (`src/app/<surface>.rs`), without a window |
| a painted widget of the kit (field, list, tabs, theme) | the `tests` module of its file in `crates/stokesforge-widgets/src/`, with the helpers of `stokesforge-ui-testkit`; never make an item `pub` for a test: the pub caps (A5) refuse it in review |
| a painted screen, grid, panel or tree of the Import wizard or Origin chooser body | the `tests` module of its file in `crates/stokesforge-import-wizard/src/` on the crate bench (`import_body/test_bench.rs`: `import_contents` in a fixed rect); what needs the modal window (Enter, Cancel, templates) is driven from `app/import_wizard.rs` or `app/origin_import.rs`; never `pub` for a test |
| a painted form, preview, values zone or warning of the Analysis body | the `tests` module of its file in `crates/stokesforge-analysis-forms/src/`, from literal inputs (`analysis_contents` in a fixed rect, `values_panel`); what needs the modal window (Accept, Cancel, pick mode, delete confirmation) is driven from `app/analysis_dialog.rs`; never `pub` for a test |
| a painted page or field of Graph Properties (an editor, a check, a label) | the `tests` module of its file in `crates/stokesforge-graph-properties/src/`, from literal inputs (`paint_body`); what needs the modal window (OK, Cancel, Escape) is driven from `app/plot_settings.rs`; never `pub` for a test |
| a painted gesture, menu or layout of the worksheet grid | `stokesforge-grid/src/grid/tests.rs` on the crate bench (`grid_area` in a 700 x 420 frame, strips computed by the bench, `GridInputs` set by hand) when the test names a private grid item (a constant, a pure function, a type); `app/workbook_grid_tests.rs` (the real workbook) when it needs a dialog, the Project Manager, the open graphs or the tab strip; never `pub` for a test |
| orchestration (panel order, deferred application, confirmations, global shortcuts) | the `tests` module of `app.rs`, and nothing else |

A new test file of a crate needs its `mod` line in that crate's `tests/it.rs` (or a `[[test]]` entry with the reason it needs its own process): `docs/tests.md` § Integration test layout.

A decision that must live near the UI is extracted as a **pure function** and tested (`app::grid::column_grip_bands`, `state::active_graph`, `state::drop_payload_action`). Tests follow their code: moving a function moves its tests. A test helper shared between `app` modules is `pub(in crate::app)` in the test module that owns it. A target painted by hand also checks its name, role and state in the published AccessKit tree.

## The witness

A test comparing two paths can pass because both are right — or because **both are wrong the same way**. It needs a case that must stay **different**: `docs/tests.md` § The witness, without which an equality test proves nothing. In the agent pipeline (`.claude/skills/stokesforge-feature/references/agent-prompts.md` § Steps), each witness is checked by mutation (break the code, see the test fail, restore).

## Reproduction vs guard

A **reproduction** fails on purpose and carries `#[ignore = "<reason>"]` (with the issue number). When it starts passing, remove `#[ignore]`: it becomes the guard.

## Measure, do not time

`b17` and `b21` count **allocated bytes**, not milliseconds, so the assertion holds on any machine. Follow that for any new cost test.

## Interface standard building blocks

Which guards and building blocks are *in place* or *planned*: `docs/interface-standard.md` § Building blocks and guards. A *planned* guard does not exist yet: never cite it as green. The rule: `.claude/rules/app.md` § Application (`stokesforge-app` and `stokesforge-app-state`): building blocks and guards, point behavior standard (#217).
