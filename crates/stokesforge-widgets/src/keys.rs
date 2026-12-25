//! Single registry of the keys of the application: every `KeyboardShortcut`
//! constant, `KEY_*` for the bare keys of a field or a list and `SHORTCUT_*`
//! for the shortcuts (those that are consumed and the decorative ones, which
//! only serve for the reminder shown in a menu).
//!
//! **Single registry of keys** (#231, S-K1): every key the application
//! consumes is a constant of this module, read by
//! `input.consume_shortcut(&…)`. No `consume_key` elsewhere (guard
//! `no_consume_key_outside_the_registry`, `tests/guards.rs`). The Help ›
//! Keyboard Shortcuts window is generated from `HELP`, at the bottom of
//! `app/shortcuts.rs`, which also holds the global handling of the shortcuts
//! (the shell): a new shortcut is added there, otherwise it stays invisible to
//! the user.

use stokesforge_app_state::tr;

/// Escape — cancels the current input, closes the list or the dialog.
pub const KEY_ESCAPE: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::Escape);
/// Enter — confirms the current input or the dialog; in a list (Project
/// Manager, Object Manager), opens the selected row (S-K9).
pub const KEY_ENTER: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::Enter);
/// Space — selects or unselects the focused row of a multi-select list (Open
/// from Document, #623).
pub const KEY_SPACE: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::Space);
/// Tab — confirms the input and moves to the next field.
pub(crate) const KEY_TAB: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::Tab);
/// Delete — deletes the selection (the grid first clears it, S-K2).
pub const KEY_DELETE: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::Delete);
/// Backspace — clears the grid selection.
pub const KEY_BACKSPACE: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::Backspace);
/// ↑ — neighboring value of a number field or a list; previous row of a
/// manager (Project Manager, Object Manager, S-K9).
pub const KEY_ARROW_UP: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::ArrowUp);
/// ↓ — neighboring value of a number field or a list; next row of a manager
/// (S-K9).
pub const KEY_ARROW_DOWN: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::ArrowDown);
/// ← — collapses the open folder, or goes to the parent folder (Project
/// Manager, #423).
pub const KEY_ARROW_LEFT: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::ArrowLeft);
/// → — expands the closed folder, or goes to its first child (Project
/// Manager, #423).
pub const KEY_ARROW_RIGHT: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::ArrowRight);
/// Shift+↑ — ten steps up in a number field; extends the selection one row
/// up in the Project Manager (#423).
pub const KEY_SHIFT_ARROW_UP: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::ArrowUp);
/// Shift+↓ — ten steps down in a number field; extends the selection one row
/// down in the Project Manager (#423).
pub const KEY_SHIFT_ARROW_DOWN: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::ArrowDown);
/// Shift+← — ten nudge steps left in the Page Layout Mode (#426).
pub const KEY_SHIFT_ARROW_LEFT: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::ArrowLeft);
/// Shift+→ — ten nudge steps right in the Page Layout Mode (#426).
pub const KEY_SHIFT_ARROW_RIGHT: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::ArrowRight);
/// G — turns Snap on or off in the Page Layout Mode (#426).
pub const KEY_LAYOUT_SNAP: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::G);
/// Alt+↓ — opens the list of suggested values of a number field.
pub const KEY_ALT_ARROW_DOWN: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::ALT, egui::Key::ArrowDown);

/// 1, 2, 3 — the first, second and third answer of a question of the Import
/// Wizard review (Enter takes the first).
pub const KEY_ANSWER_1: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::Num1);
pub const KEY_ANSWER_2: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::Num2);
pub const KEY_ANSWER_3: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::Num3);

/// Ctrl+Z — undo.
pub const SHORTCUT_UNDO: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Z);
/// Ctrl+Y — redo (Windows convention).
pub const SHORTCUT_REDO_Y: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Y);
/// Ctrl+Shift+Z — redo (Unix / macOS convention). Both are accepted.
pub const SHORTCUT_REDO_Z: egui::KeyboardShortcut = egui::KeyboardShortcut::new(
    egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
    egui::Key::Z,
);

/// Ctrl+S — save (into the already known file, with no dialog).
pub const SHORTCUT_SAVE: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::S);
/// Ctrl+Shift+S — choose a destination and save there.
pub const SHORTCUT_SAVE_AS: egui::KeyboardShortcut = egui::KeyboardShortcut::new(
    egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
    egui::Key::S,
);

/// Ctrl+O — choose a project to open.
pub const SHORTCUT_OPEN: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::O);
/// Ctrl+N — new project (confirmation if changes would be lost).
pub const SHORTCUT_NEW_PROJECT: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::N);
/// Ctrl+E — export the active graph as SVG, PDF or PNG (issue #34). No effect
/// when the active tab is not a graph.
pub const SHORTCUT_EXPORT_GRAPH: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::E);
/// Ctrl+" — open the import window. On an AZERTY keyboard, `"` is the digit 3
/// key **without** Shift: egui has no `"` key and falls back to the physical
/// key, so the shortcut is consumed as Ctrl+3. On a QWERTY keyboard, `"` is
/// Shift+apostrophe ([`SHORTCUT_IMPORT_QWERTY`]).
pub const SHORTCUT_IMPORT: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Num3);
/// Ctrl+Shift+' — the same import shortcut on a QWERTY keyboard, where `"` is
/// typed with Shift.
pub const SHORTCUT_IMPORT_QWERTY: egui::KeyboardShortcut = egui::KeyboardShortcut::new(
    egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
    egui::Key::Quote,
);
/// Reminder shown in the menu: the character, not the name of the physical
/// key.
pub const SHORTCUT_IMPORT_TEXT: &str = "Ctrl+\"";
/// Ctrl+Enter — run the console script.
pub const SHORTCUT_RUN_SCRIPT: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Enter);

/// F2 — rename the selection of the Project Manager or the Object Manager.
pub const SHORTCUT_RENAME_OBJECT: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::F2);
/// Ctrl+↑ — move the selected series up one rank (Object Manager and
/// figure; consumed by `series_shortcuts`).
pub const SHORTCUT_MOVE_SERIES_UP: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::CTRL, egui::Key::ArrowUp);
/// Ctrl+↓ — move the selected series down one rank.
pub const SHORTCUT_MOVE_SERIES_DOWN: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::CTRL, egui::Key::ArrowDown);
/// F2 — edit a cell or a header field in the focused grid (#143).
pub const SHORTCUT_EDIT_CELL: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::F2);
/// Ctrl+D — duplicate the displayed sheet of the active workbook. No Delete
/// to delete a sheet: too many false positives, the menu alone is enough.
pub const SHORTCUT_DUPLICATE_SHEET: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::D);

/// Ctrl+D — duplicate the selected objects of the Project Manager.
pub const SHORTCUT_DUPLICATE_OBJECT: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::D);

/// Ctrl+C — copy the grid selection.
///
/// # These five shortcuts are **never** consumed
///
/// Unlike [`SHORTCUT_UNDO`] and the like, the five constants that follow are
/// purely **decorative**: they exist only to write the shortcut reminder to
/// the right of a context menu entry (`Context::format_shortcut`, which
/// renders "Ctrl+C" or "⌘C" depending on the platform). No call to
/// `consume_shortcut` takes them, and one must not try: `egui-winit`
/// intercepts Ctrl+C/X/V when translating the window events and never lets an
/// `Event::Key` through — an earlier attempt, based on the opposite
/// assumption, produced shortcuts that never fired. The keyboard block of
/// `grid_contents` (`app/grid.rs`) reads the matching
/// `Event::Copy`/`Event::Cut`/`Event::Paste`, and that is where the real logic
/// lives.
pub const SHORTCUT_COPY: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::C);
/// Ctrl+Shift+C — copy the touched columns in full (decorative, see
/// [`SHORTCUT_COPY`]).
pub const SHORTCUT_COPY_FULL_COLUMNS: egui::KeyboardShortcut = egui::KeyboardShortcut::new(
    egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
    egui::Key::C,
);
/// Ctrl+Shift+C on a graph — Copy Graph with Data (#661). Same key as
/// [`SHORTCUT_COPY_FULL_COLUMNS`] (the grid's, when a workbook is in the
/// foreground); decorative too: `figure_copy.rs` reads the `Event::Copy` with
/// Shift held.
pub const SHORTCUT_COPY_GRAPH_WITH_DATA: egui::KeyboardShortcut = SHORTCUT_COPY_FULL_COLUMNS;
/// Ctrl+A — select all in the grid and in Edit (#159), same effect as the
/// corner box.
pub const SHORTCUT_SELECT_ALL: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::A);
/// Ctrl+X — cut (decorative, see [`SHORTCUT_COPY`]).
pub const SHORTCUT_CUT: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::X);
/// Ctrl+V — paste from the anchor (decorative, see [`SHORTCUT_COPY`]).
pub const SHORTCUT_PASTE: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::V);
/// Ctrl+Shift+V — paste in place (decorative, see [`SHORTCUT_COPY`]).
pub const SHORTCUT_PASTE_ABSOLUTE: egui::KeyboardShortcut = egui::KeyboardShortcut::new(
    egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
    egui::Key::V,
);
/// Ctrl+Alt+V — paste transposed (decorative, see [`SHORTCUT_COPY`]).
pub const SHORTCUT_PASTE_TRANSPOSED: egui::KeyboardShortcut = egui::KeyboardShortcut::new(
    egui::Modifiers::COMMAND.plus(egui::Modifiers::ALT),
    egui::Key::V,
);

/// Shortcut reminder for Backspace, spelled out in full rather than through
/// `Context::format_shortcut`.
///
/// egui names its keys in English ("Backspace", "Delete"): passing them
/// through `format_shortcut` would put two English words in the middle of a
/// fully French menu. Shortcuts with a modifier, on the other hand, render
/// identically in all languages ("Ctrl+C") and are better off going through
/// `format_shortcut`, which knows how to adapt them to macOS.
pub fn shortcut_text_backspace() -> String {
    tr!("shortcut-backspace")
}

/// Counterpart of [`shortcut_text_backspace`] for Delete.
pub fn shortcut_text_delete() -> String {
    tr!("shortcut-delete")
}

/// Shift and Alt held for a paste of this pass: held now **or** at the end of
/// the previous pass of this viewport (#495). `Event::Paste` carries no
/// modifiers, and `egui-winit` reads the clipboard while handling the V key: a
/// slow clipboard owner (LibreOffice) blocks it long enough for the key
/// releases to land in the same pass, so the end-of-pass modifiers alone would
/// turn Ctrl+Alt+V into a plain paste. The value is remembered once per pass,
/// so a second grid painted in the same pass reads the same answer.
#[allow(clippy::disallowed_methods)] // #709
pub fn held_paste_modifiers(ctx: &egui::Context) -> egui::Modifiers {
    #[derive(Clone, Copy, Default)]
    struct Held {
        pass: u64,
        now: egui::Modifiers,
        before: egui::Modifiers,
    }
    let id = egui::Id::new(("grid_paste_modifiers", ctx.viewport_id()));
    let (pass, now) = (ctx.cumulative_pass_nr(), ctx.input(|i| i.modifiers));
    let stored: Held = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    // Only the pass just before counts: a value read many passes ago (the grid
    // was not focused meanwhile) says nothing about the keys held now.
    let before = if stored.pass == pass {
        stored.before
    } else if stored.pass + 1 == pass {
        stored.now
    } else {
        egui::Modifiers::NONE
    };
    ctx.data_mut(|d| d.insert_temp(id, Held { pass, now, before }));
    egui::Modifiers {
        shift: now.shift || before.shift,
        alt: now.alt || before.alt,
        ..now
    }
}
