# Sheet: docked / detached views

Read before touching a UI surface (workbook, graph, note, matrix, fixed panel, global shortcut, field added to `AppState`).

## Where the rule lives

- Detached view wiring (shared state, sender identity, global shortcuts, egui IDs): `.claude/rules/windows.md` § Interface: wiring not to forget (detached window, layer, dialog).
- Detached windows and viewport wake-up: `.claude/rules/windows.md` § New graphs and detached windows.
- The `'static` constraint of `show_viewport_deferred`: `docs/application/windows-and-panels.md` § Generic detaching of content tabs ; `docs/application/managers.md` § Project Manager and windows by content.
- Fixed panels (PM, OM, console) attached / detached: `.claude/rules/menus-panels.md` § Object Manager, fixed panels, menus ; `docs/application/windows-and-panels.md` § Collapsible and detached panels (#100).
- Object copy between projects, F2 and Ctrl+D: `.claude/rules/copy.md` § Copying objects and figures.

## Check

- [ ] one writing per content, otherwise factor, or change both and say so in the report (rule: "Detached view" in `.claude/rules/windows.md`)
- [ ] the detached window serves itself, with no fork and no queue, and Reattach / Close tried on native Wayland (L4: `docs/application/windows-and-panels.md`)
- [ ] one cell entry in the whole application; a detached write runs under its window's sender identity
- [ ] a new `AppState` field tried in the detached workbook, graph and panels; a state a panel shows besides the model enters `PanelsView` so that the root wakes the panels when it changes
- [ ] a global shortcut tried with a graph active and a workbook detached (the three keys wired in a detached window: `docs/windows.md`)
- [ ] no egui ID computed under `Context::data_mut`
- [ ] a new dialog adds its variant to `OpenDialog` (`state/open_dialog.rs`, exhaustive `kind`) and its predicate to `AppState::open_dialog`; a new detached gesture source drains through `accept_detached_actions` (refused while a dialog is open, band in its window, #471)
- [ ] a new key reader in a detached closure comes after `window_band::stop_keys` (a dialog in the main window removes the key events there, #460); nothing re-reads raw keys before it
- [ ] a new dialog is painted through `show_edit_dialogs` / `confirmations::show` only, by the root, never in a detached closure (#472); a content feature works in every window, a global one stays in the main window
