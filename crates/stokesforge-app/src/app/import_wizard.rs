//! The import window (`Import…`, File menu): **one screen that creates**.
//! The file tabs, what was understood, the left panel (the format sentence,
//! the points to check, what was found) and the file cut into a grid you mark
//! directly. This module only paints [`AppState`] and turns events into calls
//! of it; every decision (what is a doubt, what a role does to the recipe,
//! which template fits) lives in `stokesforge-app-state`.
//! A single entry point for `app.rs`: [`import_window`], a `modal_dialog_with`
//! (never a raw `egui::Window`). The body of the window (the screen, the footer
//! buttons) is in the crate `stokesforge-import-wizard` (#671); this module owns
//! the frame, the footer and the outcome, and the windows of the templates.

use eframe::egui;

mod templates;
#[cfg(test)]
mod test_bench;

use stokesforge_app_state::state::{Action, AppState};
use stokesforge_app_state::tr;
use stokesforge_import_wizard::import_body::{
    apply_requests, escape_first, import_contents, import_footer_buttons, ImportClose,
    ImportRequests,
};

use super::dialogs::{
    modal_dialog_with, DialogFooter, DialogNature, DialogOutcome, InteractiveSize,
};

/// Runs `paint` with the pointer hidden from the input (`hidden`), then gives
/// it back. The grid and the panels read the raw pointer position, which no
/// layer order stops: the nested modal windows are painted after them, so they
/// cannot cover what was already read in the frame.
fn without_pointer(ctx: &egui::Context, hidden: bool, paint: impl FnOnce(&egui::Context)) {
    if !hidden {
        paint(ctx);
        return;
    }
    let saved = ctx.input_mut(|input| {
        let pointer = std::mem::take(&mut input.pointer);
        let scroll = std::mem::take(&mut input.smooth_scroll_delta);
        (pointer, scroll)
    });
    paint(ctx);
    ctx.input_mut(|input| {
        input.pointer = saved.0;
        input.smooth_scroll_delta = saved.1;
    });
}

/// The import window (« Import… », File menu): **one screen that creates**.
/// The file tabs, what was understood, the left panel (the format sentence, the
/// points to check, what was found) and the file cut into a grid you mark
/// directly; « Import » is always there, the doubts are a warning in the footer,
/// not a gate. A draft dialog of the common building block ([`modal_dialog_with`]),
/// painted from [`StokesForgeApp::ui`](eframe::App::ui) as long as
/// [`AppState::import_state`] is `Some`; the close cross and Escape mean
/// "Cancel", Enter "Import". Footer (S-F6): Destination and Template on the
/// left, the message area, Cancel, Import. The windows of the templates are
/// painted **inside** the content (see [`templates::windows`]) to read Enter and
/// Escape before it.
pub(super) fn import_window(ctx: &egui::Context, state: &mut AppState, actions: &mut Vec<Action>) {
    if state.import_state().is_none() {
        return;
    }
    let has_files = state
        .import_state()
        .is_some_and(|import| !import.paths.is_empty());
    // The two closures of the building block (content, footer buttons) write
    // into the same requests, one after the other: `RefCell`.
    let requests = std::cell::RefCell::new(ImportRequests::default());
    // Escape clears the selection of the grid first.
    escape_first(ctx);
    // Doubts left do not block the import: the footer says so.
    let doubts = state.to_check_count();
    let reviewing = state.check_review_kind().is_some();
    let warning = if doubts > 0 && !reviewing {
        tr!("import-footer-unchecked", count = doubts)
    } else {
        String::new()
    };
    let finish_label = tr!("import-grid-import");
    let finish_hint = tr!("import-button-finish", "hint");
    let can_finish = state.import_has_readable_file();
    let add_file_first = if has_files {
        tr!("disabled-no-readable-file")
    } else {
        tr!("disabled-add-file-first")
    };
    let state_cell = std::cell::RefCell::new(&mut *state);
    let outcome = modal_dialog_with(
        ctx,
        egui::Id::new("stokesforge_import_wizard"),
        &tr!("import-window-title"),
        // FREE-SIZE(#300): the one-screen import (tabs, left panel, grid, result line) needs the room; a smaller screen shrinks it
        DialogNature::Draft(InteractiveSize::Free(egui::vec2(1320.0, 840.0))),
        DialogFooter::gated(&finish_label, &finish_hint, can_finish, &add_file_first)
            .with_warning(&warning),
        |footer| {
            let mut guard = state_cell.borrow_mut();
            let state: &mut AppState = &mut guard;
            let mut requests = requests.borrow_mut();
            import_footer_buttons(footer, state, &mut requests);
        },
        |ui| {
            let mut requests = requests.borrow_mut();
            let mut guard = state_cell.borrow_mut();
            let state: &mut AppState = &mut guard;
            // A template window is modal over the screen: while one is open the
            // screen below ignores the pointer (no hover, no scroll, no click).
            let covered = templates::window_open(state);
            without_pointer(&ui.ctx().clone(), covered, |_| {
                import_contents(ui, state, &mut requests, covered);
            });
            templates::windows(ui.ctx(), state);
        },
    );
    // Previews are recomputed after a pause in typing (S-T1, #224).
    let now = ctx.input(|input| input.time);
    if let Some(wait) = state
        .import_state_mut()
        .and_then(|import| import.debounce_preview(ctx.text_edit_focused(), now))
    {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait + 0.01));
    }
    let close = match outcome {
        DialogOutcome::Open => None,
        DialogOutcome::Accept => Some(ImportClose::Import),
        DialogOutcome::Cancel => Some(ImportClose::Cancel),
    };
    // Everything that needs the whole state is applied here, once the window
    // is painted.
    apply_requests(state, requests.into_inner(), close, actions);
}

#[cfg(test)]
mod tests {
    use eframe::egui;
    use stokesforge_app_state::state::{Action, ImportDestination, ImportFolder};
    use stokesforge_app_state::tr;

    use super::test_bench::{
        bench, click_at, click_text, enter, escape, paint, settle, DOUBTS, SURE,
    };

    /// Closes the first-use guide with Escape (it is open at every first
    /// paint), then paints until the layout settles.
    fn without_guide(
        ctx: &egui::Context,
        state: &mut stokesforge_app_state::state::AppState,
        actions: &mut Vec<Action>,
    ) -> Vec<stokesforge_ui_testkit::Text> {
        for _ in 0..3 {
            paint(ctx, state, actions, Vec::new());
        }
        paint(ctx, state, actions, vec![escape()]);
        settle(ctx, state, actions)
    }

    /// The Folder: button of the footer lists the project folders (root
    /// first) and a pick is applied; with Active Workbook the folder is not
    /// used and the button does nothing. Witness: with the pick not applied,
    /// the folder stays the root.
    #[test]
    fn the_folder_button_lists_the_folders_and_is_greyed_for_the_active_workbook() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(SURE);
        let root = bench.state.tree().root();
        bench.state.dispatch(Action::AddFolder { parent: root });
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        without_guide(&ctx, &mut bench.state, &mut actions);
        let button = |folder: &str| tr!("import-footer-folder", value = folder);
        // Active Workbook: the button is greyed, a click opens nothing.
        let before = bench.state.import_state().unwrap().destination;
        bench.state.import_state_mut().unwrap().destination = ImportDestination::ActiveBook(root);
        click_text(&ctx, &mut bench.state, &mut actions, &button("Project"));
        let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        assert!(!painted.iter().any(|t| t.text == "Folder1"), "greyed");
        bench.state.import_state_mut().unwrap().destination = before;
        // Otherwise the menu lists the folders and a pick is applied.
        click_text(&ctx, &mut bench.state, &mut actions, &button("Project"));
        let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        assert!(painted.iter().any(|t| t.text == "Folder1"), "listed");
        click_text(&ctx, &mut bench.state, &mut actions, "Folder1");
        let folder = bench.state.import_state().unwrap().folder.clone();
        assert!(
            matches!(folder, ImportFolder::Existing(id) if id != root),
            "{folder:?}"
        );
    }

    /// One screen: the format sentence, the groups of what was found, the
    /// footer with the two menus, Cancel and Import (S-F6).
    #[test]
    fn the_one_screen_paints_its_panel_and_its_footer() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(SURE);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        let painted = settle(&ctx, &mut bench.state, &mut actions);
        for wanted in [
            tr!("import-format-short-delimiter"),
            tr!("import-format-short-decimal"),
            tr!("import-format-short-thousands"),
            tr!("import-format-short-encoding"),
            tr!("import-found-group-data"),
            tr!("import-found-group-columns"),
            tr!("import-found-group-sheet"),
            tr!("import-grid-import"),
            tr!("dialog-cancel"),
            tr!("import-footer-to", value = tr!("import-destination-new")),
        ] {
            // Trailing spaces are those of a button with a caret icon.
            assert!(
                painted.iter().any(|t| t.text.trim_end() == wanted),
                "not painted: {wanted:?}"
            );
        }
        // The instrument is recognised and nothing is left to check: the offer.
        let offer = tr!("import-template-offer-title", name = "JASCO V-770");
        assert!(painted.iter().any(|t| t.text == offer), "{offer}");
    }

    /// Finish imports the recipe the state chose for each file, as it is, and
    /// Cancel imports nothing; Escape first closes the guide, which is over
    /// the window, and only then the window.
    #[test]
    fn finish_imports_the_recipe_as_it_is_and_cancel_imports_nothing() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut complete = bench(SURE);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        without_guide(&ctx, &mut complete.state, &mut actions);
        let (each, skipped) = complete.state.import_each_recipe();
        assert_eq!(each.len(), 1);
        paint(&ctx, &mut complete.state, &mut actions, vec![enter()]);
        assert_eq!(
            actions,
            vec![Action::StartImportEach {
                destination: ImportDestination::NewBookForAll,
                folder: ImportFolder::Existing(complete.state.creation_folder()),
                each,
                skipped,
            }]
        );
        assert!(complete.state.import_state().is_none(), "Finish closes");
        drop(complete);

        let mut empty = bench("");
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        paint(&ctx, &mut empty.state, &mut actions, vec![enter()]);
        assert!(actions.is_empty(), "without a file, nothing to import");
        assert!(empty.state.import_state().is_some(), "nor closed");
        drop(empty);

        let mut cancelled = bench(SURE);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        for _ in 0..3 {
            paint(&ctx, &mut cancelled.state, &mut actions, Vec::new());
        }
        assert!(cancelled.state.import_guide_open(), "the guide is open");
        paint(&ctx, &mut cancelled.state, &mut actions, vec![escape()]);
        assert!(!cancelled.state.import_guide_open(), "Escape closed it");
        assert!(
            cancelled.state.import_state().is_some(),
            "and not the window"
        );
        paint(&ctx, &mut cancelled.state, &mut actions, vec![escape()]);
        assert!(actions.is_empty(), "Cancel imports nothing");
        assert!(cancelled.state.import_state().is_none(), "Cancel closes");
    }

    /// The guide opens with the window until « Don't show again » is ticked,
    /// and « Show Guide » brings it back.
    #[test]
    fn the_guide_shows_until_dont_show_again_and_show_guide_brings_it_back() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(SURE);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        let step = |n: &str| tr!("import-guide-step", n = n, total = "3");
        let painted = settle(&ctx, &mut bench.state, &mut actions);
        assert!(painted.iter().any(|t| t.text == step("1")), "shown first");
        // Done without ticking: it comes back with the next window.
        for button in [
            tr!("import-guide-next"),
            tr!("import-guide-next"),
            tr!("import-guide-done"),
        ] {
            click_text(&ctx, &mut bench.state, &mut actions, &button);
        }
        assert!(!bench.state.import_guide_open());
        bench.state.cancel_import();
        bench.state.open_import(None::<stokesforge_core::NodeId>);
        assert!(bench.state.import_guide_open(), "every time until ticked");

        // Ticked: not shown again.
        bench.state.import_guide_dont_show_again();
        bench.state.cancel_import();
        bench.state.open_import(None::<stokesforge_core::NodeId>);
        bench.state.set_import_paths(bench.files.clone());
        let painted = settle(&ctx, &mut bench.state, &mut actions);
        assert!(!bench.state.import_guide_open());
        assert!(!painted.iter().any(|t| t.text == step("1")));
        // « Show Guide » brings it back, small, over the grid.
        click_text(
            &ctx,
            &mut bench.state,
            &mut actions,
            &tr!("import-guide-show"),
        );
        let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        assert!(bench.state.import_guide_open());
        assert!(painted.iter().any(|t| t.text == step("1")));
        // Its box starts ticked, as the preference has it.
        click_text(
            &ctx,
            &mut bench.state,
            &mut actions,
            &tr!("import-guide-dont"),
        );
        for button in [
            tr!("import-guide-next"),
            tr!("import-guide-next"),
            tr!("import-guide-done"),
        ] {
            click_text(&ctx, &mut bench.state, &mut actions, &button);
        }
        assert!(
            !bench.state.import_guide_hidden(),
            "unticked and closed: it comes back with the next window"
        );
    }

    /// The guide is a small card over the grid; a template window (Save as
    /// Template, Manage Templates) is a modal and the guide does not paint
    /// over it.
    #[test]
    fn the_guide_waits_behind_a_template_window() {
        use stokesforge_app_state::i18n::{self, Language};
        let _language = i18n::test_language(Language::English);
        let mut bench = bench(SURE);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        let step = tr!("import-guide-step", n = "1", total = "3");
        let painted = settle(&ctx, &mut bench.state, &mut actions);
        assert!(painted.iter().any(|t| t.text == step), "shown first");
        bench.state.template_save_open();
        let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        assert!(bench.state.template_save_draft().is_some());
        assert!(
            !painted.iter().any(|t| t.text == step),
            "the guide is not painted over the Save window"
        );
        bench.state.template_save_cancel();
        bench.state.template_manage_open();
        let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        assert!(!painted.iter().any(|t| t.text == step));
        bench.state.template_manage_close();
        let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        assert!(painted.iter().any(|t| t.text == step), "and comes back");
    }

    /// The Advanced fold is closed by default; a setting changed there reads
    /// as a sentence in the left panel.
    #[test]
    fn the_advanced_fold_is_closed_by_default_and_a_change_shows_as_a_sentence() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(SURE);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        let painted = without_guide(&ctx, &mut bench.state, &mut actions);
        let label = tr!("import-advanced-skip-chars");
        assert!(painted
            .iter()
            .any(|t| t.text == tr!("import-advanced-title")));
        assert!(
            !painted.iter().any(|t| t.text == label),
            "closed: its rows are not painted"
        );
        click_text(
            &ctx,
            &mut bench.state,
            &mut actions,
            &tr!("import-advanced-title"),
        );
        let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        assert!(painted.iter().any(|t| t.text == label), "open: its rows");

        let sentence = tr!("import-advanced-sentence-skip-chars", count = 3usize);
        assert!(!painted.iter().any(|t| t.text.contains(&sentence)));
        bench
            .state
            .import_set_advanced(stokesforge_app_state::state::AdvancedChange::SkipChars(3));
        // The sentences sit below the fold: scroll down to them.
        let wheel = vec![
            egui::Event::PointerMoved(egui::pos2(200.0, 400.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                phase: egui::TouchPhase::Move,
                delta: egui::vec2(0.0, -2000.0),
                modifiers: egui::Modifiers::NONE,
            },
        ];
        for _ in 0..3 {
            paint(&ctx, &mut bench.state, &mut actions, wheel.clone());
        }
        let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        assert!(
            painted.iter().any(|t| t.text.contains(&sentence)),
            "the changed setting is a sentence of the left panel"
        );
    }

    /// A setting changed in the Advanced fold adds (or removes) a sentence
    /// below the fold: the control just clicked keeps its screen position on
    /// the same frame and on the frames after, in both directions.
    #[test]
    fn changing_an_advanced_setting_keeps_the_clicked_control_where_it_was() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(SURE);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        without_guide(&ctx, &mut bench.state, &mut actions);
        let title = tr!("import-advanced-title");
        click_text(&ctx, &mut bench.state, &mut actions, &title);
        let file = tr!("import-advanced-sheet-name-file");
        let from_title = tr!("import-advanced-sheet-name-title");
        let y = |p: &[stokesforge_ui_testkit::Text], label: &str| {
            p.iter()
                .find(|t| t.text == label)
                .map(|t| t.center.y)
                .unwrap_or_else(|| panic!("{label} is in view"))
        };
        // The panel is scrolled down by the wheel, over the left panel.
        let wheel = vec![
            egui::Event::PointerMoved(egui::pos2(200.0, 400.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                phase: egui::TouchPhase::Move,
                delta: egui::vec2(0.0, -300.0),
                modifiers: egui::Modifiers::NONE,
            },
        ];
        for _ in 0..3 {
            paint(&ctx, &mut bench.state, &mut actions, wheel.clone());
        }
        // Let the smooth scrolling come to rest.
        for _ in 0..30 {
            paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        }
        let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        let top = painted.iter().find(|t| t.text == "Recognised:").unwrap();
        assert!(top.center.y > 0.0);
        for (to_file, label) in [(true, &file), (false, &from_title)] {
            let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
            let (before_title, before) = (y(&painted, &title), y(&painted, label));
            bench.state.import_set_advanced(
                stokesforge_app_state::state::AdvancedChange::SheetNameFromFile(to_file),
            );
            for frame in 1..=4 {
                let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
                assert_eq!(
                    !bench.state.import_advanced_sentences().is_empty(),
                    to_file,
                    "frame {frame}: the sentence block follows the setting"
                );
                for (name, was) in [(&title, before_title), (label, before)] {
                    let now = y(&painted, name);
                    assert!(
                        (now - was).abs() < 1.0,
                        "to_file={to_file} frame {frame}: {name} moved from {was} to {now}"
                    );
                }
            }
        }
    }

    /// Save as Template says how many points are still to check and that they
    /// are saved as they are; with nothing left to check it says nothing.
    #[test]
    fn save_as_template_warns_about_the_points_still_to_check() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        let mut doubts = bench(DOUBTS);
        without_guide(&ctx, &mut doubts.state, &mut actions);
        let count = doubts.state.to_check_count();
        assert!(count > 0);
        doubts.state.template_save_open();
        let painted = paint(&ctx, &mut doubts.state, &mut actions, Vec::new());
        let warning = tr!("import-template-save-unchecked", count = count);
        assert!(painted.iter().any(|t| t.text == warning), "{warning}");
        drop(doubts);
        let mut sure = bench(SURE);
        without_guide(&ctx, &mut sure.state, &mut actions);
        sure.state.template_save_open();
        let painted = paint(&ctx, &mut sure.state, &mut actions, Vec::new());
        assert!(!painted.iter().any(|t| t.text.contains("still to check")));
    }

    /// Forgetting a template asks first, in a modal confirmation: Enter
    /// cancels it (and does not import), the verb forgets.
    #[test]
    fn deleting_a_template_goes_through_a_modal_confirmation() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(SURE);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        without_guide(&ctx, &mut bench.state, &mut actions);
        bench.state.template_save_open();
        bench.state.template_save_commit();
        let name = bench.state.template_rows()[0].name.clone();
        bench.state.template_manage_open();
        for _ in 0..4 {
            paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        }
        click_text(
            &ctx,
            &mut bench.state,
            &mut actions,
            &tr!("import-template-forget-button"),
        );
        // The confirmation takes its focus over a few frames, then Enter
        // reads its default button.
        let mut painted = Vec::new();
        for _ in 0..4 {
            painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        }
        assert_eq!(bench.state.template_forget_pending(), Some(name.as_str()));
        assert!(painted
            .iter()
            .any(|t| t.text == tr!("import-template-forget-title")));
        paint(&ctx, &mut bench.state, &mut actions, vec![enter()]);
        assert!(
            bench.state.template_forget_pending().is_none(),
            "Enter = Cancel"
        );
        assert_eq!(bench.state.template_rows().len(), 1, "nothing forgotten");
        assert!(
            bench.state.import_state().is_some(),
            "the import stays open"
        );
        assert!(actions.is_empty(), "the import validated nothing");

        bench.state.template_forget_ask(&name);
        for _ in 0..3 {
            paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        }
        // The verb has the title's words: the button is painted after it.
        let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        let verb = painted
            .iter()
            .rev()
            .find(|t| t.text == tr!("import-template-forget-yes"))
            .expect("the verb is painted")
            .center;
        click_at(&ctx, &mut bench.state, &mut actions, verb);
        assert!(bench.state.template_rows().is_empty(), "the verb forgets");
        assert!(actions.is_empty());
    }

    /// Clicking the « auto » button of the grid only explains the automatic
    /// choice; it is dropped through the explicit « Drop » button of the card
    /// and never by the click that opens it.
    #[test]
    fn clicking_the_auto_button_never_deletes_the_choice() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(SURE);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        let painted = without_guide(&ctx, &mut bench.state, &mut actions);
        let pills = bench.state.import_auto_info().unwrap().pills.len();
        assert!(pills > 0, "the file gives automatic choices");
        let auto = tr!("import-auto-pill");
        let at = painted
            .iter()
            .find(|t| t.text == auto)
            .expect("an auto button is painted")
            .center;
        click_at(&ctx, &mut bench.state, &mut actions, at);
        let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        assert!(painted
            .iter()
            .any(|t| t.text == tr!("import-auto-pick-why-title")));
        assert_eq!(
            bench.state.import_auto_info().unwrap().pills.len(),
            pills,
            "the click kept the choice"
        );
        click_text(
            &ctx,
            &mut bench.state,
            &mut actions,
            &tr!("import-auto-pick-drop"),
        );
        paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        assert_eq!(
            bench.state.import_auto_info().unwrap().pills.len(),
            pills - 1,
            "the explicit action drops it"
        );
    }

    /// A point to check shows its sentence with « Mark as Checked » beside
    /// it; marking settles that point only, and Import stays possible.
    #[test]
    fn a_point_to_check_is_marked_beside_its_sentence() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(DOUBTS);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        let painted = without_guide(&ctx, &mut bench.state, &mut actions);
        let points = bench.state.to_check();
        assert!(points.len() >= 2, "{points:?}");
        let title = tr!("import-check-warn-title", count = points.len());
        assert!(painted.iter().any(|t| t.text == title), "{title}");
        assert!(painted
            .iter()
            .any(|t| t.text == tr!("import-check-warn-check-now")));
        let mark = tr!("import-check-mark-checked");
        let at = painted
            .iter()
            .find(|t| t.text == mark)
            .expect("Mark as Checked is painted")
            .center;
        click_at(&ctx, &mut bench.state, &mut actions, at);
        assert_eq!(
            bench.state.to_check().len(),
            points.len() - 1,
            "one point settled, the others stay"
        );
        paint(&ctx, &mut bench.state, &mut actions, vec![enter()]);
        assert!(
            actions
                .iter()
                .any(|a| matches!(a, Action::StartImportEach { .. })),
            "the points left do not block the import"
        );
    }

    /// In the pseudo-locale (texts 30 % longer) nothing of the left panel is
    /// cut at its edge: « Mark as Checked » of the « To check » block and the
    /// « To check » tags of the rows stay inside the panel, whose edge is the
    /// one of the frame of the « To check » block.
    ///
    /// The language is a global state of the process: this body runs only in
    /// a child process started with `STOKESFORGE_LANG=en-XA` by
    /// [`long_texts_of_the_left_panel_are_never_cut`], so it never changes
    /// the language under the neighbouring tests.
    #[test]
    #[ignore = "run in a subprocess by long_texts_of_the_left_panel_are_never_cut"]
    fn long_texts_of_the_left_panel_are_never_cut_in_the_process_language() {
        use stokesforge_app_state::i18n::{self, Language};
        assert_eq!(i18n::language(), Language::PseudoEnglish);
        println!("left panel checked in {}", i18n::language().tag());
        let mut bench = bench(DOUBTS);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        // The default window of the application, 1100 x 700.
        let mut frame = |events: Vec<egui::Event>| {
            stokesforge_ui_testkit::frame_of(&ctx, egui::vec2(1100.0, 700.0), events, |ui| {
                super::import_window(ui.ctx(), &mut bench.state, &mut actions)
            })
        };
        frame(Vec::new());
        // The size the window takes on that screen: the left panel keeps its
        // least width, 380 points.
        crate::app::dialogs::set_dialog_size(
            &ctx,
            egui::Id::new("stokesforge_import_wizard"),
            egui::vec2(1040.0, 640.0),
        );
        for _ in 0..3 {
            frame(Vec::new());
        }
        frame(vec![escape()]);
        for _ in 0..3 {
            frame(Vec::new());
        }
        let shapes = frame(Vec::new()).shapes;
        let frame_right = shapes
            .iter()
            .filter_map(|painted| match &painted.shape {
                egui::Shape::Rect(rect)
                    if rect.stroke.width == 1.5 && rect.fill != egui::Color32::TRANSPARENT =>
                {
                    Some(rect.rect.right())
                }
                _ => None,
            })
            .fold(f32::NAN, f32::max);
        assert!(frame_right.is_finite(), "the frame of the block is painted");
        let wanted = [
            tr!("import-check-mark-checked"),
            tr!("import-check-tag-check"),
        ];
        let mut seen = 0;
        for painted in &shapes {
            let egui::Shape::Text(text) = &painted.shape else {
                continue;
            };
            if !wanted.contains(&text.galley.job.text) {
                continue;
            }
            seen += 1;
            let right = text.pos.x + text.galley.rect.right();
            assert!(
                right <= frame_right + 0.5 && right <= painted.clip_rect.right() + 0.5,
                "{:?} ends at {right}, past the panel edge {frame_right} or its clip edge {}",
                text.galley.job.text,
                painted.clip_rect.right(),
            );
        }
        assert!(seen >= 2, "both texts are painted, saw {seen}");
        // The buttons at the end of the top rows (« Add Files… » of the file
        // row, « Show Guide » of the grid tabs) are not pushed out of the
        // window by longer texts: the file row keeps the room its end needs.
        let buttons = [tr!("import-files-add-files"), tr!("import-guide-show")];
        let mut seen = 0;
        for painted in &shapes {
            let egui::Shape::Text(text) = &painted.shape else {
                continue;
            };
            if !buttons.iter().any(|w| text.galley.job.text.trim_end() == w) {
                continue;
            }
            seen += 1;
            let right = text.pos.x + text.galley.rect.right();
            assert!(
                right <= painted.clip_rect.right() + 0.5,
                "{:?} ends at {right}, past its clip edge {}",
                text.galley.job.text,
                painted.clip_rect.right(),
            );
        }
        assert!(seen >= 2, "both buttons are painted, saw {seen}");
    }

    /// Reruns [`long_texts_of_the_left_panel_are_never_cut_in_the_process_language`]
    /// in a child process in the pseudo-locale; the child must succeed and say
    /// it ran in that language (witness: a child that ran nothing would not).
    #[test]
    fn long_texts_of_the_left_panel_are_never_cut() {
        use stokesforge_app_state::i18n::{Language, LANGUAGE_VARIABLE};
        let executable = std::env::current_exe().unwrap();
        let module = module_path!()
            .split_once("::")
            .map_or(module_path!(), |(_, rest)| rest);
        let name =
            format!("{module}::long_texts_of_the_left_panel_are_never_cut_in_the_process_language");
        let output = std::process::Command::new(&executable)
            .args([
                name.as_str(),
                "--exact",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(LANGUAGE_VARIABLE, Language::PseudoEnglish.tag())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stdout}\n{stderr}");
        assert!(
            stdout.contains(&format!(
                "left panel checked in {}",
                Language::PseudoEnglish.tag()
            )),
            "the child did not run in the pseudo-locale:\n{stdout}"
        );
    }

    /// Two templates that fit the file as well make a point to check that
    /// offers the other one.
    #[test]
    fn a_tie_between_templates_offers_the_other_one() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(SURE);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        without_guide(&ctx, &mut bench.state, &mut actions);
        for name in ["Alpha", "Beta"] {
            bench.state.template_save_open();
            bench.state.template_save_draft_mut().unwrap().name = name.to_string();
            bench.state.template_save_commit();
        }
        bench.state.template_use_auto();
        paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        let points = bench.state.to_check();
        let tie = points
            .iter()
            .find_map(|p| match &p.source {
                stokesforge_app_state::state::ToCheckSource::Tie { others } => Some(others.clone()),
                _ => None,
            })
            .expect("a tie is a point to check");
        let other = tie[0].clone();
        let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        let label = tr!("import-tie-use", name = other.clone());
        let at = painted
            .iter()
            .find(|t| t.text == label)
            .expect("the other template is offered")
            .center;
        click_at(&ctx, &mut bench.state, &mut actions, at);
        assert_eq!(bench.state.template_in_use(), Some(other));
    }

    /// #760: a row of the templates list is a list row: its name starts clear
    /// of the accent strip and is centred in it, two rows do not overlap, and
    /// a click on a name selects it. Witness: the label back without the row
    /// of the kit.
    #[test]
    fn a_template_row_is_a_list_row() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(SURE);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        without_guide(&ctx, &mut bench.state, &mut actions);
        for name in ["Alpha", "Beta"] {
            bench.state.template_save_open();
            bench.state.template_save_draft_mut().unwrap().name = name.to_string();
            bench.state.template_save_commit();
        }
        bench.state.template_manage_open();
        let mut rows = Vec::new();
        for name in ["Alpha", "Beta"] {
            paint(&ctx, &mut bench.state, &mut actions, Vec::new());
            let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
            // The list is the leftmost place where the name is written.
            let at = painted
                .iter()
                .filter(|t| t.text == name)
                .map(|t| t.center)
                .min_by(|a, b| a.x.total_cmp(&b.x))
                .expect("listed");
            click_at(&ctx, &mut bench.state, &mut actions, at);
            let manage = bench.state.template_manage().expect("open");
            assert_eq!(manage.selected.as_deref(), Some(name));
            paint(&ctx, &mut bench.state, &mut actions, Vec::new());
            let shapes = stokesforge_ui_testkit::image(&ctx, Vec::new(), |ui| {
                super::import_window(ui.ctx(), &mut bench.state, &mut actions)
            });
            let marks = stokesforge_ui_testkit::selected_row_marks(&shapes);
            assert_eq!(marks.len(), 1, "{name}: one selected row");
            let label = shapes
                .iter()
                .filter_map(|item| match &item.shape {
                    egui::Shape::Text(text) if text.galley.text() == name => {
                        Some(item.shape.visual_bounding_rect())
                    }
                    _ => None,
                })
                .min_by(|a, b| a.left().total_cmp(&b.left()))
                .expect("painted");
            assert!(
                label.left() >= marks[0].right() + 2.0,
                "{name}: {label:?} {marks:?}"
            );
            assert!(
                (label.center().y - marks[0].center().y).abs() <= 2.0,
                "{name}: {label:?} {marks:?}"
            );
            rows.push(marks[0]);
        }
        assert!(rows[0].bottom() <= rows[1].top() + 0.1, "{rows:?}");
    }

    /// Manage Templates lists the answers remembered per kind of file, each
    /// with a Forget action that brings the doubt back.
    #[test]
    fn manage_templates_lists_the_remembered_answers_and_forgets_one() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(DOUBTS);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        without_guide(&ctx, &mut bench.state, &mut actions);
        let before = bench.state.to_check_count();
        assert!(before > 0);
        let first = bench.state.to_check()[0].id.clone();
        bench.state.to_check_mark(&first);
        assert_eq!(bench.state.to_check_count(), before - 1);
        let answers = bench.state.remembered_answers();
        assert_eq!(answers.len(), 1, "one answer is remembered");
        bench.state.template_manage_open();
        paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        assert!(painted
            .iter()
            .any(|t| t.text == tr!("import-answers-title")));
        assert!(painted
            .iter()
            .any(|t| t.text.contains(&answers[0].doubt_text)));
        click_text(
            &ctx,
            &mut bench.state,
            &mut actions,
            &tr!("import-answers-forget"),
        );
        assert!(bench.state.remembered_answers().is_empty());
        assert_eq!(bench.state.to_check_count(), before, "the doubt is back");
    }

    /// While a template window is open the import screen below ignores the
    /// pointer: a wheel over the grid does not scroll it, and the same wheel
    /// does when nothing is open (the control).
    #[test]
    fn the_screen_under_a_template_window_ignores_the_pointer() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let wheel = vec![
            egui::Event::PointerMoved(egui::pos2(654.0, 291.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                phase: egui::TouchPhase::Move,
                delta: egui::vec2(-300.0, 0.0),
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let moved = |open_manage: bool| {
            let mut bench = bench(&super::test_bench::kinetic_630_by_241());
            let ctx = stokesforge_ui_testkit::context();
            let mut actions = Vec::new();
            without_guide(&ctx, &mut bench.state, &mut actions);
            if open_manage {
                bench.state.template_manage_open();
            }
            let shot = |painted: Vec<stokesforge_ui_testkit::Text>| -> Vec<(String, i32, i32)> {
                painted
                    .into_iter()
                    .map(|t| (t.text, t.center.x as i32, t.center.y as i32))
                    .collect()
            };
            settle(&ctx, &mut bench.state, &mut actions);
            let before = shot(paint(&ctx, &mut bench.state, &mut actions, Vec::new()));
            for _ in 0..3 {
                paint(&ctx, &mut bench.state, &mut actions, wheel.clone());
            }
            let after = shot(paint(&ctx, &mut bench.state, &mut actions, Vec::new()));
            before != after
        };
        assert!(moved(false), "control: the wheel scrolls the open screen");
        assert!(
            !moved(true),
            "a wheel under Manage Templates scrolls nothing"
        );
    }

    /// The body of Save as Template scrolls: its last line, below the window's
    /// edge at the default size, is reached by the wheel, the footer staying put.
    #[test]
    fn save_as_template_scrolls_to_its_last_line() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(SURE);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        without_guide(&ctx, &mut bench.state, &mut actions);
        bench.state.template_save_open();
        bench
            .state
            .template_save_draft_mut()
            .expect("the draft is open")
            .rules
            .extend((0..40).map(|n| format!("long rule {n}")));
        settle(&ctx, &mut bench.state, &mut actions);
        let last = "\u{2022} long rule 39";
        let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        // Two « Cancel »: the import's and the window's (painted last).
        let cancel = painted
            .iter()
            .rfind(|t| t.text == "Cancel")
            .expect("the footer of Save as Template")
            .center
            .y;
        let at = |p: &[stokesforge_ui_testkit::Text]| {
            p.iter().find(|t| t.text == last).map(|t| t.center.y)
        };
        assert!(at(&painted).is_none_or(|y| y > cancel), "hidden at first");
        // The window is centered: the wheel goes over its body.
        let wheel = vec![
            egui::Event::PointerMoved(egui::pos2(700.0, 300.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                phase: egui::TouchPhase::Move,
                delta: egui::vec2(0.0, -5000.0),
                modifiers: egui::Modifiers::NONE,
            },
        ];
        for _ in 0..4 {
            paint(&ctx, &mut bench.state, &mut actions, wheel.clone());
        }
        let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        let y = at(&painted).expect("the last line is painted once scrolled");
        assert!(
            y < cancel,
            "the last line ({y}) is above the footer ({cancel})"
        );
    }

    /// A click whose press and release reach egui in the same frame (a tap, or
    /// a slow frame).
    fn quick_click(
        ctx: &egui::Context,
        state: &mut stokesforge_app_state::state::AppState,
        actions: &mut Vec<Action>,
        pos: egui::Pos2,
        button: egui::PointerButton,
    ) {
        paint(ctx, state, actions, vec![egui::Event::PointerMoved(pos)]);
        let events = [true, false]
            .map(|pressed| egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: egui::Modifiers::NONE,
            })
            .to_vec();
        paint(ctx, state, actions, events);
        settle(ctx, state, actions);
    }

    fn window_layer() -> egui::LayerId {
        egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("stokesforge_import_wizard"),
        )
    }

    /// #770: a list reopened by a click that also raises the Import window
    /// stays above it. Witness: no `keep_above` in `drop_list`.
    #[test]
    fn a_reopened_list_of_the_import_window_stays_above_it() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(SURE);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        let painted = without_guide(&ctx, &mut bench.state, &mut actions);
        let to = painted
            .iter()
            .find(|t| t.text.starts_with("To: "))
            .expect("the To: list")
            .center;
        let entry = tr!("import-destination-new");
        let left = egui::PointerButton::Primary;
        for round in ["first opening", "reopened", "reopened again"] {
            quick_click(&ctx, &mut bench.state, &mut actions, to, left);
            let painted = paint(&ctx, &mut bench.state, &mut actions, Vec::new());
            let at = painted
                .iter()
                .find(|t| t.text == entry)
                .unwrap_or_else(|| panic!("{round}: no list"))
                .center;
            let top = ctx.layer_id_at(at).expect("a layer under the list");
            assert_ne!(top, window_layer(), "{round}: the list is behind");
            quick_click(&ctx, &mut bench.state, &mut actions, to, left);
        }
    }

    /// #770: with the guide up, the first Escape closes the list, the second
    /// the guide. Witness: the guide taking Escape while a list is open.
    #[test]
    fn a_list_takes_escape_before_the_guide() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(SURE);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        let painted = settle(&ctx, &mut bench.state, &mut actions);
        assert!(bench.state.import_guide_open());
        // Escape with a list open.
        let to = painted
            .iter()
            .find(|t| t.text.starts_with("To: "))
            .unwrap()
            .center;
        let left = egui::PointerButton::Primary;
        quick_click(&ctx, &mut bench.state, &mut actions, to, left);
        assert!(egui::Popup::is_any_open(&ctx), "the list is open");
        paint(&ctx, &mut bench.state, &mut actions, vec![escape()]);
        settle(&ctx, &mut bench.state, &mut actions);
        assert!(!egui::Popup::is_any_open(&ctx), "Escape closed the list");
        assert!(bench.state.import_guide_open(), "the guide stays");
        assert!(bench.state.import_state().is_some(), "and the window");
    }

    /// #770: « Add condition » drops a menu of the application: rows of the
    /// menu's width, the rule keeps it open, an entry adds its condition and
    /// closes it. Witness: a plain `egui::Popup::menu` in place of
    /// `drop_down`.
    #[test]
    fn add_condition_is_a_drop_down_of_the_application() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(SURE);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        without_guide(&ctx, &mut bench.state, &mut actions);
        bench.state.template_save_open();
        settle(&ctx, &mut bench.state, &mut actions);
        let conditions = |state: &stokesforge_app_state::state::AppState| {
            state.template_save_draft().unwrap().conditions().len()
        };
        let before = conditions(&bench.state);
        let button = format!("{}\u{2003}\u{2002}", tr!("import-condition-add"));
        let (short, long) = (
            tr!("import-condition-add-ext"),
            tr!("import-condition-add-columns"),
        );
        click_text(&ctx, &mut bench.state, &mut actions, &button);
        let painted = settle(&ctx, &mut bench.state, &mut actions);
        let at = |text: &str| {
            painted
                .iter()
                .find(|t| t.text == text)
                .unwrap_or_else(|| panic!("no {text}"))
                .center
        };
        let (short_at, long_at) = (at(&short), at(&long));
        let highlight = |state: &mut stokesforge_app_state::state::AppState,
                         actions: &mut Vec<Action>,
                         pos: egui::Pos2| {
            paint(&ctx, state, actions, vec![egui::Event::PointerMoved(pos)]);
            settle(&ctx, state, actions);
            let fill = ctx.global_style().visuals.widgets.hovered.weak_bg_fill;
            stokesforge_ui_testkit::image(&ctx, Vec::new(), |ui| {
                super::import_window(ui.ctx(), state, actions)
            })
            .into_iter()
            .find_map(|shape| match shape.shape {
                egui::Shape::Rect(r) if r.fill == fill && r.rect.contains(pos) => Some(r.rect),
                _ => None,
            })
            .expect("the row under the pointer is highlighted")
        };
        let short_row = highlight(&mut bench.state, &mut actions, short_at);
        let long_row = highlight(&mut bench.state, &mut actions, long_at);
        assert_eq!(short_row.x_range(), long_row.x_range(), "full width");
        // The rule under the last entry of the section.
        let rule = egui::pos2(short_row.center().x, short_row.bottom() + 3.5);
        click_at(&ctx, &mut bench.state, &mut actions, rule);
        let painted = settle(&ctx, &mut bench.state, &mut actions);
        assert!(painted.iter().any(|t| t.text == short), "still open");
        assert_eq!(conditions(&bench.state), before, "nothing added");
        // The far end of a row is the row.
        let end = egui::pos2(short_row.right() - 2.0, short_row.center().y);
        click_at(&ctx, &mut bench.state, &mut actions, end);
        let painted = settle(&ctx, &mut bench.state, &mut actions);
        assert_eq!(conditions(&bench.state), before + 1, "added");
        assert!(!painted.iter().any(|t| t.text == short), "closed");
    }

    /// #770: the action bar of a marked line is over the guide card, also after
    /// a click on the card. Witness: the bar painted in the layer of the window.
    #[test]
    fn the_action_bar_is_over_the_guide() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(SURE);
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        let painted = settle(&ctx, &mut bench.state, &mut actions);
        let next = tr!("import-guide-next");
        let at = |painted: &[stokesforge_ui_testkit::Text], text: &str| {
            painted
                .iter()
                .find(|t| t.text == text)
                .unwrap_or_else(|| panic!("no {text}: {painted:?}"))
                .center
        };
        // A click on the card brings it forward.
        click_text(&ctx, &mut bench.state, &mut actions, &next);
        let painted_after = settle(&ctx, &mut bench.state, &mut actions);
        let card = ctx
            .layer_id_at(at(&painted_after, &next))
            .expect("the guide");
        assert_ne!(card, window_layer(), "the card is over the window");
        let card_area = ctx.memory(|memory| memory.area_rect(card.id)).unwrap();
        let cell = at(&painted, "799");
        let line = egui::pos2(card_area.left() - 40.0, cell.y);
        let secondary = egui::PointerButton::Secondary;
        quick_click(&ctx, &mut bench.state, &mut actions, line, secondary);
        let painted_bar = settle(&ctx, &mut bench.state, &mut actions);
        let entry = tr!("import-role-data-end");
        let button = at(&painted_bar, &entry);
        let bar = ctx.layer_id_at(button).expect("the bar");
        assert!(bar != card && bar != window_layer(), "{bar:?}");
        let bar_area = ctx.memory(|memory| memory.area_rect(bar.id)).unwrap();
        let shared = bar_area.intersect(card_area);
        assert!(shared.is_positive(), "{bar_area:?} {card_area:?}");
        assert_eq!(ctx.layer_id_at(shared.center()), Some(bar));
    }

    /// #770: « New Folder… » gives the open Folder list the room of its name
    /// field, without closing it. Witness: no `measure_again` in `drop_list`.
    #[test]
    fn the_folder_list_grows_for_the_new_folder_name() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(SURE);
        // Enough rows for the list to have its own size, as in the report.
        let parent = bench.state.tree().root();
        for _ in 0..2 {
            bench.state.dispatch(Action::AddFolder { parent });
        }
        let ctx = stokesforge_ui_testkit::context();
        let mut actions = Vec::new();
        without_guide(&ctx, &mut bench.state, &mut actions);
        let button = tr!("import-footer-folder", value = "Project");
        click_text(&ctx, &mut bench.state, &mut actions, &button);
        let painted = settle(&ctx, &mut bench.state, &mut actions);
        let row = painted
            .iter()
            .find(|t| t.text == tr!("import-folder-new"))
            .expect("the list is open")
            .center;
        let list = ctx.layer_id_at(row).expect("the list").id;
        let width = ctx.memory(|memory| memory.area_rect(list)).unwrap().width();
        click_text(
            &ctx,
            &mut bench.state,
            &mut actions,
            &tr!("import-folder-new"),
        );
        let painted = settle(&ctx, &mut bench.state, &mut actions);
        let at = |text: String| {
            painted
                .iter()
                .find(|t| t.text == text)
                .unwrap_or_else(|| panic!("no {text}: {painted:?}"))
                .center
        };
        let root = at("Project".to_owned());
        let list = ctx.layer_id_at(root).expect("the list");
        assert_ne!(list, window_layer(), "the list is open");
        let field = at(tr!("import-folder-name-hint"));
        let shown = ctx.memory(|memory| memory.area_rect(list.id)).unwrap();
        assert!(
            shown.contains(field),
            "the field is cut: {shown:?} {field:?}"
        );
        assert!(shown.contains(root), "the top row left: {shown:?} {root:?}");
        // No wider than the name field needs.
        assert!(shown.width() < width + 150.0, "{width} then {shown:?}");
    }
}
