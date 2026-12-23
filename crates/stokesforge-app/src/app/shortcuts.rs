//! Global handling of the keyboard shortcuts of the application (the shell):
//! the consumption of undo/redo in the active viewport, the three keys a
//! detached window reads, their reminders spelled out in full, and the table
//! [`HELP`] the Help › Keyboard Shortcuts window is generated from.
//!
//! Moved out of `app.rs` as is (#117). The global consumption of shortcuts,
//! `collect_shortcuts`, stays in `app.rs` (#115). A detached window reads
//! three of them, Undo, Redo and Save, with [`read_detached_history_and_save`]
//! (#459): a content feature works everywhere, a global feature stays in the
//! main window.
//!
//! The constants themselves (`SHORTCUT_*`, `KEY_*`) live in the single registry
//! of keys, `keys.rs` (#231, S-K1; #668). A new shortcut is added there **and**
//! in [`HELP`], at the bottom of this file, otherwise it stays invisible to the
//! user.

use eframe::egui;

use stokesforge_app_state::state::Action;
use stokesforge_app_state::tr;

use stokesforge_widgets::keys::{
    KEY_ALT_ARROW_DOWN, KEY_LAYOUT_SNAP, SHORTCUT_COPY, SHORTCUT_COPY_FULL_COLUMNS,
    SHORTCUT_COPY_GRAPH_WITH_DATA, SHORTCUT_CUT, SHORTCUT_DUPLICATE_OBJECT,
    SHORTCUT_DUPLICATE_SHEET, SHORTCUT_EDIT_CELL, SHORTCUT_EXPORT_GRAPH, SHORTCUT_IMPORT_TEXT,
    SHORTCUT_MOVE_SERIES_DOWN, SHORTCUT_MOVE_SERIES_UP, SHORTCUT_NEW_PROJECT, SHORTCUT_OPEN,
    SHORTCUT_PASTE, SHORTCUT_PASTE_ABSOLUTE, SHORTCUT_PASTE_TRANSPOSED, SHORTCUT_REDO_Y,
    SHORTCUT_REDO_Z, SHORTCUT_RENAME_OBJECT, SHORTCUT_RUN_SCRIPT, SHORTCUT_SAVE, SHORTCUT_SAVE_AS,
    SHORTCUT_SELECT_ALL, SHORTCUT_UNDO,
};

/// Undo/redo in the active viewport, root or detached workbook.
///
/// Stands aside while a modal dialog is open in this viewport: a text field of
/// the dialog keeps its own text undo, and the command the key would send is
/// refused anyway while the dialog's history macro is open (#457).
pub(super) fn collect_undo_redo_shortcuts(ctx: &egui::Context, actions: &mut Vec<Action>) {
    if super::dialogs::modal_shown(ctx) {
        return;
    }
    ctx.input_mut(|input| {
        // Redo is tested before undo: Ctrl+Shift+Z would also match Ctrl+Z
        // with the extra modifiers.
        if input.consume_shortcut(&SHORTCUT_REDO_Z) || input.consume_shortcut(&SHORTCUT_REDO_Y) {
            actions.push(Action::Redo);
        } else if input.consume_shortcut(&SHORTCUT_UNDO) {
            actions.push(Action::Undo);
        }
    });
}

/// The three global keys a detached window reads (#459): Ctrl+Z, Ctrl+Y (and
/// Ctrl+Shift+Z) and Ctrl+S. A content feature works everywhere, a global
/// feature stays in the main window: nothing else (Ctrl+N, Ctrl+O, Ctrl+E,
/// Ctrl+Shift+S...) acts from a detached window.
///
/// Called **first** in the window's frame, before anything is painted: a text
/// field that has the keyboard (a cell, the console, a name field) then never
/// sees the key, so one press is one action on the history stack and the text
/// being typed stays as it is. The caller appends the result **after** the
/// actions the frame's own gestures produce (#398), through the window's
/// `requests.actions`, which the root drains with the dialog refusal of #471.
///
/// Ctrl+Shift+S is consumed first and dropped: Ctrl+S would match it too, and
/// Save As would silently save. The Ctrl+S that reaches the root with no file
/// yet opens the system file picker there (`Action::Save`).
pub(super) fn read_detached_history_and_save(ctx: &egui::Context) -> Vec<Action> {
    ctx.input_mut(|input| input.consume_shortcut(&SHORTCUT_SAVE_AS));
    let mut actions = Vec::new();
    collect_undo_redo_shortcuts(ctx, &mut actions);
    if !super::dialogs::modal_shown(ctx) && ctx.input_mut(|i| i.consume_shortcut(&SHORTCUT_SAVE)) {
        actions.push(Action::Save);
    }
    actions
}

/// Ctrl+Q in a detached window quits nothing and closes nothing: the
/// application quits from the main window only (#459). egui itself would close
/// the window where the key is pressed (`Options::quit_shortcuts`, read at the
/// end of the pass), and a typed cell would seem lost. The key is consumed and
/// the window says where Quit is.
pub(super) fn refuse_quit_in_detached(ctx: &egui::Context) {
    let shortcuts = ctx.options(|options| options.quit_shortcuts.clone());
    let pressed = ctx.input_mut(|input| {
        shortcuts.iter().fold(false, |seen, shortcut| {
            input.consume_shortcut(shortcut) | seen
        })
    });
    if pressed {
        super::window_band::post(
            ctx,
            ctx.viewport_id(),
            tr!("refused-quit-in-main"),
            super::window_band::BandLevel::Warning,
        );
    }
}
/// Shortcut reminder for Backspace, spelled out in full rather than through
/// `Context::format_shortcut`.
///
/// egui names its keys in English ("Backspace", "Delete"): passing them
/// through `format_shortcut` would put two English words in the middle of a
/// fully French menu. Shortcuts with a modifier, on the other hand, render
/// identically in all languages ("Ctrl+C") and are better off going through
/// `format_shortcut`, which knows how to adapt them to macOS.
pub(super) fn shortcut_text_backspace() -> String {
    tr!("shortcut-backspace")
}

/// Counterpart of [`shortcut_text_backspace`] for Delete.
pub(super) fn shortcut_text_delete() -> String {
    tr!("shortcut-delete")
}

/// Where a shortcut applies: the sections of Help › Keyboard Shortcuts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum HelpArea {
    General,
    Workbook,
    Graph,
    Managers,
    Fields,
}

impl HelpArea {
    pub(super) const ALL: [HelpArea; 5] = [
        HelpArea::General,
        HelpArea::Workbook,
        HelpArea::Graph,
        HelpArea::Managers,
        HelpArea::Fields,
    ];

    pub(super) fn title(self) -> String {
        match self {
            HelpArea::General => tr!("help-area-general"),
            HelpArea::Workbook => tr!("help-area-workbook"),
            HelpArea::Graph => tr!("help-area-graph"),
            HelpArea::Managers => tr!("help-area-managers"),
            HelpArea::Fields => tr!("help-area-fields"),
        }
    }
}

/// What is shown to the right of a help row.
pub(super) enum HelpKeys {
    /// A shortcut with a modifier, written by `Context::format_shortcut`.
    Shortcut(&'static egui::KeyboardShortcut),
    /// Two equivalent shortcuts.
    Either(
        &'static egui::KeyboardShortcut,
        &'static egui::KeyboardShortcut,
    ),
    /// A key or gesture that is not a shortcut with a modifier (Delete, the
    /// wheel): translated text.
    Text(fn() -> String),
}

/// A row of Help › Keyboard Shortcuts.
pub(super) struct HelpEntry {
    pub(super) area: HelpArea,
    pub(super) label: fn() -> String,
    pub(super) keys: HelpKeys,
}

impl HelpEntry {
    /// The keys of the row, as they are displayed.
    pub(super) fn keys_text(&self, ctx: &egui::Context) -> String {
        self.keys_text_with(|shortcut| ctx.format_shortcut(shortcut))
    }

    /// Same as [`keys_text`](Self::keys_text) with another spelling of a
    /// shortcut: the manual pages (#364) spell them the same way on every
    /// host (Ctrl, never the Cmd symbol).
    pub(super) fn keys_text_with(
        &self,
        format: impl Fn(&egui::KeyboardShortcut) -> String,
    ) -> String {
        match &self.keys {
            HelpKeys::Shortcut(shortcut) => format(shortcut),
            HelpKeys::Either(a, b) => {
                tr!("help-keys-either", first = format(a), second = format(b))
            }
            HelpKeys::Text(text) => text(),
        }
    }
}

macro_rules! entry {
    ($area:ident, $label:literal, shortcut $shortcut:expr) => {
        HelpEntry {
            area: HelpArea::$area,
            label: || tr!($label),
            keys: HelpKeys::Shortcut(&$shortcut),
        }
    };
    ($area:ident, $label:literal, either $a:expr, $b:expr) => {
        HelpEntry {
            area: HelpArea::$area,
            label: || tr!($label),
            keys: HelpKeys::Either(&$a, &$b),
        }
    };
    ($area:ident, $label:literal, text $text:expr) => {
        HelpEntry {
            area: HelpArea::$area,
            label: || tr!($label),
            keys: HelpKeys::Text($text),
        }
    };
}

/// The shortcuts the help shows, in the display order of each section. A new
/// shortcut of the registry is added here, otherwise the user does not
/// discover it (S-K5).
pub(super) const HELP: &[HelpEntry] = &[
    entry!(General, "help-undo", shortcut SHORTCUT_UNDO),
    entry!(General, "help-redo", either SHORTCUT_REDO_Y, SHORTCUT_REDO_Z),
    entry!(General, "help-new-project", shortcut SHORTCUT_NEW_PROJECT),
    entry!(General, "help-open", shortcut SHORTCUT_OPEN),
    entry!(General, "help-save", shortcut SHORTCUT_SAVE),
    entry!(General, "help-save-as", shortcut SHORTCUT_SAVE_AS),
    entry!(
        General,
        "help-import",
        text || SHORTCUT_IMPORT_TEXT.to_string()
    ),
    entry!(General, "help-export-graph", shortcut SHORTCUT_EXPORT_GRAPH),
    entry!(General, "help-run-script", shortcut SHORTCUT_RUN_SCRIPT),
    entry!(Workbook, "help-edit-cell", shortcut SHORTCUT_EDIT_CELL),
    entry!(Workbook, "help-select-all", shortcut SHORTCUT_SELECT_ALL),
    entry!(Workbook, "help-copy", shortcut SHORTCUT_COPY),
    entry!(Workbook, "help-copy-full-columns", shortcut SHORTCUT_COPY_FULL_COLUMNS),
    entry!(Workbook, "help-cut", shortcut SHORTCUT_CUT),
    entry!(Workbook, "help-paste", shortcut SHORTCUT_PASTE),
    entry!(Workbook, "help-paste-absolute", shortcut SHORTCUT_PASTE_ABSOLUTE),
    entry!(Workbook, "help-paste-transposed", shortcut SHORTCUT_PASTE_TRANSPOSED),
    entry!(Workbook, "help-clear-cells", text shortcut_text_delete),
    entry!(Workbook, "help-duplicate-sheet", shortcut SHORTCUT_DUPLICATE_SHEET),
    entry!(Graph, "help-copy-graph", shortcut SHORTCUT_COPY),
    entry!(Graph, "help-copy-graph-with-data", shortcut SHORTCUT_COPY_GRAPH_WITH_DATA),
    entry!(Graph, "help-delete-object", text shortcut_text_delete),
    entry!(Graph, "help-move-series-up", shortcut SHORTCUT_MOVE_SERIES_UP),
    entry!(Graph, "help-move-series-down", shortcut SHORTCUT_MOVE_SERIES_DOWN),
    entry!(Graph, "help-zoom", text || tr!("help-keys-ctrl-wheel")),
    entry!(Graph, "help-layout-snap", shortcut KEY_LAYOUT_SNAP),
    entry!(
        Graph,
        "help-layout-nudge",
        text || tr!("help-keys-four-arrows")
    ),
    entry!(
        Graph,
        "help-layout-nudge-ten",
        text || tr!("help-keys-shift-four-arrows")
    ),
    entry!(Graph, "help-layout-leave", text || tr!("help-keys-escape")),
    entry!(Managers, "help-rename", shortcut SHORTCUT_RENAME_OBJECT),
    entry!(Managers, "help-delete-selection", text shortcut_text_delete),
    entry!(Managers, "help-duplicate", shortcut SHORTCUT_DUPLICATE_OBJECT),
    entry!(Managers, "help-copy", shortcut SHORTCUT_COPY),
    entry!(Managers, "help-cut", shortcut SHORTCUT_CUT),
    entry!(Managers, "help-paste", shortcut SHORTCUT_PASTE),
    entry!(
        Managers,
        "help-select-neighbour",
        text || tr!("help-keys-arrows")
    ),
    entry!(
        Managers,
        "help-extend-selection",
        text || tr!("help-keys-shift-arrows")
    ),
    entry!(
        Managers,
        "help-fold-with-arrows",
        text || tr!("help-keys-left-right")
    ),
    entry!(Managers, "help-open-entry", text || tr!("help-keys-enter")),
    entry!(Fields, "help-validate", text || tr!("help-keys-enter")),
    entry!(Fields, "help-cancel", text || tr!("help-keys-escape")),
    entry!(Fields, "help-next-field", text || tr!("help-keys-tab")),
    entry!(Fields, "help-step-value", text || tr!("help-keys-arrows")),
    entry!(
        Fields,
        "help-step-value-ten",
        text || tr!("help-keys-shift-arrows")
    ),
    entry!(Fields, "help-open-list", shortcut KEY_ALT_ARROW_DOWN),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// What [`collect_undo_redo_shortcuts`] draws from a frame where `key` is
    /// pressed with `modifiers`, then what is left of it for a second reader
    /// in the same frame.
    fn actions_for(key: egui::Key, modifiers: egui::Modifiers) -> (Vec<Action>, Vec<Action>) {
        let context = egui::Context::default();
        let mut first = Vec::new();
        let mut leftovers = Vec::new();
        let mut output = context.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..Default::default()
            },
            |ui| {
                collect_undo_redo_shortcuts(ui.ctx(), &mut first);
                collect_undo_redo_shortcuts(ui.ctx(), &mut leftovers);
            },
        );
        output.textures_delta.clear();
        (first, leftovers)
    }

    /// Ctrl+Z undoes; Ctrl+Y and Ctrl+Shift+Z redo. Ctrl+Shift+Z contains
    /// Ctrl+Z: it must redo **without** undoing (redo is tested first). The
    /// shortcut is consumed: a second reader of the same frame sees nothing of
    /// it, and Z without Ctrl is not a shortcut.
    #[test]
    fn undo_and_redo_are_read_from_the_keyboard_only_once() {
        let ctrl = egui::Modifiers::COMMAND.plus(egui::Modifiers::CTRL);
        let ctrl_shift = ctrl.plus(egui::Modifiers::SHIFT);
        for (key, modifiers, expected) in [
            (egui::Key::Z, ctrl, vec![Action::Undo]),
            (egui::Key::Y, ctrl, vec![Action::Redo]),
            (egui::Key::Z, ctrl_shift, vec![Action::Redo]),
            (egui::Key::Z, egui::Modifiers::NONE, vec![]),
            (egui::Key::A, ctrl, vec![]),
        ] {
            let (first, leftovers) = actions_for(key, modifiers);
            assert_eq!(first, expected, "{key:?} {modifiers:?}");
            assert!(leftovers.is_empty(), "{key:?} {modifiers:?} read twice");
        }
    }
}

#[cfg(test)]
mod help_tests {
    use super::*;

    /// Each help section has rows, each row a non-empty key text, in both
    /// languages.
    #[test]
    fn the_shortcut_help_is_complete() {
        let ctx = egui::Context::default();
        for area in HelpArea::ALL {
            assert!(
                HELP.iter().any(|entry| entry.area == area),
                "empty section: {area:?}"
            );
        }
        for entry in HELP {
            assert!(!(entry.label)().is_empty());
            assert!(!entry.keys_text(&ctx).is_empty());
        }
    }

    /// The help is generated from the registry: every consumed `SHORTCUT_*`
    /// constant appears in it. A forgotten shortcut would fail this test.
    #[test]
    fn every_consumed_shortcut_appears_in_the_help() {
        let ctx = egui::Context::default();
        let shown: Vec<String> = HELP.iter().map(|entry| entry.keys_text(&ctx)).collect();
        for shortcut in [
            &SHORTCUT_UNDO,
            &SHORTCUT_REDO_Y,
            &SHORTCUT_SAVE,
            &SHORTCUT_SAVE_AS,
            &SHORTCUT_OPEN,
            &SHORTCUT_NEW_PROJECT,
            &SHORTCUT_EXPORT_GRAPH,
            &SHORTCUT_RUN_SCRIPT,
            &SHORTCUT_RENAME_OBJECT,
            &SHORTCUT_EDIT_CELL,
            &SHORTCUT_MOVE_SERIES_UP,
            &SHORTCUT_MOVE_SERIES_DOWN,
            &SHORTCUT_DUPLICATE_SHEET,
            &SHORTCUT_DUPLICATE_OBJECT,
            &SHORTCUT_SELECT_ALL,
        ] {
            let text = ctx.format_shortcut(shortcut);
            assert!(
                shown.iter().any(|keys| keys.contains(&text)),
                "{text} missing from the help"
            );
        }
    }
}
