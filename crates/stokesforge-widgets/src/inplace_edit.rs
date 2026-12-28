//! **The** contract of in-place editing (#224, `docs/interface-standard.md`,
//! § Text fields and in-place editing, S-T4): the grid, sheet tabs, Project
//! Manager, Object Manager and graph titles all call it.
//!
//! The contract, identical everywhere:
//!
//! - on opening the field takes the focus and **all the text is selected**
//!   (except when the keystroke that opens it is already its content: the grid,
//!   [`Opening::KeepCursor`]);
//! - Enter and a click elsewhere **validate**, Escape **cancels**, Tab
//!   **validates and moves to the next** (Shift+Tab to the previous);
//! - a refused entry ([`Resolution::Stay`]) keeps the field open and its text,
//!   red frame of `field_state`; a click elsewhere on a refused entry gives back
//!   the old value.
//!
//! The building block owns neither the buffer nor the model: the caller keeps
//! its `String` and its state, sets its layout ([`show`] adds the field,
//! [`show_at`] places it at a rect; the block creates no `Ui`, so changes no
//! egui identifier) and translates [`Resolution`] into an action.
//! Enter, Tab and Escape are **consumed** here: no shortcut further down the
//! frame sees them again (the trap of the grid's double move, #38).
//!
//! Why a pure function ([`resolve`]): the decision "validate, stay, give back
//! the old value" is tested without a window; [`show`] is only the reading of
//! keys and focus.

use crate::field_state::{show_issue, FieldIssue};
use stokesforge_ui_memory::{Key, Mailbox};

/// The keys the field keeps for itself: Tab must not make the focus leave for
/// the rest of the interface (the field reads it, #38). Escape stays with egui,
/// which gives the focus back: [`show`] reads it first.
pub(crate) const KEYS: egui::EventFilter = egui::EventFilter {
    tab: true,
    horizontal_arrows: true,
    vertical_arrows: true,
    escape: false,
};

/// How the field opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    /// All the text is selected: typing replaces it.
    SelectAll,
    /// The cursor stays where egui put it (at the end): the text has just been
    /// typed, it must not be selected to be replaced.
    KeepCursor,
}

/// What losing the focus does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusLoss {
    /// A click elsewhere ends the entry ([`EditEnd::Elsewhere`]): the general
    /// case.
    Ends,
    /// The field may lose the focus without the entry ending: an editor that
    /// carries other settings (size, rotation, color) and decides itself what an
    /// "elsewhere" is (graph titles, free texts). The field does not take the focus
    /// back by force.
    Ignored,
}

/// What ended the entry this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditEnd {
    /// Enter; `shift` if Shift was held (the grid goes up one row).
    Enter { shift: bool },
    /// Tab; `shift` for Shift+Tab (the previous field).
    Tab { shift: bool },
    /// A click elsewhere, or the focus taken by another field.
    Elsewhere,
    /// Escape.
    Cancel,
}

/// What the caller does with the end of the entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    /// The field stays open with its text (Enter or Tab on a refused
    /// entry).
    Stay,
    /// The field closes. `write`: the text is to be applied (it changed and it is
    /// readable); otherwise the old value comes back. `end` says how to continue
    /// (Tab moves to the next, Enter advances in the grid).
    Close { write: bool, end: EditEnd },
}

/// The cycle's decision, without egui. `unchanged`: the text still equals the
/// original; `refused`: the caller refuses the text (empty name, already taken…).
pub fn resolve(end: EditEnd, unchanged: bool, refused: bool) -> Resolution {
    match end {
        EditEnd::Cancel => Resolution::Close { write: false, end },
        EditEnd::Enter { .. } | EditEnd::Tab { .. } if refused => Resolution::Stay,
        EditEnd::Elsewhere if refused => Resolution::Close { write: false, end },
        _ => Resolution::Close {
            write: !unchanged,
            end,
        },
    }
}

/// What [`show`] returns.
pub struct Shown {
    pub response: egui::Response,
    /// The end of the entry of this frame, if there is one.
    pub end: Option<EditEnd>,
}

/// Last frame in which the field `id` was painted: a way to recognize its
/// opening (the `TextEdit` of a stable identifier keeps its cursor from one
/// edit to the next, so it does not say whether it is new).
struct SeenKey;
impl Key for SeenKey {
    type Value = ();
}

/// Is the opening of the field `id` this frame? To be called **before**
/// painting the `TextEdit`, once per frame and per field.
pub(crate) fn begin(ctx: &egui::Context, id: egui::Id) -> bool {
    let seen_id = id.with("inplace_seen");
    let fresh = Mailbox::<SeenKey>::peek(ctx, seen_id, 2).is_none();
    Mailbox::<SeenKey>::post(ctx, seen_id, ());
    fresh
}

/// Reads the end of the entry of an already painted field (`response`): focus
/// and selection on opening, Enter, Tab, Escape, loss of focus. `fresh` comes
/// from [`begin`], `text_len` is the length of the field's text in characters
/// (to select it all), the `TextEdit` carried [`KEYS`] and the identifier
/// `response.id`. `refusal`: the sentence that says why the current text is
/// refused, painted as a red frame. `deferred`: an end of entry that the caller
/// kept for this field (Enter or Tab pressed in the batch that opened it, #708);
/// applied on the paint that receives it. `hold`: the caller keeps the field
/// open whatever ends it but Escape (a gesture refused because a dialog is open
/// in the main window, #471): the field stays seen, so the next frame does not
/// read it as a new opening, which would select all its text again.
pub(crate) fn finish(
    ui: &egui::Ui,
    response: &egui::Response,
    (fresh, text_len): (bool, usize),
    opening: Opening,
    loss: FocusLoss,
    refusal: Option<&str>,
    (deferred, hold): (Option<EditEnd>, bool),
) -> Option<EditEnd> {
    let ctx = ui.ctx().clone();
    let id = response.id;
    // Read before any focus request: asking for the focus again would erase the
    // loss that Enter signals (the trap of `cell_widget`).
    let lost = response.lost_focus();
    if fresh {
        response.request_focus();
        if opening == Opening::SelectAll {
            if let Some(mut state) = egui::TextEdit::load_state(&ctx, id) {
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(text_len),
                    )));
                state.store(&ctx, id);
            }
        }
    }
    if let Some(message) = refusal {
        show_issue(ui, response, &FieldIssue::refused(message));
    }

    let focused = response.has_focus();
    let (escape, enter, tab, shift) = ctx.input(|input| {
        (
            input.key_pressed(egui::Key::Escape),
            input.key_pressed(egui::Key::Enter),
            input.key_pressed(egui::Key::Tab),
            input.modifiers.shift,
        )
    });
    let consume = |key: &egui::KeyboardShortcut| {
        ctx.input_mut(|input| input.consume_shortcut(key));
    };
    // A field opened by typing (`KeepCursor`) is not yet focused on its opening
    // frame, but an Enter, Tab or Escape pressed right after the character must
    // still end it: otherwise a fast typist loses the key and the next entry
    // overwrites the field (#440).
    let armed = !fresh || opening == Opening::KeepCursor;
    let end = if let Some(end) = deferred {
        if end == EditEnd::Cancel {
            consume(&crate::keys::KEY_ESCAPE);
        }
        Some(end)
    } else if armed && (focused || lost || fresh) && escape {
        consume(&crate::keys::KEY_ESCAPE);
        Some(EditEnd::Cancel)
    } else if armed && (focused || fresh) && tab {
        consume(&crate::keys::KEY_TAB);
        Some(EditEnd::Tab { shift })
    } else if armed && (lost || (fresh && enter)) && (enter || loss == FocusLoss::Ends) {
        if enter {
            consume(&crate::keys::KEY_ENTER);
            Some(EditEnd::Enter { shift })
        } else {
            Some(EditEnd::Elsewhere)
        }
    } else {
        // An open field without focus (after a window change) takes it back: there is
        // no "open but inert" state.
        if !fresh && !focused && !lost && loss == FocusLoss::Ends {
            response.request_focus();
        }
        None
    };
    if let Some(ended) = end {
        response.surrender_focus();
        if !hold || ended == EditEnd::Cancel {
            Mailbox::<SeenKey>::remove(&ctx, id.with("inplace_seen"));
        }
        ctx.request_repaint();
    }
    end
}

/// Paints the field and reads its end of entry. `edit` is the caller's
/// `TextEdit` (width, font, frame, hint text): the block only sets its
/// identifier and the key filter on it. For a field placed at a fixed rect:
/// [`show_at`].
pub fn show(
    ui: &mut egui::Ui,
    id: egui::Id,
    edit: egui::TextEdit<'_>,
    opening: Opening,
    loss: FocusLoss,
    refusal: Option<&str>,
) -> Shown {
    let fresh = begin(ui.ctx(), id);
    let output = crate::text_in_view::show(ui, edit.id(id).event_filter(KEYS));
    finished(ui, fresh, output, opening, loss, refusal, (None, false))
}

/// [`show`] for a field placed at a fixed `rect` (a canvas editor, no scroll
/// area): the block builds the `TextEdit` on `text`, `style` sets its font,
/// frame, alignment or hint, and the identifier and key filter are set after it.
pub fn show_at(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    id: egui::Id,
    text: &mut String,
    style: impl FnOnce(egui::TextEdit<'_>) -> egui::TextEdit<'_>,
    opening: Opening,
    loss: FocusLoss,
) -> Shown {
    let fresh = begin(ui.ctx(), id);
    // CARET-IN-VIEW(#681): placed at a fixed rect by the caller, no scroll area
    let edit = style(egui::TextEdit::singleline(text))
        .id(id)
        .event_filter(KEYS);
    let response = ui.put(rect, edit);
    let len = text.chars().count();
    let end = finish(
        ui,
        &response,
        (fresh, len),
        opening,
        loss,
        None,
        (None, false),
    );
    Shown { response, end }
}

/// [`show`] for a field whose scrolling parent keeps its own view (the
/// worksheet grid, whose editors may sit under a clip that is not theirs):
/// the page does not follow the caret here: the grid follows its editors
/// through its own `follow_edit` (S-T8, #681). `kept` is `(deferred, hold)`:
/// `deferred` is an end the caller kept from an earlier pass, played on this
/// one; under `hold` an end other than Cancel leaves the field open, so the
/// next pass is not an opening and does not select everything again.
pub fn show_pinned(
    ui: &mut egui::Ui,
    id: egui::Id,
    edit: egui::TextEdit<'_>,
    opening: Opening,
    loss: FocusLoss,
    refusal: Option<&str>,
    kept: (Option<EditEnd>, bool),
) -> Shown {
    let fresh = begin(ui.ctx(), id);
    let output = crate::text_in_view::show_pinned(ui, edit.id(id).event_filter(KEYS));
    finished(ui, fresh, output, opening, loss, refusal, kept)
}

fn finished(
    ui: &mut egui::Ui,
    fresh: bool,
    output: egui::text_edit::TextEditOutput,
    opening: Opening,
    loss: FocusLoss,
    refusal: Option<&str>,
    kept: (Option<EditEnd>, bool),
) -> Shown {
    let text_len = output.galley.text().chars().count();
    let response = output.response.response;
    let end = finish(
        ui,
        &response,
        (fresh, text_len),
        opening,
        loss,
        refusal,
        kept,
    );
    Shown { response, end }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_ui_testkit::{context, image, key};

    const ENTER: EditEnd = EditEnd::Enter { shift: false };
    const TAB: EditEnd = EditEnd::Tab { shift: false };

    #[test]
    fn escape_always_cancels() {
        for refused in [false, true] {
            assert_eq!(
                resolve(EditEnd::Cancel, false, refused),
                Resolution::Close {
                    write: false,
                    end: EditEnd::Cancel
                }
            );
        }
    }

    #[test]
    fn enter_and_tab_validate_what_changed() {
        for end in [ENTER, TAB] {
            assert_eq!(
                resolve(end, false, false),
                Resolution::Close { write: true, end }
            );
            // Without change, nothing is written but the gesture continues (Tab moves to
            // the next).
            assert_eq!(
                resolve(end, true, false),
                Resolution::Close { write: false, end }
            );
        }
    }

    #[test]
    fn enter_and_tab_on_a_refused_entry_keep_the_field_open() {
        for end in [ENTER, TAB] {
            assert_eq!(resolve(end, false, true), Resolution::Stay);
        }
    }

    #[test]
    fn a_click_elsewhere_validates_or_restores_the_old_value_if_refused() {
        assert_eq!(
            resolve(EditEnd::Elsewhere, false, false),
            Resolution::Close {
                write: true,
                end: EditEnd::Elsewhere
            }
        );
        assert_eq!(
            resolve(EditEnd::Elsewhere, false, true),
            Resolution::Close {
                write: false,
                end: EditEnd::Elsewhere
            }
        );
    }

    /// A field opened on "Spectrum", driven frame by frame.
    struct Bench {
        context: egui::Context,
        text: String,
        ends: Vec<EditEnd>,
        opening: Opening,
        refusal: Option<String>,
        deferred: Option<EditEnd>,
        hold: bool,
    }

    impl Bench {
        fn new(opening: Opening) -> Self {
            Self {
                context: context(),
                text: "Spectrum".to_string(),
                ends: Vec::new(),
                opening,
                refusal: None,
                deferred: None,
                hold: false,
            }
        }

        fn image(&mut self, events: Vec<egui::Event>) {
            let Self {
                context,
                text,
                ends,
                opening,
                refusal,
                deferred,
                hold,
            } = self;
            image(context, events, |ui| {
                let kept = (deferred.take(), *hold);
                let shown = if kept != (None, false) {
                    show_pinned(
                        ui,
                        egui::Id::new("field"),
                        egui::TextEdit::singleline(text),
                        *opening,
                        FocusLoss::Ends,
                        refusal.as_deref(),
                        kept,
                    )
                } else {
                    show(
                        ui,
                        egui::Id::new("field"),
                        egui::TextEdit::singleline(text),
                        *opening,
                        FocusLoss::Ends,
                        refusal.as_deref(),
                    )
                };
                ends.extend(shown.end);
            });
        }

        fn open(&mut self) {
            self.image(Vec::new());
            self.image(Vec::new());
        }
    }

    #[test]
    fn opening_selects_everything_and_typing_replaces() {
        let mut bench = Bench::new(Opening::SelectAll);
        bench.open();
        bench.image(vec![egui::Event::Text("New".to_string())]);
        assert_eq!(bench.text, "New");
        assert!(bench.ends.is_empty());
    }

    #[test]
    fn keeping_the_cursor_does_not_erase_the_typed_text() {
        let mut bench = Bench::new(Opening::KeepCursor);
        bench.open();
        bench.image(vec![egui::Event::Text("!".to_string())]);
        assert_eq!(bench.text, "Spectrum!");
    }

    #[test]
    fn enter_validates_and_is_consumed() {
        let mut bench = Bench::new(Opening::SelectAll);
        bench.open();
        bench.image(vec![key(egui::Key::Enter)]);
        assert_eq!(bench.ends, [ENTER]);
    }

    /// A field opened by typing is not focused on its opening frame: the key
    /// pressed right after the character must still end it (#440).
    #[test]
    fn enter_tab_and_escape_in_the_opening_frame_end_a_typed_field() {
        for (pressed, end) in [
            (egui::Key::Enter, ENTER),
            (egui::Key::Tab, TAB),
            (egui::Key::Escape, EditEnd::Cancel),
        ] {
            let mut bench = Bench::new(Opening::KeepCursor);
            bench.image(vec![key(pressed)]);
            assert_eq!(bench.ends, [end], "{pressed:?}");
        }
    }

    /// One frame of a field placed by [`show_at`] at `rect`, followed by a
    /// button the focus could go to.
    fn frame_at(
        context: &egui::Context,
        rect: egui::Rect,
        text: &mut String,
        events: Vec<egui::Event>,
    ) -> (egui::Rect, Option<EditEnd>) {
        let mut seen = None;
        image(context, events, |ui| {
            let shown = show_at(
                ui,
                rect,
                egui::Id::new("placed"),
                text,
                |edit| edit.desired_width(rect.width()),
                Opening::SelectAll,
                FocusLoss::Ignored,
            );
            let _ = ui.button("next");
            seen = Some((shown.response.rect, shown.end));
        });
        seen.expect("painted")
    }

    fn placed_rect() -> egui::Rect {
        egui::Rect::from_center_size(egui::pos2(200.0, 150.0), egui::vec2(120.0, 40.0))
    }

    /// #711: a field placed at a rect selects all its text on opening.
    /// Witness: length 0 in `show_at`.
    #[test]
    fn a_field_at_a_rect_selects_all_its_text_on_opening() {
        let context = context();
        let mut text = "Spectrum".to_string();
        for events in [vec![], vec![], vec![egui::Event::Text("x".to_string())]] {
            frame_at(&context, placed_rect(), &mut text, events);
        }
        assert_eq!(text, "x");
    }

    /// #711: the field sits on the rect it is given. Witness: `ui.add` instead
    /// of `ui.put`.
    #[test]
    fn a_field_at_a_rect_is_centred_on_it() {
        let context = context();
        let mut text = "Spectrum".to_string();
        let (response, _) = frame_at(&context, placed_rect(), &mut text, Vec::new());
        let gap = response.center() - placed_rect().center();
        assert!(gap.length() < 0.5, "{response:?}");
    }

    /// #711: Enter, Tab and Escape end a field placed at a rect; Tab does not
    /// move the focus away first. Witness: without `.event_filter(KEYS)` in
    /// `show_at`.
    #[test]
    fn a_field_at_a_rect_reads_enter_tab_and_escape() {
        for (pressed, end) in [
            (egui::Key::Enter, ENTER),
            (egui::Key::Tab, TAB),
            (egui::Key::Escape, EditEnd::Cancel),
        ] {
            let context = context();
            let mut text = "Spectrum".to_string();
            for _ in 0..2 {
                frame_at(&context, placed_rect(), &mut text, Vec::new());
            }
            let (_, got) = frame_at(&context, placed_rect(), &mut text, vec![key(pressed)]);
            assert_eq!(got, Some(end), "{pressed:?}");
        }
    }

    /// #711, #471: a held end is reported but the field stays seen, so the next
    /// frames do not select all again. Witness: `hold = false` leaves "c".
    #[test]
    fn a_held_end_does_not_reopen_the_field() {
        let mut bench = Bench::new(Opening::SelectAll);
        bench.hold = true;
        bench.open();
        bench.image(vec![egui::Event::Text("ab".to_string())]);
        bench.image(vec![key(egui::Key::Enter)]);
        assert_eq!(bench.ends, [ENTER]);
        bench.image(Vec::new());
        bench.image(Vec::new());
        bench.image(vec![egui::Event::Text("c".to_string())]);
        assert_eq!(bench.text, "abc");
    }

    /// #711: Escape ends even a held field: the next paint is an opening.
    /// Witness: the stamp kept on `Cancel` too.
    #[test]
    fn escape_ends_a_held_field() {
        let mut bench = Bench::new(Opening::SelectAll);
        bench.hold = true;
        bench.open();
        bench.image(vec![egui::Event::Text("ab".to_string())]);
        bench.image(vec![key(egui::Key::Escape)]);
        assert_eq!(bench.ends, [EditEnd::Cancel]);
        bench.open();
        bench.image(vec![egui::Event::Text("New".to_string())]);
        assert_eq!(bench.text, "New");
    }

    /// The opening frame of a field opened by a menu or a double-click ignores the
    /// keys: the Enter that opened it must not close it at once.
    #[test]
    fn the_opening_frame_of_a_select_all_field_ignores_enter() {
        let mut bench = Bench::new(Opening::SelectAll);
        bench.image(vec![key(egui::Key::Enter)]);
        assert!(bench.ends.is_empty());
    }

    /// The end the caller kept for the field is applied on the paint that receives it;
    /// with none given and no key, nothing ends (#708). Witness: `finish`
    /// ignores its parameter.
    #[test]
    fn a_deferred_end_ends_the_field_on_its_opening_frame() {
        for end in [ENTER, TAB] {
            let mut bench = Bench::new(Opening::KeepCursor);
            bench.deferred = Some(end);
            bench.image(Vec::new());
            assert_eq!(bench.ends, [end]);
        }
        let mut bench = Bench::new(Opening::KeepCursor);
        bench.image(Vec::new());
        assert!(bench.ends.is_empty());
    }

    #[test]
    fn escape_cancels() {
        let mut bench = Bench::new(Opening::SelectAll);
        bench.open();
        bench.image(vec![key(egui::Key::Escape)]);
        assert_eq!(bench.ends, [EditEnd::Cancel]);
    }

    #[test]
    fn tab_validates_and_moves_to_the_next_without_egui_moving_the_focus() {
        let mut bench = Bench::new(Opening::SelectAll);
        bench.open();
        bench.image(vec![key(egui::Key::Tab)]);
        assert_eq!(bench.ends, [TAB]);
    }

    #[test]
    fn a_refused_field_is_painted_red() {
        let mut bench = Bench::new(Opening::SelectAll);
        bench.refusal = Some("Name already used".to_string());
        bench.open();
        let red = crate::theme::field_refused_color();
        let mut painted = false;
        let context = bench.context.clone();
        let Bench {
            text,
            opening,
            refusal,
            ..
        } = &mut bench;
        let clipped_shapes = image(&context, Vec::new(), |ui| {
            show(
                ui,
                egui::Id::new("field"),
                egui::TextEdit::singleline(text),
                *opening,
                FocusLoss::Ends,
                refusal.as_deref(),
            );
        });
        for clipped in clipped_shapes {
            if let egui::Shape::Rect(rect) = clipped.shape {
                painted |= rect.stroke.color == red;
            }
        }
        assert!(painted, "a red frame surrounds the refused field");
    }

    /// A rename field (tree, tab) in a scrolled page follows its caret (#681).
    #[test]
    fn a_rename_field_scrolled_out_of_view_follows_typing() {
        let mut text = String::from("abc");
        let (field, clip) = stokesforge_ui_testkit::typed_below_the_view(|ui| {
            show(
                ui,
                egui::Id::new("rename"),
                egui::TextEdit::singleline(&mut text),
                Opening::SelectAll,
                FocusLoss::Ends,
                None,
            )
            .response
        });
        let gap = field.bottom() - clip.bottom();
        assert!(gap.abs() <= 6.0, "the field ends on the bottom edge: {gap}");
    }
}
