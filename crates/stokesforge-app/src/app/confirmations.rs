//! The application's **blocking** dialogs (#229,
//! `docs/interface-standard.md`, § Confirmations): while one waits for its
//! answer, it is the only one acting in the frame (`StokesForgeApp::
//! blocking_confirmations` empties the other actions).
//!
//! Classification of the dialogs that ask something (S-F3):
//!
//! - **confirmations** — only what Ctrl+Z does not recover: unsaved project
//!   (New Project, Open…, Quit, window close:
//!   "Discard Changes · Cancel · Save"), export that would overwrite a file
//!   the native picker did not see (here), deletion of an import template
//!   (`import_wizard`). An undoable deletion (sheet, Project Manager objects)
//!   asks nothing;
//! - **choices** — a question where no answer is "yes": the X axis of a row
//!   drop (here), deletion of a computation with or without its columns
//!   (`analysis_dialog`), export of stale series (`stale_export`). They keep
//!   the shape of dialogs (`modal_dialog_with`);
//! - **serious failure** (S-M8) — failed save, unreadable project: message,
//!   Close and one possible action.

use eframe::egui;

use stokesforge_app_state::state::{
    Action, AlertKind, AppState, RowAxis, UnsavedChoice, UnsavedGesture,
};
use stokesforge_app_state::tr;

use super::dialogs::{
    modal_alert, modal_confirm, modal_dialog_with, modal_read_only, modal_read_only_with,
    modal_save_changes, AlertOutcome, ConfirmOutcome, DialogFooter, DialogNature, DialogOutcome,
    PlainSize, SaveChangesOutcome, SizeClass,
};

// All blocking dialogs are of class Small (S-F11), the default size of their
// nature, except two read-only ones that ask for it.

/// The confirmation before a user theme is deleted (#542). The user's library
/// has no history: Ctrl+Z cannot bring a theme back (a project theme is
/// undoable and asks nothing). Painted by `show_edit_dialogs` **before** Graph
/// Properties, so that its Escape cancels this question only; it does not
/// block the other actions, the modal backdrop already blocks the clicks.
pub(super) fn theme_delete_window(
    ctx: &egui::Context,
    state: &AppState,
    actions: &mut Vec<Action>,
) {
    let Some(theme) = state.pending_theme_delete() else {
        return;
    };
    let name = state
        .theme_by_key(theme)
        .map(|theme| theme.name)
        .unwrap_or_default();
    match modal_confirm(
        ctx,
        egui::Id::new("stokesforge_delete_theme"),
        &tr!("theme-delete-title"),
        PlainSize::Default,
        &tr!("theme-delete-verb"),
        &tr!("theme-delete-verb", "hint"),
        |ui| {
            ui.label(tr!("theme-delete-body", name = name.as_str()));
        },
    ) {
        ConfirmOutcome::Open => {}
        ConfirmOutcome::Confirm => actions.push(Action::ConfirmDeleteTheme),
        ConfirmOutcome::Cancel => actions.push(Action::CancelDeleteTheme),
    }
}

/// Puts the alert box and its backdrop above the other modals of its order.
fn bring_alert_to_front(ctx: &egui::Context) {
    let alert_id = egui::Id::new("stokesforge_alert");
    for layer_id in [alert_id.with("backdrop"), alert_id] {
        ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, layer_id));
    }
}

/// Paints the pending blocking dialog, if there is one, and pushes its answer.
pub(super) fn show(ctx: &egui::Context, state: &AppState, actions: &mut Vec<Action>) {
    if let Some(gesture) = state.unsaved_pending() {
        unsaved_dialog(ctx, gesture, actions);
    }
    if let Some(alert) = state.alert().filter(|a| a.kind == AlertKind::LowRSquared) {
        // A warning, not a failure (#288): nothing to retry, Close alone
        // (Enter, Escape, cross) closes it.
        // A deletion can raise it in the same frame as the window that follows
        // the gesture (#773): keep it in front, its answer comes first.
        if state.column_use_lines().is_some() {
            bring_alert_to_front(ctx);
        }
        let outcome = modal_read_only(
            ctx,
            egui::Id::new("stokesforge_alert"),
            &tr!("alert-low-r2-title"),
            PlainSize::Class(SizeClass::Small),
            |ui| {
                ui.label(tr!("alert-low-r2"));
                // Normal text: the counters are the content of the box.
                ui.label(&alert.message);
            },
        );
        if outcome != DialogOutcome::Open {
            actions.push(Action::DismissAlert);
        }
    } else if let Some(alert) = state.alert().filter(|a| a.kind == AlertKind::NoXPrime) {
        // A warning (#493), twin of the low R² one: Close (Enter, Escape, cross)
        // keeps the analysis. While the analysis window is open, "Cancel
        // Analysis" also aborts it (same effect as the window's Cancel).
        let mut cancel = false;
        let cancellable = state.row_analysis_cancellable();
        // It is raised in the same frame as the analysis window, itself a
        // modal of the same order: keep it in front, else it hides behind that
        // window and its (blocking) answer can never be given.
        bring_alert_to_front(ctx);
        let outcome = modal_read_only_with(
            ctx,
            egui::Id::new("stokesforge_alert"),
            &tr!("alert-no-x-prime-title"),
            PlainSize::Class(SizeClass::Small),
            |ui| {
                if cancellable {
                    cancel = ui
                        .add(egui::Button::new(tr!("alert-no-x-prime-cancel")))
                        .on_hover_text(tr!("alert-no-x-prime-cancel", "hint"))
                        .clicked();
                }
            },
            |ui| {
                ui.label(&alert.message);
            },
        );
        if cancel {
            actions.push(Action::DismissAlert);
            actions.push(Action::CloseAnalysis);
        } else if outcome != DialogOutcome::Open {
            actions.push(Action::DismissAlert);
        }
    } else if let Some(alert) = state.alert().filter(|a| a.kind == AlertKind::SessionLost) {
        // The session is dead (#310): the model is lost, Close closes the
        // application (`Action::DismissAlert`). The message says where the
        // backup copy is.
        let outcome = modal_read_only(
            ctx,
            egui::Id::new("stokesforge_alert"),
            &tr!("alert-session-lost-title"),
            PlainSize::Class(SizeClass::Small),
            |ui| {
                ui.label(tr!("alert-session-lost"));
                ui.label(stokesforge_widgets::theme::secondary_text(&alert.message));
            },
        );
        if outcome != DialogOutcome::Open {
            actions.push(Action::DismissAlert);
        }
    } else if let Some(alert) = state.alert() {
        let (title, intro, action, retry) = match alert.kind {
            AlertKind::SaveFailed => (
                tr!("alert-save-failed-title"),
                tr!("alert-save-failed"),
                (tr!("alert-save-as"), tr!("alert-save-as", "hint")),
                Action::PickFile(
                    stokesforge_app_state::file_picker::PickRequest::SaveProjectAs {
                        suggested: super::suggested_file_name(state.path()),
                    },
                ),
            ),
            // Handled above: neither the warning nor the lost session has an
            // action to retry.
            AlertKind::LowRSquared | AlertKind::NoXPrime | AlertKind::SessionLost => return,
            AlertKind::OpenFailed => (
                tr!("alert-open-failed-title"),
                tr!("alert-open-failed"),
                (tr!("alert-open-another"), tr!("alert-open-another", "hint")),
                Action::PickFile(stokesforge_app_state::file_picker::PickRequest::OpenProject),
            ),
        };
        match modal_alert(
            ctx,
            egui::Id::new("stokesforge_alert"),
            &title,
            PlainSize::Default,
            (&action.0, &action.1),
            |ui| {
                ui.label(intro);
                ui.label(stokesforge_widgets::theme::secondary_text(&alert.message));
            },
        ) {
            AlertOutcome::Open => {}
            AlertOutcome::Close => actions.push(Action::DismissAlert),
            AlertOutcome::Action => {
                actions.push(Action::DismissAlert);
                actions.push(retry);
            }
        }
    }
    if let Some(path) = state.pending_overwrite() {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        match modal_confirm(
            ctx,
            egui::Id::new("stokesforge_overwrite"),
            &tr!("overwrite-title"),
            PlainSize::Default,
            &tr!("overwrite-replace"),
            &tr!("overwrite-replace", "hint"),
            |ui| {
                ui.label(tr!("overwrite-confirm", name = name.as_str()));
            },
        ) {
            ConfirmOutcome::Open => {}
            ConfirmOutcome::Confirm => actions.push(Action::ConfirmOverwrite(true)),
            ConfirmOutcome::Cancel => actions.push(Action::ConfirmOverwrite(false)),
        }
    }
    if let Some((name, what)) = state.pending_discarded_save() {
        match modal_confirm(
            ctx,
            egui::Id::new("stokesforge_discarded_save"),
            &tr!("discarded-save-title"),
            PlainSize::Default,
            &tr!("discarded-save-replace"),
            &tr!("discarded-save-replace", "hint"),
            |ui| {
                ui.label(tr!(
                    "discarded-save-confirm",
                    name = name.as_str(),
                    what = what.as_str()
                ));
            },
        ) {
            ConfirmOutcome::Open => {}
            ConfirmOutcome::Confirm => actions.push(Action::ConfirmDiscardedSave(true)),
            ConfirmOutcome::Cancel => actions.push(Action::ConfirmDiscardedSave(false)),
        }
    }
    if let Some(name) = state.pending_recovery_delete() {
        match modal_confirm(
            ctx,
            egui::Id::new("stokesforge_recovery_delete"),
            &tr!("recovery-delete-title"),
            PlainSize::Default,
            &tr!("recovery-delete"),
            &tr!("recovery-delete", "hint"),
            |ui| {
                ui.label(tr!("recovery-delete-confirm", name = name.as_str()));
            },
        ) {
            ConfirmOutcome::Open => {}
            ConfirmOutcome::Confirm => actions.push(Action::ConfirmRecoveryDelete(true)),
            ConfirmOutcome::Cancel => actions.push(Action::ConfirmRecoveryDelete(false)),
        }
    }
    if let Some(path) = state.pending_script_drop() {
        script_drop_dialog(ctx, path, actions);
    }
    if state.pending_row_drop().is_some() {
        row_drop_dialog(ctx, actions);
    }
    if let Some(question) = state.extension_trust_question() {
        extension_trust_dialog(ctx, &question, actions);
    }
    if let Some(question) = state.extension_overwrite_question() {
        extension_overwrite_dialog(ctx, &question, actions);
    }
}

/// The first time an extension file is opened (#617): it is a Python file that
/// runs on this computer with the user's rights, which Ctrl+Z does not undo
/// (S-F3). Cancel is the default; Open remembers the file (its path) and runs it.
fn extension_trust_dialog(
    ctx: &egui::Context,
    question: &stokesforge_app_state::extensions::TrustQuestion,
    actions: &mut Vec<Action>,
) {
    match modal_confirm(
        ctx,
        egui::Id::new("stokesforge_extension_trust"),
        &question.title,
        PlainSize::Default,
        &question.open_label,
        &tr!("extension-trust-open", "hint"),
        |ui| {
            ui.label(&question.message);
            if let Some(installs) = &question.installs {
                ui.add_space(stokesforge_widgets::theme::SPACE_ITEM);
                ui.label(installs);
            }
        },
    ) {
        ConfirmOutcome::Open => {}
        ConfirmOutcome::Confirm => actions.push(Action::ExtensionTrust(true)),
        ConfirmOutcome::Cancel => actions.push(Action::ExtensionTrust(false)),
    }
}

/// The result column of an extension was edited by hand since (#617): a choice
/// with no "yes" answer. Overwrite (the main button), New Column (secondary),
/// Cancel (the sliders go back to the last written values).
fn extension_overwrite_dialog(
    ctx: &egui::Context,
    question: &stokesforge_app_state::extensions::OverwriteQuestion,
    actions: &mut Vec<Action>,
) {
    use stokesforge_app_state::extensions::OverwriteAnswer;
    let hint = tr!("extension-overwrite-overwrite", "hint");
    let mut new_column = false;
    match modal_dialog_with(
        ctx,
        egui::Id::new("stokesforge_extension_overwrite"),
        &question.title,
        DialogNature::Choice(PlainSize::Default),
        DialogFooter::always(&question.overwrite_label, &hint),
        |ui| {
            new_column = ui
                .button(question.new_column_label.as_str())
                .on_hover_text(tr!("extension-overwrite-new", "hint"))
                .clicked();
        },
        |ui| {
            ui.label(&question.message);
        },
    ) {
        _ if new_column => actions.push(Action::ExtensionAnswer(OverwriteAnswer::NewColumn)),
        DialogOutcome::Accept => actions.push(Action::ExtensionAnswer(OverwriteAnswer::Overwrite)),
        DialogOutcome::Cancel => actions.push(Action::ExtensionAnswer(OverwriteAnswer::Cancel)),
        DialogOutcome::Open => {}
    }
}

/// A script dropped on a window (#552): what it writes outside the project
/// is not undone by Ctrl+Z, which is why this is a confirmation (S-F3). Cancel
/// is the default; Run runs that file.
fn script_drop_dialog(ctx: &egui::Context, path: &std::path::Path, actions: &mut Vec<Action>) {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let folder = path
        .parent()
        .map(|folder| folder.display().to_string())
        .unwrap_or_default();
    match modal_confirm(
        ctx,
        egui::Id::new("stokesforge_script_drop"),
        &tr!("script-drop-title"),
        PlainSize::Default,
        &tr!("script-drop-run"),
        &tr!("script-drop-run", "hint"),
        |ui| {
            ui.label(tr!(
                "script-drop-body",
                name = name.as_str(),
                folder = folder.as_str()
            ));
            ui.label(stokesforge_widgets::theme::secondary_text(tr!(
                "script-drop-warning"
            )));
        },
    ) {
        ConfirmOutcome::Open => {}
        ConfirmOutcome::Confirm => actions.push(Action::ConfirmScriptDrop(true)),
        ConfirmOutcome::Cancel => actions.push(Action::ConfirmScriptDrop(false)),
    }
}

/// "Discard Changes · Cancel · Save" (S-F4); Enter = Save.
fn unsaved_dialog(ctx: &egui::Context, gesture: &UnsavedGesture, actions: &mut Vec<Action>) {
    let question = match gesture {
        UnsavedGesture::NewProject => tr!("unsaved-new"),
        UnsavedGesture::Open(_) | UnsavedGesture::OpenRecovery(_) => tr!("unsaved-open"),
        UnsavedGesture::Quit => tr!("unsaved-quit"),
    };
    let choice = match modal_save_changes(
        ctx,
        egui::Id::new("stokesforge_unsaved"),
        &tr!("unsaved-title"),
        PlainSize::Default,
        |ui| {
            ui.label(question);
        },
    ) {
        SaveChangesOutcome::Open => return,
        SaveChangesOutcome::Discard => UnsavedChoice::Discard,
        SaveChangesOutcome::Cancel => UnsavedChoice::Cancel,
        SaveChangesOutcome::Save => UnsavedChoice::Save,
    };
    actions.push(Action::ConfirmUnsaved(choice));
}

/// The axis choice of a row drop (#166): a **choice**, not a
/// confirmation — "Create Axis" by default, "Use Present Axis" as the second
/// button, "Cancel" abandons the drop.
fn row_drop_dialog(ctx: &egui::Context, actions: &mut Vec<Action>) {
    let label = tr!("row-drop-new-axis");
    let hint = tr!("row-drop-new-axis", "hint");
    let mut present = false;
    match modal_dialog_with(
        ctx,
        egui::Id::new("stokesforge_row_drop"),
        &tr!("row-drop-title"),
        DialogNature::Choice(PlainSize::Default),
        DialogFooter::always(&label, &hint),
        |ui| {
            if ui
                .button(tr!("row-drop-present-axis"))
                .on_hover_text(tr!("row-drop-present-axis", "hint"))
                .clicked()
            {
                present = true;
            }
        },
        |ui| {
            ui.label(tr!("row-drop-confirm"));
        },
    ) {
        _ if present => actions.push(Action::ConfirmRowDrop(Some(RowAxis::Present))),
        DialogOutcome::Accept => actions.push(Action::ConfirmRowDrop(Some(RowAxis::New))),
        DialogOutcome::Cancel => actions.push(Action::ConfirmRowDrop(None)),
        DialogOutcome::Open => {}
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::script_python;
    use super::{show, Action, AppState};
    use eframe::egui;
    use egui_kittest::kittest::Queryable;
    use std::path::PathBuf;
    use stokesforge_app_state::tr;

    struct Bench {
        _session: stokesforge_session::Session,
        _dir: tempfile::TempDir,
        script: PathBuf,
        state: AppState,
    }

    /// A state with a dropped script waiting for its answer (#552). The
    /// test interpreter is chosen by the caller (`script_python`).
    fn bench() -> egui_kittest::Harness<'static, Bench> {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("drop_run.py");
        std::fs::write(&script, "print('dropped')\n").unwrap();
        let session = stokesforge_session::Session::spawn(
            stokesforge_core::Project::new("Drop").unwrap(),
            None,
        )
        .unwrap();
        let mut state = AppState::new_with_preferences(
            session.handle(),
            String::new(),
            stokesforge_app_state::preferences::Preferences::load_from(None),
        )
        .unwrap();
        state.dispatch(Action::DropFiles {
            paths: vec![
                PathBuf::from(script.to_string_lossy().to_uppercase()),
                script.clone(),
            ],
            target_book: None,
        });
        assert!(
            state.pending_script_drop().is_none(),
            "two scripts: refused, no dialog"
        );
        state.dispatch(Action::DropFiles {
            paths: vec![script.clone()],
            target_book: None,
        });
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(800.0, 600.0))
            .build_ui_state(
                |ui, bench: &mut Bench| {
                    let mut actions = Vec::new();
                    show(ui.ctx(), &bench.state, &mut actions);
                    for action in actions {
                        bench.state.dispatch(action);
                    }
                },
                Bench {
                    _session: session,
                    _dir: dir,
                    script,
                    state,
                },
            );
        harness
            .ctx
            .set_fonts(stokesforge_render_egui::font_definitions());
        stokesforge_widgets::theme::install(&harness.ctx);
        harness.run();
        harness
    }

    /// The dialog names the file and its folder, says a script can change files,
    /// and offers Cancel and Run. Witness: paint no dialog for the pending file.
    #[test]
    fn the_dialog_names_the_file_and_its_folder_and_warns() {
        let harness = bench();
        let script = harness.state().script.clone();
        let name = script.file_name().unwrap().to_string_lossy().into_owned();
        let folder = script.parent().unwrap().display().to_string();
        harness.get_by_label(&tr!(
            "script-drop-body",
            name = name.as_str(),
            folder = folder.as_str()
        ));
        harness.get_by_label(&tr!("script-drop-warning"));
        harness.get_by_label(&tr!("script-drop-run"));
        harness.get_by_label(&tr!("dialog-cancel"));
    }

    /// Cancel and Escape run nothing; Run runs that file (once the answer is
    /// given). Witness: run on Cancel.
    #[test]
    fn cancel_and_escape_run_nothing_and_run_runs_the_file() {
        if !script_python() {
            return;
        }
        let mut harness = bench();
        harness.get_by_label(&tr!("dialog-cancel")).click();
        harness.run();
        let state = &harness.state().state;
        assert!(state.pending_script_drop().is_none());
        assert!(state.last_script_file().is_none() && !state.script_running());

        let mut harness = bench();
        harness.key_press(egui::Key::Escape);
        harness.run();
        let state = &harness.state().state;
        assert!(state.pending_script_drop().is_none());
        assert!(state.last_script_file().is_none() && !state.script_running());

        let mut harness = bench();
        harness.get_by_label(&tr!("script-drop-run")).click();
        harness.run();
        let script = harness.state().script.clone();
        let state = &harness.state().state;
        assert!(state.pending_script_drop().is_none());
        assert_eq!(state.last_script_file(), Some(script.as_path()));
        assert!(state.script_running() || state.script_output().is_some());
    }
}
