# Context loading rules

**Load what the task needs, not the workspace.** Each row of Routing says what to
open, in which order, and above all **what not to open**.

The order is always the same: the `docs/` page **first** (it routes and gives
the invariants), the code after. `docs/invariants.md` applies to all domains:
read it before touching rendering, history or the actor.

**Rules files.** One file per domain in `.claude/rules/<domain>.md`, listed in the "Rules file" column below. This file stays outside `.claude/rules/` on purpose: a file there without `paths:` would load at every start.

## Routing

| Task | Read first | Load | Do not open | Rules file |
|---|---|---|---|---|
| Tree, columns, `PlotSpec` | `docs/data-model.md` | `stokesforge-core`, `stokesforge-id`, `stokesforge-plot` | `commands`, `session`, `persistence`, `app` | `series.md` |
| Undo/redo, macros | `docs/commands-and-history.md` | `stokesforge-commands` + `stokesforge-core` read-only | `session`, `persistence`, `app` | `copy.md`, `formulas.md` |
| `.stf` format, `save`/`load` | `docs/persistence.md` | `stokesforge-persistence`, `stokesforge-core`, `stokesforge-plot` | `session`, `render*`, `app` | `analysis.md`, `series.md` |
| Actor, concurrency, snapshots | `docs/session.md` | `stokesforge-session`, `stokesforge-core`, `stokesforge-commands`, `stokesforge-persistence` | `script`, `app` | `formulas.md`, `copy.md`, `analysis.md` |
| Plot, axes, export, formulas | `docs/rendering.md` | `stokesforge-render` **first**, then the target backend, + `stokesforge-plot` and `stokesforge-core::resolve` read-only | `commands`, `persistence`, `script` | `rendering.md`, `series.md` |
| Script runner, `pyst` surface | `docs/python-and-scripting.md` | `stokesforge-script` (`src/host/`, `python/pyst/`, `wire.rs`) | `render*`, `persistence` | `pyst.md` |
| Extension process (Python child, uv environment, `stokesforge_extension`, host/client protocol) | `docs/python-and-scripting.md` § Extensions: a Python file in its own process (#616), then `docs/session.md` § An extension's write | `stokesforge-extensions` (`lib.rs` `//!`, then the module; the author API is `python/stokesforge_extension/`); `stokesforge-session/src/extension_write.rs` read-only | `render*`, `persistence`, `script`; `app-state` except the extensions below | `formulas.md` |
| Open extensions in the application (#617: panel state, previews, commit, menu) | `docs/python-and-scripting.md` § Extensions: a Python file in its own process (#616), then the `//!` of `stokesforge-app-state/src/extensions.rs` | `stokesforge-app-state/src/extensions.rs` + `state/extensions.rs`, `stokesforge-extensions/src/{process,fake,ui}.rs`, `stokesforge-app-state/tests/extensions.rs`; `stokesforge-core/src/preview.rs` read-only | `render*`, `persistence`, the rest of `app-state` | `app.md`, `app-state.md`, `windows.md` |
| Window, shortcuts, grid | `docs/application/shell-and-code.md` (§ Code split: `app.rs` and `src/app/` (#115) — the module → role table) | `stokesforge-app-state/src/state.rs` (the state without egui, #263) for the decision, then **the single module** of the surface in `src/app/` (grid `stokesforge-grid/src/grid.rs`, workbook `app/workbook.rs`, graph `graph_window.rs`, Graph Properties window `plot_settings.rs` and its panel `stokesforge-graph-properties/src/`, Analysis window `analysis_dialog.rs` and its body `stokesforge-analysis-forms/src/`, Import window `import_wizard.rs` and Origin chooser `origin_import.rs` with their bodies `stokesforge-import-wizard/src/`, Analysis menu `stokesforge-shared-pieces/src/analysis_menu.rs`, menus `menus.rs`, windows `window_*.rs`…); `app.rs` only for orchestration (panel order, `collect_shortcuts`, deferred application, confirmations); `stokesforge-session`; `stokesforge-render-egui` if the task touches the graph | `render-svg`, `persistence`, the other modules of `src/app/` (except a new window or dialog: see the rule under the table) | `app.md`, `app-state.md`, `app-ui.md`, `menus-panels.md`, `windows.md`, `formulas.md`, `rendering.md` (a file of `stokesforge-widgets` or `stokesforge-shared-pieces`: `app.md`, `app-ui.md`, `menus-panels.md`; of `stokesforge-ui-memory`: `app.md` and `app-ui.md` only, it draws no menu; of `stokesforge-graph-properties`: `app.md`, `app-ui.md`, `menus-panels.md`, `windows.md`, and `series.md` for `curve_settings.rs`; of `stokesforge-analysis-forms`: `app.md`, `app-ui.md`, `menus-panels.md`, `windows.md`, and `analysis.md`; of `stokesforge-import-wizard` or `stokesforge-grid`: `app.md`, `app-ui.md`, `menus-panels.md`, `windows.md`) |
| Menu, right-click (entry, section, disabling) | `docs/menus.md` | `stokesforge-app/src/app/menus.rs` + the shared painting of the surface (`object_menu`, `columns_menu_contents`…), `stokesforge-widgets/src/menu_sections.rs` | the other modules of `src/app/` | `app.md`, `app-ui.md`, `menus-panels.md`, `windows.md` (a file of `stokesforge-widgets`: `app.md`, `app-ui.md`, `menus-panels.md`) |
| Behaviour of a field, message, dialog, confirmation, disabling, keyboard/mouse gesture | `docs/interface-standard.md` (#217: *in place* / *planned* state of each section) | the module of the surface in `src/app/`, `app/dialogs.rs`, `app/shortcuts.rs`, `keys.rs`, `theme.rs` | the other modules of `src/app/` | `app.md`, `app-ui.md`, `menus-panels.md`, `windows.md` (a file of `stokesforge-widgets` or `stokesforge-shared-pieces`: `app.md`, `app-ui.md`, `menus-panels.md`; of `stokesforge-ui-memory`: `app.md` and `app-ui.md` only, it draws no menu; of `stokesforge-graph-properties`: `app.md`, `app-ui.md`, `menus-panels.md`, `windows.md`, and `series.md` for `curve_settings.rs`; of `stokesforge-analysis-forms`: `app.md`, `app-ui.md`, `menus-panels.md`, `windows.md`, and `analysis.md`; of `stokesforge-import-wizard` or `stokesforge-grid`: `app.md`, `app-ui.md`, `menus-panels.md`, `windows.md`), `errors.md` |
| Interface text (label, tooltip, message) | `docs/ui-texts.md` + skill `stokesforge-ui-texts` | the single file of `stokesforge-app`, `stokesforge-app-state`, `stokesforge-widgets`, `stokesforge-shared-pieces`, `stokesforge-graph-properties`, `stokesforge-analysis-forms` `stokesforge-import-wizard` or `stokesforge-grid` that holds the text (catalogs in `stokesforge-app-state/i18n/`) | the rest of the crate, the other crates | `app.md`, `app-state.md`, `app-ui.md`, `menus-panels.md`, `windows.md`, `errors.md` (a file of `stokesforge-widgets` or `stokesforge-shared-pieces`: `app.md`, `app-ui.md`, `menus-panels.md`; of `stokesforge-ui-memory`: `app.md` and `app-ui.md` only, it draws no menu; of `stokesforge-graph-properties`: `app.md`, `app-ui.md`, `menus-panels.md`, `windows.md`, and `series.md` for `curve_settings.rs`; of `stokesforge-analysis-forms`: `app.md`, `app-ui.md`, `menus-panels.md`, `windows.md`, and `analysis.md`; of `stokesforge-import-wizard` or `stokesforge-grid`: `app.md`, `app-ui.md`, `menus-panels.md`, `windows.md`) |
| Robustness test `bN` | `docs/tests.md` | `stokesforge-robustness/src/lib.rs` (index) + the **single** `bN` file concerned + the crate it tests | the 20 other files of `tests/` | - |
| Cross-cutting question ("where does X live?") | `docs/README.md` | nothing yet | everything | - |

**New window or dialog (#300, E1).** Choose its **nature** (`DialogNature` in `app/dialogs.rs`, S-F11: it sets the footer, the size class Small / Medium / Large, the initial focus) and add it to the catalog with its `stokesforge_…` identifier. Open the list of existing windows (`docs/windows.md`) and **a reference window of the same type** (its module in `src/app/`: `window_*.rs`, `dialogs.rs`…): imitate a twin, do not invent. These modules then leave the "Do not open" column. Also read `docs/ui-principles.md`.

## AIDevDesk skills

`aidevdesk-builds`, `aidevdesk-forms`, `aidevdesk-trials`, `aidevdesk-work`, `gitlab-issues` and `release-wait` (the folders of `.claude/skills/` holding an `.aidevdesk-stamp`) are synced from AIDevDesk: never edited here, a sync overwrites them. Boundary (#678): a StokesForge skill, rule or `CLAUDE.md` line may **specify** how one of them applies here (which command, file, setting or project rule) and point to it, never copy, correct or work around it. A problem in one of them (a contradiction, a stale rule, a missing behaviour) is reported on the AIDevDesk project (`aidevdesk ticket new --project aidevdesk --title "…" --body-file body.md`, not a GitLab issue); when AIDevDesk offers no place for a project behaviour, that report asks for one (a setting, a hook, a project section) instead of a twisted rule here.

## Committing `.claude/` (#736)

Claude Code's auto-mode classifier reviews every edit and commit of `.claude/rules.md`, `.claude/rules/`, `.claude/skills/` and `.claude/agents/` (its built-in Self-Modification rule). The user decided (form 736-1) to allow, in their own settings (`~/.claude/settings.json`, `autoMode.allow`, after `"$defaults"`), routine edits of these files in this repository and its worktrees whose content grants no permission and changes no hook or auto-mode behaviour; `.claude/settings*.json` and hooks stay outside it. A project `.claude/settings.json` cannot hold that rule (Claude Code reads `autoMode` only from user or managed settings), and no agent writes it. A commit refused anyway is never retried by another path: leave the change as `_stokesforge/<n>-<what>.patch`, say so in the report and on the item (`aidevdesk item set --what`), and the user decides.

## `docs/archive/`

Code comments cite documents by their file name
(`architecture-choisie.md` §4.3, `guide-de-correction-robustesse.md` §F6,
`roadmap-rendu.md`…): they are all in `docs/archive/`. Not maintained —
useful for the *why* of a decision and for options already ruled out,
never as a description of the current state.

The phases cited here and there (0-5 for the foundation, R0-R8 for rendering) are
**all closed**: an `R6`/`R7`/`R8` in a comment names work
done, not work to come.

They predate the renaming (#87): they still say PlotYx, `plotyx-*`, `.plx` and `pyx`, which now read StokesForge, `stokesforge-*`, `.stf` and `pyst` (the file `format-fichier-plx.md` keeps its name).

The bug reports `retours-2026-09-23-bugs.md` and `retours-2026-09-24-bugs.md` (B1…B9, "Bug 1"…), cited in `crates/stokesforge-app/src/app.rs` and `src/app/`, were deleted; all their bugs are fixed. Read them with `git show a6fd933^:docs/chantiers/<file>`. Bugs are tracked as GitLab issues (`glab issue list --label bug`).
