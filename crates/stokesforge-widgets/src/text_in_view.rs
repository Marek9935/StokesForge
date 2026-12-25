//! The text edit that keeps its caret in view (#681): the single place where a
//! `TextEdit` is added inside a scrolling page.
//!
//! Why a helper: egui follows the caret with `scroll_to_rect`, but only when
//! the field is at least partly visible (`ui.is_rect_visible`, in its
//! `TextEdit::show`). A field scrolled fully out of view (typed into after the
//! wheel moved the page, or focused by a shortcut) never follows, and a partly
//! visible one glides to its target over a few frames, so a second key pressed
//! during the glide re-aims it from the half-way offset and the view
//! overshoots (measured at the trial of #675). Here the animation is off, and
//! a field out of view is followed by hand: the view scrolls the least it can
//! (a caret below ends on the bottom edge, above on the top edge, visible
//! nothing moves).
//!
//! Nothing happens under an empty clip (the grid paints its off-window editor
//! with `Rect::NOTHING`, and typing there must not move the grid).
//! `TextEdit`s outside any scroll area carry `// CARET-IN-VIEW(#681): <why>`
//! (guard `every_text_edit_goes_through_the_in_view_helper`).

use stokesforge_ui_memory::{Key, Slot};

/// What [`follow`] remembers of a field between frames.
#[derive(Clone, Copy, Default)]
struct Memory {
    /// The caret of the last frame, to tell a moved caret.
    caret: Option<egui::text::CCursorRange>,
    /// The frame of the last scroll request.
    asked_at: u64,
    /// A request was held back (see [`follow`]) and is still owed.
    owed: bool,
}

/// The [`Memory`] of a field, under `response.id.with("caret_in_view")`.
struct CaretInViewKey;
impl Key for CaretInViewKey {
    type Value = Memory;
}

/// Adds `edit` and keeps the page on its caret; the output is
/// `TextEdit::show`'s.
pub fn show(ui: &mut egui::Ui, edit: egui::TextEdit<'_>) -> egui::text_edit::TextEditOutput {
    show_with(ui, edit, true)
}

/// [`show`] without the follow: egui's own behaviour, for a field whose
/// scrolling parent decides alone where to look (the worksheet grid, which
/// follows its editors through its own `follow_edit`, S-T8).
pub(crate) fn show_pinned(
    ui: &mut egui::Ui,
    edit: egui::TextEdit<'_>,
) -> egui::text_edit::TextEditOutput {
    show_with(ui, edit, false)
}

fn show_with(
    ui: &mut egui::Ui,
    edit: egui::TextEdit<'_>,
    follow_caret: bool,
) -> egui::text_edit::TextEditOutput {
    if !follow_caret {
        return edit.show(ui);
    }
    ui.scope(|ui| {
        ui.style_mut().scroll_animation = egui::style::ScrollAnimation::none();
        let output = edit.show(ui);
        follow(ui, &output);
        output
    })
    .inner
}

/// [`show`], for the caller that needs only the response.
pub fn add(ui: &mut egui::Ui, edit: egui::TextEdit<'_>) -> egui::Response {
    show(ui, edit).response.response
}

/// Scrolls to the caret when the field has focus, its text or caret moved, and
/// egui will not do it itself (field out of view, in a positive clip).
///
/// A scroll takes two frames to show. egui places the content of a scroll area
/// at the old offset (`scroll_area.rs`, `content_max_rect`) and applies the
/// target offset only afterwards, in the same `begin`: the frame after a
/// request is still laid out at the old offset (logged in the tests: request
/// at frame N, field still at its old place at N+1, moved at N+2). A key typed
/// in that frame asks again from the stale layout and scrolls twice, an
/// overshoot of one request (60 px, with keys one frame apart): the request is
/// held back that once, and made in the next frame if the field is still out
/// of view.
fn follow(ui: &egui::Ui, output: &egui::text_edit::TextEditOutput) {
    let response = &output.response.response;
    let key = response.id.with("caret_in_view");
    let mut memory = Slot::<CaretInViewKey>::get(ui.ctx(), key).unwrap_or_default();
    let moved = memory.caret.is_some() && memory.caret != output.cursor_range;
    memory.caret = output.cursor_range;
    let frame = ui.ctx().cumulative_frame_nr();
    let wanted = response.has_focus() && (response.changed() || moved || memory.owed);
    memory.owed = false;
    // A visible field is left to egui (no double call); an empty clip is a
    // field painted off-window on purpose.
    if wanted && !ui.is_rect_visible(response.rect) && ui.clip_rect().is_positive() {
        if frame <= memory.asked_at + 1 {
            memory.owed = true;
        } else if let Some(range) = output.cursor_range {
            let caret = output.galley.pos_from_cursor(range.primary).translate(
                output.galley_pos.to_vec2() - egui::vec2(output.galley.rect.left(), 0.0),
            );
            ui.scroll_to_rect(caret, None);
            memory.asked_at = frame;
        }
    }
    Slot::<CaretInViewKey>::set(ui.ctx(), key, memory);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;
    use std::cell::{Cell, RefCell};
    use stokesforge_ui_testkit::{context, frame_of, key};

    const SIZE: egui::Vec2 = egui::vec2(400.0, 300.0);
    const ROWS: usize = 30;
    // The field sits away from both ends of the page (rows 8 and 16 of 30):
    // at the end, the scroll would clamp and hide a missing follow.

    /// A page of `ROWS` rows with the field at `row`, focused.
    struct Bench {
        context: egui::Context,
        text: RefCell<String>,
        row: usize,
        field: Cell<egui::Rect>,
        clip: Cell<egui::Rect>,
        scroll_id: Cell<Option<egui::Id>>,
    }

    impl Bench {
        fn new(row: usize) -> Self {
            let bench = Self {
                context: context(),
                text: RefCell::new("abc".to_owned()),
                row,
                field: Cell::new(egui::Rect::NOTHING),
                clip: Cell::new(egui::Rect::NOTHING),
                scroll_id: Cell::new(None),
            };
            bench.frame(Vec::new());
            bench
                .context
                .memory_mut(|memory| memory.request_focus(egui::Id::new("field")));
            bench.settle();
            bench
        }

        fn frame(&self, events: Vec<egui::Event>) {
            let _ = frame_of(&self.context, SIZE, events, |ui| {
                let scrolled = theme::page_scroll_area().id_salt("page").show(ui, |ui| {
                    for index in 0..ROWS {
                        if index == self.row {
                            let mut text = self.text.borrow_mut();
                            let output = show(
                                ui,
                                egui::TextEdit::singleline(&mut *text).id(egui::Id::new("field")),
                            );
                            self.field.set(output.response.response.rect);
                            self.clip.set(ui.clip_rect());
                        } else {
                            ui.label(format!("row {index}"));
                        }
                    }
                });
                self.scroll_id.set(Some(scrolled.id));
            });
        }

        fn settle(&self) {
            for _ in 0..40 {
                self.frame(Vec::new());
            }
        }

        fn wheel(&self, dy: f32) {
            self.frame(vec![
                egui::Event::PointerMoved(egui::pos2(50.0, 50.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, dy),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
            self.settle();
        }

        /// Types `count` keys, one frame apart, then settles.
        fn type_keys(&self, count: usize) {
            for _ in 0..count {
                self.frame(vec![egui::Event::Text("Z".to_owned())]);
            }
            self.settle();
        }

        fn offset(&self) -> f32 {
            egui::scroll_area::State::load(&self.context, self.scroll_id.get().unwrap())
                .map_or(0.0, |state| state.offset.y)
        }

        fn field(&self) -> egui::Rect {
            self.field.get()
        }

        fn clip(&self) -> egui::Rect {
            self.clip.get()
        }
    }

    /// Margin of the field around its text: the caret ends on the edge, the
    /// field a few pixels past it.
    const EDGE: f32 = 6.0;

    /// Field below the view: typing ends with it on the bottom edge. Four keys
    /// one frame apart are the witness of both the animation being off (a glide
    /// re-aimed from half way overshoots, #675) and the hold-back (a second
    /// request from the stale frame scrolls twice).
    #[test]
    fn typing_in_a_field_below_the_view_ends_on_the_bottom_edge() {
        let bench = Bench::new(16);
        bench.wheel(100_000.0);
        assert!(
            bench.field().top() > bench.clip().bottom(),
            "below the view"
        );
        bench.type_keys(4);
        let gap = bench.field().bottom() - bench.clip().bottom();
        assert!(
            (-EDGE..=EDGE).contains(&gap),
            "the field ends on the bottom edge: {gap}"
        );
    }

    /// Field above the view: typing ends with it on the top edge.
    #[test]
    fn typing_in_a_field_above_the_view_ends_on_the_top_edge() {
        let bench = Bench::new(8);
        bench.wheel(-100_000.0);
        assert!(
            bench.field().bottom() < bench.clip().top(),
            "above the view"
        );
        bench.type_keys(4);
        let gap = bench.clip().top() - bench.field().top();
        assert!(
            (-EDGE..=EDGE).contains(&gap),
            "the field ends on the top edge: {gap}"
        );
    }

    /// Field in view: typing does not move the page.
    #[test]
    fn typing_in_a_visible_field_does_not_scroll() {
        // Low in the view, so that a centring scroll would show.
        let bench = Bench::new(12);
        let before = bench.offset();
        bench.type_keys(4);
        assert_eq!(bench.offset(), before);
    }

    /// The arrow keys bring the caret back into view too.
    #[test]
    fn an_arrow_key_brings_the_field_back_into_view() {
        let bench = Bench::new(16);
        // Scrolled to the top, the field is below the view.
        bench.wheel(100_000.0);
        assert!(
            bench.field().top() > bench.clip().bottom(),
            "below the view"
        );
        bench.frame(vec![key(egui::Key::ArrowLeft)]);
        bench.settle();
        assert!(bench.clip().intersects(bench.field()), "back in view");
    }

    /// Under an empty clip nothing scrolls.
    #[test]
    fn an_empty_clip_never_scrolls() {
        let context = context();
        let id = egui::Id::new("field");
        let mut text = "abc".to_owned();
        let mut offsets = Vec::new();
        for frame in 0..6 {
            let events = if frame > 2 {
                vec![egui::Event::Text("Z".to_owned())]
            } else {
                Vec::new()
            };
            let _ = frame_of(&context, SIZE, events, |ui| {
                context.memory_mut(|memory| memory.request_focus(id));
                let scrolled = theme::page_scroll_area().id_salt("page").show(ui, |ui| {
                    for _ in 0..ROWS {
                        ui.label("row");
                    }
                    ui.set_clip_rect(egui::Rect::NOTHING);
                    show(ui, egui::TextEdit::singleline(&mut text).id(id));
                });
                offsets.push(scrolled.state.offset.y);
            });
        }
        assert!(text.contains('Z'), "the field took the keys");
        assert!(offsets.iter().all(|offset| *offset == 0.0), "{offsets:?}");
    }
}
