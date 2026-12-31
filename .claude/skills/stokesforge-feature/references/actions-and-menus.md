# Sheet: an action's four surfaces and its place in the menus

Read for every feature before coding (decide where the user finds it), and whenever adding an action, a shortcut, a menu or right-click entry. An action has four surfaces nothing keeps consistent but review: shortcut, menu entry, greying, label.

## Where the rule lives

- Grammar (sections, submenus, absent / greyed, bare verbs, separators): `docs/menus.md` § Rules ; `docs/menus.md` § Canonical order of sections ; `docs/menus.md` § Adding an entry.
- Content and envelope: `docs/menus.md` § The principle: content and envelope.
- Shared painters, operational summary: `.claude/rules/menus-panels.md` § Object Manager, fixed panels, menus.
- Menu bar and thematic menus: `docs/application/menus-and-toolbars.md` § Themed menus (#114).
- Grid context menu, deliberate menu / keyboard gaps: `docs/application/grid.md` § Grid context menus.
- What Qt gave for free: `docs/application/state-and-console.md` § What Qt gave for free, and must be written here.
- Shortcut registry, `SHORTCUT_*`, cursors: `docs/interface-standard.md` § Keyboard and mouse ; `docs/gestures.md` § The model.
- Tab, arrows and `GRID_KEYS`: `docs/application/grid.md` § Tab and arrows belong to the grid (#38).
- Labels: `docs/ui-texts.md` § 1. Rules (skill `stokesforge-ui-texts`).

## Check

- [ ] place decided and stated in the report (menu bar and context menus); nothing reachable only by right-click
- [ ] entry in a section (guard `no_raw_separator_in_a_menu`); absent (no object) or greyed with `.disabled`
- [ ] menu built through `menu_sections::{context_menu, menu_button, drop_down, MenuEntry, menu_config}` (guard `menus_go_through_the_helper`); an entry that acts calls `ui.close()`, or the menu stays open
- [ ] test in the `mod tests` of `app/menus.rs` (greying read through the accessibility tree); toggles: two clicks in the same menu
- [ ] grid menu: decision in `AppState::grid_menu`, tested in `stokesforge-app-state/tests/shell.rs`
- [ ] a new generic widget goes in `crates/stokesforge-widgets` (never in the shell); an item the shell names becomes `pub`, which raises the cap A5 of `PUB_CAPS` (`tests/guards.rs`): the new number shows in review
- [ ] an Analysis form, preview, values zone or warning goes in `crates/stokesforge-analysis-forms` (the shell window `app/analysis_dialog.rs` reads the published margins, hands them in through `BodyInputs` and takes back `BodyOutcome`); the result table is `crates/stokesforge-shared-pieces/src/result_table.rs`; a field, panel, grid or footer menu of the Import window or a row of the Origin chooser goes in `crates/stokesforge-import-wizard` (the windows `app/import_wizard.rs` and `app/origin_import.rs` call `import_contents` / `origin_import_contents` in a fixed order; the template windows stay in the shell); no egui memory shared with the shell
- [ ] a Graph Properties page, field or editor goes in `crates/stokesforge-graph-properties` (the shell window `app/plot_settings.rs` only reads and hands in what the graph published, and takes back `BodyOutcome`); what two surfaces draw goes in `crates/stokesforge-shared-pieces`; no egui memory shared with the shell
- [ ] shortcut collisions: `rg "SHORTCUT_" crates/stokesforge-widgets/src/keys.rs`; shortcut in the registry, a `HELP` row and `help-*` keys in en/fr
- [ ] menu entry with its `shortcut_text`; greying computed from `AppState`
- [ ] label from `state` and a `tr!` key of the `en` catalogue
- [ ] a *view* mode (Page Layout Mode, #426) is toggled by a menu entry and a toolbar button that send **no action** (`request_layout_mode_toggle`, run at the start of the next frame); only a control that changes the model sends an action, after a pending gesture is committed (`flush_layout_edit`); a strip control disabled by the placement says why (`.on_disabled_hover_text`), never `add_enabled_ui` alone
- [ ] shortcut tried while editing a cell (Ctrl+Z undoes the model, not the keystroke)
