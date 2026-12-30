# Application: the shell and the code split

Continuation of the contents page [`README.md`](README.md). Contents: the bench principle, the crates (`stokesforge-app-state`, `stokesforge-widgets`, `stokesforge-shared-pieces`, `stokesforge-graph-properties`, `stokesforge-analysis-forms`, `stokesforge-import-wizard`, `stokesforge-grid` / `stokesforge-app`), the **widget kit** (#668, #669) and the module → role table of `src/app/`.

## `stokesforge-app` — the UI shell

**What this crate is not**: a draft of the final interface. The editable grid
with delegates, the properties panel and a complete graph system (multiple
selection, reordering, persisted closing…) will be taken up again entirely
later; nothing here must preempt them.

The bench is deliberately poor. Its role remains to prove that the end-to-end
integration holds — model → command → undo → save → reload, in a real window
— **as long as a failed integration costs only a rewrite of this crate**, and
not a rewrite of everything built on top of it. Two technical foundations are
laid on top of this principle (see below): the layout uses **confined floating
windows** (`egui::Area`), and Save/Load go through a real native file picker
(`rfd`) — these are only scaffolding, not the final panels they will host.

Toolkit: `eframe` / `egui` (layout and rendering), `rfd` (native file
picker).

### The UI crates: the state, the kit, the pieces, the panels and the shell (#263, #669)

The application is split into UI crates, and the compiler holds the
boundaries. **`stokesforge-app-state`** (no egui) receives everything the
application decides without drawing it: `state.rs` + `state/` (`AppState`,
`Action`), `selection.rs`, `preferences.rs`, `analysis.rs`,
`analysis_recent.rs`, `object_manager.rs`, `object_drag.rs`,
`history_text.rs`, `quantities.rs`, `user_colors.rs`, `object_format.rs`,
`text_format.rs`, `errors.rs`, `i18n.rs` (with the `i18n/` catalogs) and
`file_picker.rs`. **`stokesforge-widgets`** (egui, no eframe, no winit) is the
**widget kit** (#668, #669): `theme.rs`, `icons.rs` (with `assets/icons/`),
`keys.rs` (the single registry of keys), `cursors.rs`, `field_state.rs`,
`number_field.rs`, `slider_field.rs`, `font_list.rs`, `color_picker.rs`,
`form.rs`, `tab_strip.rs`, `list_row.rs`, `list_frame.rs`, `tree_lines.rs`,
`reorder_list.rs`, `inplace_edit.rs`, `menu_sections.rs`, `state_toggle.rs`,
`hover_help.rs`, `empty_state.rs`, `busy.rs`, `target_page.rs` and `text_in_view.rs` (the text edit that keeps its caret in view, #681). **`stokesforge-shared-pieces`** (#670; egui, no eframe, no winit; above the kit, below the shell) holds the pieces that two surfaces draw: `theme_picker.rs`, `object_dnd.rs`, `legend_template.rs`, `result_table.rs` and `analysis_menu.rs` (the Analysis menu, #700); the egui-memory and drag-and-drop-state doors of the shared pieces, the panel crates and the kit (exchanges in `MEMORY_DOORS`, own state in `OWN_STATE_DOORS`), and the drag payloads they set (`PANEL_DRAG_PAYLOADS`), are listed in `stokesforge-app/tests/guards.rs` (#698, #702); egui memory itself is reached only through `stokesforge-ui-memory`, under a key private to the crate. **`stokesforge-graph-properties`** (#670; egui, no eframe, no winit; above the shared pieces, below the shell) is the Graph Properties panel: `plot_settings.rs` (body), `curve_settings.rs`, `color_bar_settings.rs` and `theme_manager.rs` (entry `plot_settings_contents`, fed by the `BodyInputs` record the shell fills: published layout and bounds, formula help preference, the drawings and drag slots); the window around it stays in the shell. **`stokesforge-analysis-forms`** (#672; egui, no eframe, no winit; above the shared pieces, below the shell) is the body of the Analysis window: `analysis_body.rs` (entry `analysis_contents`), `analysis_forms.rs` and `analysis_preview.rs`; the window around it (`app/analysis_dialog.rs`) stays in the shell. **`stokesforge-import-wizard`** (#671; egui, no eframe, no winit; above the kit, below the shell) is the body of the Import window and of the Origin chooser: `import_body.rs` (entries `escape_first`, `import_contents`, `import_footer_buttons`, `apply_requests`; the grid and its panels under `import_body/`), `origin_body.rs` (entry `origin_import_contents`) and the private `import_to.rs`; the two windows (`app/import_wizard.rs`, `app/origin_import.rs`) and the template windows stay in the shell. **`stokesforge-grid`** (#700; egui and egui_extras, no eframe, no winit, no system clipboard; above the shared pieces, below the shell) is the worksheet grid: `grid.rs` (entry `grid_area`, the contract types `GridInputs` / `GraphTarget` / `GridStrips`, the cells, header, selection, entry row and menus; the tests are in `grid/tests.rs`), `send_to_graph.rs`, `column_formula_help.rs` and `pick_overlay.rs`; the workbook around it (`app/workbook.rs`) stays in the shell. **`stokesforge-app`** keeps
`main.rs`, `app.rs`, `app/`, `app_logo.rs` and `toolbar.rs`: the windows and the
offer of the figure to the clipboard (`stokesforge-clipboard` pulls in winit, so
it cannot move down). In the paths of this document, a module without a prefix
is in `stokesforge-app/src/` if it is under `app/`, `toolbar` or `app_logo`, in
`stokesforge-widgets/src/` if it is a kit file (listed above, written
`widgets/<file>.rs` in the tables), in `stokesforge-shared-pieces/src/` if it is
one of its five files (written `shared-pieces/<file>.rs`), in
`stokesforge-graph-properties/src/` if it is one of its four files (written
`graph-properties/<file>.rs`), in `stokesforge-analysis-forms/src/` if it is one of its three files
(written `analysis-forms/<file>.rs`), in `stokesforge-import-wizard/src/` if it is one of its
files (written `import-wizard/<file>.rs`), in `stokesforge-grid/src/` if it is one of its files (written `grid/<file>.rs`), and in `stokesforge-app-state/src/`
otherwise.

The kit is generic widgets only (no legend, graph or column knowledge) and sits
**below** the shell: `stokesforge-widgets` does not depend on `stokesforge-app`,
and Cargo refuses the cycle. A new widget goes in `stokesforge-widgets`. Its
`pub` surface is capped, like the shell's and that of `stokesforge-ui-testkit`
(guard A5 `pub_items_stay_capped`, `tests/guards.rs`): an item the shell names
is `pub`, an item only a test names stays `pub(crate)` and its assertion lives
in the kit's own tests. The kit's tests use the helpers of
`stokesforge-ui-testkit` (dev-dependency only, egui and core types in and out).

### Code split: `app.rs` and `src/app/` (#115)

`app.rs` keeps only the **orchestration** of the frame; each interface surface
is a real module of `src/app/` (work package #115, #116–#123): explicit
imports, minimal visibility (`pub(super)` between `app` modules), no
`use …::*` outside test code (guard `no_global_import_outside_tests`), a
head doc per module. Direction of dependencies: `app.rs` → surface modules →
shared building blocks, locked for the widget kit by Cargo
(`stokesforge-widgets` cannot name the shell). A panel never names
`StokesForgeApp` (guard `no_panel_names_the_central_app`). Internal tests follow the code they test: a test lives in
the module of its surface, and the `tests` module of `app.rs` tests only the
orchestration. The guards that read the code walk all of `src/`,
subfolders included, and look for their functions by name (#116): see
`docs/tests.md`.

| File | Role |
|---|---|
| `app.rs` | orchestration: `StokesForgeApp` and its fields, `new` (initial layout, restoring the window state), `ui()` and the **panel order**, `collect_shortcuts` (global shortcuts, consumed before the widgets), deferred application of actions and openings after painting, blocking confirmations (new project, sheet deletion), draining of detached windows, capture and auto-close for verification. No module of `src/app/` borrows a helper from it: what they share lives in `tab.rs`, `window_detach.rs` or `stokesforge-widgets` (#128) |
| `app/menus.rs` | menu bar (`menu_bar` calls `file_menu`, `edit_menu`, `workbook_menu`, `graph_menu`, `view_menu`, `window_menu`) and status bar (`status_bar`, `status_line`) |
| `app/status_history.rs` | read-only window of the last 50 status bar messages, timestamped in UTC (#230) |
| `shared-pieces/analysis_menu.rs` | Analysis menu (#181, moved to the shared pieces with #700): `analysis_menu_contents` (menu bar), `analysis_open_menu` / `analysis_entry` (right-click: `Analysis ▸` submenu, one entry per category, #248), `recent_entries` (last three analyses, #249; state in `analysis_recent.rs`), `calculation_section` (Edit / Recalculate / Detach / Delete on a calculated column), `category_preset`; the shell's `app/analysis_menu.rs` keeps only the last-preset key published for the Object Manager |
| `app/apply_theme_window.rs`, `app/save_theme_window.rs`, `shared-pieces/theme_picker.rs`, `app/theme_menu.rs` | graph themes (#541, #543): the Apply Theme window, the Save Theme As window, the shared tile picker with its cached specimen drawings, and the theme entries of the menus |
| `app/transpose_ui.rs` | linked transposed sheet (#253): the band at the top of the grid (origin, state, Recalculate / Relink) and the confirmation before overwriting edited values |
| `app/export_graph_window.rs` | the Export Graph window: format and Include data, before the system picker (#576) |
| `state/object_edit.rs`, `object_files.rs` | the "edit this object" mode (#577, shared with #579; no egui): `object_edit.rs` is neutral (open from bytes, `take_object_update`, `object_delivered` / `object_failed`, `object_caller_gone`, `object_finish`, `object_raise`, `ObjectWire` channels pumped by the server tick); `object_files.rs` is the file transport on its own thread (`update-N/`, `update.txt`, `done.txt`, `raise`, `gone`, `finish`), `startup::edit_object_request` the flags |
| `state/office_module.rs`, `office_package.rs` | the LibreOffice module in Preferences ▸ Export (#577, Linux; #612, Windows; no egui): `OfficeModule` (status, notice, job under way), `AppState::start_office_job` (one thread per job, ignored while one runs) and `poll_office_module` (non-blocking, in the server tick), `run_job` (look for a `soffice.bin` of the user first, in `/proc`, or on Windows in the process list of the session (`office_windows.rs`): while LibreOffice runs, `unopkg` hangs on Linux, and on Windows starts a hidden LibreOffice on the default profile and leaves it running; then `unopkg add` / `remove`, then `unopkg list` again), `parse_list` (canned outputs), the injectable `OfficeSystem` (`RealOfficeSystem`: locale C, no stdin, 30 s timeout then the process group is killed, with `taskkill /T` on Windows; `unopkg` comes from the `PATH`, on Windows `unopkg.com` from the `InstallPath` LibreOffice registers, then the Program Files folders, then the `PATH`; the shell holds it as `office_system`, whose default panics in tests, like `folder_opener`). `office_package::build_oxt` writes the `.oxt` in memory from `integrations/libreoffice/` (`include_bytes!`, `@VERSION@` = the crate version, `program.txt` = the running program, or its `current` path under a versioned folder) as a stored, fixed-date (deterministic) zip written with `zip::ZipWriter`, the workspace's one zip implementation (#625). The page is `office_module_row` of `app/preferences_window.rs`; it looks once when opened, never on a timer |
| `app/stale_export.rs` | confirmation of an export or a figure copy that shows out-of-date series (#198) |
| `app/analysis_dialog.rs` | analysis window (`modal_dialog_with`: title, footer gating, Accept and Cancel; it reads the published auto margins, hands them to the body and takes back `BodyOutcome`) and confirmation of the deletion of a calculation (`calculation_delete_window`) |
| `analysis-forms/analysis_body.rs` | the body of the analysis window (#672): `analysis_contents` (two columns: form + preview with its tools), the values zone (`values_panel`) and the warning sentences (`warning_text`) |
| `analysis-forms/analysis_forms.rs` | the forms per family (`form_body`, `value_row`, parameter table) |
| `app/analysis_handles.rs` | draggable handles of a calculation on the project graph (#199): visible when the calculation is selected (its curve, or its row in the Results pane), one drag = one `MoveCalculationHandle` |
| `analysis-forms/analysis_preview.rs` | the hand-painted preview (painting only): Point / Zone gestures, navigation like the graph (Ctrl + wheel, Ctrl + drag, double-click), magnet (Shift), average (Shift + wheel), residuals band, cache in egui's temporary memory; its geometry and ticks come from `stokesforge-render` (#261) |
| `app/results_pane.rs` | Results pane under the grid of a workbook: counter, Sheet / Workbook scope, list and series × value table |
| `app/format.rs` | text and object format bars, contextual bar: `format_target`, `text_format_state`, `object_format_state`, `tools_context`, `format_zone`, `format_text`, `format_object`, `run_toolbar_request` (the bars themselves: `crate::toolbar`) |
| `app/project_manager.rs` | Project Manager: `project_manager_panel` (fixed panel) and the tree `project_manager_contents_from_tree`, shared by the panel and the detached window |
| `graph-properties/curve_settings.rs` | series properties window (#177–#179): list, group page and curve page chosen by the selection (#510), color gradients, the bar rows of a group (`curve_settings_page`); opened as the `PlotSettingsTab::Series` tab of `plot_settings_window` |
| `app/object_manager_ui.rs` | painted Object Manager: `object_manager_panel`, `run_object_manager_request`, rows, checkboxes, menus, dragging of series, groups and free objects by the handle (the model: `crate::object_manager`) |
| `app/server.rs` | the server thread (#475): `AppSlot` (owned guard of the shared `StokesForgeApp`: the lock covers the whole application since #475 step 2, the thread touches only `.state`; `Deref` to the app), `lock_app_from_viewport` (the one blocking door for a window closure, panics with a clear message if its own thread holds the UI guard), `ServedApp` (the `eframe::App` the binary runs: takes the lock at the start of `logic`/`ui`/`on_exit`, gives it back at their end; `ui` collects the detached windows into `pending_viewports` and publishes them with `window_detach::publish_viewports` AFTER releasing the guard, the only `show_viewport_deferred` call), `serve_once` / `ServerThread` (try_lock only, autosave write without the lock, `wake()` the single wake rule, exit = release then join). `logic` keeps only the close request; the autosave, script and recalculation polls are the thread's tick, and the paint pass polls them itself only when no thread runs (`poll_*_without_server`). L6: Quit waits for an autosave write in flight (`take_quit_ready` returns false, status message `status-quit-waiting-autosave`, the window keeps painting every 50 ms, the end of the write wakes it); a thread that died of a panic is replaced by the paint pass with one warning (`status-server-stopped`, `tell_server_stopped`); a finished import is applied by the thread (`state/import_apply.rs`: begin under the lock, the commands on a scratch `AppState` over a handle with its own sender identity (a UI write meanwhile is refused with MacroOpen) with the lock released, finish under the lock; the paint pass only opens the windows of `take_books_to_open`; the recent files are recorded after the lock is released); a finished script calls the waker (`AppState::set_waker`, a plain closure that unparks the thread; the 50 ms look stays as the fallback) |
| `app/script_console.rs` | script console: `script_panel`, `script_contents` (the one content, docked and detached, read from the shared state), input, Run/Stop, output |
| `app/tab.rs` | `Tab`, the tab of a content window (workbook, graph, matrix, note, Script Settings), its translations to the model (`tab_for_window`, `tab_node`), its title (`tab_title`, `tab_title_from_tree`, deleted node included) and its mirror readable by `crate::state` (`active_tab_kind`) |
| `app/contents.rs` | contents shared by floating/detached: `tab_contents`, `note_contents`, `matrix_contents` (placeholder) |
| `app/settings_contents.rs` | the Script Settings window (#548): Form / Text tabs, one field per kind of value, hint-shaped fields, number reading that keeps an `i64` exact |
| `app/workbook.rs` | workbook: `book_contents` (content shared by floating/detached: tab strip, Results pane, transpose band, `grid_inputs` fill, then the grid crate's `grid_area`), `sheet_tabs`, `workbook_menu`; its screen tests are in `app/workbook_grid_tests.rs` (#700) |
| `grid/grid.rs` | grid of a sheet (#700, crate `stokesforge-grid`): `grid_area` (scroll area, follow of the keyboard cursor, both mirrored bars; takes `GridInputs`, returns whether an entry was refused), `grid_contents` prepares the table, paints its headers and its virtualized body, then handles the keyboard with `grid_keyboard` (after the cells: the editors consume Tab/Enter first and take the focus back), stacked header, gutter, cells, `grid_edit_menu`, keyboard focus (`GRID_KEYS`, `keyboard_focus_outside_grid`), `column_grip_bands` (grip for dragging columns), type and role labels |
| `grid/send_to_graph.rs`, `grid/column_formula_help.rs`, `grid/pick_overlay.rs` | the "Send to" entries over the open graphs handed in, the "?" icon of the formula cell (#404) and the column-pick layer over the grid (#630) |
| `app/figure_copy.rs` | copy the figure of the active graph to an external application (#149): the Ctrl+C gesture (`request_figure_copy`, `take_figure_copy_gesture`), the menu entry (`request_graph_figure_copy`) and the offer to the system (`offer_figure`) |
| `app/graph_targets.rs` | "Send to", the shell's side: the open graphs are published there in the `Context` at each frame; `targets` gathers them with title and active layer into `GraphTarget` for the grid's `GridInputs` (#700); the entries are drawn by `grid/send_to_graph.rs` (#165) |
| `app/graph_window.rs` | graph window: `graph_view_contents` (shared by floating/detached), `graph_drop_target`, context menu of the figure, `annotation_interactions`, order and properties of objects, `request_graph_export` |
| `app/graph_text_edit.rs` | in-place editors (free text, title, legend name) and pending formatting requested by the format bar |
| `app/file_drop.rs` | file drop: `begin_file_drop`, `claim_file_drop`, `finish_file_drop` (one slot per viewport), `open_project_in_new_window` |
| `widgets/inplace_edit.rs` | **the** contract of in-place editing (#224): opening selected, Enter/Tab/click elsewhere confirm, Escape cancels; pure decision `resolve` |
| `app/import_wizard.rs` | the window of the one-screen import (#488): `import_window` (modal frame, footer, outcome; calls the body of the crate in a fixed order); `import_wizard/templates.rs` (Save as Template, Manage Templates, Forget); every decision lives in `stokesforge-app-state` (`state/import_*.rs`) |
| `import-wizard/import_body.rs` | the body of the one-screen import (#671): `import_contents`, `import_footer_buttons`, `escape_first`, `apply_requests`; `import_body/grid.rs` (the file as a grid marked directly), `grid/panel.rs` (left panel: To check, What was found, Advanced), `grid/screen.rs` (file tabs, footer menus), `grid/guide.rs` (first-use guide) |
| `import-wizard/import_to.rs` | the To: and Folder: menus, shared by the Import window and the Import from Origin window (#537); private to the crate |
| `app/origin_import.rs` | the window of the Origin chooser (#490, #537): modal frame, Check All / None footer, outcome |
| `import-wizard/origin_body.rs` | the body of the Origin chooser: `origin_import_contents` (To: / Folder: line, Show tabs, the tree of files, workbooks, sheets, columns and graphs) |
| `app/plot_settings.rs` | graph properties, the window: `plot_settings_window` (the modal dialog, what the graph published read and handed in, the Series list row handed back once per change); `column_metadata_window` (the modal dialog and the note draft) |
| `graph-properties/plot_settings.rs` | graph properties, the body: `plot_settings_contents` (the tree of `plot_settings/tree.rs`, one page per row in `plot_settings/`, the Essentials page in `plot_settings/essentials.rs`, the formula fields `formula_field`; the help icon `formula_help` and the legend Template field are in `shared-pieces/legend_template.rs`), `column_metadata_contents`; the types the shell hands in and takes back (`BodyInputs`, `PanelBounds`, `BodyOutcome`) |
| `graph-properties/color_bar_settings.rs`, `graph-properties/theme_manager.rs` | the Color bar page (#499) and the Theme page (#635) of graph properties |
| `widgets/hover_help.rs` | shared building block of the hover help of a field (#197): `hover_help`, the greyed icon to the right of the field whose bubble shows the reminder |
| `widgets/field_state.rs` | shared building block of the state of a field (#219): `FieldIssue` (refused red / brought back orange), `show_issue`, 2 s memory private to the kit (`flag`, `active`), cycle of a validated text field (`edit_text`, `decide`, `Verdict`) |
| `widgets/target_page.rs` | the page of a target (#706, #498): `TargetPage` (key hashed into the identifier of every draft field drawn through it, `new(key, &Pick)` or `keyed(key)`), `Pick` (the panel's pick of the pass: `note()` where a tab or row click is reported, `refused()` read before applying it), `DraftFields` (`number_field`, `number_field_checked`, `auto_number_field`, `auto_number_field_effective`, `font_field`, the free functions' names) implemented by `TargetPage` and by the unit `Plain` of an ordinary page; the kit's `edit_text_with_arrow` reads the page instead of egui memory |
| `widgets/font_list.rs` and `font_search.rs` (in `stokesforge-app-state`) | "font" building block (#554): `font_field` (typed field with a searchable list, same frame and arrow as the number list, list in an `egui::Area`, rows by `show_rows`, hand-back of the focus to the canvas text editor: the field returns the request, `toolbar` keeps it in a private mailbox, #707), used by the Format bar and the General and Legend tabs of Graph Properties; `font_search` is the pure filter (`rows`, `step`, `first_selectable`, `current_index`) |
| `widgets/number_field.rs` and `quantities.rs` (in `stokesforge-app-state`) | "number" building block (#220): `number_field` (text field, full arrow in the frame if the quantity has values, keyboard arrows, hover wheel that follows the list, list in an `egui::Area`) and the table of quantities (`Quantity`); built on `field_state::edit_text_with_arrow`; `list_frame.rs`: arrow and backgrounds shared with the drop-down lists (#234) |
| `app/confirmations.rs` | blocking dialogs of the application (#229): "Discard Changes · Cancel · Save", serious failure (S-M8), overwriting an export, axis choice of a row drop; confirmation / choice classification at the top of the module |
| `app/dialogs.rs` | shared building block of modal dialogs: `modal_dialog`, `modal_dialog_with`, `modal_wizard` (wizard), `modal_read_only` (Close only), `modal_confirm` (Cancel by default, destructive verb), `modal_save_changes` (trio, Enter = Save), `modal_alert` (S-M8), shared body `modal_frame`; ordered footer (S-F6), message area (error of `AppState::dialog_error`, otherwise reason for the greyed primary button), two-level Escape, geometry per kind of dialog in the preferences and initial focus on the first field (#228); `sync_dialogs`, called by `show_edit_dialogs`, links footer, preferences and state |
| `widgets/form.rs` | shared building block of the form (#227): `form` and `Form` (two-column grid: `row`, `field`, `checkbox`, `color`, `note`, `section`, `enabled`), fixed exclusive choice `choice` / `choice_by` (radios for 2–3 options, list from 4, `choice_layout`) |
| `widgets/tab_strip.rs` | shared building block of the tab strip: `tab_strip`, `tab_strip_with` (`TabOps`, `TabEvent`) |
| `widgets/menu_sections.rs` | shared building block of menus: `MenuSections::section` (only separator line, #155), `menu_choice` (check mark alone for an exclusive choice, S-C3, #227) |
| `app/extension_panel.rs` | the panel of an open extension (#617), **one drawing for two places**: `panel_contents` (Data row(s), the controls the extension declared, footer), the free window (`StokesForgeApp::show_extension_windows`, `show_floating_window`, a list of its own apart from the tabs) and the band of a graph (`paint_bands`, called by `graph_view_contents`); `publish` / `published` carry the views and the preview tree through the egui context to the windows that have no `AppState` (detached graphs) |
| `widgets/slider_field.rs` | the slider of the extensions (#617), the only `egui::Slider`, always beside `number_field`: `slider_field` and `number_events` return `SliderEvent`s (drag = preview, release = one write, typed value = one write, Esc = cancel) |
| `widgets/state_toggle.rs` | shared building block of the two-state toggle button (#426): `state_toggle`, `state_toggle_width`, `paint_hover_outline`; ONE widget with one hit area, both labels always visible and fixed, the current state in the selection colour, a click anywhere switches, the whole button outlined on hover with the theme's hovered stroke; Page Layout Mode strip |
| `widgets/list_row.rs` | shared building block of the selectable list row (#169): `list_row`, `composed_list_row` (height, leading padding clear of the accent strip and background of a row of several widgets, #760), `ListRowBackground`, `list_row_label`, `list_row_text`, `LIST_ROW_MARK`, `LIST_ROW_HEIGHT` (single height, 24 pt, #170) and `with_list_row_height` / `raise_to_list_row_height` / `restore_row_height` (placing it in a `ui.horizontal` or around a `show_header`); Project Manager, Object Manager, series list of the properties |
| `widgets/keys.rs` | **single registry of keys** (#231, #668): every `SHORTCUT_*` and `KEY_*` constant; the guard `no_consume_key_outside_the_registry` exempts only this file |
| `app/shortcuts.rs` | the global handling of the keys (#231): their reminders spelled out (`shortcut_text_*`), the `HELP` table that generates Help › Keyboard Shortcuts, consumption of undo/redo in the active viewport (`collect_undo_redo_shortcuts`), the keys of a detached window |
| `app/preferences_window.rs` | File › Preferences (#148): General (language), Display (Metadata and x' rows of new workbooks, `Action::SetWorkbookHeaderDefaults`) and Export (Copy Graph formats: drag order, checkboxes, `Action::SetCopyFormats`, `copy_formats` preference) sections, applied immediately, `modal_read_only` |
| `shared-pieces/object_dnd.rs` | drag state of series, groups and free objects, used by the Object Manager (preview, one action on release) and the series window (draft modified live); the state is a slot the shell owns and lends as a parameter, no egui memory (#698), and empties at the start of each root pass when no row drag exists (#701); pure decisions in `stokesforge_app_state::object_drag` (`step`, `finish`): enter a group, leave it, swap single series, move a group as a block, reorder text or shape within its category; "end of list" zone during the drag |
| `widgets/reorder_list.rs` | shared building block of a list reordered by dragging: `Grip` handle, row that follows the pointer, rows that move apart live (`reorder_row`, `reorder_move`, `move_before`); only the handle can be grabbed, so as not to steal the click of the checkboxes |
| `app/keyboard_shortcuts_window.rs` | Help › Keyboard Shortcuts (#231, S-K5): read-only window, generated from `HELP` |
| `widgets/busy.rs`, `widgets/empty_state.rs` | "work in progress" building blocks (indicator after 0.5 s, progress, Stop after 3 s; #232; background import and formula recalculation #239) and "empty state" (centered greyed sentence that says the gesture) |
| `widgets/cursors.rs` | only module that names a `CursorIcon` (#231, S-X2): open/closed hand, resize arrows, finger of clickable elements that are not buttons |
| `app/window_chrome.rs` | common frame of windows and panels: `window_header`, `panel_header`, `floating_window_frame`, active outline, handles, `show_window_in_layer`, `show_window_contents_bounded` |
| `app/window_placement.rs` | placement: default sizes, cascade, workspace extent (`workspace_extent`, no fixed size), `clamp_to_workspace`, drag and resize bounds, logical → screen conversion |
| `app/window_stack.rs` | stack of floating windows: `open_tab` (the only place that decides to open or focus), egui order and layers, hiding, collapsing, maximizing, `show_workspace` |
| `app/test_support.rs` | (compiled in test only) test helpers that need the shell: `bench` (a root and a detached graph, #472: the app behind its `AppSlot`, a child pass releases the lock for its window to take), `script_python`, `caret_row`; the generic helpers (`context`, `image`, `frame_of`, `key`, `click`, `painted`, `texts`, `text_exact`, `distinct`, `xy_columns`, `selected_row_marks`, #128) live in `stokesforge-ui-testkit` (#669) |
| `app_logo.rs` | the application identity in the window system (#388): `APP_ID` (`stokesforge`, the name of the desktop entry), `viewport()` (the one door to a `ViewportBuilder`, which sets the `app_id`: every window starts from it, guard `no_viewport_without_identity`), `main_viewport` (identity and icon), and the logo read at run time from `<exe dir>/share/icons/hicolor/256x256/apps/stokesforge.png` (`load`; absent or unreadable gives the empty icon and no logo, an unreadable file adds one stderr line). The logo is never compiled in: official builds only (`scripts/logo-dist.sh`). `StokesForgeApp::set_logo` hands it over; the About window gets a texture created at its first opening |
| `app/main_dialogs.rs` | (compiled in test only) the tests of "every dialog opens in the main window" (#472), on the `test_support::bench` bench: a root and one detached graph driven like eframe |
| `app/detached_graph.rs` | the detached graph window (#475, L1): `DetachedGraph` (view state: the `GraphView`, collapse, focus, size to restore, Reattach/Close flags), `show_detached_graphs` (publishes the viewport; its closure locks the application through `lock_app_from_viewport`), the pass (`detached_graph_pass`: keys, paint, `pass_prelude`, then `apply_pass_actions` at once, the wake of the other windows) and `keep_or_close_own_window` (Reattach and Close in its own pass on native Wayland) and `drain_detached_graph_flags` (the root path under X11 and on Windows) |
| `app/detached_panel.rs` | the three detached panels (#475, L3): `PanelWindow` (Reattach flag, self-registration, sender identity), `show_detached_panels` (publishes the viewport; the closure locks the application), the pass (`detached_panel_pass`: keys, paint with `project_manager_body` / `object_manager_body` / `script_contents`, then `apply_pass_actions` at once), `PanelsView` (what the panels show besides the model, wakes them), `drain_detached_panel_flags` and `keep_or_close_own_panel` (Reattach) |
| `app/window_detach.rs` | detaching into OS windows: `detached_panel_contents` (frame of a detached panel), `panel_viewport`, `publish_viewports`, `detach_tab`/`reattach_tab`, `snapshot_stamp` (the fingerprint of the panels' snapshot that wakes the viewports, #104), `sync_window_views` (window state sent to the session, #16) |
| `app/panel_memory.rs` | the layout of the three fixed panels between two launches (#148): startup restore (`apply_startup_panels`), change detection (`sync_panel_layout`), live geometry of the detached windows (`LiveWindow`), flush at exit |

A new large surface is written in its own module, on this model; `app.rs`
gains only the call. Since #124, `ui()` describes the steps of the frame:
background jobs, shortcuts, panels in the order above, workspace, dialogs,
window requests, confirmations and dispatch. The menus, the grid (headers,
keyboard, body and drag), the Object Manager (headers, layers, series, axes and
objects), the properties pages and the files/format steps of the import are
split in place. Detaching separates publication and content (no request queue: a detached window applies its own actions); the
workspace separates maximizing, scrolling and painting of a window; the tab
strip separates menus, renaming, scrolling and callbacks.

An extraction preserves the nesting of the `Ui`s, the persisted identifiers and
the order of event consumption. The small private painting contexts group only
the disjoint data or borrows needed for one frame; they add neither business
state nor sub-`Ui`. Openings and closings remain applied after the walk of the
stack. A future re-split stays in a commit separate from a move.
