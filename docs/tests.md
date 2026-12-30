# Tests and continuous integration

**Contents**

- [Licenses and notices (#129)](#licenses-and-notices-129)
- [Three families](#three-families)
- [Guards not to break](#guards-not-to-break)
- [The robustness bench](#the-robustness-bench)
- [Targeted recalculation (#193) — and what to test when relying on it](#targeted-recalculation-193--and-what-to-test-when-relying-on-it)
- [Randomised sweeps (#522)](#randomised-sweeps-522)
- [Integration test layout (#683)](#integration-test-layout-683)
- [Running](#running)
- [CI (GitHub Actions for Linux and Windows)](#ci-github-actions-for-linux-and-windows)
- [Intermittent tests (#447)](#intermittent-tests-447)
- [Local build queue and build modes (#476)](#local-build-queue-and-build-modes-476)
- [Server thread (#475)](#server-thread-475)
- [Time report (#452)](#time-report-452)
- [What to know before writing a test](#what-to-know-before-writing-a-test)
- [Re-split of interface functions (#124)](#re-split-of-interface-functions-124)
- [Series groups (#196, #197, #209)](#series-groups-196-197-209)
- [Copy/paste of cells (#259)](#copypaste-of-cells-259)
- [Cell input and paste: a single rule (#258)](#cell-input-and-paste-a-single-rule-258)
- [Composition of graphs (#257)](#composition-of-graphs-257)
- [Column used by a calculation (#306)](#column-used-by-a-calculation-306)
- [Transposed sheet affected (#773)](#transposed-sheet-affected-773)
- [Formulas by identifier (#321, #320)](#formulas-by-identifier-321-320)
- [Column width (#325)](#column-width-325)
- [Wide sheet (#534)](#wide-sheet-534)
- [Drag past the edge (#535)](#drag-past-the-edge-535)
- [Moving columns (#319)](#moving-columns-319)
- [Constrained polynomial on a shifted X (#296)](#constrained-polynomial-on-a-shifted-x-296)
- [Demo project (`demo/`)](#demo-project-demo)
- [Generated manual pages (#364)](#generated-manual-pages-364)
- [Manual screenshots (#365)](#manual-screenshots-365)
- [Analyzing rows (#253)](#analyzing-rows-253)

## Licenses and notices (#129)

The automatic, blocking job `licenses` installs the versions in
`scripts/licenses-tools.env`, runs `cargo deny --locked check licenses`, then
produces the Rust notices with `cargo-about`. Resolution covers all platforms
and features, without compiling. The artifact keeps the texts generated from the
lock file of this pipeline.
`scripts/licenses-test.sh` checks the refusal witnesses: runtime without a
notice, supplements for another Cargo lock
file and a GPL-2.0-only dependency outside the policy. These probes use temporary directories and do not modify the sources.

**Windows distribution (#332).** `scripts/app-dist-windows.sh` is its own
test: packaged window opened then closed in an emptied environment (PATH
reduced to System32), the installer built then installed in a folder with a
space and an accent, `.stf` keys checked, full uninstall. The package carries
program-side Python (#639); it carries `uv.exe` and `python-dist/` (#641) and its
checks refuse an executable that imports the dynamic Visual C++ runtime (the
build links the CRT statically, see the header of the script) and run the
packaged `uv.exe` in the emptied environment. The Python parts that need a real
desktop (offline base set with the `file://` mirror, job object, console,
extensions, Preferences ▸ Python) were tried by hand on Windows 11 (#650, see
`python-and-scripting.md`). What these trials do not prove:
startup on a machine without the Visual C++ runtime
(the development machine has one in System32; the static CRT and the grep of the
import table stand in for it) and, without a parent
terminal, the display of the messages of `console_windows::attach_parent`.

Distributions call `scripts/licenses-dist.sh`, which adds the texts
of StokesForge, the Rust, OFL and Phosphor notices and those of the patches
and, for a package that carries them (#641), those of `uv`
(`licenses/uv/`: the crates linked into it and `SOURCES.txt`, where the source of
uv and of its MPL-2.0 crates is) and of the base set (`licenses/python/`,
`licenses/numpy/`, `licenses/scipy/`). `scripts/licenses-test.sh` is the witness:
delivered, absent without the binary or `python-dist/`, stale refused.
Policy and commands:
[`license-and-extensions.md`](license-and-extensions.md).

## Three families

| Family | Where | What it guards |
|---|---|---|
| **unit tests** | `#[cfg(test)]` in `src/` | a local behavior, as close as possible to its code |
| **integration tests** | `crates/*/tests/` | a crate property: public contract, boundary, agreement between paths |
| **robustness bench** | `stokesforge-robustness/tests/` | the foundation at its limits — 25 batteries `b1`…`b25` |

## Guards not to break

A few tests do not check a behavior but **an architecture property**. They
fail on purpose when someone crosses a boundary by accident, and they are the
ones to understand before changing them.
Each entry is the test path, then one clause per line; entries are sorted by path, held by `guard_doc_names.rs`.

- `*/tests/no_ui_dependency.rs` (every crate that must stay UI-free, including `stokesforge-extensions` since #616 and `stokesforge-app-state` since #263: no `egui`, no `eframe`, no `winit`, no `stokesforge-clipboard`):
  dependency allow-list: every addition to `Cargo.toml` must be added to it explicitly (invariant 2).
  Shared reading `stokesforge-arch-guard`: normal, build, `target.*` and renamed (`package`) dependencies;
  `dev-dependencies` excluded;
  negative witnesses in `stokesforge-arch-guard/src/lib.rs`.
  `stokesforge-widgets` (#669) has its own `tests/dependencies.rs`, which lists egui, `egui_extras` and the app-state, core, plot and render-egui crates, never eframe, winit, session, commands or clipboard
- `busy.rs`, `empty_state.rs`, `stokesforge-app-state/tests/shell.rs` (#232):
  indicator absent before 0.5 s then the word, Stop only after 3 s and only if the work can be interrupted;
  empty-state phrase dimmed (`dimmed_text`) and centered;
  import Stop: nothing created, no history entry, a later import runs to the end
- `scripts/french-guard.py` (French guard, #377):
  the repository is written in English: every tracked text file is scanned and a line that looks French (at least two French stop words, or accented French words) fails.
  **Exempt by path**: `*/i18n/fr/*`, `assets/logo/` (the logo's working archive, #443), `docs/archive/`, `test/import/`, the guard's own test, and the `CHANGELOG.md` sections up to `1.0.0`.
  `vendor/` is no longer exempt (#380): our files there are in English, and a future upstream file with French needs a `lang: fr` marker or an `EXEMPT_FILES` entry.
  **Exempt by content**: «…» spans (also across two lines), `` `code` `` spans, URLs.
  **Markers** for deliberate French elsewhere, after a comment opener (`//`, `#`, `<!--`, `/*`, `;`): `lang: fr` on the line or alone on the line above;
  a block `lang: fr begin` … `lang: fr end` (unclosed = error);
  for a Markdown table `<!-- lang: fr columns: French, Refused -->` just above it exempts only the named columns (used by the glossary tables of `ui-texts.md`).
  File names are not checked.
  Local run: `python3 scripts/french-guard.py` (`--help` for paths), exit 1 and `path:line: excerpt` per hit.
  Witnesses: `python3 scripts/french-guard-test.py` (false positives, markers, exemptions, exit codes, git edge cases);
  run by the `fmt` job
- `stokesforge-analysis-forms/src/{analysis_forms,analysis_body,analysis_preview}.rs` (tests, #714):
  the crate keeps its egui state through `stokesforge-ui-memory` (no `disallowed_methods` allow left): a new range row shows two empty ("auto") bounds over the whole extent (`a_new_range_row_shows_two_auto_bounds_over_the_whole_extent`;
  witness: the write of the pending bounds on the click removed);
  "Add Reference" asks the focus for the new row's field once, a focus moved away is not pulled back on the pass after (`add_reference_asks_the_focus_for_the_new_row_once`;
  witness: the request not removed when read);
  the pick request is consumed by its pass, the next one returns `None` (`the_pick_button_returns_the_request_for_the_pick_mode`;
  witness: `get` instead of `take`);
  Ctrl pressed after the drag started is still a draw (`ctrl_pressed_after_the_drag_started_is_still_a_draw`;
  witness: the drag mode decided again at each pass)
- `stokesforge-app` `app/detached_book.rs` (tests, #475 L2):
  the detached workbook serves itself, on `Bench::with_detached_book`: `a_key_in_the_window_acts_in_its_own_pass_and_wakes_the_root` (Ctrl+Z in the window's pass alone;
  witness: queue for the root), `a_selection_made_in_the_detached_workbook_is_seen_by_the_root_at_once` (T13-like;
  witness: a copy of the state), `a_cell_committed_in_a_detached_workbook_during_a_root_macro_is_refused` (T4 b, #21: a root macro with no dialog, the click that would commit the typed cell is refused, the band shows, the rollback removes nothing of it;
  witness: no identity swap), `the_window_identity_is_in_the_state_only_for_the_paint` (the guard gives the main identity back, a panic included;
  witnesses: no swap, no restore), `a_preference_changed_in_the_main_window_reaches_the_detached_grid_at_once` (T10;
  witness: a copy of the preferences), Reattach/Close in the window's own pass on Wayland and by the root elsewhere;
  in `detached_keys.rs` T5 `typing_in_one_workbook_and_clicking_in_another_commits_the_entry_once` (docked or detached A, detached B, child passes only: one commit, one undo entry;
  witness: drop the commit on a press elsewhere) and `a_press_in_the_main_window_or_a_graph_window_ends_the_entry_of_a_detached_workbook`;
  `window_detach.rs` `a_detached_workbook_closes_only_the_view_on_the_os_cross`, the drop and clipping tests on `Bench`;
  `tests/guards.rs` T11 `no_detached_window_has_a_fork_of_the_state` (witness `the_fork_guard_sees_every_name_of_the_fork`);
  app-state `cancelling_plot_settings_does_not_undo_a_detached_entry` (the swapped identity is refused during a macro); #533, app-state `shell.rs`: `a_cell_entry_committed_by_the_click_survives_cancel_of_properties`,
  `opening_properties_commits_the_open_entry_as_its_own_step`,
  `no_open_entry_commits_while_the_properties_macro_is_open`,
  and `stokesforge-app` `a_rename_of_the_frame_lands_before_the_properties_macro` and `closing_the_window_asks_before_losing_work` (the cross only flashes Properties while it is open) (witnesses:
  the commit before the macro,
  the macro guard,
  the dispatch order,
  the `open_dialog` check in `logic`)
- `stokesforge-app` `app/detached_graph.rs` (tests, #475 L1):
  the detached graph serves itself, on `Bench`: `a_reattached_graph_keeps_its_view` (T3: same `GraphView` identity and selection after Reattach and detaching again;
  witness: build a new view), `ctrl_c_in_the_detached_graph_alone_offers_the_figure` (T8: through a fake `FigureOffer`, no root pass;
  witness: offer at the root only), `a_write_in_the_graph_wakes_the_root_and_the_other_open_windows` (T12: the root and the open windows are woken, not the painting one, not a closed one;
  witness: wake the root only, or every id ever open);
  T1 is `undo_and_redo_work_from_a_detached_graph_window` and `detached_keys`, T6 `ctrl_s_with_no_file_yet_saves_as_from_a_detached_graph_without_any_root_pass` (the picker is scripted with `FilePicker::script_next_answer`;
  witness: poll the picker at the root only), T7 `a_mutation_wakes_the_detached_windows_at_rest` (root and five windows asleep at rest, a write in the root's pass wakes them;
  witness: unconditional wake);
  `tests/guards.rs` `the_application_lock_is_taken_only_by_the_server_module`;
  `server.rs` `a_change_wakes_the_root_and_the_other_open_windows_only`, `the_end_of_a_recalculation_wakes_the_open_windows_too`
- `stokesforge-app` `app/detached_keys.rs` (#459):
  Ctrl+Z,
  Ctrl+Y,
  Ctrl+S and Ctrl+Q in the five detached windows,
  on `Bench::with_every_window` (graph,
  workbook,
  three panels,
  a project with a file):
  one step per press in each window,
  one Save and the file written (every window applies it in its own pass),
  Ctrl+Shift+S saves nothing,
  no file yet:
  the graph asks the picker,
  typed text of a cell and of the Project Manager name field stays while the command is undone,
  the keys are read before painting and queued after the window's own actions (a strip click undone in its own frame),
  a dialog in the main window refuses the keys with the cursor in a cell,
  an empty history says so in that window only,
  Page Layout Mode keeps its mode on Ctrl+S,
  Ctrl+Q closes nothing and says where Quit is,
  the #460 stop for a detached workbook grid and Project Manager;
  the console field case is `python`-only (the field is disabled without it); #518 replaces the routine trial steps (Ctrl+Z/Y, save and reopen) with `ctrl_s_with_a_pending_cell_entry_saves_it_in_its_cell_and_nowhere_else` (docked and detached, reopened file compared cell by cell),
  `switching_sheet_tab_with_a_pending_cell_entry_commits_it_docked` (its detached twin is ignored for #524) and `the_same_keys_give_the_same_result_docked_and_detached` (absolute values at every step, docked = detached), on `Bench::with_docked_workbook` / `with_every_window`;
  witnesses: `commit_view_entries`, `commit_open_entries` in save, the grid's `commit_edit`, `collect_undo_redo_shortcuts`, the key order after the window's actions, Save dropped
- `stokesforge-app` `app/detached_panel.rs` (tests, #475 L3):
  the three detached panels serve themselves, on `Bench::with_every_window`: `reattach_in_the_panel_pass_alone_docks_it_on_wayland` (T2 for the panels;
  witness: flags drained at the root only), `without_wayland_the_root_docks_the_panel` (flag and OS cross;
  witness: self-close on that path), `the_os_cross_of_a_panel_window_docks_it_on_wayland`, `a_hidden_detached_panel_has_no_window`, `a_panel_window_reports_its_geometry_from_its_pass` (#148;
  witness: drop the `report` call), `a_selection_in_the_detached_project_manager_is_seen_by_the_root_at_once` (T13;
  witness: a copy of the selection), `a_rename_in_the_detached_project_manager_is_applied_in_its_own_pass` (T13;
  witness: queue the rename for the root), `a_half_typed_name_is_committed_by_a_click_elsewhere_in_the_panel`, `the_detached_object_manager_follows_a_selection_made_in_the_main_window` (the original fear of #475;
  witness: a stale copy), `the_detached_object_manager_refuses_all_but_a_selection_while_a_dialog_is_open` (#471), `a_press_in_a_panel_ends_the_entry_of_a_detached_workbook_under_its_identity` (#21;
  witness: main identity during the commit) and `a_press_in_a_panel_commits_the_entry_of_a_detached_workbook` (witness: no `PassOf::Panel`), `the_detached_console_refuses_a_run_while_a_dialog_is_open`, `opening_a_window_from_the_detached_project_manager_is_done_in_its_pass`;
  `python` only: `a_command_typed_in_the_detached_console_runs_and_shows_its_output` (output shown in the window;
  a script that writes is refused while a macro of the main window is open);
  `tests/guards.rs` `no_detached_panel_has_a_copy_or_a_queue` (witness `the_panel_guard_sees_every_name_of_the_queue`)
- `stokesforge-app` `app/main_dialogs.rs` (#472):
  every dialog opens in the main window,
  on the `test_support::bench` bench (a root and one detached graph,
  driven like eframe):
  painted by the root only,
  woken by the commands sent to it,
  one `Focus` per opening,
  the band of the window of the gesture only (5 s),
  OK reaches the detached window in the same pass,
  a dialog opened while the root is unfocused paints in full and takes typing,
  Ctrl+Z in a dialog field,
  a confirmation drops the detached action,
  closing the window leaves the dialog,
  a small window does not change the remembered size
- `stokesforge-app` unit tests `graph_text_edit::tests::a_pending_format_is_taken_once`, `a_pending_none_is_taken_and_removed`, `app::tests::a_new_project_forgets_the_open_editors_and_the_pending_values` (#721):
  the shell's text-editing memory (keys private to `graph_text_edit.rs` and `toolbar.rs`,
  `stokesforge-ui-memory` slots):
  a pending format is taken once (witness:
  read it with `get` instead of `take`),
  a pending `None` is taken and removed (witness:
  flatten the key's value type to `TextFormat`),
  a new project forgets the editors open in two views and the pending format and font (witness:
  drop one of the four removals of `forget_text_editing`)
- `stokesforge-app`: confirmations on the state and window side (#229):
  `stokesforge-app-state/tests/shell.rs`:
  New Project / Quit / Open… ask only if there is work to lose,
  Save saves then continues (and a failure or a closed picker abandons the gesture),
  unreadable project:
  path and project kept (S-M8),
  failed save (S-M8),
  export whose added extension would target an existing file;
  sheet and objects deleted without confirmation, message that names the graphs (`tests/project_objects.rs`);
  `app::tests::closing_the_window_asks_before_losing_work` (CancelClose, then Close after Discard);
  `import_wizard::tests::deleting_a_template_goes_through_a_modal_confirmation` (Enter cancels without validating the import)
- `stokesforge-app/src/app/about_window.rs` (tests, #388):
  without a logo no image is painted and the texts are those of before;
  with one, exactly one image of 96 pt above the version text and Copy still clickable (the window grows by the logo room).
  Proven mutants: image always painted, `Some` ignored
- `stokesforge-app/src/app/apply_theme_window.rs` (tests, #541, #543):
  Esc closes only the Apply window;
  a click chooses a tile and resting on it only previews it;
  unticking every box greys Apply with its reason;
  the specimens are drawn once and let go with their theme;
  several targets say which is previewed;
  a narrow screen keeps the preview;
  the right-click of a graph row and of a graph carries the three entries in order (`project_manager`, `graph_window` tests)
- `stokesforge-app/src/app/dialogs.rs` (module `tests`):
  window natures (#300, S-F11): `each_nature_fixes_its_footer_size_and_focus` (table nature → footer, default class Small 480 x 170 / Medium 480 x 420 / Large 640 x 500, focus;
  the field of the variant wins), `the_initial_focus_follows_the_nature` (confirmation → Cancel, save and alert → primary, never the content field;
  read-only → nothing;
  witness: the draft goes to the field), `a_greyed_out_footer_shows_its_reason_and_not_its_tooltip` (`DialogFooter::gated` / `always`);
  S-F8 witness kept (`a_reopened_dialog_takes_back_its_size_and_position`); #562 centring: `a_small_dialog_opens_centred_with_its_remembered_size` and `a_small_dialog_reopened_in_a_bigger_window_is_centred_there` (red without the re-centring),
  `a_small_dialog_dragged_while_open_stays_where_dropped` (red if re-centred every frame),
  `only_small_question_and_alert_dialogs_open_centred` (table;
  red if Confirm is false or any read-only is centred), `a_closed_small_dialog_still_hands_back_its_size` (red if the save is skipped);
  proven mutants (Small and Medium swapped, confirmation moved to the first field)
- `stokesforge-app/src/app/dialogs.rs` (tests):
  dialog building block (#228):
  button order read in the shapes (dialog,
  wizard,
  read-only),
  pure decision of the footer (`footer_message`:
  the error comes before the reason) and its painting (the reason returns when the error disappears,
  active button witness),
  initial focus on the first text field and no focus without a field,
  Esc that leaves a field then cancels,
  geometry returned on close and taken back on open;
  proven mutants (initial focus, Esc);
  state side (`tests/shell.rs`): geometry written to the preferences outside the history, error in the footer of the open dialog only.
  Confirmations (#229): Enter and Esc = Cancel in `modal_confirm` (the click of the verb confirms), Enter = Save and Esc = Cancel in the trio, Discard Changes on the left, verb red on hover then on keyboard focus (Tab), pointer gone to rest;
  `modal_alert`: Enter = Close, action by its button;
  proven mutants (Enter of the confirmation, red on focus)
- `stokesforge-app/src/app/front_keys_tests.rs` (#727):
  keys read without egui focus go to the content window in front of its viewport only,
  on `Bench` (floating `[Book, Graph]` stacks,
  a maximized book,
  a detached book with a graph in front in the root):
  Delete with a graph in front removes the curve and leaves the cells (witness:
  drop `|| !front` in `grid_inputs`);
  Esc, Ctrl+A, typing, ArrowDown, Backspace and a paste do nothing in the workbook behind (witness: the same);
  Delete with the book in front clears the cell (witness: `front = false` from `show_floating_tab`);
  a maximized book clears it (witness: `show_maximized` passes `false`);
  a detached book clears it while the root graph takes its own Delete (witness: `detached_book` passes `false`);
  a graph behind a book in front keeps its selected curve (witness: drop `&& front` in `graph_figure_contents`) and its selected free text (witness: drop `!front ||` in `annotation_interactions`)
- `stokesforge-app/src/app/graph_window.rs` (tests):
  axis bounds published to the properties panel (#170, point 1, delivered by #221): `published_bounds_are_those_of_the_draw_in_ascending_order` (inverted axis plotted backwards, published bounds ascending, unknown layer = `None`),
  `bound_fields_show_the_bounds_and_the_grayed_auto_button_says_why` (`stokesforge-graph-properties/src/plot_settings/axes_page.rs`, #344) (logarithmic axis from 1 to 1000: "1000" shown, disabled, and `plot-axes-auto-range.disabled` on hover only);
  proven mutants: `ascending` removed, `on_disabled_hover_text` removed, published bounds replaced by the logarithms
- `stokesforge-app/src/app/import_wizard.rs` (tests, bench `import_wizard/test_bench.rs`) and `stokesforge-import-wizard/src/import_body/grid.rs` (tests, bench `import_body/test_bench.rs`, the body painted alone in a fixed rect, #671) (#488):
  the one-screen import: `the_one_screen_paints_its_panel_and_its_footer`,
  `finish_imports_the_recipe_as_it_is_and_cancel_imports_nothing` (Enter imports each file with its recipe, without a file nothing, Escape closes the guide first and the window second, Cancel imports nothing),
  `the_guide_shows_until_dont_show_again_and_show_guide_brings_it_back`,
  `the_advanced_fold_is_closed_by_default_and_a_change_shows_as_a_sentence`,
  `deleting_a_template_goes_through_a_modal_confirmation`,
  `clicking_the_auto_button_never_deletes_the_choice` (deleted only by the explicit Drop button of the card),
  `a_point_to_check_is_marked_beside_its_sentence`,
  `a_tie_between_templates_offers_the_other_one`,
  `manage_templates_lists_the_remembered_answers_and_forgets_one`,
  `the_grid_paints_only_the_visible_rows_and_columns` (630 lines x 241 columns, synthetic) and `only_the_visible_rows_are_laid_out`,
  `the_role_bar_closes_when_the_pointer_leaves_and_when_the_grid_scrolls`,
  `the_guide_waits_behind_a_covering_window` and `escape_first_clears_the_selection_and_consumes_the_key` (crate),
  `the_role_badge_is_wide_enough_for_the_longest_role_name` (`origin_body.rs`), the memory of the body through `stokesforge-ui-memory` (#716, each test in its module): `the_file_filter_is_kept_and_emptied_after_a_pick` (witness: the reset of the pick removed),
  `the_new_folder_name_asks_for_focus_once_per_appearance` (witness: the `false` write of the else branch removed),
  `a_focused_draft_is_kept_and_an_unfocused_field_shows_the_recipe_value` (witness: draft never stored),
  `the_fingerprint_popup_stays_between_the_chip_and_the_popup` (witness: rectangle removed instead of set),
  `the_last_clicked_column_is_per_sheet` (witness: sheet left out of the `Id`),
  `long_texts_of_the_left_panel_are_never_cut` (pseudo-locale `en-XA`, window of the least width: « Mark as Checked » and the « To check » tags end inside the panel);
  every decision (what is a doubt, what a role does, which template fits) is tested in `stokesforge-app-state`
- `stokesforge-app/src/app/plot_settings.rs` (tests), #755:
  the note Graph Properties lends to a Figure size field (`number_field_noted`): raised, lowered, on the other field under the lock;
  gone on Escape, on commit and after 2 s (`the_note_of_a_figure_size_leaves_on_escape_on_commit_and_in_time`);
  shown before the field's own state (`a_width_above_the_bound_of_the_field_says_the_maximum_of_the_figure`)
- `stokesforge-app/src/app/project_manager.rs` (tests), `stokesforge-app-state/tests/project_objects.rs`:
  selectable folders (#170, point 4; the plain click and the double-click are the #423 tests of the keyboard navigation entry): `a_click_on_an_open_folder_selects_it_without_collapsing_it`,
  `the_triangle_collapses_an_open_folder`,
  `a_selected_folder_carries_background_bar_and_hover_like_a_window`,
  `delete_and_f2_act_on_a_selected_folder` (`DeleteObjects([dossier])`, in-place rename),
  `ctrl_v_with_a_selected_folder_pastes_into_the_folder` and `the_paste_parent_follows_the_creation_folder_rule` (#425),
  `ctrl_c_on_a_folder_copies_the_folder`, the right-click of a folder (Copy and Duplicate push their action, #391);
  state side (#391) `a_copied_folder_pasted_into_another_folder_reads_its_own_workbook`,
  `pasting_with_the_copied_folder_selected_puts_the_copy_beside_it`,
  `duplicating_a_folder_is_one_history_entry_beside_the_original`,
  `a_folder_and_a_window_inside_it_make_a_single_copy`,
  `the_copied_graph_is_not_a_user_of_the_original_workbook`;
  core side `project_model.rs` module `folder_copy` (graph,
  graph before its workbook,
  graph reading outside,
  formulas inside and outside,
  calculation,
  transposed sheet),
  persistence `clipboard.rs` (folder with a calculation,
  external paste with no hidden workbook and `#REF`),
  session `recalc_targeted.rs` (`a_pasted_folder_recalculates_its_own_formulas_and_not_the_original`),
  battery `b22` step `PasteFolder`;
  proven mutants: folder insertion removed from the selection, click that toggles instead of only expanding, double-click without collapse, click without expand,
  `paste_parent` always at the root, Copy not disabled,
  `selected` of the folder row forced to false,
  remap only for an external copy,
  graph remap inside the node loop,
  reservation for everything outside,
  embedded inside columns,
  calculation output or transposed source not renumbered,
  calculations dropped from the clipboard record,
  paste-beside redirect removed
- `stokesforge-app/src/app/selection_keys_tests.rs` (#791):
  Esc deselects the figure (every kind in one press, tool kept, no action) and is
  left to a field, the pick mode, the Page Layout Mode, a focused Project Manager,
  a press in progress, an open menu, the Properties window of a shape, the name
  editor and a graph behind; a detached graph reads its own; a refused Ctrl+C says
  so, in the detached window too (`app/figure_copy.rs`, `app/detached_graph.rs`)
  (`stokesforge-render-egui/tests/interaction.rs` for `clear_selection`);
- `stokesforge-app/src/app/{dialogs,preferences_window,window_band,file_drop,analysis_dialog}.rs` (tests, #724: the shell's dialogs and windows reach egui memory only through `stokesforge-ui-memory`, key types private to each module):
  `a_claim_with_no_drop_in_the_frame_gives_no_action` (witness: `Slot::update` at the claim in `claim_file_drop`: the inserted default is taken for a drop, the end of the frame emits an action;
  the existing `a_drop_is_claimed_by_the_workbook_under_the_cursor` fails too), `a_failed_preview_greys_create_in_the_next_frame` (witness: never store the failed flag: Create stays enabled in the next frame).
  Witnesses "writer never sets" on the block height of `apply_theme_window` and on `published` of `extension_panel` fail existing tests (`a_click_selects_and_only_the_button_applies`,
  `no_ticked_graph_greys_apply`,
  `a_release_in_a_detached_graph_is_applied_in_its_own_pass_and_wakes_the_root`): no new test.
  The cross's flash is read by `dialogs::flash_start` (`cfg(test)`) in `app.rs`.
  The existing tests of the modules stay the proof of every other key
- `stokesforge-app/src/app/{graph_window,page_layout,menus,workbook_grid_tests}.rs` (tests), #722:
  the graph surface of the shell reaches egui memory through `stokesforge-ui-memory` (keys private to each module).
  New tests: `columns_held_over_a_covered_window_raise_it_once_and_leaving_restarts_the_timer` (spring load timer;
  witness: `since` never stored), `two_toggles_asked_in_one_pass_are_drained_once_and_in_order` (witness: drain without clearing), `the_fit_answer_is_kept_for_the_same_spec_and_computed_again_for_another` (menus answer cache;
  witness: `cached == spec` dropped), `the_first_paint_while_picking_learns_the_refusal_count_without_flashing` (witness: flash on first sight), `a_drag_is_kept_between_passes_and_forgotten_on_release` in `analysis_handles.rs` (a drag of an analysis handle on a painted graph;
  witness: `Drag` removed at every pass)
- `stokesforge-app/src/app/{list_row,object_manager_ui,project_manager}.rs` and `stokesforge-graph-properties/src/curve_settings.rs` (tests):
  single row height (#170, points 5 and 8): `every_list_row_has_the_single_height` (with or without an icon, selected or not = `LIST_ROW_HEIGHT`, a bare label is lower),
  `the_composed_row_takes_the_single_height_and_hands_it_back`,
  `the_reserved_background_imposes_the_minimum_height`,
  `group_series_and_object_have_the_same_row_height` (text centered in the row),
  `a_folder_has_the_height_of_a_window` (constant step folder/window),
  `the_series_row_has_the_single_height_with_its_checkbox`;
  proven mutants (height not imposed on the row, on the folder header, on `list_row_sensed`)
- `stokesforge-app/src/app/{project_manager,object_manager_ui,list_row}.rs` (tests):
  keyboard navigation of the managers (#170, point 6, S-K9): `two_downs_reach_the_third_visible_row` (collapsed folder skipped, bounds),
  `without_focus_the_arrows_do_not_touch_the_panel`,
  `a_panel_arrow_does_not_reach_the_grid` (↓ consumed before the grid),
  `shift_arrows_extend_and_shrink_the_range_and_alt_down_does_nothing`,
  `left_and_right_fold_unfold_and_walk_the_tree_like_a_file_explorer`,
  `left_and_right_do_not_reach_the_grid`, and (#423) `a_click_on_a_folder_selects_it_without_expanding_it`,
  `a_double_click_toggles_the_folder_once`,
  `a_click_on_the_selected_name_never_renames_it_only_f2_does`,
  `ctrl_x_cuts_the_selection_only_with_the_focus`,
  `a_cut_row_is_dimmed_and_a_cleared_mark_restores_it`,
  `a_cut_row_fades_its_icon_and_a_closed_window_does_not`, app-state `a_cut_pastes_once_a_second_paste_does_nothing_until_a_new_copy`,
  `a_paste_into_a_closed_folder_opens_it`;
  app-state `tests/project_objects.rs` cut and paste = move (`cut_then_paste_of_the_same_text_moves_the_node_in_one_history_entry`, text from elsewhere, descendant and name refusals),
  `enter_opens_the_window_and_toggles_the_folder`,
  `the_neighbor_row_is_bounded_and_without_a_cursor_we_start_from_one_end` (`neighbour`);
  Object Manager side `arrows_and_enter_walk_through_the_object_manager_rows` (neighbor Select, Properties on Enter, Ctrl+↓ = `MoveSeries` without selection); kit `a_selected_row_never_has_the_focus_outline`;
  proven mutants (#423):
  open or expand on a plain click,
  close instead of toggle on double-click,
  ← / → handlers,
  Shift+arrow as a plain arrow,
  Cut event,
  dimming,
  reveal after paste,
  menu Cut,
  Alt+↓ not consumed,
  text equality of the cut,
  mark not cleared by Copy,
  descendant and name-taken checks,
  move not run;
  proven mutants: navigation on `order` instead of the visible rows, arrow read without being consumed, Shift or Alt+↓ variant not consumed, Enter removed, focus outline painted on a selected row (kit), neighbor not bounded, neighbor without a cursor
- `stokesforge-app/src/app/{project_manager,object_manager_ui,results_pane}.rs` (tests, #723: the three modules reach egui memory only through `stokesforge-ui-memory`, key types private to each module):
  `forget_views_closes_the_name_fields_of_both_panels` (witness: drop the `PmMemory` removal in `forget_views`: both name fields stay open and the focus stays),
  `a_paste_after_forget_views_follows_the_selection_rule` (witness: drop the paste-parent removal: Paste goes into the stale folder),
  `the_details_checkbox_shows_every_value_in_the_next_frames` (witness: never store the Details flag: Copy All keeps the brief table).
  The existing tests of the three modules, `detached_keys.rs` and `detached_panel.rs` stay the proof of every other key
- `stokesforge-app/src/app_logo.rs` (tests, #388):
  no file: the window icon is `Some` and empty, no logo;
  valid PNG at the literal installed path: dimensions kept;
  corrupt bytes degrade like an absent file;
  the main builder has the icon and `app_id` `stokesforge`;
  the texture keeps straight alpha.
  Proven mutants: no icon without a logo, wrong path, `unwrap` on the decoding
- `stokesforge-app/src/{theme,app/file_drop,app/graph_window,app/window_detach,app/window_stack}.rs` (tests):
  single drop stroke on the target window's border (#170 point 2, #386, S-X5): `the_drop_target_stroke_is_a_light_blue`,
  `a_file_over_the_workspace_outlines_the_application_alone`,
  `a_file_over_a_workbook_lights_up_its_window_border_alone`,
  `the_drop_border_replaces_the_active_outline`,
  `the_drop_target_does_not_outlive_its_frame`,
  `a_hover_outlines_the_book_under_the_real_cursor`,
  `a_file_over_a_maximized_workbook_lights_up_its_area`,
  `a_file_over_a_detached_workbook_lights_up_the_viewport_border`,
  `dropping_columns_on_the_graph_adds_a_series_and_elsewhere_nothing` (stroke on the window rect);
  proven mutants: accent green back, main outline without the claim condition, no claim marker, marker not reset, both outlines painted, marker ignored by the detached tab / maximized area / graph
- `stokesforge-app/tests/extension_bench.rs`, `examples/extension_bench.rs`, `tests/fixtures/bench_extension.py`, `stokesforge-app-state/src/extension_stats.rs` (#617 lot D):
  the stop threshold of #617: from the slider's input event to the frame that shows its preview, a curve of 64 k points, **p95 <= 33 ms**.
  `STOKESFORGE_EXTENSION_STATS=<file>` (off:
  one `OnceLock` load,
  no clock read) stamps the preview job at the application of `ExtensionDrag` (**event**),
  after the post (**posted**),
  at the drain of its answer (**result**) and at the end of the pass in which a graph drew that generation of the preview tree (**painted**;
  the GPU submit and the compositor are not in it);
  one sample per painted request, with the split, plus the count of previews posted.
  `the_latency_stats_make_one_sample_per_painted_request` (normal suite, in-memory child): one sample per painted request, none for a request replaced in the mailbox, a result not drawn waits for the frame that draws it, the parts add up;
  witness: close a frame without requiring that a graph drew (a result is then sampled before it is shown).
  `a_slider_drag_of_a_64k_curve_shows_within_two_frames` (`#[ignore = "manual"]`): the real application and the real Python child under a headless mutter, release,
  `python` feature, 30 warm-up then 300 drags at 60 Hz driven in the paint pass (`ExtensionDrag`, a repaint requested as a pointer move does;
  no continuous repaint), the scratch `STOKESFORGE_CONFIG_DIR` confirms the file.
  Run it with `scripts/extension-bench.sh --drag`;
  the machine's load belongs in the quoted numbers
- `stokesforge-app/tests/guards.rs` `no_viewport_without_identity`, `the_application_id_is_the_desktop_name` (#388):
  no `ViewportBuilder::default()` outside `app_logo.rs` (every window has the `app_id`);
  `APP_ID` is the name of the desktop entry and of the icon `install-linux.sh` writes.
  Witness on fake sources;
  proven mutants: `window_detach.rs` back to a bare builder, constant renamed
- `stokesforge-app/tests/guards.rs` `nothing_keeps_the_root_running_for_a_covering_window`, `the_covered_root_guard_sees_both_names` (#475 L5):
  no `set_reports_occlusion` and no `frame_starvation` in the production code of the app crates: a window covering the root serves itself, the winit patch of #457 is gone.
  Witness: both names seen;
  a comment, test code and a longer identifier pass
- `stokesforge-app/tests/guards.rs` `the_slider_guard_sees_a_slider_outside_the_block`, `the_preview_of_an_extension_is_read_by_the_graph_window_alone`, `the_preview_guard_sees_a_read_in_the_grid` (#617):
  the egui `Slider` is named only in `slider_field.rs` (exception to S-N12, itself checked to call `number_events` and so `number_field`;
  a `DragValue` stays refused there);
  the preview tree of an extension is read (`AppState::data_previews`) by `app/extension_panel.rs` and the published preview by `app/graph_window.rs` alone, so the grid, the export, the save and the axes read the snapshot.
  Witnesses on fake sources;
  proven mutants: the exemption removed (the real file fails), a read added in the grid
- `stokesforge-app/tests/guards.rs`, `app/shortcuts.rs`, `app/keyboard_shortcuts_window.rs`, `project_manager.rs` (tests):
  keyboard and mouse (#231): guards `no_consume_key_outside_the_registry` and `no_cursor_outside_the_cursors_module` (witnesses), every consumed constant appears in `HELP`, shortcuts window, Help menu, double-click in the Project Manager (activates, never closes, two Ctrl-clicks do not open)
- `stokesforge-app/tests/guards.rs`:
  no function that holds a target page draws an ordinary draft field (`no_ordinary_draft_field_in_a_function_that_holds_a_target_page`, #706): a holder is a production function whose signature names `TargetPage` or `DraftFields`, or whose body holds `TargetPage::`;
  rule 1: it calls no free `number_field`, `number_field_checked`, `number_field_noted`, `auto_number_field`, `auto_number_field_effective`, `font_field`, `edit_text`, `edit_text_hinted` (a method `page.number_field(…)` is the right call) and names no `Plain`;
  rule 2: it calls no function of its crate without the page in its signature whose call closure reaches one (short-name match, may overreach, never misses);
  not seen: a target page that never makes its `TargetPage`, a raw `TextEdit`, a closure handed to another crate, a holder calling a function of another crate (kit, shared pieces) that draws an ordinary draft field (rule 2 stops at the crate boundary);
  witnesses `the_target_page_guard_sees_an_ordinary_field_in_a_holder`, `the_target_page_guard_sees_a_pageless_helper_that_draws_a_field`, `the_target_page_guard_lets_a_page_method_and_other_code_pass`;
  proven mutant: one `page.number_field_checked` of `axis_editor` back to the free function fails the guard and the axis sweep `an_unreadable_draft_never_leaks_through_a_pick_on_the_axis_pages`;
  the kit block is held by `target_page.rs` tests (`a_refused_leave_with_a_pending_pick_stays_open_and_refuses_the_pick`, `a_refused_leave_without_a_pending_pick_reverts`, `a_page_without_a_pick_never_blocks`, `two_keys_give_two_identifiers_and_two_drafts`)
- `stokesforge-app/tests/guards.rs`:
  a panel file never names `StokesForgeApp` or a handle to it (`no_panel_names_the_central_app`, #667, witness `the_central_app_guard_sees_a_panel_naming_it`;
  the list also holds `app/workbook.rs`, #700: the worksheet grid left it with its crate, which Cargo covers;
  what the grid may name is held by the allow list of `stokesforge-grid/tests/dependencies.rs`, its memory keys by `no_egui_memory_key_is_shared_with_a_panel_crate`);
  A5, the `pub` items of each UI crate (the shell,
  `stokesforge-widgets`,
  `stokesforge-ui-memory`,
  `stokesforge-shared-pieces`,
  `stokesforge-graph-properties`,
  `stokesforge-analysis-forms`,
  `stokesforge-import-wizard`,
  `stokesforge-grid`,
  `stokesforge-ui-testkit`) stay at the exact number of `PUB_CAPS` (`pub_items_stay_capped`, #669,
  witness `the_pub_cap_counts_pub_items_only`:
  `pub(crate)` and `pub` under `#[cfg(test)]` do not count),
  so a new door into a crate shows in review (the widget kit never names the shell:
  Cargo refuses widgets → app);
  a panel crate shares no egui memory key with another source (`no_egui_memory_key_is_shared_with_a_panel_crate`, #670: a string literal inside an `Id::new(…)` of a panel prefix (`graph-properties/`,
  `analysis-forms/`,
  `import-wizard/`,
  `grid/`, list `PANEL_PREFIXES`) appears in no `Id::new(…)` of another prefix;
  witness `the_memory_key_guard_sees_a_key_shared_with_a_panel_crate`;
  a key reached through a function is not seen by that one: `no_egui_memory_key_lives_in_a_shared_piece` allows no key in `shared-pieces/` except the allow-list `SHARED_PIECES_KEYS` (`theme_group_open`), and a stale entry fails;
  witness `the_shared_piece_key_guard_sees_a_key_and_a_stale_entry`;
  the doors, #698 and #702:
  `every_memory_door_of_a_panel_crate_is_listed` takes every bare `pub fn` of a panel crate,
  a shared piece or the widget kit (`door_prefixes()`) whose same-crate call closure reaches egui memory or drag-and-drop state and requires it in one of two lists:
  `MEMORY_DOORS` (the exceptions to the rule "state crossing crates goes through signatures":
  kind `Read`/`Write`/`Clear`,
  each with the issue that removes it) or `OWN_STATE_DOORS` (kind `Entry`:
  a function that keeps only its own crate's state);
  the test checks the kinds (an `Entry` is never an exception, an exchange never own state) and that no name is in both;
  an unlisted door and a stale entry fail.
  How it reads: by function name and by the way the name is written (`.name(` a method, `name(` a free function, `X::name` either, a field or a bare variable nothing;
  a bare `name(` of a name the function binds itself, as a parameter, a `let` or a closure parameter, is that local and no mention;
  a turbofish `name::<Vec<u8>>(` is skipped as a balanced `<…>`);
  a body reaches memory through the raw egui memory text markers (`get_temp`,
  `insert_temp`,
  `remove_temp`,
  `get_persisted`,
  `insert_persisted`,
  `data_mut(`,
  `.data(`,
  `.data.`,
  `remove::<`) or through the turbofish forms `Slot::<`,
  `Mailbox::<`,
  `PassLocal::<`, `DragPayload::<` (every call site of the repo uses them) and the whole identifiers `forget_scroll_areas`,
  `set_panel_state` of `stokesforge-ui-memory` (`SlotKey` alone is no door;
  a call to `dragged_id` is a door too (#710), so `widgets/` `dragging` and `reorder_move` are listed `Read` doors;
  `every_ui_memory_import_keeps_its_names` refuses a `use … as …` of the crate and a `type` alias over `Slot`, `Mailbox`, `PassLocal` or `DragPayload`;
  not seen, on purpose: a private wrapper `fn` that takes or returns a storage type by value, called under another name from another crate);
  it is a named list, not a proof, and two same-name functions of one crate merge;
  `no_memory_key_type_is_bare_pub` refuses a bare `pub` type that implements `stokesforge_ui_memory::Key`, the type read as the last segment of a path (the key stays private to its crate);
  the root `clippy.toml` forbids the `IdTypeMap` methods and egui's drag payload functions (`disallowed-methods`, #728) outside `stokesforge-ui-memory`, and `stokesforge-arch-guard/tests/memory_allow.rs` keeps the allows of the lint to the listed places (its own entry);
  `every_drag_payload_of_a_panel_crate_is_listed` does the same for the egui drag-and-drop payload types a panel or shared piece sets or reads (`PANEL_DRAG_PAYLOADS`: `ColumnDragPayload`, `RowDragPayload`, the kit's `RowDrag`;
  the type is read in `DragPayload::<T>::`, and a use written any other way fails);
  witnesses `the_memory_door_guard_sees_a_door_and_a_stale_entry`, `the_door_guard_sees_drag_state` (a `DragPayload::<T>`, directly or through one private hop, and a `dragged_id` call are doors;
  a variable of that name, a comment, test code and a `pub(crate) fn` are not),
  `the_key_and_import_guards_see_a_pub_key_and_a_rename`, `the_drag_payload_guard_sees_a_payload_and_a_stale_entry`;
  proven mutants: `forget_gutter_width` removed from `MEMORY_DOORS`,
  `RowDragPayload` and `RowDrag` removed from `PANEL_DRAG_PAYLOADS`,
  a word marker matched as a substring,
  an `Entry` moved to `MEMORY_DOORS`,
  a bare `pub` key,
  a payload read of an unlisted type added in the grid, #710:
  `("widgets/", "dragging")` removed from `MEMORY_DOORS`,
  a `pub fn` in `grid/` reading `DragPayload::<ColumnDragPayload>`,
  `dragging` moved to `OWN_STATE_DOORS` as a `Read`,
  `DragPayload` dropped from the family) and depends on no other panel (`no_panel_crate_depends_on_another_panel`, list `PANEL_CRATES`;
  `stokesforge-widgets` and `stokesforge-shared-pieces` name no panel either;
  witness `the_panel_dependency_guard_sees_a_panel_naming_another`);
  no icon loaded outside `widgets/icons.rs` (`no_icon_outside_the_component`,
  `app/manual_pages.rs` alone exempt),
  no `ScrollStyle` outside `widgets/theme.rs` (`no_scroll_style_outside_the_theme`),
  no egui `strong()` (`no_egui_strong_outside_the_theme`),
  every text size field passes its effective size (`every_text_size_field_knows_its_effective_size`, #614),
  moved here from the kit's own tests (#669);
  the sources read include `widgets/` and `ui-memory/` (production) and `ui-testkit/` (test code);
  no bare `egui::Window` (`no_window_is_a_raw_egui_window`);
  the properties window goes through `modal_dialog` → `modal_dialog_with` → `modal_frame` → `show_window_in_layer` (like `modal_wizard`, the import window, `modal_live_settings` and `modal_read_only`, #228, then `modal_confirm`, `modal_save_changes` and `modal_alert`, #229);
  no global import (`use …::*`) outside test code (`no_global_import_outside_tests`, decision 2 of #115, absolute since #117);
  no `ui.separator()` in a menu outside the section building block (`no_raw_separator_in_a_menu`, #155, absolute);
  no menu built by hand (`.context_menu(`, `.menu_button(`, `Popup::menu`, `MenuConfig::new`, `MenuButton::`, a `MenuBar::new()` without `.config(menu_config())`)
  and no raw button as a menu entry outside `menu_sections.rs` (`menus_go_through_the_helper`, #764; one exemption, the template menu of the import window, #770);
  egui selectable button only in a menu, a drop-down list or the color picker (`no_selectable_button_outside_a_menu`, #169);
  no color `Color32::from_…` or named tint outside `theme.rs` and `color_picker.rs` (`no_hardcoded_color_outside_the_theme`, #169);
  no `ui.separator()` just before a section title or a text level (`section_heading`, `table_header`) (`no_separator_before_a_section_title`, #169, #170);
  no `bold(…).small()` outside `theme.rs` (`no_small_bold_outside_the_theme`, witness `the_small_bold_guard_sees_a_bold_small`, #170);
  neither `DragValue` nor `Slider` (`no_numeric_field_outside_the_building_block`, #220, absolute);
  no bare bubble (`on_hover_text`/`on_hover_ui`) on a box, a radio, a text or number field, a field label outside a menu (`no_bare_tooltip_on_a_form_field`, #225, absolute — the reminder goes through `help_beside`/`help_text`);
  every `add_enabled` carries `.on_disabled_hover_text` (`no_disabled_element_without_its_reason`, #226, absolute);
  no `add_space(<nombre>)` outside `theme.rs` (`no_literal_add_space_outside_the_theme`, #227, absolute — `theme::SPACE_ITEM` / `SPACE_SECTION`);
  no `.weak()` outside `theme.rs` (`no_weak_outside_the_theme`, #392, absolute — `theme::secondary_text` / `dimmed_text`;
  witness `the_weak_guard_sees_a_weak_written_in_place`, proven mutant: `.weak()` back in the worksheet header text fails it);
  a `rfd::` only in `file_picker.rs` of `stokesforge-app-state` (`no_rfd_picker_outside_the_module`, #192, witness `the_picker_guard_sees_an_rfd_outside_the_module`);
  no integration test (of the two `tests/` folders) calls `AppState::new` (`no_integration_test_uses_appstate_new`);
  no free size of an interactive window without `// FREE-SIZE(#300): <justification>` in the 12 preceding lines (`no_free_size_without_justification`, #300, S-F11, witness `the_sizes_guard_sees_a_bare_free_size`, proven mutation: marker removed);
  every `stokesforge_…` identifier passed to a `modal_*` appears in `docs/windows.md` and every line of the catalog has its call, without reading the sizes (`the_window_catalog_and_the_code_agree`, #300, witness `the_catalog_guard_sees_a_deviation`, proven mutation: catalog line removed);
  the witnesses of the source reader
- `stokesforge-app/tests/labels.rs`:
  no hard-coded interface text (`no_hardcoded_label`, absolute guard, no exemption, #48), including the `set_title` titles and visible `add_filter` names of file boxes (#127;
  technical extensions and format acronyms preserved) and the free functions `section_title`, `section_heading`, `table_header`, `secondary_text`, `dimmed_text`, `bold`, `list_row`, `list_row_text` (#169, #170, #392);
  the #43 zone (`ZONE_43`) with no literal at all, its functions looked up by name in all sources — a missing entry fails;
  the translation dependencies stay in `stokesforge-app` and `stokesforge-app-state`;
  `no_catalog_key_is_dead` (a key of `en` unused in the sources of both crates, witness `the_dead_keys_guard_reads_both_crates`);
  the `history-*` keys used;
  `notice`/`fail` of `app-state/state.rs` read (`the_guard_reads_the_state_messages_of_the_state_crate`);
  the witnesses that prove the guard sees a literal, including in a subfolder of `src/`
- `stokesforge-app/tests/manual_labels.rs` (#363):
  every menu or submenu entry built by the functions of `MENU_FUNCTIONS` (menu bar, Sheet and Columns menus, sheet-tab and column context menus;
  102 entries) has its English label (catalog `en`) written in bold, alone or as an item of a menu path, in a page of `manual/src/`, the generated pages `reference/interface-texts.md` and `reference/shortcuts.md` excluded.
  `NOT_IN_MANUAL` (key, reason) holds the exceptions;
  a stale key or a renamed function fails.
  Not covered: the context menus of the Project Manager and of the graph components (action tables).
  Proven mutations: a label un-bolded in the manual fails naming key and label;
  a stale exception fails
- `stokesforge-app/tests/server_bench.rs` + `examples/server_bench.rs` (#475 step 1, lot L4; step 2 L4 adds the `reattach` scenario and the test `a_covering_detached_graph_reattaches_itself`: a detached graph maximised over the root, Reattach clicked from a bench thread,
  `click_to_gone` <= 500 ms,
  root `ui` delta <= 1 until then,
  the tab floating afterwards; measured 2.8 ms,
  delta 0,
  3 passes once uncovered; L5 adds the `covering` scenario and the test `covering_windows_serve_themselves_with_the_root_left_alone`:
  a graph,
  then a workbook,
  then the Project Manager,
  each detached and maximised over the root,
  Reattach clicked from a bench thread,
  each `click_to_gone` <= 500 ms with the root `ui` delta 0 (measured 2.3 ms,
  21.7 ms and 1.1 ms,
  delta 0; witness:
  the Wayland self-close forced off sends the click to the root and fails it); the unit twin is `app::detached_graph::tests`,
  with a guard that fails at an egui upgrade; after the GNOME trial,
  `reattached_windows_leave_no_native_window_behind` runs `covering` under `WAYLAND_DEBUG=client` and counts the xdg toplevels created (4 expected; 7 before the fix,
  three empty "egui window" ghosts) and alive after each Reattach (`BENCH_STAGE` markers:
  3,
  2,
  1; 4,
  4,
  4 before; witness:
  drop `viewport_ghosts::install`),
  whose windowless twin is `app::viewport_ghosts::tests::a_window_that_closed_itself_is_never_listed_again` (witness:
  the same line); manual,
  `#[ignore = "manual: …"]`):
  what the server thread's lock costs, on the real application (`StokesForgeApp` behind `ServedApp`, thread, actor, autosave) under the headless mutter of `wayland_covered_root` (launcher shared in `tests/support/compositor.rs`).
  Samples (lock wait of a root pass, lock held per tick, autosave write, wakes) come from `app/server_stats.rs`, off unless `STOKESFORGE_SERVER_STATS=<file>` is set.
  Prints `server-bench: M<n> … PASS|FAIL|NOT RUN`:
  M1 lock wait (p99 <= 0.5 ms,
  max <= 4 ms),
  M2 lock held per tick (p99 <= 1 ms,
  max <= 8 ms),
  M3 slot file mtime at each autosave deadline +-1 s with every window covered or the root minimised,
  M4 recalculation end noticed <= 150 ms,
  M5 nothing wakes at rest,
  M6 quit during an autosave write <= save time + 100 ms.
  Run in release, `SERVER_BENCH_RUNS=3` runs per test: `cargo test --release -p stokesforge-app --test it -- server_bench:: --ignored --nocapture --test-threads=1` (about 40 min in all).
  Limits: headless mutter only (not the real GNOME session), GL backend (not Vulkan), Linux (not Windows);
  edits while hidden come from a bench thread that takes the lock;
  no Python script (feature `python`)
- `stokesforge-app/tests/source_rules.rs` `a_missing_cell_is_never_erased_by_replacing_the_display_constant` (#695):
  no `.replace(MISSING_TEXT_DISPLAY, "")` in production code, bare, path-qualified, with `&`, or split over lines.
  Witness: fake `app-state/x.rs` with three forms (reported), another replacement string, a comparison, a comment and a test module (not).
  Proven mutant: the call put back in `cell_copy_text_in` of `stokesforge-app-state/src/state.rs`
- `stokesforge-app/tests/source_rules.rs` `every_crate_depending_on_egui_is_read_by_the_sources_list` (#695):
  every crate whose manifest has `egui`, `eframe` or `egui_extras` (`x = …`, `x.workspace = true` or a `[dependencies.x]` table) has files in `sources()` or is in `NOT_READ` with its reason (`stokesforge-render-egui`), so the three guards above cover a UI crate added later;
  an exemption that no longer depends on egui fails.
  Witness: fake manifests, an egui crate without sources (reported), with sources, exempt, and the shell without unprefixed files.
  Proven mutant: `stokesforge-render-egui` removed from `NOT_READ` fails it
- `stokesforge-app/tests/source_rules.rs` `no_float_parse_in_production_code` (#695):
  no `parse::<f64>` / `parse::<f32>` in production code of the UI crates (a typed number goes through `number_format::parse_input`);
  not seen: `let v: f64 = t.parse()`.
  Witness: fake `widgets/x.rs` (reported, also with spaces in the turbofish), the same in `#[cfg(test)]`, a comment, a string and `parse::<usize>` (not).
  Proven mutant: a `t.parse::<f64>()` fn planted in `stokesforge-analysis-forms/src/lib.rs`
- `stokesforge-app/tests/source_rules.rs` `the_logo_is_never_embedded_nor_named_in_code` (#695):
  production code of every UI crate (read by `support/sources.rs`) never names `assets/logo` nor passes a path with `logo` to any `include_*!` macro;
  a comment may name it.
  Witness: fake `grid/x.rs` with an `include_bytes!` of the logo, and one split with `concat!` (reported), a comment and an icon (not).
  Proven mutant: an `include_bytes!` of `assets/logo/LISEZMOI.md` planted in `stokesforge-grid/src/grid.rs`
- `stokesforge-app/tests/support/sources.rs`:
  not a test: the **single reader** of all guards that read the code (`labels.rs`, `guards.rs`, and through `src/lib.rs` those of `icons` and `theme`).
  Reads `src/` of **both** crates recursively (`stokesforge-app` and `stokesforge-app-state`, the latter under the prefix `app-state/`: `app-state/state.rs`);
  production view without comments or `#[cfg(test)]` items (each one, not only the first;
  a `#[cfg(test)] mod x;` makes its whole file a test file);
  finds a function by its name, wherever it lives (#116).
  A new guard that reads the code goes through it, never through `include_str!` or a named file
- `stokesforge-app/tests/wayland_covered_root.rs` + `examples/wayland_covered_root.rs` (#457, rewritten by #475 L5, manual, `#[ignore = "manual: …"]`):
  the covering window serves itself on native Wayland: a root fully covered by a maximised child window gets no frame callback and is left alone.
  The probe's child locks one shared state, applies the gestures and paints them in its own pass.
  Starts its own headless `mutter` (`dbus-run-session`), runs the example with `WGPU_BACKEND=gl`, kills the whole process group also on failure;
  skips with a message when `mutter` or `dbus-run-session` is absent.
  Run: `cargo test -p stokesforge-app --test it -- wayland_covered_root:: --ignored --nocapture`.
  Four tests: `a_covering_window_is_served_by_its_own_passes` (root `ui` count <= 2, every gesture applied within 2 child passes;
  measured `root_ui=0 queued=25 drained=25 max_frames_to_apply=1`),
  `an_idle_covering_window_leaves_the_root_asleep` (#104),
  `a_covering_window_closes_itself_with_no_root_pass` (gone in 4 ms, root delta 0),
  `with_every_window_hidden_the_probe_reports_what_still_runs` (informative, a second maximised process).
  The three tests of the #457 patch (root drains a covered child, no occlusion report of a covered child) went with the patch of `vendor/winit`.
  Under the Vulkan backend this compositor stops answering frame callbacks to every window, hence GL.
  `PROBE_X11=1` runs the same under mutter's Xwayland.
  The real application is measured by the `covering` scenario of `server_bench` (its own entry)
- `stokesforge-app-state/src/i18n.rs` (tests):
  every key of `fr` exists in `en` with the same arguments;
  the pseudo-language surrounds and lengthens every message;
  blocking completeness (every key of `en` exists in `fr`);
  French plurals and typography;
  an `fr` preference opens the interface in French;
  language choice without panic;
  `tests/language_switch.rs`: the language changes without restarting
- `stokesforge-app-state/tests/analysis_combination.rs`,
  `stokesforge-app-state/tests/analysis_columns.rs`,
  `stokesforge-app/src/app/workbook_grid_tests.rs` (`while_picking_references_a_ctrl_click_toggles_the_column_into_the_selection`),
  `stokesforge-app/src/app/analysis_dialog.rs` (`the_combination_window_adds_rows_and_asks_the_pick_of_a_row`):
  Linear Combination Fit window (#644): category Peaks and Deconvolution (not Fitting);
  `NeedsReferences` when no row is filled (nothing written, the sentence shown), an empty row among filled ones left out at Create (trial 644-2);
  rows added and removed, cap at 8 with its reason, the last row kept;
  pick of a row (select + confirm, double click), Ctrl+click toggles columns into one selection across workbooks and the confirm adds them in click order (trial 644-6: `ctrl_click_selects_columns_across_workbooks_and_confirm_adds_them_in_click_order`,
  `a_plain_click_in_another_workbook_leaves_only_the_new_column`,
  `shift_click_with_the_anchor_in_another_workbook_selects_only_the_new_column`,
  `ctrl_click_on_a_selected_column_removes_it`,
  `a_plain_click_then_a_shift_click_back_to_back_select_the_range`: the anchor is the state's,
  `refused_columns_never_enter_the_selection`,
  `for_an_auxiliary_column_ctrl_and_shift_select_one_column`,
  `ctrl_selected_columns_past_the_cap_are_not_added_and_count_a_refusal`),
  Shift+click and a drag across the letters select a range of columns (painted in the pick colour,
  refused columns left out),
  the hint says **Use These Columns**,
  a double click with a range selected picks its column only,
  the confirm adds the usable columns in order,
  skips the refused ones,
  stops at 8 with a counted refusal,
  and a range for an auxiliary column is its last column (trial 644-2:
  `a_shift_range_adds_the_usable_columns_in_order_and_skips_the_x_columns`,
  `a_range_past_the_cap_adds_up_to_eight_rows_and_counts_a_refusal`,
  `while_picking_references_a_shift_click_on_a_letter_selects_the_range`,
  `the_hint_says_use_these_columns_for_a_range`);
  a column selected before the pick keeps the accent (`while_picking_an_earlier_selection_keeps_the_accent`, trial 644-1), a used column, the analysed series and the ninth reference refused;
  Columns list (fit locked, residuals and weighted references unticked, one column per reference when ticked);
  Results name each weight (`w2 — …`) and the inputs lines name the references;
  Edit Calculation reloads references, sign, range and boxes;
  New workbook copies include the references;
  painted: the window shows the first row, **+ Add Reference** adds a row, **Pick in Workbook** asks the pick of its row, the button does nothing at 8
- `stokesforge-app-state/tests/extensions.rs` § several instances, `stokesforge-app/tests/extension_examples.rs`, `tests/fixtures/extensions/{phase,normalize}.py` (#618):
  two instances over one history and the two example extensions through the real Python child.
  T1 a crash leaves the other's preview and commit (witness: clear the whole `PreviewSet` at the end of a process);
  T2 three writers' entries each undo their own column and sliders (witness: `sync_notes` off);
  T3 two extensions writing twice on one column give two result columns, no question (witness: result looked up by name in the sheet);
  T4 a write by another extension marks Data changed (witness: `check_stale` off);
  T5 two questions are asked one at a time (witness: a single `question` slot);
  T6 settings come back after save and reopen (witness: notes seeded at open);
  T7 decision A, the first commit after reopening replaces the old result curve (witness: no `earlier` results);
  opening on two columns fills both rows of a two-input panel (witness: `opened_on` ignored);
  a result column written without being read fails 8 existing tests (witness: no `reads.push`).
  P1 phase of 90 degrees gives minus the imaginary part (witness: `_run` passes one column);
  P2 normalize peaks at 1, ranges frozen again, one undo (witness: no rescale);
  P3 a crashing extension leaves phase's preview and commit (witness: as T1).
  Run P1-P3 with `scripts/python-test.sh`
- `stokesforge-app-state/tests/freeze_at_load.rs` (#529, L4):
  freeze at opening: an old file's Auto axes written with the user's margins, no history, project modified, orange message with the count;
  a file with no Auto axis opens clean and silent;
  a formula column's range reads the recalculated values, not the file's cache;
  proven witnesses (normaliser not called, dirty always set, normaliser run before the recalculation)
- `stokesforge-app-state/tests/script_bridge_lazy.rs`:
  no Python process starts when the window opens (`AppState::new` starts none;
  the interpreter is prepared in the first run's thread)
- `stokesforge-app-state/tests/script_panel.rs`, `tests/shell.rs`, `app/confirmations.rs`, `app/script_console.rs`, `app/menus.rs`, `app/detached_panel.rs` (#552, file runs from the window; the first one needs the test interpreter):
  `file_drop_plan` sends `.py`/`.pyst` of any case to `scripts`, never `data` (witness: drop the extension test);
  a file run shows output, refreshes the snapshot, imports a sibling module, is one undo step and leaves the console text alone (witness: run it as text);
  a missing file is a red message and no revision;
  refused while a script runs and not remembered (witness: remove the running check);
  Run Again reruns the edited file and does nothing before a first one;
  opening a project runs and remembers nothing;
  the picker starts in the last script folder and never feeds nor reads the Import memory (witness: let `RunScriptFile` feed it);
  a dropped script asks first, Cancel and Escape run nothing, Run runs once (witness: run in the drop handler);
  several scripts, a running script and an open import window are refused with a message and no dialog;
  the dialog names the file and folder;
  File ▸ Run Script File… and Run File… ask the picker, Run Again is greyed out before a first file;
  the console is shown by a file run when collapsed or hidden;
  the detached console's Run File… runs through a scripted picker answer and shows the output
- `stokesforge-app-state/tests/shell.rs` (#512):
  `SetFreeLayout` keeps `Resize Layer` / `Move Layer` when the page changes or grows, the typed size `SetFreeFigure` is `Resize Figure` (`setting_the_free_layout_is_one_undoable_step_with_the_page`;
  witness: `page_resized` wins the label again);
  an outer edge growing the page with the padlock of Figure size closed: frames grown as pulled, history label `Resize Plot Area`, the lock takes the new ratio (`an_outer_edge_growing_the_page_with_the_padlock_closed_makes_the_lock_adopt_the_new_ratio`;
  witness: `adopt_size_lock` called for this edit)
- `stokesforge-app-state/tests/shell.rs` (figure copy) and `stokesforge-app/src/app/figure_copy.rs` (tests), #149/#263:
  the state prepares neutral bytes (`FigureBytes`) in the order of the preferences (SVG, PNG, PDF by default;
  order and unchecked boxes followed), without touching the model;
  the window translates each `ExportFormat` into its MIME type (`mime_of`, witness: two swapped types fail the test) and each `ClipboardError` into a sentence that repeats the detail (`clipboard_error_message`);
  the system's refusal replaces the "copied" message;
  Ctrl+Shift+C and the Shift of the previous pass (#709,
  `held_figure_copy_shift`, a key private to figure copy, written every pass): `shift_released_in_the_copy_pass_is_still_copy_graph_with_data` (witness: drop the previous-pass `||`),
  `shift_released_in_the_copy_pass_of_a_detached_graph_is_copy_graph_with_data` (a detached viewport through `request_figure_copy`;
  the memo is per viewport;
  witness: the memo written on the root path only), `a_shift_two_passes_old_does_not_turn_a_copy_into_copy_with_data` (witness: never overwrite the memo when Shift is false and read any older pass)
- `stokesforge-app-state/tests/theme_gestures.rs` (#541):
  Paste Theme keeps the axis ranges, with nothing copied nothing happens;
  the menu greys each entry with its reason;
  the Apply Theme window targets graphs only, once each;
  Apply is greyed with its reason when nothing is ticked and applies nothing;
  one Ctrl+Z undoes an apply on two graphs and the use is counted;
  hovering previews without changing the choice;
  Light and Dark stay first;
  Save Theme As to the project is one undo step, to Mine survives a restart;
  a refused name keeps the window open.
  Proven mutants: Paste with AxisRanges, no blocked reason, first graph only, hover ignored, reversed ranking, project saved as Mine, Mine not saved, Copy not greyed, no graph filter, refusal skipped
- `stokesforge-app-state/tests/widen_on_add.rs`, `analysis_state.rs`, `shell.rs` (rows drop) , `stokesforge-script/tests/set_graph.rs` (#529, L5):
  widen on add: a series beyond the top moves the top only, two history steps (first Ctrl+Z keeps the series), orange message;
  inside the ranges one entry and no message;
  overlay Y widened, covered layer kept;
  hand zoom kept when the new series adds nothing beyond the data;
  inverted and log axes;
  an analysis result and a row drop widen in a second step after the macro;
  `pyst` adding a curve never widens;
  proven witnesses (both sides widened, always widen, widening in the add's own entry, widening inside the analysis macro)
- `stokesforge-arch-guard/tests/config_dir.rs` (#332):
  `ProjectDirs::from` is called only by `stokesforge-import/src/config_dir.rs` (comment lines ignored): every profile path goes through `config_dir()`, which tests redirect with `STOKESFORGE_CONFIG_DIR`.
  Witness: a fake source that calls it is refused, a comment is not;
  proven mutant: the call added to `recent.rs` fails the guard
- `stokesforge-arch-guard/tests/core_mutation.rs` (#695, invariant 1):
  every `pub fn …(&mut self` of `stokesforge-core/src` (one-line and split-line signatures,
  `const`/`unsafe`/`async` qualifiers,
  `&'a mut self`,
  `self: &mut Self`) is in the frozen list `FROZEN`, exact both ways: a new mutator fails until its command exists and it is listed, a removed one fails until it is unlisted.
  Not seen: free functions taking `&mut Tree`, `pub(crate)`.
  Witnesses: fake sources with a one-line and a split-line generic mutator (reported), `pub(crate)`, `&self`, a free function and a comment (not), an entry gone (reported).
  Proven mutant: `pub fn zap(&mut self) {}` added to `column.rs` fails it
- `stokesforge-arch-guard/tests/guard_doc_names.rs` (#734):
  this section stays current at the test gate instead of at a merge;
  every backticked identifier of it with a `_` that is SCREAMING_CASE or 12+ characters long must exist as a whole word under `crates/`, `scripts/`, `.github/` or `python/`;
  layout: no table line, no line over 300 characters, no continuation line starting like a list, heading or block;
  it does not compare the contents of lists with the source and does not see a stale description whose names still exist;
  witnesses: an absent name, an over-long line, a table line, the section bounds and the folder walk on a fake tree
- `stokesforge-arch-guard/tests/lib_language.rs` (#729):
  no unit (lib) test switches the process language: in `crates/*/src/**/*.rs`,
  `test_language(` with an argument other than `Language::English` and `set_language(` outside the exact-count allow list (`i18n.rs` 3,
  `app.rs` 1) are refused (witness: scan only `tests/`, or accept every file: the synthetic cases of `stokesforge_arch_guard::tests` fail)
- `stokesforge-arch-guard/tests/line_endings.rs` (#647):
  the first rule of `.gitattributes` is `* text=auto eol=lf`, and no tracked file is stored with CRLF (`git ls-files --eol`) unless a `-text` pattern says so;
  skipped outside a git checkout.
  Witnesses: a first rule that differs or is missing, a CRLF entry, a `-text` entry and an LF entry on literal listings
- `stokesforge-arch-guard/tests/memory_allow.rs` (#702):
  where `#![allow(clippy::disallowed_methods)]` may stand, on code with comments and strings masked: at the root of a crate of `UNMIGRATED_MEMORY_CRATES` or of `stokesforge-ui-memory`, or on a function of `ITEM_MEMORY_ALLOWS` (`file`, `fn`, issue), whose line cites the issue;
  nowhere else;
  `allow(clippy::style)`, `allow(clippy::all)`, `allow(warnings)` (also `expect`) and a crate or workspace manifest lint table (`[lints.clippy]`, `[workspace.lints.clippy]`, `[workspace.lints.rust]`) that sets `disallowed_methods`, `style`, `all` or `warnings` to `allow` fail;
  a `clippy.toml` in a crate that names egui must repeat the whole `disallowed-methods` list of the root file (clippy takes the nearest file and does not merge;
  `crates/stokesforge-analysis/clippy.toml` has no egui and is not read);
  a listed entry with no allow or no access (tight markers: `.data(|`, `.data_mut(|`, `memory.data.`, the `IdTypeMap` method names) is stale;
  no entry cites #702 (`no_entry_cites_the_issue_that_wrote_the_guard`).
  Plugins and caches (#725): the root `clippy.toml` also refuses `Context::{add_plugin, with_plugin, plugin, plugin_opt, plugin_or_default, on_begin_pass, on_end_pass}`,
  `CacheStorage::cache` and, with no allow, the `Ui` tag values (`UiStackInfo::with_tag_value`, `UiTags::{insert, get_downcast, get_any}`;
  the field `UiTags.0` is out of reach);
  the two shell functions that register a plugin (`hand_over`, `install`) carry an item allow with a `//` reason and stand in the permanent list `PLUGIN_SITES` (`(file, fn, why)`;
  only `stokesforge-app` files;
  stale without allow or plugin/cache call;
  refused if the body holds an `IdTypeMap` access marker, since the allow is lint-wide);
  witnesses `witness_a_listed_plugin_site_*`, `witness_a_plugin_site_*`, `witness_a_plugin_allow_without_a_reason_comment_is_refused`;
  proven by removing the allow on `install` (clippy names `add_plugin`) and by a `CacheStorage::cache` call in `stokesforge-widgets`.
  Witnesses on a fake tree (`witness_*`: unlisted item, wrong function, wider allow, manifest, unrelated `.data.` field gives stale, comment and string).
  Proven by planting a `ctx.data` access in another file of `stokesforge-widgets`: clippy fails with `disallowed_methods` (the first proof, at lot 2a, planted it in `stokesforge-ui-testkit`).
  The shell (`stokesforge-app`) has no allow left (#719): planting a `ctx.data(..)` access in `app.rs` fails `cargo clippy -p stokesforge-app --all-targets -- -D warnings` with `disallowed_methods`;
  `a_new_project_forgets_the_scroll_offsets` (`app.rs`, #719: a scrolled area, `forget_project_views`, `scroll_area::State::load` gives nothing;
  witness: the `forget_scroll_areas` call removed)
- `stokesforge-arch-guard/tests/rule_paths.rs` `no_path_loads_more_rule_bytes_than_the_cap` (#695 lot 4):
  for every file of the repository, the sizes of the `.claude/rules/*.md` files whose `paths:` match it add up to at most `MAX_RULE_LOAD_BYTES` (44,000, the measured maximum 43,575 for `stokesforge-analysis-forms` rounded up to the next 500);
  the error names the path, the total and the rule files.
  Split a rule file by audience, or turn a rule into a script, test or setting;
  never raise the cap alone.
  Witness (`witness_load_cap_names_the_path_and_the_rule_files`): a fake tree with one file matched by two rule files over a small cap (one error naming path and files), at the cap (none), a file matched by no rule (none).
  Proven mutants: `crates/stokesforge-analysis-forms/**` added to the `paths:` of `app-state.md` fails it (`analysis_forms.rs` loads 47,780 over 44,000, the error names the six rule files);
  the `>` of the check made unreachable turns the witness red.
  `crates/stokesforge-app-state/**` added back to `app-ui.md` stays under the cap (state files load about 32,000) and is caught by `routing_rules_column_matches_the_rule_paths` instead
- `stokesforge-arch-guard/tests/rule_paths.rs` `routing_rules_column_matches_the_rule_paths` (#695):
  the "Rules file" column of the Routing table of `.claude/rules.md` is computed: every rule file whose `paths:` cover a whole crate, file or folder named in "Load" must be listed, and every listed one must match something named there (and exist);
  a named crate or file that exists nowhere fails;
  rows with `-` a crate named whole is judged over its `src/` files (a `src/**` rule is required), a `-` cell is an empty list, rows naming no `stokesforge-…` item are skipped.
  Witness: fake tree with a correct row (none), a row missing a required rule file, a row naming a rule matching nothing in Load, an unknown rule file, a stale crate name, a `-` row naming a covered crate, a `src/**` rule missing for a crate named whole (reported).
  Proven mutants: `formulas.md` removed from the "Undo/redo" row;
  `windows.md` removed from the "Interface text" row
- `stokesforge-arch-guard/tests/skill_references.rs` (F1, #301):
  in all project skills (`.claude/skills/stokesforge-*` and `run-stokesforge`, `SKILL.md` and `references/*.md`), every reference "`fichier.md` § Title" names a file and a heading that exist, a `§` without a path is refused;
  every link `](references/x)` of a `SKILL.md` points to an existing file and no file of `references/` is orphaned.
  Witnesses on fake trees (missing heading or file, `§` without a path, dead link, orphan, third-party skill ignored)
- `stokesforge-arch-guard/tests/standard_codes.rs` (#301):
  every `S-XN` code cited (docs, skills, comments, tests) appears in the rule index of `docs/interface-standard.md`;
  witness on an unknown code
- `stokesforge-arch-guard/tests/test_binaries.rs` (#683):
  integration test layout: every `tests/*.rs` of a crate with `autotests = false` is run by exactly one binary, and no file merged into `it` mutates the environment, the working directory, the allocator or the language (§ Integration test layout)
- `stokesforge-clipboard/src/object_data.rs` (tests), `stokesforge-clipboard/examples/offer_object.rs` with `stokesforge-ole/examples/container.rs` scenario 10, `stokesforge-app-state/tests/copy_object.rs`, `stokesforge-app` `app/figure_copy.rs` (#579, lot L4):
  Copy Graph with Data on Windows: the Windows list on Linux (`set_copy_object_only(true)`): the object (decodes to the copied graph) and the EMF only, no SVG, PNG, PDF or drawing;
  plain copy unchanged whatever the switch;
  switch off = today's list;
  a payload over the cap, or either half failing (`keep_object_copy`), offers nothing and wipes the earlier copy;
  `figure_copy.rs` offers `OLE_OBJECT` naming the `Preview` stream, then `EMF`.
  The descriptors are bytes: `Star Object Descriptor (XML)` reproduces, byte for byte, the 80-byte capture of LibreOffice copying an OLE object (invisible Impress, `~/.cache/stokesforge-ole577/cap/4`);
  `Object Descriptor` offsets;
  the EMF frame;
  the user type read from `CompObj`.
  Wine (`scenario 10`, never in the default run): `offer_object.exe` offers and ENDS, then `container.exe 10` takes the clipboard: the six formats present, the EMF played into a bitmap (not blank),
  `Star Embed Source` and `Star Object Descriptor` read back (`Native` and `Preview` identical, class, frame),
  `OleCreateFromData` makes the object (class,
  `Native` and `Preview` identical) and the double-click on it gives one update saved and a Close.
  Proven mutants: SVG left in the list, the object kept when its picture failed, the switch ignored, a changed signature word and header length (Linux);
  no `Preview` stream, a wrong clipboard order (Wine).
  Only a real Office proves the paste
- `stokesforge-commands/tests/memory_pinning.rs`:
  the history does not pin big buffers indefinitely
- `stokesforge-core/src/calc.rs` (module `output_name_tests`), `stokesforge-app-state/tests/output_names.rs`, `stokesforge-script/tests/analysis.rs` (#256):
  names of analysis output columns: the rule (`OutputName::of`, `output_unit`, `wants_output`, `family_english`) is tested in core;
  the **agreement test** checks that the `en` catalog says `OutputName::english()` for each variant (list of examples guarded by an exhaustive `rank()`) and `analysis-kind-*` = `family_english`;
  `pyst` gives the same name, unit and comment as the interface, and `peak_columns`/`sum_column` filter like the boxes, and a reconvolution writes only its fit and residuals from a script (#631: the components and the background are boxes of the window, `OutputChoice`).
  A new `OutputName` variant does not compile without an `analysis-output-*` key
- `stokesforge-extensions/tests/{process,session,python_child,python_lifetime,python_path,uv_environment}.rs`, `stokesforge-app/tests/extension_roundtrip.rs` (#616, #638):
  the extension process.
  `process.rs` (Unix): the host against the fake child `stokesforge-fake-extension` (echo, crash, hang, a child that ignores the end of its input, noise on stdout, oversized frame).
  `session.rs`: the write client against a REAL session (one undo entry named after the extension, a column changed in between writes nothing, a commit that comes back after the project was replaced leaves the new one untouched;
  mutant: `StaleEpoch` reported as superseded fails the last).
  `python_child.rs` (the real pure-Python child on a fixed interpreter, `STOKESFORGE_EXTENSION_PYTHON`;
  the raw-channel cases run under a watchdog that kills a child that hangs, so a broken child fails instead of hanging the test): a tool doubles a column,
  `print` and `os.write(1, …)` land in the log and leave the channel intact, a `while True: pass` dies with its host, an import error is a typed error with its traceback in the log, a column is read-only,
  `import pyst` fails;
  mutants: no `dup2(2, 1)`, a stdin watcher that returns instead of `hard_exit`, writable columns, no traceback in the log.
  `python_path.rs`: no program is found through `PATH` (fake `python`, `uv`), no `PYTHON*`/`UV_*` variable reaches the child, a source guard.
  `uv_environment.rs` (needs `STOKESFORGE_UV` and the network, else `SKIPPED`;
  `scripts/python-test.sh` sets it when `vendor/uv/uv` exists): `# /// script` dependencies installed by the real uv in a temporary data folder, the second open rebuilds nothing, an unknown package ends crashed with uv's message in the log, nothing written in HOME or next to the extension;
  the block parser has unit tests in `environment.rs`).
  `uv_offline.rs` (#641;
  needs `STOKESFORGE_UV` and `STOKESFORGE_PYTHON_DIST`, which `scripts/python-env.sh` sets;
  a failure under `STOKESFORGE_REQUIRE_PYTHON=1` if absent): every proxy variable of the test process points at a closed port, so no download can succeed;
  the default environment is built from the base set alone and imports numpy and scipy at the shipped versions,
  a block numpy-only too,
  a base set without its wheels fails (witness:
  drop `--find-links` in `build_offline`) and a block needing `six` tries the base set,
  logs the fallback and fails on the cut network.
  `uv_stop.rs` (#641,
  Linux,
  a fake `uv` script that records its pid and sleeps):
  `Host::stop` during the first build kills uv and leaves the host `Stopped`,
  dropping the host does too,
  a cancelled `prepare_cancellable` returns and leaves no uv (witness:
  remove the `cancel.cancel()` of `Host::stop`) `extension_roundtrip.rs` is the T12 bench:
  a phase-like tool on 64 k points and two columns,
  20 warm-up then 1000 runs timed from `Host::post` to the decoded result,
  p95 <= 10 ms (the stop threshold of #616).
  Run it with `scripts/extension-bench.sh` (release, `--ignored --nocapture`);
  the machine's load belongs in the quoted numbers
- `stokesforge-graph-properties/src/plot_settings/tree.rs` (tests): the scroll of the Graph Properties tree (#760): `the_selected_row_is_in_view_once_the_scroll_bar_has_appeared` (witness: no second scroll),
  `a_resize_keeps_the_offset_the_user_scrolled_to` (witness: scroll again on any new width)
- `stokesforge-graph-properties/src/{plot_settings,curve_settings}.rs` (tests) (#715):
  the state of the panel kept through `stokesforge-ui-memory`: `the_size_layout_is_measured_again_when_the_draft_or_the_revision_moves` (witnesses: the `cached == *draft` test, then the `at == revision` test, dropped),
  `the_theme_tab_asks_for_no_repaint_once_its_controls_height_is_stable` (witness: the write of the controls height removed),
  `a_gradient_save_name_typed_is_still_shown_on_the_next_pass` (witness: the write of the name removed);
  `the_custom_stops_come_back_when_custom_is_picked_after_a_preset` (witness: the write of the stops removed);
  the crate has no `disallowed_methods` allow: planting a `ctx.data(..)` access in `plot_settings.rs` fails `cargo clippy -p stokesforge-graph-properties --all-targets -- -D warnings`
- `stokesforge-logo-gen/tests/generate.rs` (#388):
  the icon generator on synthetic SVG in a temporary folder (never the real logo):
  all eight sizes of both trees with exact dimensions,
  half-opacity fill gives alpha near 128 with unscaled colour (premultiplied pixmap demultiplied),
  the `.ico` has the ICONDIR type 1 and seven PNG frames 16 to 256 each decoding at its declared size,
  256 stored as 0,
  no 512;
  two runs write identical bytes;
  refusals with status 1 and nothing written: off-centre drawing, opaque outer ring (tile, full bleed), `feDisplacementMap` or `feImage`, missing path.
  Proven mutants: 512 dropped, pixmap written premultiplied, single `.ico` frame, a changing byte added to the PNG, each refusal check removed
- `stokesforge-ole/tests/installer.rs` (#579, lot L3):
  the Inno Setup script read on Linux (it cannot be compiled there): `#define OleClsid` equals `ole_object::CLSID` written in Inno's `{{` form, ProgID, version-independent ProgID and user type equal the frozen constants;
  the `HKA64` and `HKA32` rows carry the same keys and values (server `{app}\stokesforge-ole.exe`, `InprocHandler32`, verb, `MiscStatus`, `DataFormats\GetSet\0`, `AuxUserType`, `DefaultIcon`);
  the class and both ProgIDs carry `uninsdeletekey`;
  no `Insertable` row;
  `InitializeUninstall` asks (Retry/Cancel) when `OpusApp`, `PPTFrameClass` or `XLMAIN` exists and never when `UninstallSilent`;
  `app-dist-windows.sh` builds, copies and expects `stokesforge-ole.exe` and checks both registry views after the installation and their absence after the uninstallation;
  `test-windows` runs `-p stokesforge-ole`.
  Witnesses: one digit of the CLSID changed in the `.iss`, one `HKA32` row removed (both red).
  Only a real Windows build proves the compilation of the script, the registration and a double-click in Office
- `stokesforge-ole/tests/link.rs`, `tests/agile_guard.rs`, unit tests (#579, lot L1):
  the caller side of the file transport against a fake application (files written the way the real one writes them): update then `ok`, `failed`, `wait`;
  a withdrawn update answered with nothing (a late `ok` allowed);
  an update left at exit given before the exit;
  a refused `finish`;
  oversized, malformed, missing and linked files refused with the bound exactly accepted;
  the folder removed only after the exit;
  the command line of the application. « Same width » (`extent`), the EMF frame (`picture`), the frozen identity equal to `stokesforge-persistence`.
  The guard reads the sources and fails if a `#[implement(` lacks `Agile = false` (an agile object gets its calls on a pool thread and the window of the document freezes: measured on Windows, invisible on Wine).
  The COM part is only compiled on Linux (`cargo check --target x86_64-pc-windows-gnu -p stokesforge-ole --all-targets`);
  it runs under Wine through `examples/container.rs` (a container standing in for Word) and `examples/fake_app.rs` (the application),
  scenarios numbered 1 to 8 (double-click with one or two updates and a Close,
  Close during an edit,
  silent and refusing applications,
  a container that answers `SaveObject` without saving,
  a busy container,
  a missing application) and 13 to 15 (what Word does with a change not yet sent:
  `IsDirty` S_OK,
  `Save` asks for it through `flush`, the stored `Native` is the new one,
  `ok` from `SaveCompleted`,
  `Close(NOSAVE)` ends the application;
  "Don't save": `ok` without storing it, nothing written into the document, `finish` seen, never `gone`, the application ends (decision 628-3 T1;
  same for 12);
  a copy while pending: no `flush`, no `ok` before the close, then `ok` and the document unchanged;
  11 and 12 are `Close(NOSAVE)`), 16 to 18 replay the calls of the real Word logged by the third Windows trial (the question then "Don't save": the update held, no `SaveObject`, then `ok` dropped by the `Close(NOSAVE)`, document unchanged, application ended;
  the picture `GetData` cf=14 asked before `IsDirty` and `Save`: it is the new one;
  the question then "Save":
  `ok` from `SaveCompleted`,
  no `SaveObject`),
  and 19,
  run only when named (about 70 s),
  the question then "Cancel":
  the held update goes by `SaveObject` after 60 s. 20 to 25 replay PowerPoint's close (#628):
  `Close(SAVEIFDIRTY)` BEFORE its question with a change stored (the container holds a presentation file of its own,
  `sf-2N.pptx`, with a file moniker in the Running Object Table;
  `link::close_verdict` follows the file stamp and the table): the `GetData` cf=3 loop flushes, `Close` returns in under 5 s, `Native` holds v1, the application got `wait` and no `ok` yet;
  then 20 "Save" (file rewritten, revoked): `ok`, `finish` seen, never `gone`;
  21 "Don't save" (revoked only): `ok` too, `finish` seen, never `gone`, the server quits;
  22 "Cancel" 25 s then "Save" (run only when named): nothing final for 25 s, never `no answer in 15 s`, then `ok`;
  23 no moniker: `ok` at once, no `wait`;
  24 the update only after `finish`, inside Close, then "Don't save": `ok`;
  25 an idle application: ends as ever, no `wait`.
  Scenario 3 (no moniker) keeps today's `ok` at once.
  Not run under Wine in the session that wrote them (no Wine installed there);
  compiled for `x86_64-pc-windows-gnu`.
  On Windows 11 the old server failed 14, 16, 17 and 18 and the new one passes 1 to 9 and 11 to 19 (the #628 trial: 20, 22 failed on a bench defect only, `fake_app` sent an EMF with no drawing that GDI refuses to convert for `GetData` cf=3;
  its EMF now holds a rectangle and a line).
  Witnesses of 628-3 T1: restoring `failed document-closed` in `on_update`, `try_save` or `close` turns 12, 14, 15, 16 red;
  unit test `link::tests::an_update_of_a_document_closed_without_saving_is_dropped_and_answered_ok`.
  Scenarios 1 and 2 also check that a change of size sends no `RequestNewObjectLayout` (PowerPoint counted the change of height twice).
  `fake_app`'s `sample-update` (one update with `sample.emf` and `sample-size.txt` beside it) serves a trial in the real Word or PowerPoint, driven by COM.
  `tests/wmf.rs` (Windows only) converts a path-drawn EMF into the classic metafile of `CF_METAFILEPICT`: window extent the extent at 96 dpi, drawing reaching the edges (witnesses: the former `PlayEnhMetaFile` into a metafile DC, which returns nothing on Windows;
  the 96-dpi reframing left out).
  `pending()`/`flush()` of the link: `tests/link.rs`;
  the files of the transport and the `Flush` event: `stokesforge-app-state` `tests/object_files.rs` (several `wait` after a `finish` end with the `ok`, #628), `tests/object_edit.rs`.
  Proven mutants: `close_verdict` answering `Stored` while the document is in the table (#628), answering `failed` for a withdrawn update, ignoring the update left at exit, dropping the envelope bound, an `#[implement]` without `Agile = false`
- `stokesforge-persistence/tests/witness_files.rs` (S4, #323):
  the file `tests/witnesses/v1/project.stf` is read back to give exactly the witness project (all node, column and series types, non-default values), and saving the project gives back its bytes: the written format does not drift without a decision.
  Witness: renaming a field of `schema.rs` or `recipe_record.rs` fails both tests.
  Regeneration: see `persistence.md`, "Version rule: every V1 file can be read back up to V3"
- `stokesforge-render/src/formula.rs` (`a_reentrant_insert_keeps_the_artifact_already_handed_out`,
  `evict_unshared_keeps_what_someone_holds`),
  `stokesforge-render-egui/src/scaled.rs` (`a_set_at_scale_one_holds_the_textures_of_its_meshes`,
  `a_rebuild_of_the_source_shapes_is_never_served_stale`),
  `stokesforge-render-egui/tests/cache_session.rs` (`a_long_edit_never_paints_a_freed_texture`, plain and scaled, #508):
  one owner per screen formula texture: a re-entrant insert keeps the artifact already handed out, eviction drops only unshared entries;
  a scaled set at scale 1 still holds its textures;
  the same display key after a rebuild is not served stale;
  over 300 revisions with a legend repeating one text, every painted mesh has a live texture and the formula cache stays bounded;
  proven mutants (plain `insert`, eviction ignoring `strong_count`, no `kept.insert` at scale 1, `build` left out of the key, no eviction, `render` not filling the held set)
- `stokesforge-render/src/free_gesture.rs` (#512):
  the grown page of a box moved or resized past the page: right +40 keeps `page.left` (`a_box_moved_past_the_right_grows_the_page_and_keeps_its_left`;
  witness:
  the hold inside the page put back),
  left lowers `page.left` only (`a_box_moved_past_the_left_lowers_the_page_left_only`),
  back to the start gives the press page (`a_box_moved_back_brings_the_page_back_to_the_press_page`),
  a corner grows both axes (`a_corner_resized_past_the_bottom_right_grows_both_axes`;
  witness: one axis dropped), the figure extent stops it (`the_growth_stops_at_the_figure_extent`;
  witness: limits removed), only past the box's own start (`a_page_only_grows_where_the_box_goes_past_its_own_start`;
  witness: start condition removed), a nudge past the edge (`a_nudge_moves_and_grows_the_page_past_the_edge`;
  witness: nudge held)
- `stokesforge-render/src/grid_gesture.rs` (#512):
  an outer edge pulled outward eats the slack then grows the page (`an_outer_edge_pulled_outward_eats_the_slack_then_grows_the_page`, `a_line_dragged_alone_changes_one_row_and_the_slack_absorbs`;
  witness: the cap at the slack put back);
  the sum of the frames of an axis never passes `MAX_FIGURE_EXTENT` (`the_page_stops_at_the_figure_extent`;
  witness: the sum stop removed)
- `stokesforge-render/src/{framing,pipeline}.rs` (tests), `tests/geometry.rs`, `interact.rs`, `stokesforge-render-egui/tests/{agreement,cache_session}.rs` (#529):
  automatic framing: horizontal edge to edge, vertical 1 % / 5 %, bottom margin on the high bound of an inverted axis, positive bars exactly on 0, X error bars and bar edges in the horizontal extent, log decades, constant series, `±f64::MAX` without a non-finite bound;
  the analysis preview uses the same rule (`fit_range` / `axis_frame`);
  a click on a curve inside the axis strip takes the curve, elsewhere on the strip the axis (A4);
  proven mutants (roles swapped, `0.05` back, bottom and top swapped, old hit order)
- `stokesforge-render/src/{view,interact}.rs` (modules `tests`):
  interaction without egui (#262): framing of a gesture (zoom, pan, log scale, inverted axis, overlaid layers, axis alone, unknown panel), reset, nearest point (curve, out of range, hidden series, layer of the spec);
  proven mutants (pan sign, box filter, linked layer, radius, hidden series);
  geometry of the analysis preview (#261): `PanelTransform::new` (fractional origin, inverted log, zoom, rectangle), initial frame (`fit_range`,
  `axis_frame`),
  `snap_to_curve` (n, edge,
  `ys` too short) and `snap_to_curve_zone` (averaged zone: odd and even n, truncated edge, unsorted x values, #334) and `scale::axis_ticks` (same points as the pipeline, decades, comma, bound without an image);
  proven mutants (rounded origin, `1 - fy`, `> 0` filter in log, half window, `label_count` fixed at 5, forgotten comma, `abs` of the right-click tolerance, `.min(ys.len())`, half window of the zone, zone bounds taken at the extremities);
  snap circle (#334): `snap_radius` (one point = 6 px, half side, asymmetric zone, inverted X axis, cap, non-finite pixel) and the preview bench (the circle grows with N, text = real number of points at the edge);
  proven mutants (`abs`, `max` → `min`, floor, cap, hard-coded radius 6.0, N instead of the real number);
  `stokesforge-analysis-forms/src/analysis_preview.rs` (`zone_tests`): zone drag, right-click on an inverted X axis;
  preview navigation (#270,
  `Bench` bench frame by frame):
  wheel alone has no effect,
  Ctrl + wheel and pinch (data under the pointer kept),
  zoom per axis,
  Shift + wheel = average without zoom,
  Ctrl + drag (frame translated,
  no zone,
  inverted X axis,
  per axis),
  Ctrl + click without a point,
  double-click reframes,
  peaks (click = seed,
  drag = range);
  proven mutants (pan sign, wheel alone, `!command` of the click, axis bounds, drag mode, wheel reading under Shift, inverted factor, double-click);
  `form.rs`: surrounded texts (`toggle_texts`: solid background of the current option, toggle, click on the current one);
  `stokesforge-app-state/tests/analysis.rs`: `tool_choices` (only peaks have the choice)
- `stokesforge-render/tests/geometry.rs` (`an_overlaid_layers_own_axis_takes_its_own_tight_range`, `the_ticks_of_an_overlaid_layers_own_axes_are_its_own`), `stokesforge-render-svg/tests/edge_labels.rs` (#529):
  an overlaid layer's own axis takes its own tight range, never the covered layer's ticks (data 0..1 over a base 4..6: about -0.01..1.05;
  form 529-5 removed the #174 alignment);
  the last number at the edge of a written range stays inside the SVG, no growth when the last tick is not at the edge;
  proven mutants (overlay given the base range: the two geometry tests fail;
  reserve removed: the first SVG test fails;
  reserve always applied: the second fails)
- `stokesforge-render/tests/geometry.rs` (the hidden right axis layer), `figure_layout.rs`, `render-svg/tests/{freeze,layers,mirrors}.rs`, `render-egui/tests/agreement.rs` (#754, #768, #769):
  a hidden right axis layer axis keeps its scale, curves, reference lines, shapes and texts; no band, no title, moved or not; frozen range written; pan and zoom move its scale; the top mirror stays; a right layer whose curve is hidden keeps its objects.
- `stokesforge-render/tests/measurement.rs`:
  the single source of text measurement (invariant 4)
- `stokesforge-render-egui/src/typst_screen.rs` (`two_passes_of_a_label_share_one_environment`, #718):
  two passes of `formula_label` on one context keep one environment (`Arc::ptr_eq`) and one cache entry for one source;
  proven witness (the `Slot::set` of `label_env` removed)
- `stokesforge-render-egui/tests/agreement.rs`:
  screen and export place the same primitives at the same pixels;
  ticks inside / on both sides / cut / minor ticks on the four sides (#344), each different from the default figure;
  proven mutant (`ticks` ignored)
- `stokesforge-render-egui/tests/cursor_lock_guard.rs` (#512):
  no code under `crates/` sends a `CursorGrab` or `CursorPosition` viewport command (`no_code_locks_the_mouse_or_moves_the_cursor`;
  the spelling is obfuscated so the guard does not match itself, witness `the_guard_sees_a_plain_send`);
  a drag keeps the system cursor free, inside the drawing area and past it, and never hides it (`a_drag_never_grabs_nor_moves_the_cursor_nor_hides_it` in `tests/layout_mode.rs`;
  witness: a `CursorGrab` send added to the drag fails it)
- `stokesforge-render-egui/tests/feathering.rs`:
  feathering does not enter the cache key (invariant 6)
- `stokesforge-render-egui/tests/interaction.rs`, a slow-start drag counts from the press point (#758, `press_point`), each with its witness:
  a free text, a shape, an axis title and the legend dragged alone move by the whole pointer travel; the zoom rectangle frames what the same rectangle made in one move frames;
  a width handle pressed near the edge of its reach is still grabbed, for a text and a title (press taken as `pos - drag_delta()`);
  a shape drawn begins at the press point, the first move arriving in the frame of the press (same).
- `stokesforge-render-egui/tests/interaction.rs`, the box of a set of texts and shapes (#731, `src/set_resize.rs`), each with its witness:
  a corner scales objects and gaps, also on a log X axis and a right axis layer (scale about each member);
  Shift on a corner and on a side (Shift not passed on);
  a side alone (both factors applied);
  the fixed edge does not drift under a strong factor (drawn points as anchor);
  a corner moves a text by the pointer travel, the opposite text stays (outline used in `set_map`);
  a flat box has two handles (flat guard removed);
  mirrored then back (computed frame by frame);
  minimum size (removed);
  a text is moved, its width scaled only if it has one (text arm `None`; width always written);
  a rotated text bounds the box and keeps its width across (cos and sin swapped; rotation ignored in `set_box`);
  a corner wins over a nearer side (side comparison removed);
  a slow drag keeps the whole pointer travel (press taken as `pos - drag_delta()`);
  click and double-click on a handle keep set and zoom (guard removed);
  a hidden member is left out (fixture `hidden.visible = true`, no code mutation);
  a handle of the selected shape wins over a text lying on it (the text takes the drag); Ctrl on a handle (#731): one rectangle keeps its centre (Ctrl ignored), Ctrl+Shift its ratio, an arrow end its middle;
  a set keeps every member's own centre (scaled about the set's centre), on a log X and a right axis layer too; a text without width stays; Ctrl released mid-gesture gives the plain result; Ctrl+drag beside a handle or on a member still pans (predicate always true);
  the middle button pans on a handle;
  a whole-box grab fails the tests of the set move
- `stokesforge-render-egui/tests/typst.rs` (`every_text_of_a_figure_keeps_a_live_texture_at_every_scale`, #521, #508 point 1):
  through `ScaledShapes::get` at scales 1, 0.5, 1.37 and 2 (twice), every Typst text of a figure that repeats a legend text, a title and an annotation keeps a live texture, and the number of meshes equals the Typst groups of the SVG in text mode
- `stokesforge-render-egui/tests/{cell_handles,layout_mode}.rs` (#426):
  outside the Page Layout Mode no drag resizes or moves a graph,
  grid or Free (old cell and figure edges,
  layer edges and plot area:
  no event,
  default cursor,
  model and layout unchanged:
  `no_layout_drag_outside_the_mode`),
  while the drags of a free text,
  a shape,
  the title (and its width handle) and the legend still work on a Free graph;
  Shift + click and click selection;
  in the mode, the guides of a drag (`the_guides_of_a_box_drag_show_while_the_pointer_is_down`)
- `stokesforge-render-egui/tests/{interaction,cache_session}.rs`:
  graph gestures replayed frame by frame (#318):
  plain drag has no effect (framing,
  generation,
  cache),
  Ctrl or middle click + drag = pan (background,
  axis alone,
  Zoom and shape tools,
  above a text,
  title or shape),
  Ctrl read at the press,
  Ctrl + click without text or shape,
  feathering cut only during a real gesture;
  proven mutants (pan on plain drag, middle button, object guard, rectangle guard, text and plot guard, feathering)
- `stokesforge-render-egui/{src/handle_follow.rs,tests/layout_mode.rs}` (#512):
  the four L-shaped page corners were removed on purpose (never to be reimplemented): a press where one used to be starts no drag, the hover cursor there is not a resize cursor and no L is drawn (`a_press_at_the_former_page_corner_starts_no_drag`;
  witness: a corner hit test put back);
  moving a graph ignores raw motion (`moving_a_cell_ignores_the_raw_motion`).
  An outer edge or an Alt line pushed past the drawing area grows the page 1:1, the display zooms out, the opposite page edge stays fixed on screen, one `GridFramesEdited` at the release, no cursor grab or warp (`the_right_edge_pushed_past_the_area_grows_the_page_and_zooms_out`,
  `the_left_edge_pushed_past_the_area_keeps_the_right_page_edge_fixed`,
  `an_alt_line_pushed_past_the_area_grows_the_page_and_a_plain_line_does_not`;
  witnesses: zoom-out removed, follow not born for the Alt line);
  outside the area moving back shrinks nothing and back inside the handle follows again (`outside_the_area_moving_back_shrinks_nothing_and_inside_it_follows_again`;
  witness: the old shrink-at-once rule);
  the geometry maximum freezes the display (`the_growth_stops_at_the_geometry_maximum_and_the_display_freezes`;
  witness: maximum not probed);
  leaving the mode mid-drag commits nothing;
  inward is unchanged (`an_outer_edge_pulled_inward_keeps_the_page_size`);
  pure `follow_step` cases in `handle_follow::tests`.
  Free (#512): a box moved past the area grows the page 1:1, the page left stays, zoom-out, one `LayoutEdited` with the moved frame only and the grown page, no cursor grab (`a_box_moved_past_the_area_grows_the_page_and_zooms_out`;
  witnesses: follow not born for a box, hold inside the page put back);
  past the left the right page edge stays fixed (`a_box_moved_past_the_left_keeps_the_right_page_edge_fixed`;
  witness: the live anchor switch `reseat` removed);
  pinned at the edge nothing shrinks and back inside the box follows again (`a_moved_box_pinned_at_the_edge_shrinks_nothing_and_inside_it_follows_again`);
  the maximum freezes the display (`a_moved_box_stops_at_the_geometry_maximum_and_the_display_freezes`;
  witness: maximum not probed);
  leaving the mode commits nothing (`leaving_the_mode_in_the_middle_of_a_growing_box_drag_commits_nothing`);
  a corner grows both axes (`a_corner_pulled_past_the_area_grows_both_axes`);
  an arrow key past the edge grows the page (`a_nudge_past_the_page_grows_the_page`)
- `stokesforge-render-svg/tests/emf.rs`, `src/emf.rs` (tests), `stokesforge-ole/tests/link.rs` (`preview.emf`), `stokesforge-ole/examples/emf_play.rs` with `stokesforge-render-svg/examples/emf_figures.rs` (#579, lot L2):
  the enhanced metafile of a figure:
  frame exactly 240 x 150 pt = 8467 x 5292 (0.01 mm),
  device fields consistent with the unit,
  coordinates 35 per point and within 16 bits for a large figure,
  Y down,
  fill rule and colour (COLORREF),
  geometric pens (width,
  caps,
  joins,
  dashes),
  flattened transforms,
  quadratics raised to cubics,
  clips inside a saved state,
  no object deleted inside a saved state,
  handles reused over hundreds of colours,
  shared cell edges,
  blending with white and transparent fills,
  gradients,
  patterns,
  masks,
  images as a DIB,
  text as outlines,
  size bound,
  header counts and EOF,
  real figures walked to the end.
  `preview.emf` of an update: given, absent, not an EMF ignored, oversized refused, bound accepted, link refused.
  Wine: `emf_play.exe` plays each EMF into a DIB section and compares it with the PNG (mean difference 0.4 to 3.7 of 255, ink within 1 point, five figures plus the realistic one).
  Proven mutants: frame not exact, Y flipped, deletion inside a clip, clip not selected, bound dropped on `preview.emf`
- `stokesforge-render-svg/tests/freeze.rs`,
  `stokesforge-app-state/tests/frozen_ranges.rs`,
  `stokesforge-script/tests/{graphs,set_graph}.rs`,
  `stokesforge-app/src/app/plot_settings.rs`,
  `stokesforge-analysis-forms/src/analysis_preview.rs` and `stokesforge-graph-properties/src/plot_settings.rs` (tests) (#529):
  frozen automatic ranges: `freeze_auto_ranges` writes the drawn ranges (overlay with its own top X freezes its own tight range, #529 form 529-5), an axis with no data stays Auto, an inverted axis keeps its direction;
  a new graph (Plot, Add Layer, Y2 added by an add, `pyst.plot`) carries the ranges with the user's margins in the same history step and never moves with the preferences;
  `x_auto_range=True` and the Auto button of the Axes page compute once, an unchanged result adds no entry;
  the analysis preview frames with the user's margins
- `stokesforge-render-svg/tests/mirrors.rs`:
  "Advanced" settings of the tick marks (#344): major tick mark at 10 against 5 by default, minor Auto = half of the effective major, color of the tick marks only (line and numbers keep theirs), thickness, lengths NaN / negative / 1e30 and thicknesses 0 / NaN / 1e9 bounded without panic;
  proven mutants (`custom_ticks` without the thickness, half fixed at 3, color ignored, thickness ignored, length not read);
  mirror axes (#176) and ticks (#344) seen in the export: bare line (line kept, no ticks, no numbers), inside / both sides (outer half = Plotters tick), numbers unchanged without ticks, neighbor left at default;
  default figure identical to the byte;
  proven mutants (`ticks` ignored, sign of the direction, asymmetric `Both`, length, gap of the numbers)
- `stokesforge-render-svg/tests/no_ui_dependency.rs`:
  the export sees neither `egui`, nor `eframe`, nor `winit` — so it can be tested without a graphics server
- `stokesforge-script/tests/analysis.rs` § combination (#644):
  four tests through the real runner.
  Exact mix recovers w1=2, w2=3 with errors, R² and linked columns (witness: references not passed to `compute`);
  fit-only by default;
  `non_negative` holds a negative weight at 0 with no error (witness: flag ignored);
  0/9/duplicate/analysed references raise InvalidValueError and write nothing
- `stokesforge-script/tests/frozen_api.rs` (#331, test interpreter):
  guard of the **frozen V1 API** of `pyst`: **reads** the `pyst-api` blocks of `docs/python-and-scripting.md` (no copy) and compares them with the built module — names and kind of `pyst` / `pyst.analysis`,
  `inspect.signature` of each function (clear refusal if one fails, otherwise the test would pass vacuously),
  `Handle` without a public attribute, docstrings, option keys (`plot`,
  `set_graph`,
  `set_column_meta`, read in the unknown-key message), keys of the returned dictionaries (`info`,
  `series`,
  `series_groups`, analysis results,
  `readiness`) and enumerated values.
  It replaces `la_surface_expose_vingt_huit_appels_et_quatre_erreurs`.
  Witnesses by mutation: call added, parameter renamed, default changed, dict key added, getter on `Handle`, option key added, line removed from the doc.
  The test `the_api_version_of_the_module_is_the_constant` checks `pyst.__api_version__` against `PYST_API_VERSION` (#356).
  Limit: an additional value *accepted as input* (not listed) is seen only if it is also returned;
  the stubs are real Python (#639), so the defaults are compared as written
- `stokesforge-script/tests/script_files.rs`, `stokesforge-cli/tests/run.rs` (#552, test interpreter, one exclusive lock; the script runner moves `sys.path`):
  `ScriptEngine::run_file`: sibling module and package import;
  the environment (`sys.path`, `argv`, `__main__`, bytecode flag) is restored after success, error and Stop (witness: restore on success only);
  an edited helper, a new sibling and a namespace package are read again (witnesses: no purge, purge by `__file__` only);
  numpy and json keep their identity when the folder is above the interpreter's prefix (witness: no prefix exclusion);
  no `__pycache__`, BOM + CRLF, latin-1 cookie and `from __future__` accepted, null byte is a script error (witness: run as text);
  tracebacks name both files, `__file__`, `argv`, `__main__` (witness: `<string>` filename);
  `exit()`/`exit(0)` commit, `exit(2)`/`exit("msg")` roll back, for files and console text (witness: SystemExit as any error);
  Stop in a helper leaves it importable;
  a file run is its own run for #312 (witness: shared table), fresh namespaces both ways, one undo step;
  unreadable file is `ScriptError::ReadFile`;
  CLI: a sibling module imports whatever the working directory.
  A folder with accents is importable (runner in UTF-8 mode, `-X utf8`)
- `stokesforge-shared-pieces/src/{result_table,theme_picker}.rs` unit tests (#717):
  the two entries of egui memory of the shared pieces, kept through `stokesforge-ui-memory`: the title row of a table is as wide as its grid after two passes (witness: the title row reads the width under another suffix);
  a grid width that changes by less than 0.5 is neither stored nor repainted, a bigger one is both (witness: the `> 0.5` test removed;
  a repaint at every call too);
  a theme group never clicked is open (witness: `unwrap_or(false)`);
  a folded group is folded in a picker with another `salt` (witness: the slot keyed with `salt`)
- `stokesforge-shared-pieces/tests/dependencies.rs`,
  `stokesforge-graph-properties/tests/dependencies.rs` (#670),
  `stokesforge-analysis-forms/tests/dependencies.rs` (#672),
  `stokesforge-import-wizard/tests/dependencies.rs` (#671),
  `stokesforge-grid/tests/dependencies.rs` (#700: no `arboard`, no `eframe`, no other panel; the shared pieces' list gains `stokesforge-analysis`):
  dependency allow-lists of the UI crates above the kit (egui, never eframe or winit;
  Graph Properties adds the shared pieces and `stokesforge-session` for `Revision`;
  each of them names `stokesforge-ui-memory` for its own state (#702, #714, #715);
  the Analysis body adds the shared pieces and `stokesforge-analysis`, no session;
  the Import wizard adds `stokesforge-import`, no session): every addition to `Cargo.toml` is added to the list on purpose (witness: remove one entry), through `stokesforge-arch-guard`
- `stokesforge-ui-memory/src` (tests, #702):
  the typed door to egui memory, without a context where it can (`rules.rs`, pure) and with one: `Slot` set/get/remove, two keys with the same value type and the same `Id` never meet;
  a `Mailbox` value within N passes is read, then expired and gone (`peek`), `take` consumes;
  a `PassLocal` is empty in the next pass;
  the caller's closures run outside the lock (they may use the context).
  `DragPayload` (#728): a drag is seen only under its own type, and `take` or `cancel` of another type leaves it (witness: `take` written with egui's `take_payload`).
  Proven mutants: the value stored under its own type instead of the key's, `<=` turned into `<` in `is_live`, `take` that keeps the value, a pass-local value that survives the pass, a closure run under the lock;
  cross-viewport: a mailbox value ages by its poster viewport's counter, a pass-local is current only for the viewport and pass that stamped it;
  a nested write of the same key and `Id` inside an `update` closure trips a `debug_assert!`.
  Limits knowingly accepted: wiping or listing `Memory::data` as a whole (`m.data = …`, `temp_keys`, `count`) is not fenced;
  key privacy is checked by text (a key through a re-export of `Key` or a macro escapes `no_memory_key_type_is_bare_pub`;
  `private_interfaces` is a warning by default, an error only in the clippy `-D warnings` gate);
  two exception mechanisms coexist (the named functions of the crate for egui's own types, `ITEM_MEMORY_ALLOWS` for leftovers): after #719 only the named functions should remain
- `stokesforge-widgets/src/color_picker.rs` (tests):
  "Square | Wheel" as tabs (#170, point 7): `square_and_wheel_are_underlined_tabs` (accent stroke under the active tab and not under the other, no `selection.bg_fill` background behind a label, click on Wheel changes the view and keeps the shape (`ShapeKey`));
  the fallback test (`the_picker_is_folded_by_default_and_unfolds_on_demand`) still reads "Square" as collapsed text;
  proven mutant: `selectable_value` restored
- `stokesforge-widgets/src/field_state.rs` (tests):
  field state (#219): pure decision of the cycle (`decide`), red/orange frame and bubble read in the painted shapes, old value given back on exit, orange cleared after 2 s, witness "valid input → no frame";
  proven mutants (color, field kept open, deadline, exit without change, bubble)
- `stokesforge-widgets/src/font_list.rs` (module `tests`) and the shell, #707:
  `a_pick_with_an_editor_returns_its_request_on_that_pass_only` and `an_escape_with_an_editor_returns_its_request_on_that_pass_only` (mutant: the request returned on every pass fails),
  `a_pick_without_an_editor_returns_nothing_and_the_field_keeps_the_focus` (mutant: branches swapped fails),
  `a_click_elsewhere_or_tab_with_an_editor_returns_no_request` (mutant: `return_to` returned on `Exit::Leave` too fails);
  in the shell, `the_request_of_a_pick_is_readable_in_the_pass_of_the_pick` (`app/format.rs`, mutant: post one pass late fails) and `a_return_focus_request_lives_four_passes` (`toolbar.rs`, mutant: window of 2 passes fails)
- `stokesforge-widgets/src/inplace_edit.rs` (`a_deferred_end_ends_the_field_on_its_opening_frame`), `stokesforge-app/src/app/workbook_grid_tests.rs`, `stokesforge-app-state/tests/shell.rs`:
  an end of entry typed in the same batch as the keystroke that opens a grid field is kept in the grid's edit (`CellEdit::deferred_end`,
  `HeaderEdit::deferred_end`), taken by the grid at the paint and passed to `finish` as a parameter (#708): Enter and Tab on a cell, Enter and Tab on a header field, no theft by a field opened before the paint (#440), a new edit starts with none;
  witnesses: the cell or header branch of `start_grid_typing` writes nothing, the header painter passes `None`, `begin_header_edit` / `begin_edit` carry the value over, `finish` ignores its parameter
- `stokesforge-widgets/src/inplace_edit.rs`, `stokesforge-app/src/app/workbook_grid_tests.rs`, `stokesforge-app-state/tests/formula_gestures.rs`, #711:
  the text length and the hold of an in-place field, and the rewrite notice, pass through signatures:
  `a_field_at_a_rect_selects_all_its_text_on_opening` (mutant: length 0),
  `a_field_at_a_rect_is_centred_on_it` (mutant: `ui.add` for `ui.put`), `a_field_at_a_rect_reads_enter_tab_and_escape` (mutant: no `.event_filter(KEYS)`),
  `a_held_end_does_not_reopen_the_field` and `escape_ends_a_held_field` (mutants: `hold = false`; stamp kept on `Cancel`),
  `a_value_typed_in_a_detached_cell_stays_open_while_a_dialog_is_open` and `a_name_typed_in_a_detached_header_stays_open_while_a_dialog_is_open` (mutant: `false` for `hold` at either grid site),
  `the_rewrite_notice_ends_at_its_deadline`, `…_belongs_to_the_holder_that_took_it`, `…_goes_with_its_formula` (mutants: no deadline test; no holder comparison; no `formula_rewrite_holds` check)
- `stokesforge-widgets/src/list_row.rs`, `stokesforge-app/src/app/{object_manager_ui,import_wizard}.rs` (tests): the content of a row is clear of the accent strip (#760):
  `the_first_widget_of_a_composed_row_is_clear_of_the_accent_strip` (witness: no padding), `selection_does_not_move_the_widgets_of_a_composed_row` (padding when selected only),
  `a_tree_row_does_not_grow_when_selected` (height and wrap by the current weight), `every_selected_row_is_clear_of_the_accent_strip` (every kind of selected row of the Object Manager;
  every checkbox at the same distance from the strip; witness: a row back to a bare `horizontal`, a label padded twice, a header's checkbox at a smaller height), `the_tree_starts_with_the_graph_title_level_with_the_layers` (the title painted without `indent`),
  `a_template_row_is_a_list_row` (the old label without the row of the kit)
- `stokesforge-widgets/src/number_field.rs` (tests):
  "number" building block (#220):
  reading (refusal,
  bounds,
  integers),
  step and large steps,
  value list on the keyboard (Alt+↓,
  Enter,
  Esc),
  click = all selected,
  wheel on hover without a focus that follows the list (`step_preset`:
  off the list,
  extremities),
  field without a list = scrolling window,
  full arrow in the frame (`list_frame`:
  distinct theme backgrounds),
  consistency of the quantity table;
  in `plot_settings`: input validated on Enter, wheel notches = one history entry, Esc gives back the value then cancels the dialog
- `stokesforge-widgets/src/slider_field.rs`, `app/extension_panel.rs` (tests, #617):
  `a_drag_over_n_frames_gives_n_previews_and_one_commit` (witness: a release at every change),
  `escape_during_a_drag_cancels_it_and_its_release_writes_nothing` (witness: the Escape not read),
  `a_typed_value_is_one_set_value`,
  `the_arrows_commit_once_when_the_focus_leaves` (witness: no commit at the loss of focus);
  `the_band_and_the_free_window_paint_the_same_content` (witness: a second drawing in the band), `a_release_in_a_detached_graph_is_applied_in_its_own_pass_and_wakes_the_root` (witness: the band's actions pushed into a list nobody reads);
  `stokesforge-render-egui/tests/data_preview.rs` (the preview tree is drawn, a new generation rebuilds the figure, the same one does not;
  witness: the generation not counted)
- `stokesforge-widgets/src/text_in_view.rs` (module `tests`), `field_state.rs`, `inplace_edit.rs`, `stokesforge-analysis-forms/src/analysis_forms.rs` (#681):
  a text edit in a scrolling page follows its caret with the smallest scroll, without animation: field below / above the view ends on the bottom / top edge, visible field untouched, four fast keys do not overshoot, an arrow key brings it back, an empty clip never scrolls;
  one test per building block (`edit_text`, `inplace_edit::show`, the analysis number field) through `ui-testkit::typed_below_the_view`;
  guard `every_text_edit_goes_through_the_in_view_helper` and its witness `the_in_view_guard_sees_a_bare_text_edit` (`tests/guards.rs`;
  every production `TextEdit` is an argument of the helper or carries `// CARET-IN-VIEW(#681): <why>`);
  proven mutants (no `scroll_to_rect`, centre align, animation kept, only on `changed()`, no clip check, no hold-back of the second frame, helper bypassed in each block)
- `stokesforge-widgets/src/theme.rs` (module `tests`):
  `a_page_scroll_area_adds_an_end_margin` (#347: content = block + `SPACE_SECTION`, mutant: margin 0 fails);
  the guard `no_raw_scroll_area_without_justification` and its witness `the_scroll_area_guard_sees_a_bare_area` live in `tests/guards.rs` (mutant: `plot_settings.rs` back to a raw area fails);
  all bold through `theme::bold` (guard `no_egui_strong_outside_the_theme`, #169, in `stokesforge-app/tests/guards.rs`);
  `bold` really widens the text with the embedded fonts;
  four text levels (#170, #392): `each_text_level_sets_weight_and_size` (section title bold at normal size, table header bold at small size, secondary dimmed at 11 pt, slightly smaller than body, dimmed text muted at normal size and not bold) and `section_title_paints_the_section_heading_level`;
  proven mutants (`.small()` removed from the header, secondary back to `.small()`, bold removed from the title, `.small()` added to or `.weak()` removed from `dimmed_text`)

### The witness, without which an equality test proves nothing

This is the most important method in the repository, and it applies beyond
rendering.

A test that compares two paths can pass because both are right —
or because **both are wrong in the same way**. So `tests/measurement.rs` and
`tests/agreement.rs` each carry cases that must be **different**:

- the same figure plotted with the **bare** `SVGBackend`, the one that falls
  back on the UTF-8 byte heuristic, must be placed **elsewhere**;
- for each added feature, a variant of the graph that changes it must
  produce a **different** figure.

Without them, a wrapper that delegated `estimate_text_size` by mistake
would pass as correct. If you touch these tests, read their witnesses
first.

## The robustness bench

`stokesforge-robustness` contains **no production code**. It depends on the
whole workspace and carries two things:

- **25 batteries** (`tests/b1…b25`) that test the foundation at its limits:
  extreme numeric values (`b1`), persistence (`b2`), malformed then
  semantically hostile `.stf` files (`b3`), identifier allocator
  (`b4`), macros (`b5`), concurrency between clients (`b6`), Rust ↔ Python
  boundary (`b7`), properties drawn at random by proptest (`b8`), script
  under constraint (`b9`), version counter (`b10`), scope of name
  uniqueness (`b11`), commands accepted without effect (`b12`), bounds of a
  `PlotSpec` coming from disk (`b13`), sweep rechecking three invariants after
  each step of a randomly drawn sequence (`b14`), cell ↔ text translation
  (`b15`), series with columns of unequal lengths (`b16`), cost of operations
  as the project grows (`b17`), what remains possible while a macro is
  open (`b18`), file written by a newer version (`b19`), two
  writers on the same file (`b20`), cost and identity on the write
  path (`b21`), targeted recalculation of formulas against full recalculation
  (`b22`, see "Targeted recalculation (#193) — and what to test when relying on it" below),
  then the same oracle for structural gestures (renames, moves, removals,
  pastes, transposes, column type changes) plus an independent re-evaluation
  of every formula from a saved and reloaded copy (`b23`, #412), then every
  analysis operation on hostile series (`b24`, #522: `NaN`, infinities, `1e300`,
  subnormals, X offset by `1e6`, duplicate or unsorted X, zero to two points;
  `run` never panics, and a ready and valid operation is not refused as an
  invalid parameter on clean data; the linear combination is drawn there too, #644). The deterministic table of what each
  operation does on huge and tiny X and Y is not here: it lives next to the
  code, in `stokesforge-analysis/tests/extreme_values.rs` (#592), then the two
  sides of the file contract of the « edit this object » mode against each
  other (`b25`, #579: the caller `stokesforge_ole::link::Link` and the
  application `object_files::FileLink` with a real `AppState`, one process and
  one folder: update, `ok` saves, `failed` does not, `wait` past the delay,
  `finish` then exit, `finish` refused, `gone`; the envelope that comes back
  decodes to the edited project with its graph marked, and the application's EMF
  is accepted by the caller. Proven mutants: file name changed on one side,
  EMF not sent, `wait` not renewing the delay);
- **two out-of-process probes**, `alloc_probe` and `stack_probe`, because the
  cases they test end with an `abort()` that nothing catches:
  a Rust allocation failure is not a catchable panic, and a stack
  overflow is not either (the runtime writes `has overflowed its stack` and
  calls `abort()` — neither `catch_unwind` nor `join` gives control back, and the
  test binary would die with it).

`stack_probe` uses a 2 MiB stack by default: the size an
`std::thread` gets when nobody sets it, that is, that of the actor thread.

### Two natures of test, and how to tell them apart

**The guards** pass and must keep passing: they go into
`cargo test --workspace` like the others.

**The reproductions** fail deliberately, and are marked `#[ignore]` so
that the pipeline keeps its value as a signal — a permanently red CI says
nothing anymore. A reproduction that starts to **pass** is the expected signal: the
fix is good, and it is time to remove its `#[ignore]` so that the
guard takes over.

The correction campaign that came from the reports of 2026-09-11 is closed: no
`#[ignore]` remains in `stokesforge-robustness`. The last one, in `b9`
(`b9_race_between_script_and_interface_on_the_length`), came from two defects of the
test: the script did not catch `ConcurrentWriteError` (the contract refuses
the write of a column changed since the read), and the "interface" ignored
that the actor refuses its commands while the script's macro is open
(`ForeignMacro`), hence a drift of 999 rows on Linux CI. The oracle now counts
what the interface really succeeded in doing (#333, "zero red" criterion).

Measure rather than time: `b17` and `b21` count **allocated bytes**,
not milliseconds, so that the assertion says "this cost must not
grow with X" and stays true on any machine.
Accepted exception (#316): `b17_loading_a_folder_with_many_children_is_not_quadratic`
bounds a time (10 s, very wide) because a quadratic CPU cost allocates nothing.
The refusals of `MAX_COLUMN_ROWS` on reading are tested with `check_rows` and tiny
limits (`convert.rs`), never with 10^8 rows.

### Slow tests (#412)

A test that takes more than a couple of seconds in debug lives in a `mod slow`
of its file, so that its path starts with `slow::`: `cargo test -- --skip slow::`
leaves them out, `cargo test slow::` runs only them. This prefix is THE marker
(no other name, no `#[ignore]`: a slow test still runs in CI); it prepares a
fast/slow split of the CI jobs. Today: the two long-recalculation gestures of
`stokesforge-app-state/tests/formula_gestures.rs` (80 000 rows x 150 formula
columns, a 2.5 s recalculation, i.e. 12 times `RECALC_WAIT`; they assert that
the recalculation is still running, which is their precondition).

## Targeted recalculation (#193) — and what to test when relying on it

Since #193, the actor rewrites a formula column only if a piece of data of its
calculation has changed (`stokesforge-session/src/recalc.rs`, [`session.md`](session.md)).
This kind of optimization has only one failure mode, and it is
**silent**: one piece of data forgotten in the fingerprint, and the displayed value
stays wrong without any error. The tests below are made for that
case, and everything that reuses the mechanism must rely on them (recomputed
analyses #184, references between sheets #186,
new formula functions). A **row-wise** function (`sqrt`, `round`, `if`, #401)
adds no input to the fingerprint: it reads only the columns it names, which are
already in it (`referenced_columns` walks every node; `b22` draws such
formulas). A function that reads something else (another sheet, the row
number) does. A whole-column function (#402) reads the columns it names **and**
the X paired with them (`at`, `integral`, range forms): that X is in the
fingerprint (identifier and version) and in the dependency order; the
named cases are in `recalc_targeted.rs` (`moving_the_paired_x_recalculates_at`,
`a_role_change_pairing_another_x_recalculates_at`,
`editing_the_unnamed_x_recalculates_at`,
`an_x_computed_by_a_formula_is_recalculated_first`,
`an_x_reading_a_column_it_is_the_x_of_is_a_cycle`,
`an_unrelated_command_rewrites_no_column_function`) and `b22` draws the column
functions with a `SetRole` step. A formula that reads **another sheet or
workbook** (#403) adds the remote column, its paired X and their membership in
the sheet they must be in: named cases in `recalc_targeted.rs`
(`editing_the_remote_column_recalculates_the_reader`,
`a_role_change_in_the_remote_sheet_recalculates_the_reader`,
`deleting_the_remote_sheet_gives_ref_then_undo_restores_the_values`,
`moving_the_remote_column_to_a_third_sheet_gives_ref`,
`a_chain_across_sheets_is_calculated_in_one_pass`,
`a_loop_across_sheets_stays_not_calculated_and_stable`,
`the_result_keeps_the_length_of_its_own_sheet`; row by row, #556:
`a_row_wise_remote_sets_the_length_of_the_result`,
`a_remote_read_by_a_column_function_keeps_the_own_length`,
`a_row_wise_remote_follows_the_other_sheet`,
`a_row_wise_remote_gives_ref_when_the_sheet_goes_and_back_on_undo`,
`a_row_wise_chain_across_sheets_and_a_row_wise_loop`), `analysis.rs` (a loop
through a calculation and a remote formula, column function and row by row; a
calculation fed by a row-wise remote formula follows or is marked out of date), the `stokesforge-core/src/sheet_refs.rs`
tests (syntax, quotes, lookup, names, loops) and `b22`, which draws remote
formulas, and saves and reloads them through the `.stf` side field.

### What holds it today

| Test | What it holds |
|---|---|
| `stokesforge-robustness/tests/b22_targeted_recalc.rs` | **the oracle**: two twin sessions, one targeted, the other in full recalculation (`FormulaRecalc::Full`, the code from before #193), receive the same randomly drawn steps (transposes and their refresh included, #412; since #439 the fixture holds a sheet with a **formula Y column that has an x'**, and a sheet holding one can be transposed); same answers required after each step and the trees **compared exactly, transposed links and column versions included** (the twins number alike since #439), plus their undo histories. Plus, at each step: the version ↔ content doctrine **in the actor** (recalculation writes, macros, reloads included), and the "targeted" witness — an unrelated command evaluates no formula column (`Snapshot::formula_evaluations`, #439: a pass that finds the same content keeps the version, so the version no longer shows an evaluation) and changes the version of no column, while the full twin evaluates every formula column (the witness of the counter, with a coverage count). Since #433 the formula step stores what `Tree::formula_keeping` reads (nothing is refused), a step keeps `A+<next letter>` (`SetPending`), and after **every** step, undo and redo included, `Tree::pending_bindings` must be empty (the fixed point of the binder, invariant 11), with a coverage count of bindings. The named case `b22_an_abort_over_a_retyped_formula_column_leaves_nothing_for_the_next_pass` (#448) plays the minimal sequence the fixed draw never reaches, so property 3 judges the step after an abort over a retyped formula column. Since #463 the draw also toggles the box of a linked sheet (`ToggleAuto`), edits a Y column of a source (`EditSource`) and types in a linked column (`TypeInRow`): the twins must agree while sheets follow their source, with a coverage count of follows (`>= 20`). A final coverage check requires formulas that are computed, not computed and spared, and **at least twenty passes per kind of step**: a gesture that is always refused would prove nothing. `spared` is counted from the evaluation counter (formula columns present minus those the pass evaluated). The draw is replayable identically: no target is chosen in the order of `Tree::iter` (hash table with a random seed) |
| `stokesforge-session/tests/recalc_targeted.rs` | one named case per component of the fingerprint (stored formula, sheet membership and version of the sources, length of the result, own version, outcome), the gestures that make them change (move within the sheet or to another, deletion then undo, cycle created elsewhere, deletion of cells in a formula column, aborted macro, a macro or plain undo/redo replayed over a derived column that a pass retyped or resized (#448, in both modes), duplicated sheet…), stability of a chain and of a cycle, forgetting of the memo by `Load` and `NewProject` on a coincidence of identifiers and versions that is **manufactured and checked**. Each "not rewritten" assertion is proved by the count of formula columns evaluated (`Snapshot::formula_evaluations`, #439: 0 for an unrelated command in targeted mode, more in full mode as the witness) and keeps its version assertion; #439 adds the cases of the pass keeping or restoring a number (`a_formula_column_…`, formula recomputed to the same numbers, zero to negative zero) |
| `stokesforge-session/src/lib.rs` (`tests`), `src/recalc.rs` (`tests`) | interruptible recalculation (#239): Stop cancels the command and allows redo (stop set in advance on the next recalculation, hence deterministic), Stop after a command **without effect** undoes nothing (`History::execute_recorded`), the death of the actor (a revert that fails over an ordinary column retyped by `Request::EditForTest`: the revision advances and the pass runs, #448; panic simulated by `Request::PanicForTest`, or in the middle of a recalculation) frees the gauge and makes `actor_alive` false (#310), late Stop without effect on the next one, stop between two columns then next pass that finishes without rewriting what is already written. `stokesforge-app-state/tests/shell.rs` (`heavy`): the same gesture seen from the interface on a heavy project, with its witness without Stop, and the question "save?" asked at close during the recalculation |
| Axis direction and axis settings (#344) | `AxisSpec::orient`: table (auto or explicit × inverted × order of the bounds, bounds missing or not finite, idempotence) in `stokesforge-plot/src/axis.rs`; identical rendering before and after `orient` (`an_oriented_axis_is_drawn_like_the_original_axis`, `stokesforge-render/tests/geometry.rs`); opening a file with `inverted` and bounds (-1, 10): bounds (10, -1), `inverted` true, empty history, file untouched (`load_swaps_the_bounds_of_an_inverted_axis_without_history`, `stokesforge-session/tests/session.rs`); `pyst.set_graph` (`set_graph_orients_the_axes_from_the_order_of_the_bounds`, `stokesforge-script/tests/set_graph.rs`); axes page (`stokesforge-app/src/app/plot_settings.rs`, module `tests`): no more "Inverted axis" / "Auto range" / "Closed frame" boxes, "Advanced" block closed then opened on click (title or arrow), input of a bound under Auto = two bounds fixed in **one** history entry, From > To inverts the axis, Auto button = data while keeping the direction, From shows the high bound of an inverted axis; proven mutants (`orient` without swapping the bounds, `load_project` without `orient_graphs`, input that does not fix, Auto button that loses the direction, click on the arrow of "Advanced" counted twice) |
| `stokesforge-session/tests/analysis.rs` (`on_load_no_calculation_is_rerun_and_the_fingerprint_says_whether_it_is_stale`, `trust_on_load_applies_only_to_the_load`) | A1 (#316): on opening no calculation (automatic or manual) is rerun, in both modes (`Full` as well as `Targeted`, otherwise the oracle diverges); input modified outside the application (file bytes) → `Manual` and file values kept, then `recalculate` makes them right; intact file → up to date; the `trust_loaded` flag is single-use (a calculation without a memo after `AddCalculation` is still recalculated). Mutants: flag removed, fingerprint comparison always true, always false Also #448: undoing a deletion, or aborting a macro, over an output column the recalculation shortened, in both modes (`undoing_a_deletion_over_an_output_the_rerun_shortened`, `aborting_a_macro_over_an_automatic_output_the_pass_shortened`), the "Out of date" mark of a manual calculation kept across a further undo and cleared by Recalculate, and the box ON staying up to date (`undoing_over_an_automatic_output_the_pass_shortened_stays_up_to_date`); `stokesforge-commands/tests/calculations.rs` (`a_misfit_marks_only_a_manual_calculation_and_keeps_a_failure`) holds the rule at History level. |
| `stokesforge-session/tests/formula.rs` | the behavior of formulas itself (before #193, unchanged) |
| `stokesforge-robustness/tests/b23_formula_structure_oracle.rs` | the `b22` oracle for the gestures `b22` does not draw (renames, moves, removals, object pastes, transposed sheets, column type changes), plus an independent re-evaluation of every formula in a fresh `Full` session after save and load. Since #439 a sheet with a formula Y column that has an x' can be transposed, the trees are compared exactly (links and versions included) with the histories, and coverage counts require a reload over an up-to-date link over a formula column and a Transpose / RecalculateTranspose over it that stores no entry (`cases >= 64`). Since #433 it types formulas through `Tree::formula_keeping`, draws `SetPending`, `AddColumn` and `MoveColumn`, and asserts the fixed point of the binder (`pending_bindings` empty) after every step, reload included, with a coverage count of bindings. Since #493 sheets with no x' at all (index mode) can be transposed too (listed after the others, 96 cases by default so the binder count keeps its floor). Since #463 it draws `ToggleAuto`, `EditSource` and `TypeInRow` too, and counts the follows of checked sheets (`>= 20`) and the typed values that stop one (`cases >= 64`) |
| `stokesforge-core/tests/formula_evaluation.rs` | the evaluator against a reference evaluator (operators, functions, literals, numeric precision; seeded proptests); `logx` of exact powers and of values close to one (#429); number literals out of the `f64` range refused at entry (`1e400`, `1e-400`, a 400-digit integer) while subnormals, written zeros and `f64::MAX` pass and a stored formula holding `1e400` still compiles (witnesses: no check, subnormals or every zero refused, check moved into `tokenize_text`); the shared check `number_format::check_range` (unit tests; witnesses: comma not normalised, `abs() < MIN_POSITIVE`, mantissa = whole text, every zero refused, digit guard removed so `inf`/`nan` are refused); a data cell typed by hand refuses the same numbers (`stokesforge-app-state/tests/shell.rs`, `cell_edit_refusal`: Numeric, Mixed and Date/Time cells, a stored text `1e400` reopened passes, a pasted text block holding such a number is refused as a whole (`external_paste_range_error`: Numeric and Mixed, a last cell of a second column, the entry row, `inf`/`0e400`/subnormals accepted, a date in a Date/Time column accepted, an internal copy of a stored text `1e400` still pastes; witnesses: no scan, scan limited to Numeric, scan of the first column only, own range check instead of `check_range`), no row added from the last row or the entry row; witnesses: no check in `commit_cell`, check limited to Numeric, comparison with the displayed text dropped, check moved into `ValueBlock::from_texts`) and `grid.rs` pins the tint, the open cell and the unchanged entry row; `stokesforge-app-state/tests/formula_gestures.rs` pins the sentence and the open field |
| `stokesforge-core/tests/formula_column_functions.rs` | `at`, `max`, `min`, `mean`, `sum`, `std`, `integral` and their range forms; NIST StRD certified values (`tests/data/nist-strd/`, US government work, public domain, unmodified); a `bench:` of per-row bounds; infinite bounds read "to the end" and `integral` over equal finite bounds is 0, on literal and column bounds (#433) |
| `stokesforge-analysis/tests/erf_boost.rs` | `erf` and `erfc` (`libm`, #429) against every row of the Boost.Math tables `erf_data.ipp`, `erf_small_data.ipp`, `erf_large_data.ipp` (`tests/data/boost-erf/`, tag `boost-1.87.0`, Boost Software License 1.0, unmodified, licence file and README next to them), parsed from the C++ text; ordered-bits ulp distance, subnormals included, at most 2 ulps (observed worst: `erf` 1, `erfc` 2). Witnesses: the former series (`erfc = 1 - erf` below 2.5, Maclaurin `erf`) fails it with up to 97 976 ulps |
| `stokesforge-session/tests/formula_structure.rs` | formulas across structural gestures (copy, paste, transpose, type change, removal, move, rename, cycles, row edits, reloads), in `Targeted` and `Full`; the one-row floor of a formula that names no column of its sheet, and the same-sheet copy of a lone formula column (#433) |
| `stokesforge-app-state/tests/formula_gestures.rs` | formula gestures seen from the application state (full-column paste, header paste, undo, long recalculation) |
| `stokesforge-session/tests/formula_witness.rs` | golden test (#412): the V1 `.stf` witness (`stokesforge-persistence/tests/witnesses/v1/project.stf`, sheet `Formules`: one formula column per family) is loaded, recalculated in `Targeted` and `Full`, and its **literal** formula texts and **literal** values (computed by hand, compared with `==`) are checked. Witnesses: a renamed function in `functions.rs`, a changed text in `witness_project()` (regenerated), a left-associative `^` each fail it. `at` on a grid point (#427) is pinned in `formula_column_functions.rs`. `round` ties (#428) are pinned in `formula_evaluation.rs` and against Python's `decimal`. `logx` of powers, `erf` and `mean` of 0.1s (#429) are pinned in `formula_evaluation.rs`, `erf_boost.rs` and `formula_column_functions.rs` |
| `stokesforge-commands/tests/undo_random.rs` | the undo/redo round trip also draws `SetFormula` and `RemoveFormula` steps (`SetColumnMeta`); a coverage count requires formulas to be really set. Witness: skipping `set_column_meta` in the undo arm of `DataDelta::ColumnMeta` when the meta before had no formula |
| `stokesforge-persistence/tests/formula_roundtrip.rs` | `.stf` round trip of column formulas, local and remote |
| `stokesforge-script/tests/formulas.rs` | column formulas through `pyst` (test interpreter, run by `scripts/python-test.sh`); `round` against Python's `decimal` (`Decimal(repr(x))` quantized half up, exact equality, #428); differential check of the numeric functions against Python's `math` and `statistics`, one ULP tolerance per function (4 ulps for the transcendental ones, exact for `sqrt`, `floor`, `ceil`, `sign`, `mod`); `erf`/`erfc` relative error and `sum`/`mean`/`std` at 2 ulps are held by `erf_erfc_and_the_aggregates_meet_their_target_tolerance` (#429). Witness: `atan` multiplied by `1 + 8 epsilon` fails it |
| `stokesforge-core/src/sheet_refs.rs` (`tests`), `stokesforge-app-state/tests/formula_sheets.rs`, `stokesforge-persistence/tests/remote_formula.rs` | formulas that read other sheets (#403, batch 1): reading `Sheet3!B` / `[Book2]Sheet5!B`, case, quotes, workbook lookup (own folder, then project, path when ambiguous), the accepted row-wise forms (#556) and the refusals (remote X, workbook without sheet), sibling names that differ only by case, loops (local, remote, through a paired X) refused at typing and framed when a file holds one; a remote formula saved and reloaded keeps its sheet (`formula_remote`, batch 2), forged files (sheet id beyond the bound refused, missing or non-sheet target and bad part index degrade to `#REF`), a project without remote reference writes no such field, and the object clipboard keeps or voids the reference (`project_objects.rs`) |
| `stokesforge-robustness/tests/b14_sweep.rs` | the version ↔ content doctrine on `History` alone, on which the whole mechanism rests — including for a column added with a number already used |
| `stokesforge-core` (`project.rs`, `an_inserted_column_moves_the_counter_past_its_version`) | inserting a column moves the counter beyond its version |

Ignored tests state why in their reason string: `#[ignore = "bug: #N …"]` is a
known bug (the issue number is the handle; lift the ignore when it is fixed),
`#[ignore = "design: #433 point N …"]` is behavior awaiting a decision, and
`#[ignore = "bench: …"]` is a timing bench run by hand, `#[ignore = "manual: …"]` is a check that needs a real compositor or device (run by hand, see its entry in § Guards not to break). The proptests of these
files use a fixed seed (`rng_seed: Fixed(412)`) so that a failure replays.

The oracle does not see an error **common** to both modes (calculation order,
evaluation, output type): they share all the code except the decision
"clean / to recalculate". The named cases and `formula.rs` guard
the calculation itself.

### Proven mutants (#193)

Each component was broken in turn by a temporary mutation of the
code, removed before delivery; the table says what was broken and which
tests see it.

| Mutant (what is broken) | Seen by |
|---|---|
| formula text removed from the fingerprint | `changing_the_formula_text_recalculates`, `b22` |
| length of the result removed (revised by #194: for a computed formula, it follows from the versions of the sources; it matters only for the other outcomes and constants) | `a_cycle_follows_the_length_of_the_sheet`, `a_constant_follows_the_ordinary_columns`, `an_unreadable_formula_follows_the_sheet_then_gets_corrected`, `b22` |
| length removed for a blocked formula only | `a_cycle_follows_the_length_of_the_sheet`, `b22` |
| own version ignored (on both sides) | `a_formula_column_modified_directly_is_recalculated`, `a_blocked_or_unreadable_formula_modified_directly_is_rewritten`, `b22` |
| own version ignored for a blocked, or unreadable, formula only | `a_blocked_or_unreadable_formula_modified_directly_is_rewritten`, `b22` |
| own version noted **before** the write, or never | the "targeted" cases (`an_unrelated_command_rewrites_no_formula`, `a_recalculated_chain_is_stable_at_the_next_command`, `a_stable_cycle_is_not_rewritten`…), `b22` (property 3) |
| versions of the sources removed | eight named cases (propagation, aborted macro, promoted source…), `b22` |
| resolution of identifiers **by position** instead of by identifier (#321, bug #320) | `moving_a_source_within_the_sheet_the_formula_follows`, `an_analysis_that_inserts_its_outputs_does_not_change_what_a_formula_reads` |
| sheet membership missing from the fingerprint (the version of a column that is read is taken in the whole tree) | `moving_a_source_to_another_sheet` — not `b22` |
| an automatic `Manual` calculation read from a file is recalculated by full mode (`Manual` arm of `update_calculation`) | `an_automatic_calculation_stale_on_load_waits_for_a_gesture_even_in_full_mode`, `b22`; the **content** comparison (`Renumber`): `a_stale_automatic_calculation_reading_a_formula_stays_stale_in_full_mode` |
| memo not cleared by `Load` | `loading_forgets_the_memo_of_the_replaced_project` alone — the draw does not manufacture a coincidence between projects |
| memo not cleared by `NewProject` | `a_new_project_forgets_the_memo_of_the_old_one` alone (a paste as first request: otherwise the purge of an ordinary pass is enough) |
| insertion of a column without moving the counter beyond its version (`Project::insert_node`) | `a_column_added_with_its_version_does_not_make_that_number_serve_again`, the unit test of `core`, `b14` — not `b22`, whose draw does not land on the number |
| version of the paired X removed from the fingerprint (#402) | `editing_the_unnamed_x_recalculates_at`, `an_x_computed_by_a_formula_is_recalculated_first`, `b22` |
| paired X removed from the fingerprint altogether (#402) | `moving_the_paired_x_recalculates_at`, `a_role_change_pairing_another_x_recalculates_at`, `editing_the_unnamed_x_recalculates_at`, `an_x_computed_by_a_formula_is_recalculated_first`, `a_column_without_x_shows_dashes_until_one_appears` |
| identifier of the paired X removed, version kept (#402) | **nobody, by construction**: a version names one content in the whole project, so a different X has a different version. The identifier stays for readability |
| paired X missing from the dependency order and from the cycles (#402) | `an_x_computed_by_a_formula_is_recalculated_first`, `an_x_reading_a_column_it_is_the_x_of_is_a_cycle` — not `b22` (a chain through a formula X is too rare in the draw) |
| remote column or paired X missing from the fingerprint (#403) | `editing_the_remote_column_recalculates_the_reader`, `a_role_change_in_the_remote_sheet_recalculates_the_reader`, `b22` |
| membership read as "exists in the tree" instead of "is in the sheet it must be in" (#403) | `moving_the_remote_column_to_a_third_sheet_gives_ref`, `a_deleted_sheet_or_a_moved_column_shows_ref` |
| one order per sheet instead of one for the project (#403) | `a_chain_across_sheets_is_calculated_in_one_pass` |
| a remote column read by a column function counted in the length of the result (#403, #556) | `the_result_keeps_the_length_of_its_own_sheet`, `a_remote_read_by_a_column_function_keeps_the_own_length` |
| a remote column read row by row left out of the length (#556), or its version out of the fingerprint | `a_row_wise_remote_sets_the_length_of_the_result`, `a_row_wise_remote_follows_the_other_sheet`, `b22` (`row_wise_computed`) |
| a remote column not walked in the arguments of a column function, or its source or X counted as row-wise (#556) | `the_row_wise_remotes_are_those_read_per_row` (core) |
| a calculation trusted as saved although its input column was rewritten by the load pass (a kept formula that now computes, #556) | `a_calculation_fed_by_a_kept_formula_that_computes_at_load_is_not_left_as_saved` |
| Add rows starting below the tail of a formula column (#556) | `import_mode_add_rows_ignores_the_tail_of_a_row_wise_remote_formula` |
| cycles and calculations kept to the own sheet (#403) | `a_loop_across_sheets_stays_not_calculated_and_stable`, `a_loop_through_a_calculation_and_a_remote_formula_waits_for_a_gesture`, `loops_are_found_project_wide` |
| loop check without the paired X (#403) | `a_loop_through_a_paired_x_is_found` |
| kept refusal not tied to the revision (#403) | `the_kept_refusal_follows_the_project` |
| copy renumbers a remote reference like a local one, or keeps it on an external paste (#403) | `duplicating_a_sheet_keeps_its_remote_references`, `duplicating_a_workbook_makes_the_copy_read_its_own_sheet`, `an_external_paste_turns_a_remote_reference_into_ref` |
| siblings compared exactly instead of ignoring case, or a name generator that does not skip them (#403) | `siblings_may_not_differ_only_by_case`, `automatic_names_skip_a_name_taken_up_to_case` |
| siblings that differ only by the transpose mark read as `T` (`Sheet1T`, `Sheet1t` beside `Sheet1ᵀ`), or a loader that folds it and rejects an older file holding both (#494) | `siblings_may_not_differ_only_by_the_transpose_mark`, `a_sheet_named_with_a_plain_t_takes_the_name_of_the_transposed_sheet`, `b11_a_file_holding_a_plain_t_and_the_transpose_mark_still_loads` (`b11`) |
| name generator that ignores a sibling folder (`Book1`, `Graph1`, `MBook1`, `Note1`), so an unnamed creation fails with `DuplicateName` (#437) | `generator_skips_a_sibling_folder`, `generator_skips_a_sibling_folder_ignoring_case`, `generator_skips_a_window_and_a_sibling_folder_together`, `generator_skips_a_folder_in_the_target_parent_for_graphs`, `the_automatic_name_generator_skips_a_sibling_folder_of_the_same_name` (`b11`), `unnamed_matrix_and_note_skip_a_sibling_folder_of_the_same_name`, `an_unnamed_workbook_skips_a_sibling_folder_without_error`, `an_unnamed_graph_skips_a_sibling_folder_without_error`, `an_external_graph_paste_skips_a_sibling_folder_for_its_hidden_workbook` |
| name generator scoped to the wrong parent (the root, or the whole project, instead of the target parent) (#437) | `generator_ignores_a_folder_of_another_parent`, `generator_is_scoped_to_the_target_parent`, `generator_still_skips_a_window_of_another_parent`, `a_folder_of_another_parent_does_not_shift_the_generated_number` (`b11`), `an_unnamed_graph_in_the_selected_folder_skips_the_folder_it_holds` |
| name generator that panics on an unknown parent (#437) | `generator_with_a_removed_parent_fails_without_panicking` |
| recalculate everything (the "targeted" is no longer targeted) | the "targeted" cases and their witnesses (count of evaluated columns, #439), `b22` (property 3, by the count) |
| presence in the memo instead of fingerprint equality | fifteen named cases, `b22` |
| self-reference | refused on input (`Tree::formula_from_letters`: `SelfReference`, test of `core`); a fabricated file that carries it ends up in the cycle, never in `evaluate_formula` |
| memo purge removed | **nobody, by construction**: an identifier is never reassigned in a project, and `forget` covers replacement. Memory hygiene |

A first version put in the fingerprint of a blocked formula the
columns it names: no mutant saw it missing, and for good reason,
a `NaN` block does not read them. It was removed — that is the use of this
table: a component that no test sees is dead or not covered.
The critical review of #193 (independent agent) added three lines: the
"per outcome" components, which only `b22` saw, received their named
cases, and the insertion of a numbered column, a real latent false "clean",
was fixed in `core`.

### Proven mutants (#194, result length)

#194 changed **the calculation**, not the "clean / to recalculate" decision:
a formula has the length of the longest column it reads, failing that
that of the longest ordinary column. These mutants touch code
common to both modes: `b22` cannot see them, and does not. Only
the named cases hold them — every new calculation rule must therefore have
its own.

| Mutant (what is broken) | Seen by |
|---|---|
| back to the length of the sheet (all columns together) | `the_result_follows_the_length_of_the_columns_read`, `lengthening_an_unread_column_does_not_change_the_formula`, `moving_a_source_to_another_sheet`, `a_formula_column_modified_directly_is_recalculated`, `an_unreadable_formula_follows_the_sheet_then_gets_corrected` — not `b22` |
| columns read ignored (always the length of the ordinary ones) | `the_result_follows_the_length_of_the_columns_read`, `lengthening_an_unread_column_does_not_change_the_formula`, `moving_a_source_to_another_sheet`, `an_unreadable_formula_follows_the_sheet_then_gets_corrected` — not `b22` |
| formula columns counted in the fallback length | `a_constant_follows_the_ordinary_columns`, `an_unreadable_formula_follows_the_sheet_then_gets_corrected` — not `b22` |

### Reliability of fits (#203, #205)

`stokesforge-analysis/tests/undetermined.rs`: parameter without effect (warns, the
others keep their uncertainty), X all equal (slope undetermined), no determined
parameter (`SingularSystem`), well-posed fit (no
warning), line with empty or zero σ discarded and counted.

### Fits on a shifted X (#282, #293, #294)

`stokesforge-analysis/tests/x_offset.rs`: free line `a + b*x` and Gaussian
on an X shifted from 1e3 to 1e10, compared with the `Linear` model and the centered frame
(values **and** uncertainties). Witnesses by mutation: without refinement of the
difference step, `a_gaussian_offset_by_one_million_recovers_its_parameters` and
`a_noisy_gaussian_offset_by_one_million_has_the_centerd_frame_uncertainties`
fail; without the undamped verification step,
`a_tiny_damped_step_is_not_a_convergence` (`solver.rs`) and
`beyond_that_the_result_is_the_linear_model_one` fail; with the old
indetermination threshold (1e-6), `the_issue_case_gives_the_linear_model_uncertainties`
fails. Beyond X ≈ 3e7, the slope of a free line is declared undetermined
(uncertainty omitted, warning): the noise of the finite differences (≈ 2e-10)
no longer separates the weak direction there. The floor of the step is per kind
of slot, see "Difference step (#591)" below.

### Difference step (#591)

The floor of the difference step of a slot no longer comes from the largest free
parameter: a Y-unit slot reads the scale of Y, an X-unit slot (center, width, decay
time) the span of X, and a slot of unknown kind (power exponent, free model) its own
relative step, falling back to the largest parameter when its value is 0 or its
column is lost in rounding. A step never reaches a bound the value is strictly
inside of. The Levenberg-Marquardt step equilibrates the columns before the QR
(a Gaussian of height 1e15 has columns of 1e15 and 1). `stokesforge-analysis/tests/jacobian_step.rs`:
Gaussian at A = 1 vs 1e15 (automatic start and started off-center), center exactly
at 0, exponential, global fit of a small and a huge curve, peak decomposition,
reconvolution, Y x 1e-12, free-model Gaussian at 1e15, free line started at 0.
Witnesses by mutation: the common largest-parameter floor for Y and X slots fails
the Gaussian, center-at-0, exponential (1e30), global, peaks and reconvolution tests;
the largest-parameter floor for slots of unknown kind fails the free-model Gaussian
and `the_held_offsets_stay_consistent_with_the_linear_model` (`x_offset.rs`); removing the bound cap fails
`the_difference_step_never_reaches_a_bound` (`solver.rs`). Not separable by a
witness: tagging only (an untagged slot now takes its own step), the zero-value
fallback (the lost-column check also catches it), the Y x 1e-12 case, and the offset
of `x_offset.rs` (up to 6e6, same result under both rules). Tests of the #294
refinement above stay green unchanged.

### Numerical determinism of analysis (#332)

`stokesforge-analysis/tests/determinism.rs`: results frozen **to the bit** (`to_bits()`) for all platforms, because the transcendental functions go through the `libm` crate; Linux CI confirms them. Peak decomposition of the series in steps of five rows (20 values, R² included); the sawtooth of #290 converges on no platform (`NotConverged { iterations: 400 }`); five expression values (`exp`, `ln`, `sin`, `pow`, `atan2`) and a sweep of 256 abscissas per function (FNV-1a fingerprint of the bits). Guard: `crates/stokesforge-analysis/clippy.toml` (`disallowed-methods`, checked by `cargo clippy -p stokesforge-analysis --all-targets -- -D warnings`). Proven mutants: `x.exp()` reintroduced in `peaks.rs` (clippy fails); `Func::Exp` computed by `exp2(a * LOG2_E)` (the five isolated values did not see it, the sweep did: hence the sweep).

### Bounds, prerequisites and settings of analysis (#260)

`stokesforge-analysis/tests/limits.rs`: `Model::compile` refuses a degree beyond
the cap (`u32::MAX`) without allocating anything (the test runs under `ulimit -v` to
see the failure of a `compile` without a cap rather than a hang); `MAX_*` and
their edges in `validate` (100 peaks, not 50); `validate` refuses a fit
without a free parameter (none, or all fixed); `Operation::readiness`
has one case per variant (`NeedsPoints` with its `have`, `NeedsZone`,
`BadExpression` (also a number literal out of the `f64` range, #438: checked before
`NoParameter`, absent from `validate` and `compile` so stored models keep running), `NoParameter`, `Invalid`); `forget_positions` erases
exactly ranges, positions, `initial`/`fixed`/`min`/`max`/`shared`, reconvolution
window, and keeps the method; `FitSpec::auto_initial` filters the range
(bounds in disorder), ignores fixed parameters and unreadable models.
`stokesforge-app`: `number_field.rs` (the "Max peaks" field goes up to 100 and
each analysis quantity follows the constant of the crate), `tests/analysis.rs` (single point
or zone missing, huge degree = prerequisite refused, "Auto" reads the
range), `analysis_recent.rs` (reopening forgets `fixed`/`shared`, a huge
degree in the preferences fabricates nothing).

| Mutant (what is broken) | Seen by |
|---|---|
| `compile` without a cap | `compile_refuses_a_degree_beyond_the_cap_without_allocating` |
| `readiness` forgets `NeedsZone` | `readiness_says_what_a_baseline_lacks` |
| `forget_positions` keeps `shared` | `forget_positions_clears_the_ranges_and_the_per_parameter_settings`, `reopening_an_entry_also_forgets_fixed_and_shared_settings` |
| `MAX_PEAKS` at 50 | `the_caps_are_those_of_the_quantities_table`, `analysis_fields_follow_the_caps_of_the_analysis_crate` |
| `auto_initial` without range filter | `auto_initial_follows_the_model_on_the_points_of_the_range`, `auto_reads_only_the_fitted_range` |
| `validate` without "zero free parameters" | `validate_refuses_a_fit_without_a_free_parameter` |
| `validate` lets a non-finite range, seed, prominence, shift or window through (#278) | `validate_refuses_a_non_finite_range`, `validate_refuses_a_non_finite_seed_or_prominence`, `validate_refuses_a_non_finite_shift_or_window`, `validate_refuses_each_non_finite_field_and_accepts_the_finite_one_that_round_trips` (field-by-field table, NaN/±inf, round trip of the finite value) |
| `add_/update_calculation` without `Operation::validate` (#278) | `a_non_finite_operation_is_refused_on_add_and_on_update` (core), `every_non_finite_operation_is_refused_without_touching_the_tree` (twelve families, add/update/replace, tree and identifiers intact), `the_session_refuses_a_non_finite_operation_without_changing_anything` (session) |
| unreadable calculation discarded without a report (#278) | `an_unreadable_calculation_is_named_by_the_report_and_the_rest_loads` (persistence), `loading_a_file_with_an_unreadable_calculation_warns` (app-state), `several_discarded_calculations_are_all_listed_in_order_and_the_sound_ones_load`, `a_file_without_a_discarded_calculation_gives_an_empty_report`, `an_identifier_out_of_bounds_discards_the_calculation` (bound, all id fields), `loading_relays_the_calculations_dropped_by_persistence` (session), `the_discarded_calculations_warning_counts_and_abbreviates` (singular/plural, 5 ids then "…", fr/en), `an_entry_with_a_non_finite_number_is_never_read_back_non_finite` (preferences); #309: `an_invalid_shape_discards_and_names_the_calculation`, `a_discarded_trace_is_counted`, `an_unreadable_correction_trace_is_counted_by_the_report` (persistence), `loading_relays_the_dropped_correction_traces` (session), `mark_loaded_warns_about_the_calculations_discarded_by_the_report` (app-state), `a_duplicate_identifier_keeps_the_first_and_counts_the_second` (persistence, F4), `the_report_counts_the_records_and_the_calculations_in_a_single_message` (F1), `run_project_warns_about_discards_then_runs_the_script` (CLI, feature python, F2), confirmation on save (F3, app-state `shell.rs`): `saving_to_the_source_with_discards_asks_then_writes`, `refusing_the_overwrite_writes_nothing_and_forgets_the_gesture`, `quit_save_accept_saves_then_quits`, `save_as_elsewhere_asks_nothing_but_going_back_to_the_source_does`, `a_clean_file_or_a_new_project_opens_no_question`, `the_startup_load_sets_the_source_mark`, `startup_returns_the_report_of_discarded_calculations` (main); `a_nan_edited_by_hand_in_the_file_discards_and_reports_the_calculation` (persistence, #291: `validate` called on load) |

### Out-of-date series on the graph (#198)

`stokesforge-core/tests/calculations.rs` (`une_serie_tracee_depuis_un_calcul_perime…`:
flag set, cleared on recalculation, turned off by `stale_warning`);
`stokesforge-persistence/tests/calculations.rs` and `schema.rs` (round trip of the
setting, old file = active); `stokesforge-app/src/app/stale_export.rs`
(the four answers of the confirmation, SVG greyed `#9a9a9a` or not, graph without
warning exported without asking, Object Manager row marked).

### Constant baseline (#211)

`stokesforge-analysis/src/baseline.rs` and `tests/ops.rs` compare the free
point with the average of a zone, keep an exactly zero slope, check
the inclusive bounds, the discarded rows and the division by zero. Non-finite
settings and the zone without data are refused.
`stokesforge-app-state/tests/analysis.rs` checks the single point and zone,
their handles and the reopening of the calculation;
`stokesforge-persistence/tests/calculations.rs` goes through the `.stf` with the
two variants. `stokesforge-script/tests/analysis.rs` exercises the same
methods through `pyst`, their refusals and the cancelation of the script (test interpreter).

### Proven mutants (#181, analysis calculations)

Same mechanism, another memo (`CalcFingerprint`, `CalcMemo`). `b22` plays the steps
`AjouterCalcul` (fit or correction, automatic or manual), `RetirerCalcul`
and `RecalculerPerimes` next to the formulas; `stokesforge-session/tests/analysis.rs`
names the behaviors.

| Mutant (what is broken) | Seen by |
|---|---|
| versions of the inputs removed from the fingerprint of an automatic calculation | `b22`, `an_automatic_calculation_follows_its_inputs` |
| manual: comparison by content (`seen`) removed, at either call site | `retyping_the_same_values_in_an_input_leaves_a_calculation_as_it_was` alone (#439: `b22` no longer sees it, a pass keeps the version of unchanged content) |
| guard of the calculation → formula → calculation loops removed | `b22` (property 3: an unrelated command rewrites or evaluates columns) |
| manual: replaced calculation record not "trusted" (`Trust`, `CalcMemo::record`) | `editing_a_stale_manual_calculation_updates_it_without_making_it_stale_again`, `undoing_and_redoing_an_update_of_a_stale_manual_calculation_follows_the_gesture`, `an_update_with_the_same_recipe_after_an_edit_that_left_the_outputs_unchanged_clears_the_mark` |
| manual: a change of the output versions read as a gesture (#458) | `deleting_a_row_marks_a_manual_calculation_and_keeps_its_values`, `inserting_a_row_marks_a_manual_calculation`, the macro, undo/redo and save/load cases of the same section |
| manual: mark cleared on renumbering, or `Failed` overwritten by `Manual` | `undo_and_redo_of_a_row_deletion_leave_the_mark_until_recalculate`, `a_failed_manual_calculation_stays_failed_when_a_row_is_deleted` |
| manual: a mark on any move of an output version (row removed only from outputs moved to another sheet, decision 458-2) | `a_row_removed_only_from_the_moved_outputs_of_a_manual_calculation_does_not_mark_it` |
| output versions removed from `CalcDefinition` (automatic) | `a_row_removed_only_from_the_moved_outputs_of_an_automatic_calculation_recomputes_them` |

### Proven mutants (#313, analysis warnings and errors)

Pure calculation, outside the fingerprint: the warnings come from `ops::run`, which
targeted and full recalculation call identically (`b22` and `b19` stay
green). The cases are named in `stokesforge-analysis` (`solver.rs`, `deconv.rs`,
`correct.rs` in `mod tests`, `tests/plateau.rs`, `tests/ops.rs`), `stokesforge-core/tests/calculations.rs`
(C4) and the three transport tables of `Warning` (persistence, `stokesforge-analysis-forms/src/analysis_body.rs`,
`analysis_warning_text.rs`).

| Mutant (what is broken) | Seen by |
|---|---|
| stop without an accepted step always "converged" (`stalled` never raised) | `a_solver_with_no_accepted_step_and_a_steep_slope_is_flagged_stalled`, `a_solver_stuck_on_a_sharp_point_warns_not_converged` |
| non-finite test removed before the `max` fold (slope `NaN` read as "converged") | `a_non_finite_slope_is_a_non_evaluable_model_error` (solver and `tests/plateau.rs`), `tiny_or_non_finite_imposed_width_is_not_judged_by_decompose` |
| non-finite derivative reset to 0 ("no effect" box) | same cases (the error becomes `SingularSystem` again) |
| exact-fit threshold removed (cosine read on rounding noise) | `a_sound_or_noisy_fit_does_not_warn` (`tests/undetermined.rs`) |
| cut IRF: 1% threshold moved (0.5% or 2%), edges or points outside the window ignored | `an_irf_cut_above_one_percent_of_its_peak_is_reported` (0.5 / 0.9 / 1.1 / 5%), `an_irf_point_outside_the_window_is_reported_depending_on_the_shift`, `direct_deconvolution_reports_a_cut_irf_and_keeps_the_renormalization` |
| tiny Y: lower branch of `rescale_exponent` removed (noise ratio falls back to the fixed floor), threshold `<` turned into `<=`; result overflowing after the scale back returned with infinities; huge IRF not scaled before the kernel sum (`EmptyResponse`) | `a_tiny_y_is_scaled_up_exactly_without_a_warning`, `the_rescaling_thresholds_are_two_to_the_400_and_its_inverse` (moved to `scale.rs` in #592), the TinyY cells of `extreme_values.rs`, `a_result_that_overflows_once_scaled_back_is_refused`, `a_huge_irf_gives_the_same_kernel_and_results` |
| direct deconvolution: rescaling removed (huge Y gives `NaN`), threshold `>` turned into `>=`, `noise_ratio` scaled back, exponent off by one, mapping missing in `deconv_warnings` | `richardson_lucy_on_huge_y_stays_finite_and_warns`, `wiener_on_huge_y_keeps_the_noise_ratio_of_the_unscaled_signal`, `rescaling_is_exactly_homogeneous`, `the_rescaling_threshold_is_two_to_the_400`, the `DirectDeconvolution` HugeY cells of `extreme_values.rs` (they replace `deconvolution_of_a_huge_signal_raises_the_rescaling_warning` of `tests/ops.rs`, #592) |
| linear interpolation (#585): `dx.is_finite()` check dropped (overflowing `x1 - x0` read as 0), whole overflow fallback dropped (`NaN`), `r.is_finite()` check dropped (overflowing `y1 - y0` or product gives `inf`), Y halved on the finite branch too (subnormal loses a bit), final bound to `[min(y0, y1), max(y0, y1)]` dropped (rounding above the last Y), finiteness guard of the four points dropped (`NaN`/`inf` Y repaired) | `interpolate_survives_an_overflowing_x_difference`, `interpolate_is_exact_on_powers_of_two_when_x_overflows`, `interpolate_survives_an_overflowing_y_difference`, `interpolate_survives_an_overflowing_product`, `interpolate_next_to_the_last_x_never_leaves_the_y_range`, `interpolate_with_a_non_finite_y_is_not_repaired`, `at_interpolates_across_an_overflowing_x_difference`; product underflow (`!lost` dropped in `lerp`): `interpolate_keeps_a_product_that_underflows`, `interpolate_is_exact_when_the_product_is_subnormal`; anchor baselines back on the plain formula (`eval_segments` no longer through `lerp`): `segments_survive_an_overflowing_x_or_y_difference` (merged in #592), `segments_extrapolate_across_an_overflowing_x_difference`; at operation level `Correct x DifferenceNearOverflow` of `extreme_values.rs` (a two-node reference spans the whole extent of X; the Baseline Segments cells are no `lerp` witness since Segments bypasses `lerp`); the whole-range sweep and `interpolation_overflow::an_irf_spanning_the_whole_f64_range_still_gives_a_kernel` (`extreme_values.rs`) are guards, not witnesses; since #585, scaling the signal after `sample` or scaling the values back before `read_back` is harmless (the interpolation no longer overflows), so the two tests that guarded it were removed in #592 |
| hole in the reference: count removed, point exactly on a kept point counted | `a_hole_in_the_reference_is_bridged_and_counted`, `a_gap_in_the_middle_of_the_reference_is_bridged_and_reported`, `a_gap_at_the_end_or_without_a_position_is_not_a_bridge` |
| division by zero: count of every non-finite (overflow included), baseline not counted, `±inf` of `sat/sa` | `division_by_a_zero_reference_is_counted_not_the_overflow`, `a_baseline_passing_through_zero_counts_the_division`, `a_zero_denominator_gives_nan_and_not_infinity`, `amplitudes_with_a_zero_sum_give_nan_mean_lifetimes` |
| length of X replaced by the longest of the columns (C4) | `the_output_has_the_length_of_x_when_x_is_given`, `without_x_the_output_has_the_length_of_y` |
| "source length" refusal restored for an output shorter than Y | `replacement_with_y_longer_than_x_keeps_the_cells_beyond_x` |
| fit, peaks, reconvolution on huge Y (#588, `stokesforge-analysis/tests/extreme_values.rs`, module `rescale_contracts` and the HugeY and TinyY cells of the table): rescaling removed (`NonFiniteModel`), σ not scaled with Y, `initial`/`fixed` or `min`/`max` of a Y-unit parameter not scaled, peak area or background or seed height not scaled (back), reconvolution scaling removed, tiny-Y scale-up removed | `the_rescaled_fit_is_the_unscaled_fit_times_a_power_of_two`, `a_constrained_line_on_a_huge_y_converges_to_the_right_values`, `a_polynomial_on_the_qr_path_scales_its_coefficients_and_errors`, `peaks_on_a_huge_y_scale_heights_and_areas_only`, `reconvolution_on_a_huge_y_scales_the_background_and_amplitudes_only`, `a_weighted_fit_keeps_its_reduced_chi2_and_scales_sigma_with_y`, `a_global_fit_uses_one_scale_from_the_largest_curve` |
| custom model with Y beyond 2^400: check removed (`NonFiniteModel` again); unweighted reduced χ² overflowing once scaled back: `NaN` mapping removed (infinity stored) | `a_custom_formula_refuses_a_huge_y_with_its_own_error`, the HugeY cells of Fit, Peaks and Reconvolution (`DocumentedNan`: reduced χ² `NaN` with `ReducedChi2TooLarge`), `scaling_back_refuses_an_overflow_and_empties_a_square_that_overflows` |
| X scaling of the fits (#599, `stokesforge-analysis`, `fit::x_scaling`, `peaks::x_scaling`, `deconv::x_scaling`, `scale::tests` and the Fit Gaussian, Peaks and Reconvolution X cells of `extreme_values.rs`): `x_rescale_exponent_of` returning `None` (the three subject tests turn red), threshold `>` turned into `>=` (`the_x_threshold_is_two_to_the_32_and_its_inverse`), bounds not scaled (`a_bound_in_the_users_units_is_respected_on_an_extreme_x`), starting or fixed value not scaled (`a_fixed_value_in_the_users_units_comes_back_unchanged`), `Auto` not scaled (`the_auto_estimate_of_a_decay_reads_an_extreme_x_in_the_users_units`), one exponent per curve instead of one for the fit (`a_global_fit_uses_one_exponent_for_curves_at_two_scales`), `center_window` or the seed width not scaled and the background slope not brought back by X⁻¹ (`the_center_window_is_read_in_the_users_units`, `a_linear_background_on_an_extreme_x_has_its_slope_in_y_per_x`), reconvolution window or `shift_initial` not scaled, means of tau not brought back (`deconv::x_scaling`); a free model, a power law and a logarithm beyond 2^±400 (`ModelXOutOfRange`) | `a_gaussian_on_an_extreme_x_gives_the_clean_fit_in_the_users_units`, `x_inside_the_threshold_is_not_touched_to_the_bit`, `a_free_model_is_not_scaled_and_refuses_an_x_beyond_two_to_the_400`, `a_power_law_and_a_logarithm_refuse_an_x_beyond_two_to_the_400_too`, `a_value_comes_back_by_one_combined_exponent`, `a_value_that_leaves_the_range_is_refused_but_a_subnormal_is_accepted`, `the_fit_range_refusals_have_their_own_sentences` (app-state) |
| X scaling of the line and the polynomial (#598, `fit::x_scaling`, the `FitLinear` X cells of `extreme_values.rs`): slope or `c_n` units table wrong (`CompiledModel::param_units`), a non-zero value that underflows to 0 accepted by `rescale_back`, a fixed or constrained coefficient not scaled in | `a_polynomial_on_a_huge_x_gives_its_coefficients_with_their_power_of_x`, `a_coefficient_that_underflows_refuses_the_fit_with_its_own_error`, `a_constrained_polynomial_on_a_huge_x_keeps_its_fixed_coefficient`, `a_fixed_slope_on_a_tiny_x_comes_back_bit_for_bit`, the `FitLinear` cells HugeX600, HugeX1020, DifferenceNearOverflow (`Scaled`), ProductOverflow (`Warned`) and HugeXTinyY (`Refused`: the true slope 0.1·2^-1200 underflows) |
| normalisation of the centred X before the QR (#597, `fit::x_scaling`, `FitLinear` TinyX cells): `centred_exponent` returning 0 (the rank test gives up on an extent under 1e-13, the Levenberg-Marquardt fallback is wrong), the coefficients not brought back by `2^(-n·e2)`, the covariance not brought back by `2^(-(i+j)·e2)`, the guess of a line or a polynomial not normalised. The `FitLinear` TinyX600, TinyX1030 and TinyXHugeY cells are settled by the X scaling of #599 before the QR (the first `Scaled`, the other two `Refused`: the true slope overflows), not by this step | `a_line_on_a_tiny_extent_is_not_judged_rank_deficient` (x = 1 + i·2^-46), `the_qr_path_normalises_the_centred_x_by_a_power_of_two` (`fit_linear` called on the raw X·2^300), `the_starting_guess_of_a_polynomial_reads_an_extreme_x_too` |
| integration with an X step or a partial sum that overflows (#603, `stokesforge-analysis/src/integrate.rs` tests, `IntegrateLine` cells and module `integral_step_overflow` of `extreme_values.rs`): area fallback dropped (`an_x_step_that_overflows_still_gives_the_finite_area`, the two area-above-the-line tests), line term left unscaled (the two area-above-the-line tests), cumulative fallback dropped, plain total of several ranges, NaN of a range that truly overflows dropped (`overflow_of_one_range_out_of_two_makes_the_total_nan_but_keeps_the_other_area`); the `ey` exponent is a redundant safety no input witnesses | `an_x_step_that_overflows_still_gives_the_finite_area`, `a_true_overflow_after_the_scale_back_stays_nan`, `the_area_above_the_line_survives_a_range_difference_that_overflows`, `the_area_above_the_line_survives_two_areas_that_each_overflow`, `the_cumulative_survives_a_step_and_a_partial_sum_that_overflow`, `several_ranges_whose_plain_total_overflows_give_the_finite_total`, `integrate_line_on_extreme_values` |
| `ColumnIndex::integral` after an overflowing cumulative sum or end step (#604, `stokesforge-analysis/src/column_values.rs` tests, `stokesforge-core/tests/formula_column_functions.rs`): the scaled `cum` and the scaled recomputation dropped (`integral_reads_a_range_after_a_cumulative_sum_that_overflowed`, `integral_with_row_bounds_survives_a_cumulative_sum_that_overflowed`), an end step left unscaled (`integral_survives_an_end_step_that_overflows`, both the three-point case and the two-point `first >= end` branch) | `integral_reads_a_range_after_a_cumulative_sum_that_overflowed`, `integral_survives_an_end_step_that_overflows`, `integral_with_row_bounds_survives_a_cumulative_sum_that_overflowed` |
| extreme values at operation level (#592, `stokesforge-analysis/tests/extreme_values.rs`): `rescale_exponent_of` returning `None` (HugeY and TinyY cells of Fit, Peaks, Reconvolution, DirectDeconvolution and the `rescale_contracts` tests turn red), `dx.is_finite()` dropped in `lerp` (`Correct x DifferenceNearOverflow`), `total.is_finite()` dropped in `integrate.rs` (`Integrate x DifferenceNearOverflow` and `ProductOverflow`, `DocumentedNan` cells: the cumulative and normalised table subject keeps them, `IntegrateLine` has them `Scaled`), fallback dropped in the trapezoid helper (`Integrate x TinyXHugeY`), the X scaling of the spline dropped in `PointScaling::of` (the seven `BaselineSpline` X cells and the unit test `spline_through_subnormal_spaced_anchors_is_the_scaled_clean_spline`) or its Y scaling (`BaselineSpline x TinyXHugeY`), the finite-second-derivative check dropped from the spline branch of `baseline::build` (#605: anchors that collide once scaled give a NaN second derivative; `a_spline_on_colliding_scaled_anchors_is_refused`, `a_spline_whose_curve_leaves_the_doubles_is_refused`, `a_spline_baseline_on_colliding_scaled_anchors_is_refused` in `tests/ops.rs`; a too-eager refusal turns `a_tiny_gap_next_to_an_ordinary_one_is_still_computed` red), the scaling of the line baseline dropped in `baseline::build` (`BaselineLine x HugeXTinyY` and `DifferenceNearOverflow`, the unit test `a_line_between_huge_x_has_a_finite_slope_and_the_right_value`, `a_line_baseline_divide_with_huge_x_and_y_matches_the_clean_value` in `tests/ops.rs`), the `ey - ex` of `as_line` swapped (a `BaselineLine` slope cell) or the representability refusal dropped (the two `Refused` cells `BaselineLine x TinyX1030` and `TinyXHugeY`, #594), `SignalRescaled` push dropped in `warn_rescaled` (HugeY cells of Fit and Peaks) or in `deconv_warnings` (`Warned` cells of DirectDeconvolution, HugeY cells of Reconvolution) | one `#[test]` per subject (`baseline_segments_on_extreme_values`, `…line…`, `…spline…`, `correct_…`, `integrate_…`, `fit_gaussian_…`, `fit_linear_…`, `peaks_…`, `reconvolution_…`, `direct_deconvolution_…`, `smooth_…`); no `Defect(n)` cell is left (#602); a new one is an `#[ignore = "#n: …"]` test (`defect_<subject>_<class>`), checked by `every_defect_cell_is_registered_with_its_issue` |
| reconvolution background (#645, `stokesforge-analysis`, `deconv::tests`, `tree::tests`, `tests/limits.rs`, `tests/ops.rs`; `stokesforge-app-state` `tests/analysis.rs`, `tests/analysis_columns.rs`, `analysis_recent`; `stokesforge-persistence/tests/calculations.rs`): `default_params` giving a free `bkg`; the mode ignored in favour of `params[0]` (None, Before the rise); a fixed slot 0 forced in the file fallback (an old all-default or empty list must stay free, bit for bit); rise taken without the starting shift or with the floor of the response subtracted; a typed limit not replacing the automatic rise; no point before the rise not giving `bkg` 0 and `Warning::NoPointBeforeRise`; the key read as `None`/`BeforeRise` when absent (must be Fitted); the warning dropped from the file tables; `forget_positions` resetting the mode or keeping the limit; `set_background` not freeing the untouched `bkg` or resetting an edited row; the Background row shown with None; the new form not starting at Before the rise | `default_params_fix_the_background_at_zero_and_leave_the_rest_free`, `an_old_list_keeps_a_free_background`, `a_background_fixed_at_zero_is_exact_and_costs_no_degree_of_freedom`, `none_wins_over_a_free_row_of_the_table`, `before_the_rise_fixes_the_background_at_the_mean_of_those_channels`, `the_rise_adds_the_shift_and_does_not_subtract_the_floor_of_the_response`, `the_shift_moves_the_zone_read_even_when_it_is_fitted`, `a_typed_limit_overrides_the_automatic_rise`, `no_point_before_the_rise_gives_a_zero_background_and_a_warning`, `a_reconvolution_without_the_key_reads_fitted_and_an_unknown_value_is_refused`, `the_reconvolution_background_choice_round_trips`, `a_reconvolution_before_the_rise_reports_the_points_read_and_the_missing_ones`, `forget_positions_keeps_the_background_choice_and_clears_the_rise_limit`, `a_new_reconvolution_starts_with_the_background_before_the_rise`, `switching_to_fitted_frees_the_untouched_background_and_keeps_an_edited_row`, `the_background_row_of_a_reconvolution_is_hidden_without_a_background`, `a_recent_reconvolution_keeps_its_background_choice_and_forgets_the_rise_limit`, `every_warning_round_trips_through_the_records`, `a_stored_reconvolution_keeps_its_parameter_list_as_saved`, `a_scripted_reconvolution_reads_the_background_before_the_rise_by_default` |
| response floor of the instrument response (#658, `stokesforge-analysis` `deconv::tests`, `tree::tests`, `tests/ops.rs`, `tests/extreme_values.rs`; `stokesforge-persistence/tests/calculations.rs`; `stokesforge-app-state` `tests/analysis.rs`, `analysis_recent`; `stokesforge-script/tests/analysis.rs`, `tests/frozen_api.rs`): normalizing before subtracting; the flag ignored or the subtraction applied unticked (unticked must stay bit for bit); `irf_truncated` reading the raw response; the rise of the signal background (#645) taken on the corrected response; the clip at 0 removed for Richardson-Lucy or left on for Reconvolution and Wiener after a subtraction; the rise read from the left or from the minimum, fooled by a noisy floor or a spike; a negative floor clamped at 0; the floor taken in units that overflow on a response scaled by a power of two (#575); a typed response limit ignored; `deconvolve` reading the raw response; no point before the rise subtracting something or not warning; the warning dropped from `deconv_warnings` or from the file tables; the key read as ticked when absent or not written; a form, a loaded calculation or a recent resetting the box or the limit; the host ignoring the pyst argument | `the_floor_is_subtracted_before_the_response_is_normalized`, `subtracting_the_floor_gives_the_lifetime_of_the_clean_response`, `the_truncation_warning_reads_the_corrected_response`, `the_background_before_the_rise_does_not_depend_on_the_response_floor`, `unticked_ignores_the_floor_and_its_limit`, `a_noisy_floor_does_not_fool_the_rise`, `a_noise_spike_in_the_floor_does_not_move_the_rise`, `a_peak_at_the_first_point_leaves_nothing_before_the_rise`, `negatives_are_kept_after_the_floor_except_for_richardson_lucy`, `a_typed_response_limit_replaces_the_automatic_rise`, `a_negative_floor_is_subtracted_too`, `a_response_without_point_before_its_rise_is_left_alone_with_a_warning`, `direct_deconvolution_on_a_floored_response_matches_the_clean_one`, `a_response_times_two_to_the_1020_gives_the_same_floor_and_kernel`, `the_response_floor_is_reported_and_a_missing_rise_warns`, `the_response_floor_setting_round_trips`, `a_calculation_without_the_response_floor_keys_reads_unticked`, `a_stored_response_floor_setting_comes_back`, `every_warning_round_trips_through_the_records`, `the_response_floor_starts_ticked_and_a_loaded_calculation_keeps_its_setting`, `a_recent_keeps_the_response_floor_setting`, `a_scripted_response_floor_is_on_by_default_and_honoured_when_off` |
| reconvolution corner of the shift (#645, `stokesforge-analysis` `deconv::tests::a_corner_minimum_of_the_shift_is_not_a_stall`, `stokesforge-app` `demo::tests::the_demo_reconvolution_before_the_rise_is_not_flagged_unconverged`): a stall on a node of the response grid (χ² rising on both sides of the shift, the other parameters within a tenth of their uncertainty) reported as "did not converge" (helper not called); the two-sided check removed (a descending side read as a minimum); a held shift read as a corner. Not witnessed: the refit criterion on a stall that froze the other parameters far away. |

Known equivalent mutant: `h >= lo && h <= hi` in `bridges_hole` (a hole
at the same abscissa as a kept point assumes a duplicated X).

### Adding a feature that depends on it: the tests to write

**A. One more piece of data enters the calculation of a formula** (function
`row()`, reference by column name, unit, column of another sheet
#186, analysis parameter…).

1. Add it to the fingerprint (`Fingerprint`, or a variant of `Outcome`):
   *every piece of data the calculation reads enters it*. Beware of what the version
   of a column **does not cover**: it changes only with the type and the
   values, never with the name, the unit, the formula, the position or the
   sheet — such a piece of data is compared directly.
2. A named case in `recalc_targeted.rs` that changes **only** this piece of data and
   requires the new value.
3. A step in the draw of `b22` that makes it change. Without it, the oracle cannot
   see the omission: it compares only what the draw produces.
4. Mutation: removing the component must fail the named case **and**
   `b22`. A component that no test sees missing is either dead (remove
   it) or not covered (add the step) — write it in the table
   above in either case.

**B. A new way to write the data of a column** (primitive of
`core`, command, import, Python bridge, recalculation of another kind).

1. It draws a new number from `Project::next_column_version`: without it, the
   same number can designate two contents, and targeted recalculation believes a
   formula is up to date. A path that **inserts** an already numbered column (file,
   clipboard, snapshot kept by a client) goes through
   `Project::insert_node`, which moves the counter beyond it.
2. Add it to the draws of `b14` (doctrine on `History`) and of `b22`
   (doctrine and oracle in the actor).
3. If it can target a formula column (like `DeleteCells` and
   `SetColumnType` today), a named case: the column is rewritten by its
   formula.

Replacement by a correction (#212) is exercised by the step
`RemplacerCorrection` in `b14` and `b22`: ordinary numeric column,
constant subtracted by `compute`, `ReplaceAnalysisData` command with the
versions of its inputs. `b14` also checks the trace in the `.stf` round trip;
`b22` requires at least twenty passes for this gesture, keeping its targeted/full
oracle and its "unrelated" witness. The concurrency guards
take the own versions of each twin, whose counters can
diverge; the calculated result submitted to both stays identical.

**C. A new derived calculation reuses the mechanism** (analyses #184).

1. Same fingerprint rule (A.1), same pass order: no write after
   a reader has taken its fingerprint, otherwise a second pass rewrites and
   the "targeted" is no longer targeted.
2. Keep a full mode that shares **all** the code except the decision, and
   a twin battery on the model of `b22`, with its three properties
   (oracle, version ↔ content, unrelated command without rewrite) and its
   coverage check **per kind of step**. The draw must stay
   replayable: never choose a target in the order of `Tree::iter`, and
   do not compare versions on either side of a load (the
   counter restarts from the file there, a coincidence proves nothing there).
3. The named cases of the "targeted" family with their **witness** in full
   mode: without a witness, an unchanged version proves nothing.
4. A stable error result (cycle, fit that does not converge) is not
   rewritten at every pass: a named case checks it.
5. The memo is cleared when the project is replaced (`Load`, `NewProject`): a named
   case manufactures a coincidence of identifiers and versions, **checks**
   it, then requires the recalculation.
6. If the calculation is expensive (fit), measure that an unrelated command does not
   rerun it — by counting, like `b17`/`b21`, not by timing.
7. Rerun the mutants of each component, and complete the table.

**D. Touching the pass itself** (order of the steps, caching of the parsed
formulas, new step): rerun `b22` with more cases
(`runner(…)`) and the mutants; a step that writes after another has taken
its fingerprint is seen by the "unrelated" property of `b22` and by
`a_recalculated_chain_is_stable_at_the_next_command`.

## Randomised sweeps (#522)

The proptest batteries (`b14`, `b22`, `b23`, `b24`, and `undo_random` in
`stokesforge-commands`) draw from a fixed ChaCha seed, so `test-all` is
reproducible. Two environment variables change that, nothing else does:

- `SF_PROPTEST_SEED` (an unsigned integer) replaces the seed;
- `SF_PROPTEST_SCALE` (an integer from 1) multiplies the number of cases. `b2`
  also reads it: its sweep over the witness `.stf` hits 300 evenly spaced
  positions per unit of scale (both ends of the byte flipped from scale 2; the
  flips run in shards of the witness files, one test each).

Neither set: the draws are exactly the fixed ones. An unreadable value fails
the test naming the variable. A failing case prints `replay with
SF_PROPTEST_SEED=… SF_PROPTEST_SCALE=…`; rerun with the same two values. The
weekly workflow runs all of it at scale 8 with a new seed each week. `B23_CASES`
is gone: the scale replaces it. The parsing is tested in `b14_sweep.rs`; the
helpers are in `stokesforge-robustness/tests/common/mod.rs`.

## Integration test layout (#683)

Each integration test file used to be its own test binary: about 280 files, each linked on its own at several hundred MB. Every crate with files in `tests/` now has `autotests = false` in its `Cargo.toml` and **one** test binary, `it` (`tests/it.rs`), whose `mod <file>;` lines are the former test files. A few files keep their own process as a `[[test]]` target (name = file stem), with the reason as a comment in `Cargo.toml`:

- it sets or removes an environment variable, changes the working directory, or defines a `#[global_allocator]` (a counting allocator): in `it` every test is a thread of one process under plain `cargo test` (the CI Linux run), so the change would leak into the other tests. (Under nextest each test is its own process, which hides the problem; do not rely on it.);
- it switches the process-wide language (`i18n::set_language`): the files of `stokesforge-app-state` that do form the second binary `language` (`tests/language.rs`, among them `texts_french.rs`, the French halves of unit tests moved out of `src/` by #729); `test_language(Language::English)` only pins English under a lock and is fine in `it`. A **lib** test (`#[cfg(test)]` in `src/`) never switches the language, whatever the crate: the lib tests of a crate share one process, so any lib test reading translated text would see the switch (#729). Such a test is a file of `language`, reads a catalog through a loader (`build_loader(language)`, `display_name_in(&loader, …)`), or reruns in a child process under `STOKESFORGE_LANG`;
- a script or a test run selects it by name (`scripts/test-all.sh`: `guards`, `frozen_api`, `manual_labels`; `scripts/extension-bench.sh`: `extension_bench`, `extension_roundtrip`) or it re-executes itself (`python_lifetime`).

Files do not move: `crates/<crate>/tests/<file>.rs` stays the path. To add a test file, create it and add its `mod` line to `tests/it.rs` (a support module such as `common` is declared once in `it.rs`, and the merged files say `use crate::common;`); a file that needs its own process gets a `[[test]]` entry instead. To run one file: `cargo test -p <crate> --test it <file>::` (the filter is a substring of the test path, which starts with the file stem). Inner attributes such as `#![cfg(unix)]` stay at the top of the file and apply to its module; a support module used only by such files carries the same `#[cfg]` in `it.rs`.

The guard `stokesforge-arch-guard/tests/test_binaries.rs` (rules in `stokesforge_arch_guard::test_binary_errors`) refuses, for every crate with `autotests = false`: a `tests/*.rs` that no binary runs (forgotten `mod` line), one that is both a `[[test]]` and a `mod`, one that is the `mod` of two roots, a `[[test]]` whose name is not its file stem, and `set_var(`, `remove_var(`, `set_current_dir(`, `#[global_allocator]` or `set_language(` outside a `//` comment in a file reached from `it`. A second guard, `stokesforge-arch-guard/tests/lib_language.rs` (rules in `stokesforge_arch_guard::lib_language_switch_errors`, #729), reads `crates/*/src/**/*.rs`: `test_language(` with an argument other than `Language::English` is refused, and so is `set_language(` outside `SET_LANGUAGE_ALLOWED` (exact counts; a changed count asks for a decision).

## Running

```sh
scripts/test-all.sh                           # everything, except #[ignore]: nextest + doc tests if cargo-nextest is installed, else cargo test --workspace (no argument)
cargo test --workspace                        # everything, except #[ignore]
cargo test -p <crate> --test it <file>::     # one integration test file of a crate (its module in the `it` binary, see § Integration test layout)
cargo test -p <crate> --test <name>          # a standalone binary (its own process), e.g. `--test shell` of stokesforge-app-state
cargo test -p stokesforge-robustness -- --ignored  # reproductions and costly benches
SF_PROPTEST_SEED=7 SF_PROPTEST_SCALE=8 cargo test -p stokesforge-robustness --test it b24_analysis_sweep::  # randomised sweeps, see below
# (Typst is compiled and tested by `cargo test --workspace`; there is no optional feature)
scripts/python-test.sh                        # the Python tests (scripts, robustness, application, CLI) on the test interpreter
scripts/python-test.sh -- --ignored           # + the reproductions of the Python boundary
scripts/extension-bench.sh                    # T12 (#616): extension round trip, release, p95 <= 10 ms
scripts/extension-bench.sh --drag             # #617 lot D: preview latency in the real app, release, p95 <= 33 ms
```

**Short run for documentation (#619).** When every file changed since a commit that passed the full run is documentation (root `*.md`, `docs/**/*.md`, `.claude/**/*.md`, `.codex/**/*.md`, `manual/src/**/*.md`), `scripts/test-all.sh` runs only what reads documentation: fmt, French guard, license supplements, `stokesforge-arch-guard`, `stokesforge-app --test guards`, `stokesforge-script --test frozen_api`, and, if `manual/` changed, `--test manual_labels` and the `manual` unit tests of `stokesforge-app`. Baselines are AIDevDesk's test stamps (`<git common dir>/aidevdesk/tested/<sha>`, written by `aidevdesk test`) of any ancestor of HEAD other than HEAD itself; a stamped short run may be the next baseline, since a file changed between a baseline and a later commit changed in one of the steps between them. Without AIDevDesk there is no stamp, so the run is always full. Scripts, CI files, code (comments included), images and unknown paths need the full run; `SF_FULL=1` forces it. `[merge] no_retest` of `.aidevdesk.toml` lists the same documentation paths (#750). The CI of `main` still runs everything.

`scripts/test-all.sh` stops before the tests when `vendor/crate-license-notices/checksums.sha256` no longer matches `Cargo.lock` (#589), and prints the `sha256sum` command that refreshes it when only workspace crates changed (#735). `scripts/test-all.sh` uses cargo-nextest when `cargo nextest --version` works (install: `cargo install cargo-nextest --locked`), then runs the doc tests, which nextest skips. Under nextest each test is its own process, so an in-process lock no longer excludes anything: `manual_screenshots.rs`, `preferences_proto.rs` and `memory_pinning.rs` hold such locks; if one flakes, give it a nextest test group rather than a retry. It writes no stamp: it is the project's AIDevDesk `test` command, and `aidevdesk test <n>` stamps the commit after a green run on a clean tree whose HEAD did not move; with `[policy] require_tested` the merge refuses a head without that stamp (#515). Filters stay `cargo test -p <crate> <name>`. The dev profile keeps line tables only (`[profile.dev] debug = "line-tables-only"` in `Cargo.toml`): a panic still prints `file:line`; to inspect variables, build with `CARGO_PROFILE_DEV_DEBUG=true`.

**Python tests (#639).** There is no feature to enable: the tests that need a
Python (the script runner, the extensions' child, the console scenarios
`script_panel` and `script_bridge_lazy` in `stokesforge-app-state/tests/`) use
an interpreter named by `STOKESFORGE_SCRIPT_PYTHON` and
`STOKESFORGE_EXTENSION_PYTHON`. `scripts/python-env.sh` prepares a **pinned test
interpreter** with the vendored uv (exact pins of numpy and scipy in a lock
under `vendor/uv/`) and exports both; `scripts/python-test.sh` and
`scripts/test-all.sh` source it. The interpreter is the **base set** that the packages ship (#641): the
Python patch version and the numpy and scipy pins are the ones of
`vendor/uv/lock.env` and `vendor/uv/test-requirements.txt`, and the script also
fetches `vendor/uv/python-dist/` (`scripts/python-dist-vendor.sh`) for the offline
tests. Without an interpreter such a test prints
`SKIPPED` and passes; with `STOKESFORGE_REQUIRE_PYTHON=1` (set by `test-all.sh`
and by CI) a missing interpreter is a **failure**. To run them alone:

```sh
. scripts/python-env.sh && cargo test -p stokesforge-app-state --test script_panel --test script_bridge_lazy
```

## CI (GitHub Actions for Linux and Windows)

The Linux checks run on the GitHub mirror
(`.github/workflows/ci.yml`), Windows too (hosted runner `windows-latest`):
GitHub runs everything, release included. `.gitlab-ci.yml` keeps only the
reference definition of the Linux jobs, which the two configurations
follow together; they are disabled there by default so as not to wait for an absent
runner. `STOKESFORGE_CI_LINUX=gitlab` re-enables them if a
Linux runner is registered; Windows is not affected by this choice.

| Job | Blocking | What it does |
|---|---|---|
| `fmt` | yes | `cargo fmt --all -- --check`, plus `scripts/french-guard-test.py` and `scripts/french-guard.py` (#377), `scripts/release-notes-test.sh`, `scripts/linux-packages-test.sh` (pure part of the RPM/DEB packaging, #390: version mapping `v1.2.3-rc4` -> `1.2.3~rc4`, a fake nfpm records the staging tree; witnesses by mutation: `rc` mapped to `.` or kept `-`, `install.sh` staged, MimeType dropped, `Icon=` forced, icons (apps and the `.stf` mimetypes icon) not copied or their entries dropped, the publication switch back to 0 (#388), a write outside the staging folder by `--stage-integration`, publication guard without icon removed, publication switch inverted in `release-publish.sh`), `scripts/logo-dist-test.sh` (#388: `scripts/logo-dist.sh` with a fake generator, nothing reads the real logo; no opt-in writes nothing and does not call the generator, an opt-in with `assets/logo/` removed exits 1, an opt-in installs apps, mimetypes, scalable SVG and the notice on Linux and only the 256 PNG and the project `.ico` on Windows; `ci.yml` sets `STOKESFORGE_DIST_LOGO` in exactly `release-linux` and `dist-windows`; no `.ico` and no `hicolor` raster is committed; witnesses by mutation: test on the variable removed, silent fall-through without the folder, notice skipped, whole tree copied for Windows, opt-in removed from a job, an `.ico` added), `scripts/glibc-floor-test.sh` (glibc floor check on copies of system ELF files and a text file, #389; witnesses by mutation: comparison inverted, non-ELF files not skipped (kills the ELF count), `.so` files not scanned), `scripts/install-linux-test.sh` (installer of the Linux archive on fake archives in a temporary HOME containing a space, `--system` under `STOKESFORGE_INSTALL_ROOT`, #387; witnesses by mutation: MimeType line dropped, unquoted Exec, `ln -sf` without `-n`, previous version not removed, kept version linked through `current`, same-version guard, `rm -rf` of the data folder on uninstall (kills `recovery/`), body outside `main`, hard-coded `~/.local/share`, missing `command -v` guard, unconditional `Icon=`, the `.stf` type icon neither copied nor removed (#388), version taken from the folder name, system uninstall forgetting the MIME file, rpm/dpkg check removed or inverted, older-version prompt bypassed), `scripts/release-tag-test.sh` and `scripts/versions-aligned.sh` (all crates in the same version `X.Y.Z`, #349/#350; only the `[package]` section is read, internal dependencies `stokesforge-x = { version = … }` equal to this version, `Cargo.lock` up to date, `FORMAT_VERSION` = N requires `tests/witnesses/vN/project.stf`, #351/#352/#353; the pyst API version `PYST_API_VERSION` requires its snapshot `tests/api-witnesses/vX.Y.txt` equal to the doc, follows the bump rules, API major not above the software major, and snapshots of released tags unchanged, #356; the job fetches the tags) |
| `licenses` | yes | policy and generation of third-party notices |
| `clippy` | yes | `cargo clippy --workspace --all-targets -- -D warnings` |
| `test` | yes | `cargo test --workspace` with the test interpreter (`STOKESFORGE_REQUIRE_PYTHON=1`; uv's cache is kept keyed on the lock, offline on a hit) |
| `robustness` | no | `cargo test -p stokesforge-robustness -- --ignored` |
| `release-linux` (GitHub) | on a tag `vX.Y.Z` or `vX.Y.Z-rcN` (on an `-rcN`, `publier` creates the release then deletes it; no release remains) | checks the tag (`scripts/release-tag-on-main.sh`, `scripts/release-tag-increasing.sh`, `scripts/release-notes.sh`), runs on `ubuntu-22.04` (glibc 2.35 = the floor, #389), assembles and tests `scripts/app-dist.sh`, with `STOKESFORGE_DIST_LOGO=1` (#388: the icons are generated, installed with their notice, and the packaged window must not log a logo it cannot decode), checks `scripts/glibc-floor.sh dist/stokesforge-app` (no ELF file above the floor in `scripts/glibc-floor.env`), runs `scripts/install-linux-test.sh --archive` on the real archive, then `sudo ./install.sh --system` and `--system --uninstall` (#387), uploads the archive to the GitLab package registry, without a GitHub release (#333); builds the RPM and DEB (`scripts/release-linux-packages.sh`, #390) and keeps them with the archive as the artifact `linux-packages` |
| `linux-packages` | yes | #390: `scripts/nfpm-install.sh` (pinned nfpm, `sha256sum -c`), then `scripts/linux-packages-test.sh --nfpm`: the real nfpm packs a fake distribution and `dpkg-deb` / `rpm` read the packages back (versions, architecture, dependencies by soname and by package, nothing from `lib/python`, root/root owners, nothing group or world writable, `/opt/stokesforge/` owned as a directory, `/usr/bin/stokesforge` link, libc dependency equal to `GLIBC_FLOOR` of `scripts/glibc-floor.env` (#486), source modification times kept; witnesses by mutation: one dependency dropped, tree entry replaced by a glob). Not killed: forcing the modification times (nfpm 2.47 ignores `file_info.mtime` on a tree and `SOURCE_DATE_EPOCH`). Since #388 it also runs the real generator on the real logo sources (`STOKESFORGE_DIST_LOGO=1 scripts/logo-dist.sh generate`, on `feature/**` too): the official sources pass and `00-final/stokesforge-logo-clair.svg` (on a tile) is refused, which locks the framing of the icon |
| `manual` | yes | `scripts/manual-build.sh`: the mdBook manual (`manual/`) builds (#362); mdBook version pinned in `scripts/manual-tools.env` |
| `test-linux-packages` (GitHub) | on a tag, after `release-linux`; matrix `fedora:42` (RPM), `debian:12` and `ubuntu:22.04` (DEB) (#390) | `scripts/linux-packages-install-test.sh` in the container, as root: installs the package with its dependencies only, `stokesforge --version`, `desktop-file-validate`, `.stf` type registered by the distribution triggers (`mimeinfo.cache`, `globs2`), window under `xvfb-run` with Mesa (exit 0), `install.sh --system --yes` of the archive refused, removal leaves nothing, package refused over an `install.sh --system` installation (preinst), reinstall, every file under `/opt/stokesforge` readable by others and every folder traversable (#486), then `rpmlint` / `lintian` with the committed suppression lists `scripts/linux-packages/rpmlint.toml` and `lintian-suppress.txt` (the bundled Python's files are filtered, by path for rpmlint; `non-readable` and the libc dependency are fixed, not filtered). The Fedora release is pinned: change it on purpose. The switch is 1 (#388): a failure here and in the package steps of `release-linux` blocks the release (`continue-on-error` is read from the switch; at 0 it would only show). The install test also checks, when the package carries the logo, that the app and `.stf` icons are installed and removed with the package |
| `upload-linux-packages` (GitHub) | on a tag, after `test-linux-packages` | uploads the RPM and DEB (`scripts/release-upload.sh rpm\|deb`) only when `PUBLISH_LINUX_PACKAGES=1` in `scripts/linux-packages.env` (gated on the steps, not on the job, so that `publier` does not skip); `release-publish.sh` links them under the same switch |
| `release-manual` (GitHub) | on a tag `vX.Y.Z` or `vX.Y.Z-rcN` | same tag guards as `release-linux`; builds the manual with the version in its title and uploads `StokesForge-X.Y.Z-manual.tar.gz` to the GitLab package registry (`scripts/release-upload.sh manual`, #362) |
| `dist-windows` (GitHub, `windows-latest`) | automatic on `main`, `vN`, `release/**` and on a tag (not on `feature/**` unless the head commit message contains `[ci windows]`, #647), blocking (#333); published to GitLab like the Linux jobs (`JOBS` of `scripts/gitlab-status.py`, #452) | same checks on a clean machine; `dist-windows` sets `STOKESFORGE_DIST_LOGO=1` (#388, one line to change): the `.exe` icon (`STOKESFORGE_EXE_ICON`, `build.rs`), the setup icon and the `.stf` icon, checked in the installation and the registry, and the installer script is compiled once more with no logo define (`/O-`); #579 adds `stokesforge-ole.exe` to the installer, checks the graph class in both registry views (`reg query /reg:64` and `/reg:32`) after the installation and its absence after the uninstallation; on a tag, `dist-windows` uploads the installer to the GitLab registry (`scripts/release-upload.sh windows`) |
| `test-windows` (GitHub, `windows-latest`) | automatic on `main`, `vN`, `release/**` and on a tag (not on `feature/**` unless the head commit message contains `[ci windows]`, #647), blocking; GitHub only, not in `.gitlab-ci.yml`, but published to GitLab through `JOBS` of `scripts/gitlab-status.py` (#412, #452) | `cargo test --no-fail-fast -p stokesforge-core -p stokesforge-analysis -p stokesforge-session -p stokesforge-persistence -p stokesforge-commands -p stokesforge-extensions -p stokesforge-ole -p stokesforge-arch-guard`, then `scripts/python-test.sh`: the formula engine on Windows (float formatting, paths, stack depth), the Python environment inventory with its hard-link tests (#659: `NTFS` identities and link counts, an open archive file that stays), the COM server of the embedded graph (#579, compiled and its neutral tests run) and the repository guards, whose messages name files with `/` on every platform (#627), then `scripts/libreoffice-module-test.py` (the LibreOffice module, whose file retries exist on Windows only, #612); every test binary and every step runs even after a failure (`--no-fail-fast`, `!cancelled()`, #647: one red must not hide another); the first errors go in a `::error` annotation |
| Workflow `toolchain-weekly.yml` (GitHub, `ubuntu-latest`) | informative, blocks nothing; Monday 05:17 UTC on `main` and `workflow_dispatch`; separate from `ci.yml` so that `gitlab-status.yml` does not post it (#412) | matrix `stable` / `beta` (`RUSTUP_TOOLCHAIN` overrides `rust-toolchain.toml`): the depth-cap tests in release mode (`stokesforge-core` lib `deep depth`, `formula_evaluation deeply_nested`, `recalc_targeted too_deep`, `formula_roundtrip deeper_than_the_cap`), plus `cargo test --workspace` and clippy `-D warnings` on beta; a second job `sweeps` (#522) runs `b14`, `b22`, `b23`, `b2`, `b24` and `undo_random` at `SF_PROPTEST_SCALE=8` with `SF_PROPTEST_SEED` = the run number (debug profile, overflow checks on), then `memory_pinning` and `perf_write_under_snapshot` with `--ignored` in release. Read with `scripts/toolchain-weekly-status.sh` (public GitHub API, no `gh`) |
| `publier` (GitHub) | on a tag `vX.Y.Z` or `vX.Y.Z-rcN`, after all blocking checks and the package uploads | GitLab release with the notes of the CHANGELOG (#333), linking the installer, the Linux archive and the manual; an `-rcN` creates then deletes the release (trial); procedure and criteria: [`v1-criteria.md`](v1-criteria.md); the notes end with a line "Built with rustc … (Linux) and rustc … (Windows)" (outputs `rustc` of `release-linux` and `dist-windows`, `scripts/rustc-note.sh`), and `release-publish.sh` refuses to publish if one is missing (#412) |
| `pages` (GitLab, instance runners) | only in a pipeline started by `publier` (`scripts/release-publish.sh`, variable `STOKESFORGE_PUBLISH_MANUAL=1`) on a **final** tag `vX.Y.Z`, never an `-rcN`, never in the pipeline started at push | unpacks `StokesForge-X.Y.Z-manual.tar.gz` from the GitLab package registry into `public/` (GitLab Pages, `https://askrzypczak.gitlab.io/stokesforge/`); only the latest manual is served (#362). If the pipeline cannot be created, check that the protection rule of the tags `v*` still allows the token's role to create tags (see "Settings outside the repository" below) |

The Linux jobs run on the pushed branches `main`, `PostV1.1` (integration line, #480), `feature/**`,
`v[0-9]*`, `release/**` and on the tags `v*`. `release-linux` and `publier`
refuse a tag whose commit is an ancestor neither of `origin/main` nor of a
`release/*` branch (`scripts/release-tag-on-main.sh`, #354), or that does not
exceed the existing tags (`scripts/release-tag-increasing.sh`, #355):
a final tag must exceed every existing final; an `-rcN` must exceed the
`-rc` tags of its version and not target a version that is already final; a commit that
is only on `release/N.x` is compared only with the tags of major N. The distribution
scripts build with `--locked`.
Consequence: rerunning the pipeline of an old tag fails as soon as a more recent
tag exists. An existing tag set again on another target cannot be detected
in CI; only the protection of the `v*` tags of GitLab holds it.

**Settings outside the repository** (to be done by hand, nothing in the code sets them):
- `main` protected on GitLab: force-push and deletion by push refused for everyone, push and merge
  for Maintainers and above (read it: `glab api projects/86104040/protected_branches`). A rewrite
  on purpose means removing the rule first (Settings, Repository, Protected branches);
- `main` is **not** protected on GitHub: GitHub only runs the CI, and the mirror from GitLab
  is the only writer. A rule there would stop the mirror if the two ever diverged (#481);
- `v*` tags protected on GitLab: moving or deleting one by push is refused for everyone, deletion
  only through the GitLab web page or API (read it: `glab api projects/86104040/protected_tags`).
  Creation is allowed to **Developers + Maintainers**, not Maintainers alone:
  `GITLAB_RELEASE_TOKEN` has the Developer role, and GitLab creates a release or runs a pipeline
  on a protected tag only for a user allowed to create that tag (#481);
- `main` default branch on GitLab: this is what makes "Closes #N"
  work;
- GitLab, Settings, CI/CD, Runners: instance runners enabled on the project, for
  the `pages` job only (all the other jobs are gated by `STOKESFORGE_CI_LINUX`
  or run on GitHub); GitLab may ask to validate the account first (#362);
- GitLab, Deploy, Pages: "Use unique domain" unchecked, so that the URL is
  `https://askrzypczak.gitlab.io/stokesforge/`; Pages visibility "Everyone".
- GitLab, Settings, CI/CD, Variables: "Minimum role to use pipeline variables" at
  **Developer** (API field `ci_pipeline_variables_minimum_override_role`). `publier` starts
  the `pages` pipeline with the variable `STOKESFORGE_PUBLISH_MANUAL=1`, and
  `GITLAB_RELEASE_TOKEN` has the Developer role. With the GitLab default "No one allowed",
  the release is created, then `publier` fails with curl exit 22 and the manual is not
  published (v1.1.0): set the role, then start the pipeline by hand on the tag
  (`POST projects/:id/pipeline`, `ref` = the tag, same variable).

**What a green pipeline does not prove**, and it is written at the top of the CI file:
there is nothing left that these jobs compile empty (#639: no `python`
feature). The Python tests run in `test` on a **pinned test interpreter** that
the vendored uv prepares (the interpreter is not versioned; uv's cache is kept
keyed on the lock in `vendor/uv/`), and a missing interpreter is a failure
(`STOKESFORGE_REQUIRE_PYTHON=1`). The ignored reproductions remain explicit
trials. No system Python is used.

Typst is no longer a feature (issue #29): Clippy compiles it, the tests of the
workspace exercise it, exports included (#34). `fmt` compiles nothing; it also checks the alignment of crate versions
(`scripts/versions-aligned.sh`, at every push, not only at the tag), including internal dependencies, `Cargo.lock` and the `.stf` format witness, without cargo.

### Using CI day to day

**Who does what.** GitLab is the reference repository; a mirror copies it to
`github.com/Marek9935/StokesForge`, where `ci.yml` runs as soon as a `push` of `main`
(or a tag `v*`) arrives. A second workflow, `GitLab results`, then sends
the results back to the GitLab pipeline of the same commit. **So only GitLab is consulted**;
the full logs stay on GitHub (link in each status).

**Windows line endings (#647).** Every checkout is LF through `* text=auto eol=lf` in `.gitattributes`; files stored with CRLF on purpose are listed there with `-text`. `stokesforge-arch-guard/tests/line_endings.rs` guards both. A test never needs to normalise the CRLF of a repository file. To prove a branch on Windows before merging, put `[ci windows]` in the message of the pushed head commit.

**MSYS paths and native programs (#652).** `scripts/app-dist-windows.sh` exports `MSYS2_ARG_CONV_EXCL='*'`, so every script it starts hands `/d/a/...` paths unchanged to native Windows programs (Python, curl), which fail with "No such file or directory". Pass Python a path through `python_path` (`scripts/python3-fallback.sh`), curl a bare file name from inside the folder. A test path that must be absolute is built from a temporary folder, never written `/opt/...` (no drive: relative on Windows).

**Pushing.** `git push origin main` (GitLab). Count about fifteen minutes
for Linux CI to finish, then a few moments for the report. A more recent push
on the same reference cancels the running series. Pull requests start
GitHub CI but report nothing to GitLab (intended, see below).

**Integration line (#480).** A line is a long-lived branch; an item that must land there starts from it
with `aidevdesk git start <n> --base <line>`, which records the line as the item's merge target (its
commits say `Refs #<n>`; the issue closes when the line lands in `main`). `main` reaches the line by a
regular merge. A line in use is listed in `[modules.gitlab-ci] branches` of `.aidevdesk.toml` so its
pipeline shows on the AIDevDesk page, and `ci.yml` runs on it (`branches` of its `push` trigger).

**Several orchestrators on `main` (#413).** `ci.yml` cancels a running series when a newer push
arrives (`concurrency`): a cancelled run is *superseded*, not failed. Read the CI of the newest
`main` that contains your commit (`git merge-base --is-ancestor <commit> origin/main`), not of your
own commit. Merges and pushes go through AIDevDesk's merge button (`aidevdesk git deliver`, under a lock:
the target brought up to date, merged into the branch and retested when it moved, `--no-ff` with the stored message, a push retried). `scripts/try.sh --dir <folder>` builds in
debug; `--ask-save` (#682) brings back the "unsaved project" question on close (a trial otherwise closes without it, via `STOKESFORGE_SAVE_PROMPT=0`); `--release` (#474) builds and runs the release binary of the same folder, because debug draws about
23 frames/s against 120 in release (#340): rerun in release before diagnosing a slowness seen at a trial.
The script tests of the `fmt` job are ONE list, `scripts/script-tests.sh` (#692): the job runs it as a single step, and `test-all.sh` runs it on a full run on Linux (after the Windows check, about 20 s), so a change to a script cannot reach `main` red after a green local run (#659 did). It runs every test even after a red one, then lists the red ones. `versions-aligned.sh` (needs the tags) and `french-guard.py` stay outside it. A new script test goes in that list, in no other place.
`scripts/tools-test.sh` (`fmt` job) tests `try.sh` (dry runs: folder, branch log, target, `--release`,
a `.stf` copy, `--ask-save` and the `STOKESFORGE_SAVE_PROMPT` line, refusals) and `test-all.sh` (with a fake cargo: order, red steps, no stamp of its own, the
license check, the documentation-only short run against AIDevDesk stamps, the trim; its sandbox copy has a stub `windows-check.sh`, and a failing check first prints the last 30 lines of the captured `test-all.sh` output and its exit code, so the CI log says why), the no-fail-fast run of `script-tests.sh`, the driver run folders
and `python3-fallback.sh`.

`scripts/driver-test.py` (#452, stdlib, no display, no Xlib) pins the `run-stokesforge` driver: display reservation by locked file (distinct numbers across threads and processes, a dead holder frees its number), mode choice, process-group `stop`, modifier clicks, the glide of `move` (#787) and the drag event plan (frame and settle events, no fixed sleep), the settle loop with a fake clock and fake frames (#677), the hold after the last input and the ImageMagick command of `ss`. The driver runs on an **invisible screen** (headless mutter and Xwayland, nothing on the user's desktop); `SF_VISIBLE=1` forces the visible one. It handles no OS drag and drop (drags inside the window work). `scripts/time-report-test.py` tests `scripts/time-report.py` (below). Both run in the `fmt` job.

**Nobody polls the CI (#452).** The orchestrator reports at the merge, closes and cleans up without waiting for the CI. AIDevDesk's `gitlab-ci` module reads the newest pipeline of `main` (and of the lines listed in `.aidevdesk.toml`) about every 120 s and shows it on the project page; a red `main` is reported and fixed first. The CI is still read by hand for a tag or release and for a change to CI itself. The next sub-issue of a package does not wait.

**Reading the result.**

```sh
scripts/ci-status.sh [commit]      # HEAD by default; requires a logged-in glab
scripts/ci-status.sh --head        # the newest commit of main on GitLab, jobs only
```

Or in the GitLab interface: `Build > Pipelines`, stage `external`. One line per
job; on failure, the faulty step and the first error are in the
description, and a **comment on the commit** gives about fifty lines of
log (the script displays them): the failing step only, led by its command (`$ scripts/tools-test.sh`),
without the header, `shell:` and `env:` lines or the output of the other steps; a `FAIL:` line counts as a cause (#692). "No pipeline for this commit" means that
GitHub CI has not finished or that the mirror has not yet received the commit.

**Windows** is automatic, on GitHub: a push on `main` or a version tag
starts `test-windows` (checks) and `dist-windows` (installer) on a
hosted `windows-latest` runner, in parallel with Linux (Git Bash,
`shell: bash`: same scripts as everywhere; on a Windows machine whose Git Bash has `python` but no `python3`, `scripts/python3-fallback.sh`, sourced by `test-all.sh`, makes `python3` run `python`, #627). They are blocking, `publier` waits
for them; on failure, the first errors are set as an **annotation** (readable by
the API without login, see below). No GitLab runner serves there anymore: the
author's machine no longer needs to be on (the old GitLab runner
`windows` and its jobs, #333, are removed). `test-windows` runs the
tests in parallel; only the captures (`egui_kittest` + wgpu) exclude each other
(see below). The job sets `core.longpaths` before the checkout:
without it, `git clean` fails on `.cargo/registry` ("Filename too long").
`test-windows` and `dist-windows` are in the list of
`gitlab-status.py` (#452): their result and failure comment reach GitLab and
`ci-status.sh` like the Linux jobs, and the pipeline status on the AIDevDesk page counts them. On a `feature/**` push they are skipped by their `if`; the reporter posts
them as skipped (and also as skipped, never failed, if GitHub did not list them on
such a ref). `release-linux` and `publier` stay outside the list: their result is
read on GitHub. The GitHub API **without login** is limited to 60 requests per
hour and per address: do not poll it in a loop; beyond that, it answers 403 until
the next hour.

**Tag and mirror.** A tag pushed to GitLab sometimes arrives late on GitHub
(CI starts there only on its arrival). Force the push: mirror synchronization
button, or `glab api -X POST projects/86104040/remote_mirrors/<id>/sync`.

**Package upload.** `scripts/release-upload.sh` passes the token to
`curl` through `-K -` (standard input), not through process substitution: under
Git Bash (Windows) the latter fails (curl code 26). The token never appears
in the arguments of the command.

**Reproducing a Linux failure at home.** The runner (`ubuntu-latest`; `release-linux` uses `ubuntu-22.04`) differs from a
development machine in three ways that have already caused failures:

- **A newer stable Rust** than the machine's (`rust-toolchain.toml` asks for
  `stable`): a new Clippy lint can make `clippy` fail without anything
  having changed. Fix the code, do not pin the version.
  The weekly workflow `toolchain-weekly.yml` (#412) runs beta ahead of time
  (workspace tests, clippy) and the depth-cap tests in release mode on stable
  and beta, so a new compiler is caught before it becomes the stable that
  `ci.yml` uses.
- **No GPU**: the captures (`egui_kittest` + wgpu) look for a Vulkan
  adapter. `ci.yml` installs the software driver `mesa-vulkan-drivers libvulkan1`
  (job `test`).
- **Development packages missing**: `test` compiles `wayland-sys` with
  pkg-config and installs `libwayland-dev`. An error `failed to run custom build
  command for …-sys` signals a missing package: add it to the `apt-get` step
  of the job concerned in `ci.yml`.

To replay in a fresh Ubuntu: an `ubuntu:24.04` container with
`build-essential pkg-config curl git`, `rustup` (minimal profile) and the packages
above, mounting the repository read-only and copying its source elsewhere.
**Put `CARGO_TARGET_DIR` on disk**, never under `/tmp`: it is a tmpfs in
RAM, and a build of the workspace weighs more than 10 GB there.

**Reproducing a Windows compile error at home.** The Windows jobs do not run on
`feature/**`, so code that only compiles on Unix reaches `main` before anything
sees it. Decided on 2026-12-11 to add a local check only if it recurred; it did
(**add a line here each time**):

- #613 (2026-12-10): a test helper of #577 used `std::os::unix` without
  `#[cfg(unix)]`; `test-windows` went red after the merge.
- #659 (2026-12-21): `unused_mut` in `spawn_tied` and Unix-only imports in
  `python_path.rs`, seen by clippy on the Windows VM; CI ran clippy on Linux only.

Since #659 (decision form 659-2) `scripts/test-all.sh` runs
`scripts/windows-check.sh` on every full run on Linux: clippy of the whole
workspace for `x86_64-pc-windows-gnu`, `-D warnings`, with the stubs below, so
the merge waits for it like any test. It fails with the `rustup target add`
command when the target is missing. Measured on 2026-12-21: 1 min 45 the first
time in a worktree, then seconds; 1.5 GB in `target/x86_64-pc-windows-gnu`. It
does not see the `cfg(windows)` branch of a build script (`stokesforge-app/build.rs`
runs for the host): the real runner still does. A red `test-windows` after the
merge stays possible for what only runs there; an AIDevDesk module that opens an
issue after three red runs in a row is requested in askrzypczak/aidevdesk#7.

The errors show on Linux with a type check for the Windows target. It does not
link, so a stub that writes empty files can stand for the missing C compiler
(about 1 min; no test runs):

```sh
rustup target add x86_64-pc-windows-gnu
stub="$(mktemp -d)"
printf '%s\n' '#!/bin/sh' 'prev=' 'for a; do [ "$prev" = -o ] && : > "$a"; prev=$a; done; exit 0' > "$stub/cc"
printf '%s\n' '#!/bin/sh' 'for a; do case "$a" in *.a) : > "$a";; esac; done; exit 0' > "$stub/ar"
chmod +x "$stub/cc" "$stub/ar"
CC_x86_64_pc_windows_gnu="$stub/cc" CXX_x86_64_pc_windows_gnu="$stub/cc" AR_x86_64_pc_windows_gnu="$stub/ar" \
  cargo check --workspace --tests --target x86_64-pc-windows-gnu
```

**Room for the heavy tests of `stokesforge-app-state`** (#342). Three tests
write the "heavy project" of `tests/shell.rs` (`heavy_formula_project`, 150
columns of 200,000 values, about 240 MB) in `tempfile::tempdir()`, hence
under `TMPDIR`: `saving_during_a_heavy_recalculation_clears_the_unsaved_mark`,
`a_dead_session_raises_one_blocking_alert_with_a_recovery_copy` and
`autosave::during_a_recalculation_the_deadline_is_skipped`. About 1 GB must be free
in `TMPDIR`; on a full `/tmp` (`Disk quota exceeded`), set `TMPDIR` on
disk. The application reports the error instead of losing data: this is
not a bug. The assertions of these tests join the messages of the status
bar (`status_messages`), where the write error is read. The size of the project
is not reduced: it sets the duration of the recalculation that the tests observe
(wait of 200 ms exceeded).

**Keeping the two CIs in agreement.** Every command changed in `.gitlab-ci.yml` or
`ci.yml` is carried over to the other (see the table above). A new Linux
job is also added to `JOBS` in `scripts/gitlab-status.py`, otherwise its
result is not published. Known exception: `release-linux` and `publier` do not
appear there; their failure is read on GitHub (annotations readable by the API
without login). The Windows jobs are in the list since #452.

### GitHub results visible in GitLab

`.github/workflows/gitlab-status.yml` triggers when `CI` is finished,
even on failure or after cancelation. `scripts/gitlab-status.py` publishes the
statuses `github-actions/<job>` on the tested SHA, in the same GitLab
pipeline, with a link to the GitHub logs of each job. The results
arrive after the whole CI has ended; the logs and artifacts
stay on GitHub. Old pipelines are not corrected retroactively.

A failed `robustness` reproduction is marked `skipped`, with the description
"Non-blocking failure of the reproductions": the external statuses API offers
no `allow_failure` parameter. The other failures are red, a cancelation
stays canceled, and a missing job is never declared successful.

For a failed job, the status description gives the faulty step and the
first cause read in its GitHub log (`rustc`/`clippy` error with its
file, test panic with its message, script error), truncated to 255
characters. The log is read with `GITHUB_TOKEN` (`actions: read`); if it is
unavailable, the step alone is published, and the report never fails because of it.

The same failure is also posted as a **comment on the GitLab commit**: about
fifty lines around the first cause (10 before, the rest after) and
the link to the full log. Read with
`glab api projects/86104040/repository/commits/<sha>/comments`, like the
statuses by GraphQL (the REST API does not list external statuses):
`pipeline(iid){stages{nodes{name jobs{nodes{name status detailedStatus{label}}}}}}`.

When `licenses` succeeds, the report `THIRD-PARTY-LICENSES.txt` (GitHub artifact
`third-party-licenses`) is deposited in the GitLab generic package registry:
package `third-party-licenses`, version = first 12 characters of the SHA.
A file of about 600 KB per push of `main` consumes the storage quota of the
project; the full logs are deliberately not deposited. GitHub download
redirects are followed without sending the token again. A refused comment or
deposit is reported on stderr without failing the
report: the statuses are already published.

The reporter ignores pull requests and forks, and reads its script from
`main`, never from the code of a PR. It also ignores an attempt for which a more recent
rerun exists. A publication outage makes the workflow
`GitLab results` fail on GitHub, without turning the test results.

The GitHub repository `Marek9935/StokesForge` and the GitLab project identifier
(`86104040`) are written in `scripts/gitlab-status.py` (`REPOSITORY`, `GITLAB`),
in `gitlab-status.yml` (condition `github.repository`) and in
`scripts/ci-status.sh`. Renaming either repository requires changing them.

**Maintenance.** The GitLab project token of the GitHub secret `GITLAB_RELEASE_TOKEN`
(Developer role, scope `api`; package upload and creation of the
release, #333) also **expires**: after the deadline, `release-linux`, `dist-windows`
and `publier` fail. Recreate it in GitLab (`Paramètres > Jetons
d'accès`) and replace the secret. The GitLab token `github-ci-status` **expires**: at its deadline,
`GitLab results` fails on GitHub ("Reporting to GitLab failed") and no
status arrives anymore. Create a new token (step 1) and replace the secret
`GITLAB_STATUS_TOKEN` (step 2). The GitHub token of the mirror (step 0) **also expires**
(created on 17 October 2026, deadline 17 October 2027): after that time, the mirror
no longer pushes and CI never starts. Regenerate it on GitHub (`Regenerate
token`), then paste its value again in the GitLab mirror. A missing right (especially
`Workflows`) has the same effect: the mirror fails silently on the GitHub side.

Initial configuration (once only):

0. **GitLab → GitHub mirror.** On GitHub, create a **fine-grained** token
   (`Settings > Developer settings > Personal access tokens > Fine-grained`),
   limited to the single repository `Marek9935/StokesForge`, with these rights:
   `Contents` read and write, **`Workflows` read and write** (without it,
   GitHub refuses any push that touches `.github/workflows/`), `Metadata` read
   only (mandatory). In GitLab, `Paramètres > Dépôt > Dépôts miroirs`
   (`Settings > Repository > Mirroring repositories`): direction "Push"
   to `https://<utilisateur>:<jeton>@github.com/Marek9935/StokesForge.git`
   (GitLab then hides the credentials). The synchronization button of the
   line forces an immediate push. On GitHub, `main` must be the default branch (a `workflow_run`
   triggers only from it) and `Settings > Actions > General` must allow
   actions.
1. In the **GitLab account settings**, create a dedicated personal token
   (`Access > Personal access tokens > Legacy token`), named
   `github-ci-status`, with scope `api` and an expiration date. The account must
   be able to publish statuses in the StokesForge project. A project token
   with Developer role and scope `api` can be used if the plan allows it.
2. In the **settings of the GitHub repository** `Marek9935/StokesForge`, open
   `Secrets and variables > Actions > New repository secret`. Exact name:
   `GITLAB_STATUS_TOKEN`. Value: the GitLab token, typed directly here.
   No token is committed or asked for in the conversation.
3. Push a GitLab commit and wait for its mirror, or rerun GitHub CI.
   The workflow `GitLab results` then publishes the states in
   `GitLab > Build > Pipelines`, stage `external`.

Reporter tests, without network or real token:
`python3 scripts/gitlab-status-test.py` (also run by the `fmt` job, with `scripts/release-notes-test.sh`, which tests `release-notes.sh` and `versions-aligned.sh` on a fake repository). They cover the results, the
tolerated reproduction (including a failed step under a tolerated conclusion),
cancelations, absent jobs, excluded PRs/forks, old
attempts, pagination, pipeline selection and HTTP retries.

## Intermittent tests (#447)

`a_missing_default_folder_gets_a_note_and_an_existing_one_does_not` (`crates/stokesforge-app/src/app/preferences_window.rs`) failed once on CI, on `main` at `f6a4c832` (2026-11-04), and never since. It was never reproduced: 40 runs alone, 10 runs of the whole library on 2 cores, 17 runs on 1 core with up to 150 concurrent programs, 0 failures.

Measured on 2026-11-05 through `scripts/ci-status.sh`: of the 67 commits after `f6a4c832`, 7 have a `test` result, all green; of the 63 after `fe450cb1` (which added the diagnostics), 6 have one, all green. The other commits have no CI run (only pushed commits get one).

Ruled out: the process-wide language (no in-memory test leaves English), an overwritten setting (preferences are in memory), environment variables. Weakened: a wait that was too short (it counted frames, so it slowed down with the machine; it now waits up to 30 s of real time).

If it comes back: read the failure message in the CI log. It gives the duration, the frame count, the page on screen, the saved folder and the state of the disk probe. Then reopen #447 with that message. Do not loosen the test before reading it.

## Local build queue and build modes (#476)

On the development PC, builds and heavy scripts go through AIDevDesk's machine-wide build queue (AIDevDesk's `docs/build-queue.md`; skill `aidevdesk-builds`): `cargo` through its shim, the scripts listed under `[buildq] heavy` of `.aidevdesk.toml` by themselves (`scripts/buildq.sh`, sourced at their top, runs them again as `aidevdesk run --heavy -- <script>` when AIDevDesk is installed; without it, in CI, inside a queued job or with `AIDEVDESK_BUILDQ=off` they run as they are). A command the user types in a terminal starts at once; agents wait their turn in the mode the user chose (Full AI, Development, Background). `AIDEVDESK_BUILDQ_CLASS=small|big|low` sets the class of a call (`test-all.sh` lists the tests in `small` for its trim). The measurements of `scripts/perf/` are not queued: they want a quiet machine, not a slot beside agent builds. CI never has the queue.

**Template target (#523), AIDevDesk module `cargo-template`.** A fresh worktree compiles about 10 minutes cold (11 more for a release) and a target reaches 47 GB (on disk, `du` overcounts: the volume is XFS with reflink, `df` tells the truth), so the module keeps a build of `main` and copies it (`cp --reflink=auto -a`, never hard links: cargo rewrites fingerprints in place) into every new worktree at `aidevdesk git start`. Its four commands are the agents' own (`nextest run --workspace --no-run`, `clippy --workspace --all-targets`, `build -p stokesforge-app`, `test -p stokesforge-app --release --lib --no-run`; no doc tests: cargo refuses `test --doc --no-run`, #526), with JSON messages so a sweep deletes what they did not list; it refreshes in class `low` when `main` moves, prunes idle worktrees (3 days: `debug/incremental` and `release`), and copies only above 40 GB free (settings in `.aidevdesk.toml`). The copy is a reflink on the dev volume: free at copy time; but the first test build of a fresh worktree rewrites the workspace crates (measured 2026-12-19: 51 of 53 GB rewritten in one worktree, 49 of 52 in another), so count about 50 GB of real disk per active worktree. An interrupted copy leaves `.target-copying/` (ignored by git), removed by the next copy or prune. **Trim.** After a FULL green `scripts/test-all.sh` on a clean tree (never a short or red run; `SF_NO_TRIM=1` skips) it lists the tests with a no-op `cargo nextest run --workspace --no-run --cargo-message-format json` (class `small`) and runs `aidevdesk cargo-template trim <checkout> <log> --incremental`: the unlisted test-binary units go, `release/` never, `debug/incremental` is emptied too (1 to 6 GB per worktree; measured 2026-12-20, the next rebuild of the app took 43 s instead of 22 s, once). A shared `CARGO_TARGET_DIR` is ruled out (concurrent builds of different heads serialize on cargo's lock and invalidate each other).

`scripts/wait-for.sh [--pid PID] [--lines N] <log> <regex> [timeout_s]` waits for a log marker without polling (`tail -n +1 -F` piped to `grep -E -m1`, no `pgrep`, no `sleep`): exit 0 match, 1 timeout (default 540 s, clamped to 590 s), 2 usage or bad regex, 3 the `--pid` process ended; it prints the match or the timeout and the last lines of the log. Tested by `bash scripts/wait-for-test.sh` (`fmt` job).

`scripts/hooks/bash-guard.py` (#699) is the PreToolUse hook of the Bash tool, wired in `.claude/settings.json`: it refuses `cargo build|test|nextest|clippy`, `scripts/test-all.sh`, `aidevdesk test`, `scripts/manual-screenshots.sh` and `aidevdesk stokesforge screenshots` run in the foreground (the build queue holds them and a foreground command is cut at 10 minutes), `pgrep -f` / `pkill -f` and `while`/`until` loops that `sleep`, and `git worktree add` of a folder outside the worktrees folder `_<project>/` beside the main checkout (R7 of form 699-2: a temporary or prototype worktree is allowed there). Only words in command position count (quoted text and heredoc bodies never do); a bad input lets the call go on. Tested by `python3 scripts/hooks/bash-guard-test.py` (`scripts/script-tests.sh`). `scripts/hooks/read-only-guard.py` (#695) is a second PreToolUse hook on Bash, declared in the `hooks:` frontmatter of the read-only agents `perimetre` and `recherche` (not in `settings.json`, so it binds only them): it allows only an allowlist of read commands (`rg`, `ls`, `cat`, `sed -n`, `git log|show|diff|grep|blame|ls-files|status`, `glab issue view|list`, `cargo metadata`...) joined by pipes, `&&` or `;`, refuses every other command, redirection to a file, substitution and env assignment, and fails closed (an input it cannot parse is refused; a missing script exits 2). Tested by `python3 scripts/hooks/read-only-guard-test.py` (`scripts/script-tests.sh`), which also checks that every agent holding `Bash` declares the hook and that the commands the agents name are accepted. One exception, named in the test: `codeur` (#762), the implementer, which writes; the test pins its model, its tool list and the absence of an `effort` key. The frontmatter hook itself is proven by hand, not by a test. The same settings deny the `EnterWorktree` tool (it writes under `.claude/worktrees/`) and ask before an edit under `assets/logo/`.

What it changes for tests and for reading times:

- **Time-sensitive tests** (those that measure a duration, #447, #469) may fail while the PC is busy or the mode is `background`. Read the failure first (its message gives the measure); do not loosen a test up front.
- **The queue wait counts** in `time-report.py`'s "cargo test" and build time.
- **Foreground limit**: a foreground Bash command is cut at 10 minutes, waiting included. A heavy cargo goes in the background with its log in a file.
- A trial's build (`scripts/try.sh`, typed by the user) starts at once: it does not wait behind agent builds.
- The build runs at the slice weight, not `nice`: an unprivileged process cannot lower its nice value again, so a build could not return to full speed when the mode changes.

## Server thread (#475)

`stokesforge-app-state/tests/shell.rs`, mod `autosave`: `the_server_tick_hands_back_a_job_at_the_deadline_and_finishing_marks_clean`, `a_result_arriving_after_new_project_is_discarded`, `quitting_during_a_job_waits_for_it_with_a_message_and_leaves_no_slot_file`, `quitting_with_no_job_does_not_wait`, `an_idle_tick_changes_nothing_and_gives_the_time_left`, `a_recalculation_ending_is_collected_by_the_tick`. `stokesforge-app/src/app/server.rs` (tests, injected clock, counting waker): the autosave written with no root pass, the thread never waiting for the UI, idle ticks waking nobody, a recalculation collected with no root pass and exactly one wake, a pass with a detached graph ending while the thread ticks (embedded viewports; fails if a window callback takes the shared lock), exit releasing the guard before joining; L6: `a_finished_import_is_applied_by_the_thread_and_opened_by_the_next_pass` (no root pass, one history entry, next pass opens the workbooks once), `the_import_commands_run_with_the_lock_released` (a second thread takes the lock while the import is being applied and sees the session revisions advance), `a_dead_server_thread_is_replaced_by_the_paint_pass_with_one_warning` (a panicking clock; the fallback runs a recalculation to the end, the warning is said once), and the randomised stress `the_server_thread_survives_random_passes` (seeded xorshift, `SF_STRESS_SEED`; the thread's clock jumps a period per pass; edits, undo, redo, columns, rows, workbooks, Save and imports through the app path; watchdog against a deadlock; the thread does not panic; undo then redo restores the project; the last recovery copy reloads equal to the project; one slot file) with its long `#[ignore]` variant `the_server_thread_survives_many_random_passes` (12 seeds x 1500 passes). `a_ui_edit_during_the_import_macro_is_refused_and_never_joins_the_entry` (the import runs on `with_new_identity()`; a UI edit meanwhile gets the `error-command-foreign-group` refusal, as during a script; witness: the UI sender accepts the edit), `the_served_app_waker_unparks_the_server_thread` (witness: no `set_waker` in `ServedApp::new`); a thread that fails to spawn is treated like a panic (same warning, fallback polls), not tested because spawn cannot fail without a production seam. App state: `a_finished_import_is_applied_by_the_tick_in_one_history_entry`, `an_import_taken_by_the_tick_is_not_applied_twice_by_the_paint_pass`; python feature (`scripts/python-test.sh`): `script_panel::the_end_of_a_script_calls_the_waker_after_the_reply_is_sent`. Witnesses (each fails when broken): Quit not waiting; no fallback polls; warning not marked as told; import never taken by the tick; commands run under the lock; orphan slot file not removed; exit keeping the guard; no generation check (unit test only); no wake after the script reply. Guards (`stokesforge-app/tests/guards.rs`): `the_background_polls_and_the_wake_live_only_in_the_server_module`, `the_server_thread_never_blocks_on_the_lock`. Each was proved by mutation; the lists of witnesses are in the commit message of #475.

Windows stress (#475, step 2, L6), `stokesforge-app/src/app/window_stress.rs`: `random_window_passes_keep_the_invariants` (in every run, about 3 s in debug: one seed on the Wayland path where the windows close themselves, one on the root path) and `slow::many_random_window_passes_keep_the_invariants` (`#[ignore]`, 12 seeds x 600 steps, about 2 minutes; `cargo test -p stokesforge-app --lib window_stress::slow -- --ignored`). The root, up to three detached graphs and a detachable second workbook play seeded random steps (graph gestures that mutate, Ctrl+Z/Y/S in a random window, painted pointer passes, a dialog opened from the root or from a graph then Cancelled, detach, Reattach and Close by flag, pass of the window, pass of the root or the OS cross, edits of the DOCKED workbook, the second workbook detached, reattached and closed, digits typed in it and in the docked one, a press in another window that must end the entry, a root macro with no dialog that meets a click committing the detached entry, stale echoes of closed ids, long stretches with the root covered) while the real server thread ticks (the clock jumps a period per step). Checked after each step: a watchdog against a hang, no thread panic, no tab both docked and detached, the application's list of open windows is the detached ones, a live closure for each after a root pass, an action of a window pass applied by that very pass (refused with a band under a dialog), Cancel gives the tree and the history back, a closed id is never woken, at most one entry open in the whole application, a press in a graph window or in the detached workbook ends the entry held elsewhere (no dialog), no cell commit absorbed into a macro the root holds; at the end undo-all gives the initial tree and the last recovery copy reloads equal to the project. `SF_STRESS_SEED=<n>` replays a seed (printed on failure). L3 adds the panels: detach, Reattach (flag, OS cross, View) and View hiding; Project Manager row click (the application's selection holds at once) and a new folder with a half-typed name ended by a click elsewhere; the Object Manager showing the selection a gesture of the main window made; the console Run key (refused under a dialog); a press in a panel ending the entry held elsewhere; the panels join the window lists of `Rig::check`. A panel painting from a copy fails `panel_object_manager` (witness). Witnesses (each fails when broken): the window's actions never applied by its own pass; a viewport closure locking while the root holds the guard (panic of the helper, or the watchdog without it); Reattach leaving the id in the detached list; a write waking the id of a closed window; the sender identity of the detached workbook left out (`WindowIdentity::enter` not swapping); the commit on a press elsewhere dropped.

## Time report (#452)

`python3 scripts/time-report.py [--since DATE] [--until DATE] [--logs DIR] [--power FILE] [--json]` says where the working time of the Claude sessions goes: per activity (model, tool, cargo test, wait for the user, wait for CI, ...) and per issue. Dates are UTC (`2026-10-31` or `2026-10-31T20:00`). `--logs` defaults to the session logs of this repository's main checkout. Privacy: the logs are private, the tool prints aggregates only (hours, counts, issue numbers), never a prompt, reply, command, title or description; a malformed line is skipped silently.

`--power FILE` is a JSON object `{"suspend": [[start, end], ...], "off": [[start, end], ...]}` in epoch seconds; time spent suspended or off is taken out. Without it the windows are read from `journalctl` (suspend entries, gaps between boots); if neither is available the report says so.

Limits to remember when reading it:

- A background task that ends with no notification is not counted as running; its time falls into another category.
- "Wait" includes `AskUserQuestion` and the wait of a session just opened.
- The reason for a wait (form, trial, CI, ...) is a heuristic: the first classifier was right on 25 of 40 sampled waits in the #452 audit. Treat it as an order of magnitude.
- "cargo test" includes the compilation.

The study was a baseline: re-measure around 2026-11-18 to see what #452 changed.

## What to know before writing a test

- A test that compares two paths needs a **witness** that must differ.
- The interface language is a process global and tests run in parallel: a
  lib test (`#[cfg(test)]` in `src/`) never switches it (`set_language`, or
  `test_language` with another language than English: the arch-guard refuses it,
  #729); a test of another language goes to the `language` binary of
  `stokesforge-app-state` (or reads a catalog through `build_loader`). A test
  that asserts a text of a given language
  through `tr!`/`error_message`, takes `let _language =
  i18n::test_language(Language::English);` for its whole body (never a local
  mutex, never a bare `set_language`). A test that does not care takes nothing.
- A cap that looks like a bug is probably not one: the
  caps and counters already decided are documented where their
  constant is, and listed in
  `docs/archive/rustrewrite/questions-ouvertes.md` §11.
- **Screenshots** (`harness.snapshot`, `egui_kittest`, references in
  `crates/*/tests/snapshots/`): the references come from **Linux**. Another
  graphics driver rasterizes thin text differently at the pixel level (seen
  under Windows: `preferences_proto_analysis`, 1 pixel over the threshold out of 573
  differences). `kittest.toml` at the root sets the tolerance per system: Linux
  keeps the strict default (threshold 0.6, 0 pixels over the threshold), Windows and macOS
  tolerate `max_failed_pixels = 10`. A real regression touches
  hundreds. **Never** regenerate a reference (`UPDATE_SNAPSHOTS=1`) outside
  Linux: it would stop matching CI. A capture failure is a
  `panicked` at the `Drop` of the bench, not a crash; the test leaves `*.new.png` and
  `*.diff.png` next to the reference (not to be committed).
- **Captures in parallel under Windows**: two simultaneous wgpu instances
  crash the software rasterizer `d3d10warp.dll` (`0xc0000005`, #333; faulty
  module read in the Windows event log, three times, one of them on the
  user's machine). Any test that calls `snapshot` first takes
  `screenshot_lock()` (`app/preferences_proto.rs`); a new capture file
  must share this lock (move it to a common module).
- The interface language is a **global** state of the process
  (`i18n::set_language`): a unit test that must paint in a
  given language (`en`, `en-XA`) reruns in a subprocess with `STOKESFORGE_LANG`
  set, and checks that the child did paint in this language (model:
  `each_tab_draws_in_english_and_in_the_pseudo_locale`,
  `src/app/plot_settings.rs`, #119; also `the_role_badge_fits_in_the_pseudo_locale`,
  `stokesforge-import-wizard/src/origin_body.rs`, #729).
  Second user of the pattern: `src/app/layout_sweep.rs` (#521) sweeps the
  dialogs that open with a bare action (Graph Properties pages, Essentials with two layers, and every layer, axis and sub-tab of its tree,
  #686, Preferences,
  Shortcuts, Formula Functions, About, Status history) and the shell in `en`,
  `fr` and `en-XA`; `en` and `fr` fail on a text that is elided or cut by its
  clip rectangle (known defects in `KNOWN_FAILURES`), `en-XA` only counts.
- A number typed for one layer and a pick of another layer in the tree of the
  Graph Properties window: `a_number_typed_for_one_layer_never_reaches_another_when_the_layer_is_picked`
  (`src/app/plot_settings.rs`, #521).
- An egui menu is tested really opened (click on its title), and is read
  in the accessibility tree that egui publishes (`ctx.enable_accesskit()`,
  `platform_output.accesskit_update`): label, disabled state, checked box
  and rectangle of each entry, without assuming a position or comparing a
  color (model: `entries`, `src/app/menus.rs`, #122).
- Accessibility (#170): layer badges and window handles
  publish their name and role through `Response::widget_info`. The tests of
  `graph_window.rs` read the number and the two selection states of the
  badges; those of `window_chrome.rs` read the eight directions of the
  floating and detached handles. Removing the publication of a surface must
  fail its test: an assertion on an empty list is not enough.
- In `stokesforge-app` and `stokesforge-app-state`, a test follows the code it tests (#115): a
  decision of `AppState` in `stokesforge-app-state/tests/shell.rs` (compiles without egui), a painted gesture in the module
  `tests` of its surface (`src/app/<surface>.rs`); that of `app.rs` tests
  only the orchestration (panel order, deferred application,
  confirmations, global shortcuts, window restoration). A test
  helper that several surfaces would copy (context with fonts and theme,
  egui image, key, three-frame click, painted text, `xy_columns`) lives
  in the crate `stokesforge-ui-testkit` (#128, #669: dev-dependency only, egui and core types in and out, never a widget-kit type), imported by name; what mounts a `StokesForgeApp` (`bench`) stays in `src/app/test_support.rs`; a helper specific to
  one surface stays `pub(in crate::app)` in the test module that carries it
  (`graph_window::tests::graphe`, `project_manager::tests::click_at`). An
  assertion of emptiness ("the table is emptied") needs the witness that shows that
  the table was full before (model:
  `ctrl_n_confirms_and_forgets_the_views_of_the_previous_project`, #123).
- A test does not dispatch an action that writes the machine's `preferences.json`
  (`SetObjectManagerOpen`, `SetObjectManagerShowTexts`…): it sets the
  state in memory (`AppState::set_object_manager_open_for_test`), or only
  checks the pushed action. To exercise the setting actions (#139),
  `AppState::new_with_preferences` injects a `Preferences::load_from` on
  a file of a temporary folder, without modifying the global environment.
- Rule (#250): a test never writes to the real preferences. The unit
  tests of `stokesforge-app-state` have none (`default_path` returns `None`
  under `cfg(test)`); those of `stokesforge-app`, which build an `AppState` with
  `new`, have none either thanks to the `test-support` feature, which the
  dev-dependency of the app enables (`cfg(test)` does not cross the boundary of the
  crate, #263; removing the feature fails
  `stokesforge-app/tests/preferences_isolation.rs`); the integration tests
  (`tests/`) build their
  state with `AppState::new_with_preferences(…, Preferences::load_from(None))`,
  never `AppState::new` (guard in `stokesforge-app/tests/guards.rs`, which reads
  the two `tests/` folders). The write of the file
  is atomic (temporary + rename).
- No import template exists in production code (#378). Tests that need some
  copy `test/import/test_recipes.json` (a `RecipeStore` file) into their
  redirected configuration folder as `import_recipes.json`; the others leave
  it empty.
- A test does not read the machine's import templates or recent files either
  (`import_recipes.json`, `import_recent.json`): a saved template "Jasco"
  came before the template that recognizes the file and made the automatic choice fail
  (#195). It redirects the configuration folder to a temporary
  folder by setting `STOKESFORGE_CONFIG_DIR` **and**
  `XDG_CONFIG_HOME` (#332: `directories` honors only the latter,
  and only under Linux; under Windows the tests wrote to the real
  `%APPDATA%\StokesForge\config\` and fought over the file, "Access is
  denied") — under a lock if the test restores the values
  (`stokesforge-import/src/store.rs`, `tests/test_recipes.rs`,
  `stokesforge-app-state/tests/shell.rs`), or once per process
  before any bench (`hermetic_configuration`,
  `stokesforge-script/tests/script.rs`; `isolated`,
  `stokesforge-cli/tests/import.rs`). Single rule `config_dir`; pure forms
  `config_dir_from`/`recovery_dir_from` tested without `set_var`
  (`stokesforge-import/src/config_dir.rs`, proven mutants: empty filter,
  `recovery` suffix, variable ignored, `data_dir` replaced by `config_dir`);
  end to end, `the_isolation_redirects_the_config_folder_and_saving_writes_there`
  (`shell.rs`, proven mutant: `ProjectDirs` put back in `store.rs`).
  Known limit: `UserColors::load()` (`state.rs`) has no `cfg(test)`
  isolation, a test that saves a user color would write to
  the real `couleurs.json`.
- `stokesforge-clipboard` (#149): the decision of X11 answers (`x11::answer`) and the Windows/macOS format names are tested without a server; the X11 offer is tested against a **real server** (`tests/x11.rs`, `#[ignore]`, `DISPLAY` required, XWayland is enough: `cargo test -p stokesforge-clipboard --test it -- x11:: --ignored`). Windows is tested likewise against the **real clipboard** (`tests/windows.rs`, `#[ignore]`, interactive desktop required: `cargo test -p stokesforge-clipboard --test it -- windows:: --ignored`; witness: a `windows_format_name` that returns the MIME for PNG fails the read-back of the "PNG" format). Wayland and macOS have no automatic test: Wayland requires a compositor and a real input (serial), macOS is only compiled (`cargo check --target …`). An X11 test of a recipient does not test `response_type` of a `SelectionNotify`: an event coming from `SendEvent` carries the bit 0x80.
- Tests and their comments are in English, like the rest of the repository.

**To read**: `stokesforge-robustness/src/lib.rs` (the index of the batteries), then the
head of the targeted `b*` file.

## Re-split of interface functions (#124)

The surface benches keep the same events and rectangles: menus,
grid (since #700 two benches: the grid alone in a 700 x 420 frame in `stokesforge-grid/src/grid/tests.rs`, with the scroll-bar strips computed by the bench and the `GridInputs` set by hand, for the tests that name a private item of the grid; and the real workbook in `stokesforge-app/src/app/workbook_grid_tests.rs`, the screen proof: dialogs, Project Manager focus, open graphs, tab strip), properties pages, import window, Object Manager and tab
strip. The added cases check in particular the range targeted by the type
menu, the keeping of the format parameters, the layer and series actually
edited, the independent collapse of the tree groups and the order of the callbacks.
The detached callback of the workbook collects its close before its
application by the root; a note and a matrix never detach (#473).

In `app.rs`, the extracted phases are also tested directly: a
confirmation empties the collected actions, stops the dispatch of those that
follow, and a plot command without effect opens no tab. In
`window_stack.rs`, hiding a graph keeps its place but skips content and
geometry publication; the visible witness finds them again.

The new cases are tested by temporary mutations removed before
delivery. The before/after comparisons of egui shapes (text, positions,
colors, clipping) complete the gesture tests; they do not replace an
interactive validation of detached OS windows or native pickers.

## Series groups (#196, #197, #209)

Gestures go through egui events, never through a direct call of the
`PanelSpec` method they trigger: a test that calls
`set_series_group` itself does not see the editor lose its series.

| Mutant (what is broken) | Seen by |
|---|---|
| the list selection no longer chooses the page (header pick sets only the series) | `the_list_selection_chooses_the_group_page_or_the_curve_page` (`graph-properties/curve_settings.rs`) |
| the list's Move Up / Down always `move_series`, even on a group page | `the_list_buttons_move_the_selected_group_or_the_selected_series` |
| a group page that shares the target key of its first member | `a_width_typed_on_the_group_page_reaches_every_member_and_not_the_reverse` |
| the bar rows drawn on the group page | `the_group_page_has_no_color_bar_rows` (`graph-properties/curve_settings.rs`) |
| the Breaks block shown with a single group on the bar | `the_breaks_block_is_for_two_groups_on_the_bar` (`app/plot_settings.rs`) |
| a stale `selected_group` after the group is gone | `a_group_removed_under_the_draft_gives_the_page_back_to_a_curve` |
| the `SeriesGroup` arm of `OpenObjectProperties` leaves `selected_group` empty | `object_manager_properties_choose_the_group_page_or_the_curve_page` (`stokesforge-app-state/tests/shell.rs`) |
| `membership_editor`: the selection no longer follows the moved series (`*index = moved` removed) | `the_dropdown_joins_a_group_and_the_editor_follows_the_series` (`graph-properties/curve_settings.rs`) |
| graph: the "group selected" branch skipped, Del targets the first series | `shortcuts_of_a_selected_group_target_the_group` (`app/graph_window.rs`) |
| Ctrl+↑/↓ without the `can_move_group` bound | same |
| F2 no longer opens the group rename | same |
| `.stf`: empty group names kept on load | `an_empty_group_name_is_dropped_at_load` (`stokesforge-persistence/src/convert.rs`) |
| `.stf`: `#[serde(default)]` removed from `group_names` (old file unreadable) | `a_layer_without_group_names_reads_back_with_its_groups` |
| the `many` gate of the Group entry removed: the entry shows with a single curve | `the_group_entry_needs_two_selected_curves` (`app/object_manager_ui.rs`) |
| the `surface` gate of the Group entry removed: it shows on the figure's right-click and under Graph › Selection | `the_group_entry_is_offered_in_the_object_manager_only` (`app/object_manager_ui.rs`) |
| an empty title listed, linked texts listed without the toggle, or a hidden one not listed (#738) | `linked_texts_are_listed_in_order_only_with_their_toggle` (`app-state/src/object_manager.rs`) |
| a title row not marked, or the Delete key lost with "Titles and Legend" collapsed (#738) | `a_selected_linked_text_marks_its_row`, `delete_with_the_titles_category_collapsed_hides_the_title_not_the_layer`, `a_click_on_a_title_row_selects_the_text_in_the_figure` (`app/object_manager_ui.rs`) |
| the layer or graph box leaving the listed titles alone, or reaching them with the toggle off (#738, #173) | `object_manager_layer_box_hides_its_titles_in_one_step`, `object_manager_linked_texts_follow_their_toggle` (`app-state/tests/shell.rs`) |
| the category box ignoring its rows (#738) | `object_manager_titles_header_box_shows_every_title_in_one_step` (`app-state/tests/shell.rs`) |
| the Delete key sending `RemovePlotObject` for a linked text, toggling its visibility, or ignoring the `typing` guard (#738) | `delete_hides_a_linked_text_and_keeps_its_content` (`app/graph_window.rs`), `delete_in_the_object_manager_hides_a_title` (`app/object_manager_ui.rs`) |
| Hide of a set limited to groups (#738) | `hide_on_a_text_of_a_set_hides_the_set_in_one_step` (`app/object_manager_ui.rs`) |
| `same_selection` comparing panels for linked texts, or ignoring them for the others (#732) | `ctrl_click_gathers_titles_and_legends_across_layers` (`render-egui/tests/interaction.rs`), `a_text_and_a_shape_can_be_selected_together_but_not_a_curve` (`object_ref.rs`) |
| Ctrl or a double-click dropping a set of titles (#732) | `ctrl_on_empty_space_or_drag_keeps_a_set_of_titles`, `a_double_click_on_a_title_of_the_set_keeps_the_set` (`render-egui/tests/interaction.rs`) |
| a resize handle on the lead of a set of titles (#732) | `a_set_of_titles_has_no_resize_handle` (`render-egui/tests/interaction.rs`) |
| Delete, Hide or Reset Position of a set of titles acting on the lead alone (#732) | `delete_on_a_set_of_titles_hides_them_all_at_once`, `the_menu_of_a_set_of_titles_resets_and_hides_the_set` (`app/object_manager_ui.rs`) |
| the drag of a set of titles sharing one transform, lost to a hidden member, or taking the wrong press point (#732) | `dragging_a_set_of_titles_moves_each_by_the_same_pixels`, `a_hidden_title_does_not_break_the_set_drag` (`render-egui/tests/interaction.rs`) |
| the Format bar on a set of titles writing one action per text, touching the legend with Bold, or reading the lead alone (#732) | `a_format_on_a_set_of_titles_is_one_action` (`app/format.rs`) |
| the axis titles of a set out of the list's order (#732) | `clicks_on_title_rows_build_a_set_across_layers` (`app/object_manager_ui.rs`) |
| a right-click on a title of a set dropping the set (#732) | `a_right_click_on_a_title_keeps_the_set_inside_and_replaces_it_outside` (`app/graph_window.rs`) |
| Bold, Align or Color on a set reaching a member that should not change (#732) | `bold_on_a_set_of_titles_follows_the_lead`, `align_and_color_on_a_set_of_titles_reach_what_can_take_them` (`app/format.rs`) |
| no missing-face message for a font given to a set (#732) | `a_font_on_a_set_of_titles_says_the_missing_face` (`app-state/tests/shell.rs`) |
| a set of titles deselected by Undo or Redo (#732) | `a_moved_set_of_titles_stays_selected_through_undo_and_redo` (`app/object_manager_ui.rs`) |
| title rows left out of the click rule or of its reading order (#732) | `clicks_on_title_rows_build_a_set_across_layers` (`app/object_manager_ui.rs`) |
| the `grouped_selection` arm of `dispatch_action` removed: the grouped curves stay selected instead of the new group row | `grouping_selected_series_selects_the_new_group` (`app/object_manager_ui.rs`) |
| the segment of a group emptied by `GroupSeries` stays on the bar, or its name or gradient stay stored | `grouping_members_of_a_group_takes_them_out_of_it` |
| the sort of `sources` dropped in the `GroupSeries` handler (C before A) | `grouping_selected_series_is_one_undoable_edit` (`stokesforge-app-state/tests/shell.rs`) |
| `reorder_by_slots` no longer drops the colour-bar segment of a group that regrouping emptied (#720) | `emptying_a_group_by_regrouping_drops_its_segment` (`stokesforge-plot/src/panel.rs`) |

## Copy/paste of cells (#259)

| Mutant (what is broken) | Seen by |
|---|---|
| `tsv::needs_quotes` always false (plain `join("\t")`) | `stokesforge-core/src/tsv.rs` (round trip tab, line break, quote); `a_multiline_text_cell_pastes_into_another_session_without_shifting_anything` (`stokesforge-app-state/tests/shell.rs`) |
| `decode` without quote handling | same + `a_single_multiline_text_cell_pastes_as_one_cell` |
| `decode` without `\r\n` | `a_windows_spreadsheet_ends_its_rows_with_crlf`, `external_clipboard_from_text_reads_the_spreadsheet_format` |
| `cell_copy_text_in` that removes `MISSING_TEXT_DISPLAY` afterwards | `a_typed_non_breaking_space_survives_copy_and_paste` |
| absent cell read as empty (`unwrap_or("")`, no more `value_block_keeping_absent_cells`) | `a_pasted_row_shorter_than_the_others_keeps_the_existing_cell`, `a_short_row_pasted_over_a_mixed_column_keeps_its_cell_in_one_undo` (#311) |
| present and empty cell treated as absent | `a_present_but_empty_pasted_cell_is_still_a_missing_value`, `pure_data_copy_paste_keeps_working_without_header_markers` |
| block not cut after the last present cell (column lengthened) | `a_short_last_row_does_not_lengthen_the_shorter_column` |
| sizing-pass flag never written (#713, #337) | `the_frame_after_a_sizing_pass_gives_the_stored_widths_back` (`stokesforge-grid/src/grid/tests.rs`) |
| `visible_column_window` keeping the stored window while its columns are the same, drag or not (#713) | `a_layout_change_after_a_handle_drag_computes_the_column_window_again` (same) |
| `Slot::<ColumnWindowKey>::set` of `visible_column_window` removed (#713) | `the_column_window_of_the_previous_frame_is_kept_while_a_handle_is_dragged` (same) |
| gutter-width key without the sheet (#713) | `forgetting_the_gutter_width_of_one_sheet_leaves_the_other` (same) |
| `add_follow_scroll` replacing both axes instead of merging (autoscroll and keyboard follow in one pass, #713) | `an_autoscroll_and_a_keyboard_follow_in_one_pass_keep_both_axes` (same) |
| Paste Transposed (#495): block not rotated, header or formula travelling with a full column, ragged block not padded, x' row missing or any header row accepted, check run before the rotation, x' anchor branch removed, extra x' rows or dropped header rows not counted, Alt read after Shift | `tests/paste_transposed.rs` (15 tests: column to row, row to column, values only, frozen formula values, different lengths, 10 values creating 7 columns, `1e400` refused whole, spreadsheet table, entry row, formula target refused, header anchor, x' row both ways, x' beyond the edge), `transposed_clipboard_*` unit tests (`state.rs`), `alt_turns_a_paste_event_into_a_transposed_paste` (`app/grid.rs`), `held_paste_modifiers` (private to the grid since #709, `grid/tests.rs`): `an_alt_two_passes_old_is_forgotten` (witness: `stored.pass + 1 == pass` turned into `<`), `two_reads_in_one_pass_give_the_same_alt` (witness: the `stored.pass == pass` branch removed) |
| a paste wider than the sheet adds no column / sets an overflow status (#495, no cap) | `a_paste_wider_than_the_sheet_creates_the_missing_columns_in_one_undo`, `a_very_wide_paste_creates_every_column_in_one_undo` (`tests/paste_new_columns.rs`), `a_paste_that_fits_the_sheet_width_reports_nothing` |
| `looks_like_thousands_separator` widened to `\d+,\d+` (or to `1,5`) | `the_thousands_form_is_recognized_exactly` (`stokesforge-core/src/number_format.rs`) |
| notice `status-cell-decimal-comma` removed, or set on paste | `typing_a_thousands_looking_number_in_a_numeric_cell_notices_the_decimal_comma`, `the_decimal_comma_notice_also_applies_to_a_mixed_cell`, `pasting_a_thousands_looking_number_does_not_notice` (#311) |
| discarded header rows not counted (`status-paste-fields-dropped`) / combined message broken | `a_header_field_paste_anchored_low_counts_the_rows_beyond_formula`, `a_header_field_paste_anchored_on_long_name_reports_nothing`, `a_header_paste_beyond_the_edge_creates_the_column_and_counts_the_dropped_fields` (#311, #495) |
| "2026" in Date/Time read as anything other than 2026 seconds | `from_texts_datetime_reads_a_bare_number_as_seconds` (`stokesforge-core/src/column.rs`) |

Paste replays the internal structure when the text is the one that was pushed:
to test the "external text" path, paste into **another** session.

## Cell input and paste: a single rule (#258)

| Mutant (what is broken) | Seen by |
|---|---|
| the widened block goes through `MixedCell::from_text` again (date lost, `inf` read as a number) | `from_texts_datetime_keeps_the_date_as_a_value_in_a_widened_block`, `from_texts_numeric_keeps_infinity_and_overflow_as_text`, `from_texts_on_a_whole_column_equals_cell_by_cell_for_the_three_types` (`stokesforge-core/src/column.rs`); `a_pasted_date_keeps_its_value_when_the_column_widens_to_mixed` (`stokesforge-app-state/tests/shell.rs`) |
| the `Mixed` branch reads `inf` / `nan` as a number (without `from_texts`) | `from_texts_mixed_reads_neither_infinity_nor_nan`; `typing_or_pasting_inf_and_nan_in_a_mixed_column_keeps_text` |
| `parse_f64_text` instead of `parse_input` | `from_texts_mixed_reads_neither_infinity_nor_nan`, `from_texts_on_a_whole_column_equals_cell_by_cell_for_the_three_types`, `typing_or_pasting_inf_and_nan_in_a_mixed_column_keeps_text` |
| guard `kind == DateTime` removed (`Numeric` reads dates) | `from_texts_numeric_does_not_read_dates` |
| empty cell read as `Text("")` instead of missing | `from_texts_empty_cell_is_a_missing_value_not_a_text`, `pasting_numbers_over_a_mixed_column_makes_it_numeric_again_in_one_undo` |
| repromotion after paste removed (at the three paste points) | `pasting_numbers_over_a_mixed_column_makes_it_numeric_again_in_one_undo`, `a_multi_column_paste_with_a_repromotion_is_one_undo`, `single_value_and_full_column_pastes_also_repromote_a_mixed_column` |
| repromotion called after `end_grouped_macro` (two history entries) | `a_multi_column_paste_with_a_repromotion_is_one_undo`, `undo_state_is_fresh_right_after_a_grouped_paste` |
| own macro opened even without repromotion | `a_paste_that_leaves_a_mixed_column_mixed_is_a_plain_entry` |

`SetCellsPromoting` (stokesforge-commands) is unchanged: only the block passed to it
now comes from `from_texts`.

## Composition of graphs (#257)

| Mutant (what is broken) | Seen by |
|---|---|
| pairing with the nearest X on the **right** (or the first on the left) | `each_y_takes_the_nearest_x_to_its_left_even_if_unselected`, `a_y2_pairs_with_x2_and_goes_to_the_second_layer`, `x_for_follows_the_same_rule_as_series_from_columns` (`stokesforge-core/src/compose.rs`) |
| `x_for` no longer distinguishes Y2 → X2 | `x_for_follows_the_same_rule_as_series_from_columns` |
| palette without rank offset (`start_index`, "line" series, rank of the panel in `pyst`) | `the_palette_follows_the_rank_with_the_offset_of_each_layer`, `row_series_take_the_palette_of_the_rank_and_the_given_name`; `several_columns_form_a_group_and_a_single_one_does_not` (`stokesforge-script/tests/graphs.rs`) |
| second layer confused with the line layer, or base layer looked up among the overlaid ones | `the_second_layer_is_the_two_axes_one_not_the_rows_one`, `an_overlay_layer_covers_the_last_ordinary_layer_of_its_cell` |
| `spec_has_x` without the "line" series; non-finite x' accepted | `the_graph_has_an_x_through_an_x_column_or_a_row_series`, `x_prime_columns_are_those_whose_value_is_finite` |
| `y3_and_y4_pair_with_their_x_and_go_to_their_layer`: Y3 paired with X2, or placed in layer 2 | `stokesforge-core/src/compose.rs` |
| axis line strip (#385): depth 0 excluded, strip dropped, tolerance doubled or not divided by the display scale, no clamp on a tiny plot, strip for `size == 0` or `offset > 0`, farthest edge in a corner, overlay mapped to Right, curve before axis on double-click | `the_axis_line_is_a_strip_inward_from_the_edge`, `no_strip_without_an_axis_area`, `the_nearest_edge_wins_in_a_corner`, `an_overlay_strip_maps_to_its_spec_sides`, `a_stacked_band_has_no_strip`, `a_tiny_plot_keeps_an_interior`, `the_tolerances_keep_their_size_on_screen` (`hit.rs`); `a_pixel_picks_the_graph_component_underneath` (`geometry.rs`); `double_clicking_the_axis_line_opens_the_axis_even_under_a_curve` (`cache_session.rs`); `axis_gestures_open_the_right_layer` (`graph_window.rs`) |
| target of an axis (#746): the whole reserved band picks the axis, depth of an overlaid axis taken from the ordinary layer, a fixed depth for wide numbers or long tick marks | `an_axis_is_picked_on_its_numbers_and_not_in_the_blank_beyond`, `the_axes_of_an_overlaid_layer_stop_past_their_numbers_too`, `the_target_follows_wide_numbers_and_long_tick_marks` (render-svg `axis_target.rs`, numbers read in the SVG) |
| menu of a legend entry (#746): Hide after Properties…, the curve hidden instead of the legend, Reset Position always enabled | `a_legend_entry_offers_the_legend_entries_after_edit_text`, `hide_on_a_legend_entry_hides_the_legend_and_keeps_the_curve`, `reset_position_on_a_legend_entry_needs_a_moved_legend` (`graph_window.rs`) |
| band offset ignored (axis of layer 3 on that of layer 2) | `the_axes_of_several_overlaid_layers_stack_outward` (`geometry.rs`), `an_offset_band_picks_only_its_layer` (`hit.rs`) |
| constructor `OverlaySpec::new` inverted, `TOP_X` that also shows Y | `named_layers_say_which_axes_they_display` (`stokesforge-plot/src/panel.rs`) |
| `PanelSpec::remove_series` that removes nothing or accepts an out-of-bounds rank | `remove_series_removes_the_designated_series_and_no_other`; `object_manager_deletes_a_curve_without_touching_the_data` (`stokesforge-app-state/tests/shell.rs`) |
| `pyst.plot(y)` without `x=` that keeps the row index despite an X column on the left | `plot_without_x_takes_the_x_column_on_the_left_by_role` (`stokesforge-script/tests/graphs.rs`, test interpreter) |
| `aux_for` that loses the paired X | `reference_candidates_exclude_the_processed_series_and_pair_their_x` (`stokesforge-app-state/tests/analysis.rs`) |

The app tests (`plot_columns_*`, `add_layer_*`, `plot_rows_*`) guard the
wiring: `compose` returns the series, the app sends them in one command.

### Low R² (#288)

`app-state/src/r_squared.rs` holds the levels (0.95 / 0.8 / 0.6 exactly,
negative, `NaN`). `app-state/tests/analysis_state.rs` (end of the file) holds the
box: opened on apply (values kept or not) and on automatic
recalculation, silent for a good R², preference off, calculation setting off,
preview, opening of a project, alert already there, several calculations. Proven
mutants: alert guard, preference, calculation setting (two places),
fingerprint, strict bounds.

Grouped box and badge (#290): `app-state/tests/analysis_state.rs` (end of the
file) holds the state "low R² of the project" — counted despite the calculation
setting off, the preference off, an alert already open; kept after the
box; absent for a good R² and for an old "Show" calculation without values; back to 0 after a
recalculation that raises R² or the deletion of the calculation (and restored by undo);
counted per series; two types in the fixed order; list open/closed without
touching `alert`. `app-state/tests/low_r2_text.rs` holds the text (merge and
order of the groups, singular/plural fr+en, each type named). Proven
mutants: calculation setting that filters the badge, count per calculation instead
of per series, no refresh at the snapshot, order of the types,
automatic closing of the list. The painting of the badge (position on the right,
tint, click) has no test: only the action it pushes is guarded
by the state. The egui painting (bold, tint, bubble) has no
image test: only `theme::r_squared_color` is tested.

### Final replacement of a correction (#212)

`commands/tests/calculations.rs` holds the data/trace atomicity, undo/redo,
length and positions, version conflict, refusal of read-only columns
and contradictory corrections on a shared Y. `persistence/tests/calculations.rs`
guards the successive traces and the allocator after reload.
`session/tests/analysis.rs` checks that dependent calculations follow the
replacement and its undo. `stokesforge-app-state/tests/analysis_state.rs` exercises the
confirmation of shared sources; `form::tests` refuses the disabled
options in radios and lists. `script/tests/analysis.rs` checks the
return of the original handle and the Script macro with `replace_original=True`.

## Column used by a calculation (#306)

`stokesforge-app-state/tests/column_use.rs`. Each rule has its witness, checked by mutation.

| Rule | Witness |
|---|---|
| a formula that reads a deleted column is listed; one in which only a letter slides is not (#321: reading by identifier) | `deleting_a_column_read_by_a_formula_opens_the_list_then_close_does_nothing`, `sliding_letters_do_not_count_only_the_read_column_does` (the list of any formula as soon as a column leaves: red) |
| a column without a reader opens nothing | `a_column_without_a_reader_opens_nothing` |
| an analysis calculation is named by its family and its first output | `an_analysis_calculation_is_listed_by_its_family_and_its_first_output` |
| a calculation whose output disappears with the gesture is not listed | `deleting_a_workbook_takes_its_calculations_with_it_without_signaling_anything` (without the exclusion: red) |
| several columns, one list, a single Undo | `undo_gives_back_the_column_and_the_formula_in_one_step_and_several_columns_make_one_list` |
| Close gives nothing back | `deleting_a_column_read_by_a_formula_opens_the_list_then_close_does_nothing` |
| Ctrl+Shift+C asks the question only if a column has a formula; Values empties the Formula row | `ctrl_shift_c_on_a_formula_column_asks_the_question`, `ctrl_shift_c_without_a_formula_copies_directly` |

Limits: moving a column (#319) opens no window: the witness is `column_move.rs` ("Moving columns", further down); its effects on formulas are also held at the session level (`recalc_targeted.rs`); the hidden reference of a correction (`aux`) is excluded by construction, without a dedicated witness.

## Transposed sheet affected (#773)

`stokesforge-app-state/tests/row_shift.rs`, the same window as #306. Each rule has its witness, checked by mutation.

| Rule | Witness |
|---|---|
| a deletion above a followed row, or of it, names the sheet and the rows; below, nothing | `deleting_a_row_above_or_a_followed_row_names_the_sheet_and_its_rows` |
| only a column that feeds a row counts: a Y column without formula, or one a Y formula reads; its cell at the row must exist | `only_a_column_that_feeds_the_rows_counts`, `cells_deleted_in_a_formula_column_alone_open_nothing`, `a_followed_last_row_is_named_when_a_row_above_is_deleted`, `a_row_beyond_the_end_of_the_deleted_column_has_nothing_to_lose` |
| no window for an unchecked or edited sheet, a clear, a script, a refused deletion, whole columns | `a_sheet_that_does_not_follow_is_not_listed`, `clearing_scripts_and_formula_removal_open_nothing`, `a_refused_deletion_opens_nothing`, `whole_columns_keep_the_window_of_the_columns_read`, `only_the_second_delete_opens_the_window` |
| Close changes nothing; Undo restores in one step, also after a long recalculation | `close_changes_nothing_and_undo_restores_source_and_rows_in_one_step`, `undo_still_works_after_a_long_recalculation` |
| the sentence is in the error colour, that of #306 is not; the low R² box stays in front | `app/column_use.rs` (`the_row_shift_message_is_red`, `the_column_use_message_is_not_red`), `app.rs` (`the_low_r2_box_stays_in_front_of_the_window_after_a_deletion`) |

## Formulas by identifier (#321, #320)

A formula keeps its columns by identifier; letters exist only at the boundaries. Each rule has its witness, checked by mutation.

| Rule | Witness |
|---|---|
| letters to identifiers: refusal of an unknown letter, of the column itself, of `#REF`; the exponent is not a column | `stokesforge-core`, `formula::tests::from_letters_*` |
| `#REF` on display for a column outside the sheet | `a_column_outside_the_sheet_is_written_ref` |
| duplicating a sheet makes the copy read its own columns; a broken reference stays `#REF`; a read identifier is never reassigned on load | `project::tests` (`dupliquer_une_feuille_…`, `une_reference_rompue_…`, `from_tree_ne_reattribue_pas_…`) |
| an analysis that inserts its outputs in the middle does not change what a formula reads (#320); move, delete then undo | `analysis.rs` (`une_analyse_qui_insere_…`), `recalc_targeted.rs` (`deplacer_une_source_*`, `supprimer_une_source_donne_ref_…`) |
| `.stf`: `formula_parts` round trip, id outside the sheet loaded as `#REF`, out-of-bounds id refused, old `formula` key ignored | `roundtrip.rs` (`a_formula_*`, `a_legacy_letters_formula_…`) |
| input (#433): the field always writes; unknown letter, self-reading, modified `#REF` are kept as typed and framed (`formula_issue`), flagged while typing (`header_edit_issue`), never a syntax error while typing; unmodified `#REF` writes nothing | `shell.rs` (`a_formula_reading_its_own_column_is_flagged_while_typing_and_kept`, `a_ref_formula_is_kept_as_typed_when_its_text_is_changed`, `a_formula_naming_a_missing_column_is_kept_when_typed_and_when_pasted`), `formula_gestures.rs` (`badly_written_formulas_are_kept_framed_…`, `a_kept_formula_that_does_not_parse_tells_the_user_why`, `a_kept_formula_is_undone_with_the_old_formula_and_values`, `a_kept_formula_in_a_sheet_of_no_row_is_framed`, `a_formula_that_compiles_is_not_framed_when_its_names_became_ambiguous`). Witnesses by mutation: no `compile` branch in `formula_issue`, re-reading every formula, frame depending on the rows |
| keeping reading (#433): `A+Z` is `[Column(A), "+Z"]` and follows a move, `A*1e400` does not compile, strict `A +` is refused, own column and broken quote or bracket stay as typed | `sheet_refs.rs` tests (`a_kept_reading_…`, `a_kept_number_out_of_range_does_not_compile`, `the_strict_entry_refuses_…`); witnesses: whole text stored, no literal split, `compile()?` dropped |
| decimal comma (#433, S-R17): `max(B,1,5)` and `max(B,330,350)` rewritten with spaces and warned, orange for 10 s, not red; `max(B, 1, 5)`, `at`, `round`, `atan2`, `if` untouched | `formula_entry.rs` tests, `formula_gestures.rs` (`a_comma_range_is_rewritten_and_warned_not_framed`, `the_comma_rewrite_leaves_other_calls_as_typed_and_red`), `field_state.rs` (`a_rewritten_text_stays_orange_for_ten_seconds`), `grid.rs` (`enter_on_an_unreadable_formula_…`, `a_rewritten_comma_range_paints_the_cell_orange`); witnesses: space test dropped, range-form test dropped, 2 s constant, orange branch removed, Enter staying open on a refusal |
| empty cells (#433): an unparsable or blocked formula leaves empty cells on a Mixed column, no `---` | `recalc_targeted.rs` (`a_kept_unreadable_formula_on_a_mixed_column_has_empty_cells_not_dashes`, the cycle cases), `session/tests/formula.rs`; witness: statuses kept |
| binding (#433, Q3): a kept formula binds inside the history entry of the gesture that creates its column, sheet or workbook (add, move in, rename, delete a duplicate, load); undo unbinds, redo replays, one entry only, the label is the gesture's; the snapshot reports it once; `#REF+E` waits, a binding that would loop stays kept until the loop is broken, several bind in identifier order, a bound column moved later gives no `#REF`; a Stop undoes gesture and binding | `recalc_targeted.rs` (`a_kept_formula_binds_in_the_entry_of_the_gesture_…`, `moving_a_column_into_the_sheet_binds_…`, `renaming_a_sheet_binds_…`, `deleting_a_duplicate_workbook_binds_…`, `a_formula_with_a_ref_waits_for_all_its_names`, `a_binding_that_would_loop_…`, `several_kept_formulas_bind_in_identifier_order_…`, `a_bound_column_can_be_moved_without_a_ref`), `session/src/lib.rs` (`stop_undoes_the_gesture_and_the_binding_it_made`), `formula_structure.rs` (`a_kept_formula_binds_when_the_file_is_loaded`), `sheet_refs.rs` (`pending_bindings_come_in_identifier_order`), `commands/tests/history.rs` (`absorb_into_last_…`), `formula_gestures.rs` (`a_kept_formula_that_binds_says_which_column_it_now_reads_once`, `several_bindings_in_one_gesture_are_counted`, `a_kept_formula_typed_over_data_is_undone_with_the_data`). Proven mutants: binding written outside the history, binding as an entry of its own, no scan, scan only on `AddColumn`, scan skipped on `Move` (named case, `b22` and `b23`), no loop check, partial binding, `Tree::iter` order, load scan removed, `resync_pinned` removed, report not retracted on Stop, binding after the pass (Stop), no status message, no `values_before` |
| kept formula saved and reopened: same parts, same reason, still uncomputed | `formula_roundtrip.rs` (`a_kept_formula_round_trips_…`) |
| paste (#433, Q2 reversed): a formula that cannot be read is kept like a typed one (framed, column emptied, never the copied values, one Undo restores the data, binds when the missing object appears), the other columns go through, the status bar names the columns that do not compute then the first reason; Ctrl+Shift+C copies letters re-read in the destination sheet. Witnesses: strict reading, copied values written | `a_refused_formula_among_accepted_ones_…`, `a_pasted_unreadable_formula_is_kept_and_empties_the_column`, `a_pasted_kept_formula_binds_when_its_column_appears`, `several_unreadable_pasted_formulas_are_named_…`, `copied_formulas_travel_as_letters_…` |
| paste (#432): the body of a column whose formula the paste itself wrote (and accepted) is not written, so a successful Formulas paste does not end on the read-only error; the other columns keep their frozen values, a Formulas copy on a data cell (entry row included) acts as on the column's F(x)= field (S1), a Values copy on a data cell is unchanged, a refused formula ends on its own sentence, one Undo restores it all. Witnesses: removing the skip fails `a_successful_formulas_paste_does_not_end_on_an_error`; skipping the bodies of a whole Formulas copy fails `a_formulas_paste_of_several_columns_keeps_the_values_of_the_ordinary_ones`; not remapping a data-cell anchor fails `a_formulas_paste_on_a_data_cell_*`, skipping the entry row fails `..._on_the_entry_row_*`, remapping only formula columns fails `..._of_two_columns_on_a_data_cell_*`, remapping Values copies fails `a_values_paste_on_a_data_cell_is_unchanged` | `formula_gestures.rs` (`a_formulas_paste_*`, `a_values_paste_onto_a_formula_column_*`, `a_refused_formula_among_accepted_ones_*`) |
| `pyst`: letters on read and write, every bad formula (`A +`, unknown letter, `#REF`, loop...) raises and writes nothing, a comma range stays as typed, another field does not touch the formula | `script/tests/navigation.rs` (`les_formules_se_lisent_…`), `mutations.rs`, `formulas.rs` (`every_badly_written_formula_raises_and_writes_nothing`) |

Limit: the red frame, the orange state and the bubble (grid) are tested on the painted shapes of the bench, not on a real window: the decision (`header_edit_issue`, `formula_issue`, `formula_entry::read`) is tested without one, the painting is re-read on screen.

## Column width (#325)

`NodeId -> f32` table of the actor, outside the model and outside the history, saved in the `.stf`. Each rule has its witness, checked by mutation.

| Rule | Witness |
|---|---|
| setting a width advances only `geometry_revision`; the same width, NaN, ≤ 0, ∞: ignored | `session/tests/column_widths.rs` `setting_a_width_only_advances_geometry_revision` (going through `revision`: red) |
| the width of a deleted column comes back with Ctrl+Z | `the_width_comes_back_with_the_column_after_undo` (purging widths at the mutation: red) |
| `.stf` round trip; `NewProject` empties | `the_widths_make_the_file_round_trip` (not writing the field: red) |
| writing does not emit the key of a vanished column | `saving_does_not_write_the_width_of_a_deleted_column`, `persistence` `save_drops_dead_keys_and_invalid_widths` (removing the filter: red) |
| file without the field → empty table; orphan key, NaN, ∞, 0, negative discarded one by one; identifier > `MAX_NODE_ID` refused | `persistence` `a_file_without_the_widths_block_*`, `hostile_column_widths_*`, `a_column_width_key_above_the_id_ceiling_*`, `robustness/b3` `b3_hostile_column_widths` (reading without a filter, without `check_node_id`: red) |
| the state sets the width through the actor without history, including a detached view | `app-state/tests/column_width.rs` |
| the `.stf` gives its width to the startup snapshot | `main.rs` `startup_restores_the_column_widths_of_the_file` |
| the dragged handle pushes the width only on release | `grid::tests::a_manual_resize_sends_the_width_at_the_end_only` |
| opening and painting sends nothing, does not mark the project modified | `opening_the_worksheet_sends_no_width` (pushing the rendered width at every frame: red) |
| Add Column: widths kept, the new one at 54; Delete then Ctrl+Z | `each_column_width_survives_adding_a_column`, `delete_then_undo_gives_the_column_and_its_neighbors_their_width_back` (width by position: red; without `reset()` when the list changes with equal count: red) |

| the default width is the same floating, maximized, then restored (#337) | `window_stack::tests::the_default_width_of_a_column_is_the_same_floating_and_maximized` (not forgetting the table state after the measurement pass of the `Window`: red, 58 instead of 62) |

The width is read in the bench on the flat fill of the column letter (`painted_width`). The grid bench paints `book_contents` outside any `Window`: it does not see the measurement pass, hence the test at the level of `show_workspace`.

### Reset to default (#330)

| Guard | Test (witness) |
|---|---|
| reset: key removed, `geometry_revision` +1 only if it existed, neither `revision` nor history | `session/tests/column_widths.rs` `resetting_to_default_removes_the_key_and_advances_only_if_it_existed` (unconditional `+= 1`: red) |
| reset then save: no more key in the file | `a_column_reset_to_default_is_no_longer_in_the_file` (setting 54 instead of removing: red) |
| the action removes the width from the local copy before refresh | `app-state/tests/column_width.rs` `the_reset_action_removes_the_width_without_history` (key kept in the local copy: red) |
| B reset to 54, A and C keep theirs | `grid::tests::resetting_a_column_to_default_does_not_touch_the_others` (widths outside the layout key: red) |
| the gutter keeps its width after a drag and a column reset, returns to 90 for the sheet | `a_column_drag_keeps_the_gutter_width` (gutter not remembered: red) |
| entry after Role ▸, disabled without a width, whole selection | `the_reset_entry_follows_role_and_is_grayed_out_without_a_width`, `the_reset_handles_the_whole_selection` (`add_enabled(true)`: red; targeting only the clicked column: red) |
| sheet entry: tab, Workbook ▸ Sheet, Workbook ▸ Columns | `the_tab_right_click_resets_the_whole_sheet`, `menus::tests::the_width_reset_is_in_workbook_sheet_and_columns` (entry always active, or a single column targeted for the sheet or the tab: red) |

## Wide sheet (#534)

Column virtualization (the table holds the visible window and two spacers) and the grid following the keyboard cursor. Bench: `grid::tests::wide_sheet_frame_cost` (`#[ignore]`, release, `--nocapture`). Each witness was seen red by mutation.

| Rule | Witness |
|---|---|
| at offset 0 of 1000 columns only the visible ones and one margin column are painted | `a_wide_sheet_paints_only_its_visible_columns` (a read of what is painted; egui culls texts outside the clip, so it is NOT a witness of the table's content: the next row is) |
| a frame registers at most twice the widgets of the same grid at 20 columns | `a_wide_sheet_registers_the_widgets_of_its_visible_columns` (all columns put back in the table: red) |
| scrolled to the far right: last column painted at the edge, its cell edits, its letter selects; the content is as wide as the sum of the widths | `scrolled_to_the_far_right_the_last_column_is_reachable` (offset ignored by the window: red; a spacer 50 points too wide: red) |
| the spacers keep the content width, whatever the viewport | `the_window_and_its_spacers_keep_the_content_width` (spacer +50: red) |
| a resize after a horizontal scroll sends the width of the right column | `a_resize_after_a_horizontal_scroll_targets_the_right_column` (rank not shifted by the left spacer: red) |
| a block selected past the window has no grip band at the window's border | `a_selected_block_has_no_grip_band_at_the_edge_of_the_window` (extents taken as block edges: red) |
| no free area after the last column unless it is painted | `the_blank_column_target_needs_the_last_column_painted` (last painted column taken as the last: red) |
| ArrowRight from the last visible column, ArrowDown below the last row, Tab adding a column: the active cell is fully visible | `the_right_arrow_scrolls_to_the_next_column`, `the_down_arrow_scrolls_to_the_next_row`, `tab_on_the_last_column_scrolls_to_the_new_column` (call to `follow_cursor` dropped: red) |
| an entry (cell or header field) scrolled out of the window, horizontally or vertically, takes typed characters and Backspace, and typing does not move the grid | `typing_in_a_cell_scrolled_out_of_view_reaches_its_buffer_without_scrolling` (call to `paint_unpainted_edit` dropped: red) |
| Enter off-screen writes the text and the grid scrolls to the next row, on both axes; Tab off-screen writes, moves to the next column and scrolls | `enter_in_a_cell_scrolled_out_of_view_writes_it_and_scrolls_to_the_cursor`, `tab_in_a_cell_scrolled_out_of_view_moves_to_the_next_column_and_scrolls` (editor not drawn: red; `follow_cursor` disarmed: red) |
| Escape off-screen cancels, writes nothing, does not scroll | `escape_in_a_cell_scrolled_out_of_view_cancels_without_scrolling` (editor not drawn: red) |
| the entry keeps its text and focus when its cell scrolls back | `a_cell_scrolled_out_and_back_keeps_its_text_and_its_focus` (identifier from `ui.id()`: red) |
| a header field (Long Name) off-screen behaves like a cell, Tab scrolls to the next column | `a_header_field_scrolled_out_of_view_is_typed_in_and_tab_scrolls` (editor not drawn: red; `follow_cursor` disarmed: red) |
| a click on a partly visible column does not scroll | `a_click_does_not_scroll_the_grid` (follow not conditioned on a key: red) |
| the least scroll that shows a range | `follow_offset_scrolls_just_enough` |

## Drag past the edge (#535)

A selection drag that reaches an edge of the grid keeps scrolling; the push past the edge sets the speed; the pointer is never held. The grid tests use `wide_bench(1000, false)` with `bench.step = Some(0.1)` (each frame 0.1 s after the previous one: `stable_dt` follows only after a frame that asked for a repaint) and read what is painted (first painted letter, cursor, selection kind, the viewport commands of the frame). The cursor-lock guard stays untouched: the grid test builds the command names apart (`concat!`). Each witness named below was seen red by mutation; `a_column_resize_does_not_scroll`, `a_detached_viewport_autoscrolls_too`, `an_absolute_pointer_is_never_locked` (probe ignored) and the `all_four_edges_scroll` left edge have no mutation run.

| Rule | Witness |
|---|---|
| speed: inside the edges 0, signed by the side, grows with the push, capped, proportional to the frame time (bounded), not finite gives 0 | `edge_push::tests::*` (constant speed: red) |
| `column_at` is the inverse of `column_x_range` (gutter, spacing, past the end, NaN, no column) | `column_at_is_the_inverse_of_column_x_range` |
| a cell press then the pointer past the right edge, no more event: the grid scrolls and the cursor goes past the last column that was visible | `a_cell_drag_past_the_right_edge_scrolls_the_grid_with_the_hand_still` (`grid_autoscroll` call removed: red) |
| a bigger push scrolls further | `a_bigger_push_scrolls_further` (constant speed: red) |
| a repaint is asked while an offset can move, not at the end of the sheet | `the_autoscroll_repaints_only_while_an_offset_can_move` (`request_repaint` removed: red; `has_room` ignored: red) |
| past the bottom the rectangle grows, a far cell is selected; all four edges scroll | `a_cell_drag_past_the_bottom_grows_the_rectangle`, `all_four_edges_scroll` |
| a letter drag selects columns and scrolls sideways only; a row-number drag selects rows, scrolls up and down only, stops at the last row, pushes no action | `a_letter_drag_scrolls_horizontally_only`, `a_row_number_drag_scrolls_vertically_only_and_stops_at_the_last_row` (vertical scroll for every zone: red for the letter drag) |
| an upward cell drag over the header rows and letters scrolls up and stays a cell rectangle (no jump to row 0, no whole columns) | `an_upward_cell_drag_over_the_header_scrolls_up_and_stays_a_cell_rectangle` (`cell_drag_marked` dropped from the header widgets: red) |
| an editor text drag, a drag of columns onto a graph, and the pointer after the release never scroll | `the_other_gestures_and_the_release_do_not_scroll` (button state ignored: red; `grid_drag_in_progress` ignored: red) |
| a column resize does not scroll | `a_column_resize_does_not_scroll` |
| a detached window scrolls the same | `a_detached_viewport_autoscrolls_too` |
| the pointer past the edge, even outside the window, keeps scrolling | `a_pointer_outside_the_window_still_scrolls` |
| coming back over the grid stops the scroll and the hovered cell extends the selection | `coming_back_inside_stops_the_scroll_and_hover_selects` (push never 0 inside: red) |
| the grid never sends a grab, a cursor position or an icon change | `the_grid_never_holds_or_changes_the_cursor` (stray icon set: red; stray grab command: red) |

## Moving columns (#319)

Submenu `Move ▸` (First · Left · Right · Last). Each rule has its witness, checked by mutation.

| Rule | Witness |
|---|---|
| Left/Right keep the gap (`A [B] C [D] E` → `B A D C E` / `A C B E D`), First/Last gather in order | `column_move::tests::left_keeps_the_gap_*`, `first_and_last_gather_*` (tightening the block: red) |
| all or nothing: `[A] C` and `[A] [C]` Left → `None`; gesture without effect → `None` | `a_column_that_cannot_move_greys_*`, `a_gesture_that_changes_nothing_*` (moving only C: red) |
| the replayed `Move` sequence (index after removal) gives the target order, all selections of six columns, four directions; only the selected columns move | `the_steps_reach_the_target_order_for_every_selection` (index +1: red) |
| an `Unknown` child keeps its place, index in the full list | `an_unknown_child_keeps_its_place_*` (index = visible rank: red) |
| a single Undo for several columns, label "Move Columns"; one column: `Move “B”` | `app-state/tests/column_move.rs` `deux_colonnes_deplacees_*` (without a macro: red), `une_colonne_seule_*` |
| no "Column in use" window, formula values unchanged | `deplacer_une_colonne_lue_par_une_formule_*` (calling `open_column_use`: red) |
| the status bar says the label of the **group** ("Move Columns") at closing, like undo, for any group closed by `end_grouped_macro` (the last step does not stay displayed); a single column keeps `Move “B”` | `la_barre_d_etat_dit_le_libelle_du_groupe_*` (removing the replacement in `end_grouped_macro`: red) |
| the selection covers the same columns after the gesture | `the_selection_stays_on_the_moved_columns` (emptying the selection: red) |
| `Move ▸` between the clipboard and `Type ▸`, four entries; all-or-nothing disabling (A alone, C alone, A and C, whole rows); the active entry pushes `MoveColumns` | `grid::tests::move_est_place_*`, `les_entrees_de_move_sont_grisees_*`, `une_entree_de_move_pousse_*` (disabling removed, entry removed: red) |
| same submenu and same disabling in Workbook › Columns | `menus::tests::le_menu_colonnes_porte_move_*` (removing `Move ▸` from the shared painting: red) |
| the width follows the moved column (#325) | `grid::tests::the_width_follows_the_moved_column` (storage by position: red) |

Limit: the look of the submenu and the text of the bubbles are re-read on screen.

## Constrained polynomial on a shifted X (#296)

`fit::tests::constrained_polynomial_on_very_shifted_x_is_flagged`: flagged (`shifted_x`) for a fixed polynomial or one with an initial value on X ≈ 1e4; unflagged witnesses: centered X, moderate shift (1e2), unconstrained polynomial (centered QR). `.stf` transport: `shifted_x` in `persistence/src/calculations.rs` (round-trip and frozen-name tests).

## Demo project (`demo/`)

**Startup (#333).** `stokesforge-app-state/src/startup.rs` (`tests`): the
decision first opening / later launches / forced demo /
existing or absent path, without a window; `preferences.rs`: the marker
`first_run_done` (absent or unreadable = to do, written while keeping the unknown
fields). `main.rs` (`startup_tests`, `cargo test -p stokesforge-app --bin
stokesforge-app`): `demo.stf` written then read back without discarding anything, in-memory fallback
if the folder cannot be created, empty project without a workbook. Witnesses
proven by mutation: the file write removed, the marker ignored.
`scripts/app-dist.sh` and `app-dist-windows.sh` give a throwaway configuration
folder to the packaged window and then require `demo.stf` and the
marker: the first production opening is tested at each
distribution.

`crates/stokesforge-app/src/demo/tests.rs` (module of the **binary**: `cargo test -p stokesforge-app --bin stokesforge-app`). Each test has its witness, checked by mutation (seed changed, title given to a graph, column deleted under a graph, amplitude of the Gaussian set changed, `recalculate` removed from `session_for_project`): unique window names across the whole project, no graph title (#103), each graph resolved without a broken reference and drawn, logarithmic axes on strictly positive data (invariant 10), each analysis set finds its known parameters through `core::compute` (`Expected`, tolerance), the eight families of `OperationKind::ALL` covered (including smoothing, `Smooth` set), noise with a fixed seed pinned, formula columns computed from startup, `.stf` round trip through the session (clean report, same specs), all `PlotType` (without `Unknown`).

## Generated manual pages (#364)

Two pages of the manual's Reference part are generated, never edited by hand:
`manual/src/reference/shortcuts.md` (from the help table `HELP` of
`app/shortcuts.rs`, keys spelled with Ctrl in `<kbd>`) and
`manual/src/reference/interface-texts.md` (English and French labels of menus,
context menus, window and dialog titles, tabs and toolbars, read from the `en` and
`fr` catalogs). The generator is the test module
`crates/stokesforge-app/src/app/manual_pages.rs`. The ordinary test
`the_generated_manual_pages_are_up_to_date` rebuilds both pages and fails when a
committed page differs, naming the command to run; `the_generated_pages_cover_the_help_and_the_menus`
checks that every `HELP` row and the main menu entries are in them. After changing a
shortcut or a menu, window or tab label:

```sh
UPDATE_MANUAL_PAGES=1 cargo test -p stokesforge-app --lib manual_pages
```

and commit the regenerated pages with the change. The French column is exempt from
`scripts/french-guard.py` by the `<!-- lang: fr columns: French -->` marker above the table.

The same module keeps the **inline icons** of the manual (#367). A page shows an
icon with `<img class="icon" src="../images/icons/FILE.svg" alt="">` before the bold
label of the button. The files of `manual/src/images/icons/` are byte-identical copies
of `crates/stokesforge-widgets/assets/icons/FILE`, plus a copy of the icons' `LICENSE` (the
MIT license asks for the notice with copies). The test
`the_manual_icons_are_copies_of_the_application_icons` scans `manual/src/**/*.md` for
`images/icons/<file>` and fails when a referenced icon does not exist in the assets, or
is missing or different in the manual, when a copy is no longer referenced, or when
`LICENSE` differs. The command above also copies and removes the files. The style of
`img.icon` (size, background on the dark themes) is `manual/icons.css`, loaded by
`additional-css` in `manual/book.toml`.

## Manual screenshots (#365)

**When** (#752): at a release, before its tag (`docs/v1-criteria.md` § Publishing), and during work on the manual (its text, the shot list, a screen it shows): run the script in the background, with a name filter if wanted, and commit the changed images with the item. A merge renders nothing: a stale image is seen at the release.

The images of the user manual (`manual/src/images/*.png`) are not taken by hand:
`scripts/manual-screenshots.sh` renders the real application headless on the demo
project (`egui_kittest` + wgpu, English, light palette, 1440 x 780 points at 2x)
through the ignored test `render_manual_screenshots`
(`crates/stokesforge-app/src/app/manual_screenshots.rs`, table `SHOTS`). It is local
only: it needs a GPU adapter (or a software one such as lavapipe), so it is not in
the CI.

- **Reproducible**: the same code gives the same pixels (kittest renderer options
  `PREDICTABLE`, fixed demo, temporary configuration folder, pointer sent away, no
  hover or caret). A PNG is rewritten only if its decoded pixels differ from the file
  on disk, so a second run changes no image; `git status` then lists what really changed.
- **Manifest**: `manual/screenshots.json` has one entry per image (`image`, `page`,
  `shows`, and `"feature": "python"` for the console, a name kept from before #639: it now means the shot needs a Python interpreter). The ordinary test
  `the_manifest_and_the_shots_agree` keeps the entries equal to `SHOTS` and checks
  that their files exist.
- **Not illustrated**: what depends on the operating system (system file chooser, file
  dragged from the file manager, detached OS window) has no screenshot.
- **Python console**: `scripting-console` needs a Python (the console runs in the script
  runner). The script sources `scripts/python-env.sh` and always renders it with the
  test interpreter; a failure to prepare that interpreter fails the script.
- **Dialogs**: a crop is exactly the window frame (`dialog_rect`). A dialog whose content
  scrolls is made taller with `grow_dialog`; the analysis values list has a test seam
  (`VALUES_HEIGHT_OVERRIDE`). Fit and peaks shots add a fixed pseudo-random scatter to the
  spectrum (an exact curve gives 17-digit values).
- **Adding an image**: one entry in `SHOTS` (setup through `Action`s and labelled widgets,
  never pixel coordinates), one entry in the manifest, then the script, then look at the PNG.

## Analyzing rows (#253)

One layer, one file, one witness tested by mutation:

- `stokesforge-core/tests/transpose.rs`: creation (name, place, columns, metadata),
  reuse of a row, short column, refusal naming the letter without creating anything,
  text, name collision, derived states (stale: value, x', column added or
  deleted; modified: only a value edit), update (new version,
  deleted column recreated), life of the link (rename, deletion, copy). Mutants:
  `stale` forced to false, fingerprint of the rows ignored, `prune_transposes` removed.
  Since #463 (box "Recalculate automatically", checked by default) the same
  file holds `follow_transpose` (rewrites a changed source only when checked,
  keeps the version of a column that comes out the same, never overwrites a typed
  value nor recreates a deleted column, names the unfollowable column) and the
  rule that the source may not calculate from its followed sheet (direct
  formula, label column, chain through another sheet, analysis landing in the
  source; another sheet reading it stays allowed). Mutants: default `false`,
  `overwrite` instead of a comparison, `modified` ignored, link edge dropped
  from `column_dependencies`. The link cases of `formula_structure.rs` below
  uncheck the box in their fixtures (`uncheck_auto`): they pin the snapshot.
  New cases there, both modes: the sheet follows and one Ctrl+Z takes both back,
  the unchecked sheet stays a snapshot, a typed value stops the whole sheet until
  Relink or Ctrl+Z, a retyped identical source value leaves the rows untouched,
  a deleted Row column stays deleted, an unfollowable source keeps the numbers
  and resumes, a change travels source formula → followed row → formula of
  another sheet → automatic fit in one pass, a sheet out of date in the file is
  not rewritten until its source changes (load hold), a stored forbidden formula
  is blanked and blocks following; `commands/tests/transpose.rs`: the toggle is
  one entry, rechecking is refused with no entry, a macro over a followed link
  column finishes (`is_derived`), Recalculate and Analyze Rows are refused with no
  entry on a checked sheet with a reader and allowed once unchecked or cleared (#484); `persistence`: round trip of both states, a
  record without the field is unchecked; `b3`: a followed sheet read by its own
  source does not loop.
- `stokesforge-session/tests/formula_structure.rs` (#430, #439, links over formula columns,
  both modes): up to date after save, load and unrelated commands (stale again once the
  source is edited); stale in the file stays stale; formula values that differ from the file's
  make it stale; up to date in the file stays so after load and an unrelated command, in
  `Full` too; unrelated edit undone after a load. #439: `Transpose, AddFolder, Transpose, Undo`
  and `…RecalculateTranspose, Undo` take back the folder (a no-op stores no entry);
  writing the same value by a command is stale and Recalculate clears it; change then Ctrl+Z, or put back
  by hand, stays stale (accepted limit); a formula recomputed to the same numbers (reads
  another sheet) is not stale, to other numbers it is; zero to negative zero is written with
  a fresh version; the pass keeps the number of a formula column recomputed to the same
  content and restores a damaged one with a new number, the twins numbering alike.
  Mutants: the pass always writes (`transposing_again_…`, `recalculating_an_up_to_date_…`,
  `a_formula_recomputed_to_the_same_numbers_…`, the load cases, nine "targeted" cases,
  `b22`, `b23`); the pass compares lengths only; IEEE comparison instead of bits
  (`a_formula_going_from_zero_to_negative_zero_…`); "no version on an identical write"
  widened to `Project::set_values` (`writing_the_same_value_…` in `formula_structure.rs` and
  `stokesforge-app-state/tests/row_analysis.rs`; the mutant must also undo the version bump
  that `Column::set_values` makes itself); `FormulaRecalc::Targeted => true` in
  `is_stale` (the moved witnesses and `b22`, through the evaluation count); evaluation count
  never incremented. `b23`: a reload keeps the state (stale, modified) of every link of the
  targeted twin, and its draw transposes a sheet holding a formula column.
- `stokesforge-commands/tests/transpose.rs`: one undoable entry per command, refusal without
  an entry, `AnalyzeRows` group undone as a block; `tests/labels.rs` and
  `stokesforge-app-state/tests/history_text.rs`: the two labels.
- `stokesforge-persistence/tests/transposes.rs`: round trip of the links and derived states;
  `hostile_links_are_dropped_one_by_one` (orphan link, out of bounds).
- `stokesforge-app-state/tests/row_analysis.rs`: a single Ctrl+Z undoes sheet and calculation,
  Cancel leaves nothing of it (and no group left open), refusal by letter, second row
  in the same sheet, graph curve, confirmation before overwriting. Mutants: the group
  abort on Close and its closing on Apply.
- `stokesforge-app/src/app/transpose_ui.rs`: the embedded font carries "ᵀ"
  (proportional only: the monospace one does not have it), the strip and its buttons, the
  confirmation.
