//! The page of a **target** (#498, #706): an axis side, a series, a group, a
//! layout box, the object the text-format bar is aimed at.
//!
//! A draft field typed for one target must never be committed into another
//! (#498). A page that edits a target gets a [`TargetPage`] from its panel and
//! draws its draft fields through it ([`DraftFields`]): the identifier of such a
//! field holds the target, so its draft belongs to it. An ordinary page draws
//! the same fields through the free functions of [`crate::number_field`] and
//! [`crate::font_list`], or through [`Plain`] when it shares a helper with a
//! target page.
//!
//! A target pick (tab, list row, header) is applied *after* the page it governs
//! is drawn, in the same frame. The panel owns a [`Pick`], notes the click on
//! it ([`Pick::note`]) where the click is reported, lends it to the page
//! ([`TargetPage::new`]) and reads [`Pick::refused`] before applying the pick:
//! an unreadable draft left by that click blocks the switch and stays open, with
//! no memory shared between the panel and the field. A page with no pick to
//! block (the text-format bar, a Page Layout box) is [`TargetPage::keyed`].
//!
//! Never a `push_id` around a `form()` for that: it would reset the labels
//! column and the scroll positions. Colour fields (no draft), formula fields
//! and raw `TextEdit`s are not drawn through a page.
//!
//! Guard `no_ordinary_draft_field_in_a_target_page` (`stokesforge-app`,
//! `tests/guards.rs`): a function that holds a page calls no ordinary draft
//! field.

use std::cell::Cell;
use std::hash::{Hash, Hasher};

use stokesforge_app_state::quantities::Quantity;

use crate::font_list::{self, FontField};
use crate::number_field::{self, Number, NumberResponse};

/// What a target pick did in one pass: the panel notes the click, a field that
/// refuses its draft on leaving marks the refusal, the panel reads it. Created
/// by the panel for one pass and lent as `&Pick`, so nested closures can all
/// reach it.
#[derive(Debug, Default)]
pub struct Pick {
    pending: Cell<bool>,
    refused: Cell<bool>,
}

impl Pick {
    /// A target pick was clicked this pass (call it where the tab or the row
    /// reports the click, before the page is drawn). A field of a
    /// [`TargetPage`] built on this pick that refuses its draft on leaving then
    /// stays open (red) instead of reverting.
    pub fn note(&self) {
        self.pending.set(true);
    }

    /// Whether a field refused its draft because of the pick noted by
    /// [`Pick::note`]: the pick must then be dropped. Ask it after the page is
    /// drawn.
    pub fn refused(&self) -> bool {
        self.refused.get()
    }

    pub(crate) fn pending(&self) -> bool {
        self.pending.get()
    }

    pub(crate) fn refuse(&self) {
        self.refused.set(true);
    }
}

/// The page of one target: its key (hashed into the identifier of every draft
/// field drawn through it) and the pick it may block, if any.
#[derive(Clone, Copy, Debug)]
pub struct TargetPage<'a> {
    key: u64,
    pick: Option<&'a Pick>,
}

fn hashed(key: impl Hash) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

impl<'a> TargetPage<'a> {
    /// The page of the target `key`, whose pick is `pick`.
    pub fn new(key: impl Hash, pick: &'a Pick) -> Self {
        Self {
            key: hashed(key),
            pick: Some(pick),
        }
    }

    /// The page of the target `key` with no pick to block (the text-format
    /// bar, a Page Layout box).
    pub fn keyed(key: impl Hash) -> Self {
        Self {
            key: hashed(key),
            pick: None,
        }
    }

    /// The identifier of a draft field placed under `id_salt` on this page:
    /// `(id_salt, hash(key))`.
    pub fn field_id(&self, ui: &egui::Ui, id_salt: impl Hash + std::fmt::Debug) -> egui::Id {
        ui.make_persistent_id((id_salt, self.key))
    }

    /// Is a pick waiting on this page?
    pub(crate) fn blocks_pick(&self) -> bool {
        self.pick.is_some_and(Pick::pending)
    }

    pub(crate) fn mark_refused(&self) {
        if let Some(pick) = self.pick {
            pick.refuse();
        }
    }
}

/// The draft fields a page draws, with the names and arguments of the free
/// functions of the kit: [`TargetPage`] draws them for a target, [`Plain`] for
/// an ordinary page. A helper shared by both is written once, generic over this
/// trait.
pub trait DraftFields {
    /// [`number_field::number_field`].
    fn number_field<T: Number>(
        &self,
        ui: &mut egui::Ui,
        id_salt: impl Hash + std::fmt::Debug + Copy,
        value: &mut T,
        quantity: &Quantity,
    ) -> NumberResponse;

    /// [`number_field::number_field_checked`].
    fn number_field_checked<T: Number>(
        &self,
        ui: &mut egui::Ui,
        id_salt: impl Hash + std::fmt::Debug + Copy,
        value: &mut T,
        quantity: &Quantity,
        check: &dyn Fn(f64) -> Option<String>,
    ) -> NumberResponse;

    /// [`number_field::auto_number_field`].
    fn auto_number_field<T: Number>(
        &self,
        ui: &mut egui::Ui,
        id_salt: impl Hash + std::fmt::Debug + Copy,
        value: &mut Option<T>,
        quantity: &Quantity,
        hint: &str,
    ) -> NumberResponse;

    /// [`number_field::auto_number_field_effective`].
    fn auto_number_field_effective<T: Number>(
        &self,
        ui: &mut egui::Ui,
        id_salt: impl Hash + std::fmt::Debug + Copy,
        value: &mut Option<T>,
        quantity: &Quantity,
        hint: &str,
        effective: Option<f64>,
    ) -> NumberResponse;

    /// [`font_list::font_field`], `return_to` included (#242, #554).
    fn font_field(
        &self,
        ui: &mut egui::Ui,
        id_salt: impl Hash + std::fmt::Debug,
        width: f32,
        current: Option<&str>,
        return_to: Option<egui::Id>,
    ) -> FontField;
}

/// The draft fields of an ordinary page: the free functions of the kit.
#[derive(Clone, Copy, Debug, Default)]
pub struct Plain;

impl DraftFields for Plain {
    fn number_field<T: Number>(
        &self,
        ui: &mut egui::Ui,
        id_salt: impl Hash + std::fmt::Debug + Copy,
        value: &mut T,
        quantity: &Quantity,
    ) -> NumberResponse {
        number_field::number_field(ui, id_salt, value, quantity)
    }

    fn number_field_checked<T: Number>(
        &self,
        ui: &mut egui::Ui,
        id_salt: impl Hash + std::fmt::Debug + Copy,
        value: &mut T,
        quantity: &Quantity,
        check: &dyn Fn(f64) -> Option<String>,
    ) -> NumberResponse {
        number_field::number_field_checked(ui, id_salt, value, quantity, check)
    }

    fn auto_number_field<T: Number>(
        &self,
        ui: &mut egui::Ui,
        id_salt: impl Hash + std::fmt::Debug + Copy,
        value: &mut Option<T>,
        quantity: &Quantity,
        hint: &str,
    ) -> NumberResponse {
        number_field::auto_number_field(ui, id_salt, value, quantity, hint)
    }

    fn auto_number_field_effective<T: Number>(
        &self,
        ui: &mut egui::Ui,
        id_salt: impl Hash + std::fmt::Debug + Copy,
        value: &mut Option<T>,
        quantity: &Quantity,
        hint: &str,
        effective: Option<f64>,
    ) -> NumberResponse {
        number_field::auto_number_field_effective(ui, id_salt, value, quantity, hint, effective)
    }

    fn font_field(
        &self,
        ui: &mut egui::Ui,
        id_salt: impl Hash + std::fmt::Debug,
        width: f32,
        current: Option<&str>,
        return_to: Option<egui::Id>,
    ) -> FontField {
        font_list::font_field(ui, id_salt, width, current, return_to)
    }
}

impl DraftFields for TargetPage<'_> {
    fn number_field<T: Number>(
        &self,
        ui: &mut egui::Ui,
        id_salt: impl Hash + std::fmt::Debug + Copy,
        value: &mut T,
        quantity: &Quantity,
    ) -> NumberResponse {
        number_field::number_field_core(
            ui,
            Some(self),
            id_salt,
            value,
            quantity,
            (None, None),
            None,
        )
    }

    fn number_field_checked<T: Number>(
        &self,
        ui: &mut egui::Ui,
        id_salt: impl Hash + std::fmt::Debug + Copy,
        value: &mut T,
        quantity: &Quantity,
        check: &dyn Fn(f64) -> Option<String>,
    ) -> NumberResponse {
        number_field::number_field_core(
            ui,
            Some(self),
            id_salt,
            value,
            quantity,
            (None, None),
            Some(check),
        )
    }

    fn auto_number_field<T: Number>(
        &self,
        ui: &mut egui::Ui,
        id_salt: impl Hash + std::fmt::Debug + Copy,
        value: &mut Option<T>,
        quantity: &Quantity,
        hint: &str,
    ) -> NumberResponse {
        number_field::auto_number_field_in(ui, Some(self), id_salt, value, quantity, hint, None)
    }

    fn auto_number_field_effective<T: Number>(
        &self,
        ui: &mut egui::Ui,
        id_salt: impl Hash + std::fmt::Debug + Copy,
        value: &mut Option<T>,
        quantity: &Quantity,
        hint: &str,
        effective: Option<f64>,
    ) -> NumberResponse {
        number_field::auto_number_field_in(
            ui,
            Some(self),
            id_salt,
            value,
            quantity,
            hint,
            effective,
        )
    }

    fn font_field(
        &self,
        ui: &mut egui::Ui,
        id_salt: impl Hash + std::fmt::Debug,
        width: f32,
        current: Option<&str>,
        return_to: Option<egui::Id>,
    ) -> FontField {
        font_list::font_field_on_page(ui, self, id_salt, width, current, return_to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field_state::{self, Verdict};
    use crate::theme;

    fn context() -> egui::Context {
        let context = egui::Context::default();
        theme::install(&context);
        context
    }

    fn read(text: &str) -> Verdict<f64> {
        match text.trim().parse::<f64>() {
            Ok(value) => Verdict::Valid(value),
            Err(_) => Verdict::Refused("Enter a number".into()),
        }
    }

    /// One frame with the field `"field"` (shown value "1") on `page`, the
    /// pick noted first when `click` says so. `focus` gives or takes away the
    /// field's focus before it is placed. Returns the painted frame and the
    /// value the field committed.
    fn frame(
        ctx: &egui::Context,
        time: f64,
        events: Vec<egui::Event>,
        (key, click): (&str, bool),
        focus: Option<bool>,
    ) -> (egui::FullOutput, Option<f64>, bool) {
        let pick = Pick::default();
        let page = TargetPage::new(key, &pick);
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 200.0),
            )),
            events,
            time: Some(time),
            ..Default::default()
        };
        input.focused = true;
        let mut committed = None;
        let mut output = ctx.run_ui(input, |ui| {
            let id = page.field_id(ui, "field");
            match focus {
                Some(true) => ui.memory_mut(|memory| memory.request_focus(id)),
                Some(false) => ui.memory_mut(|memory| memory.surrender_focus(id)),
                None => {}
            }
            if click {
                pick.note();
            }
            let edited = field_state::edit_text_with_arrow(
                ui,
                Some(&page),
                "field",
                80.0,
                ("1", "1"),
                ("", 0.0),
                read,
            );
            if let Some(value) = edited.value {
                committed = Some(value);
            }
        });
        output.textures_delta.clear();
        (output, committed, pick.refused())
    }

    fn painted(output: &egui::FullOutput, needle: &str) -> bool {
        output.shapes.iter().any(|shape| {
            matches!(&shape.shape,
                egui::Shape::Text(text) if text.galley.job.text.contains(needle))
        })
    }

    fn red_frames(output: &egui::FullOutput) -> usize {
        let red = theme::field_refused_color();
        output
            .shapes
            .iter()
            .filter(
                |shape| matches!(&shape.shape, egui::Shape::Rect(rect) if rect.stroke.color == red),
            )
            .count()
    }

    /// Focus the field of page `key`, then type an unreadable text in it.
    fn type_unreadable(ctx: &egui::Context, key: &str) {
        frame(ctx, 0.0, vec![], (key, false), Some(true));
        frame(ctx, 0.1, vec![], (key, false), None);
        frame(
            ctx,
            0.2,
            vec![egui::Event::Text("abc".into())],
            (key, false),
            None,
        );
    }

    /// A pick is pending on the page and the field is left with an unreadable
    /// draft: the field stays open with its text and marks the pick refused,
    /// so the panel drops the switch (#498). Witness: `blocks_pick` always
    /// false, or `mark_refused` doing nothing.
    #[test]
    fn a_refused_leave_with_a_pending_pick_stays_open_and_refuses_the_pick() {
        let ctx = context();
        type_unreadable(&ctx, "a");
        let (left, committed, refused) = frame(&ctx, 0.3, vec![], ("a", true), Some(false));
        assert!(refused, "the pick is refused");
        assert_eq!(committed, None);
        let (after, _, _) = frame(&ctx, 0.4, vec![], ("a", false), None);
        assert!(
            painted(&left, "abc") && painted(&after, "abc"),
            "stays open"
        );
        assert_eq!(red_frames(&after), 1);
    }

    /// No pick pending (the same page, or a page with no pick at all): the
    /// refused leave reverts with the 2 s flag and refuses nothing. Witness:
    /// the field blocking whenever it has a page.
    #[test]
    fn a_refused_leave_without_a_pending_pick_reverts() {
        let ctx = context();
        type_unreadable(&ctx, "a");
        let (_, committed, refused) = frame(&ctx, 0.3, vec![], ("a", false), Some(false));
        assert!(!refused, "no pick was pending");
        assert_eq!(committed, None);
        let (after, _, _) = frame(&ctx, 0.4, vec![], ("a", false), None);
        assert!(!painted(&after, "abc"), "the old value is back");
        assert_eq!(red_frames(&after), 1, "flagged for a moment");
    }

    /// Same with a page that has no pick (the bar, a Page Layout box).
    #[test]
    fn a_page_without_a_pick_never_blocks() {
        let ctx = context();
        let page = TargetPage::keyed("a");
        let run = |time: f64, events: Vec<egui::Event>, focus: Option<bool>| {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 200.0),
                )),
                events,
                time: Some(time),
                ..Default::default()
            };
            input.focused = true;
            let mut output = ctx.run_ui(input, |ui| {
                let id = page.field_id(ui, "field");
                match focus {
                    Some(true) => ui.memory_mut(|memory| memory.request_focus(id)),
                    Some(false) => ui.memory_mut(|memory| memory.surrender_focus(id)),
                    None => {}
                }
                field_state::edit_text_with_arrow(
                    ui,
                    Some(&page),
                    "field",
                    80.0,
                    ("1", "1"),
                    ("", 0.0),
                    read,
                );
            });
            output.textures_delta.clear();
            output
        };
        run(0.0, vec![], Some(true));
        run(0.1, vec![], None);
        run(0.2, vec![egui::Event::Text("abc".into())], None);
        run(0.3, vec![], Some(false));
        let after = run(0.4, vec![], None);
        assert!(!painted(&after, "abc"), "reverted");
        assert!(!page.blocks_pick());
    }

    /// The key is part of the identifier: two targets never share a field, so a
    /// draft typed for one is never shown nor committed for the other; the
    /// derivation is `(id_salt, hash(key))`. Witness: the key left out of
    /// `field_id`.
    #[test]
    fn two_keys_give_two_identifiers_and_two_drafts() {
        let ctx = context();
        let mut ids = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let a = TargetPage::keyed("a");
            let b = TargetPage::keyed("b");
            ids = vec![
                a.field_id(ui, "field"),
                b.field_id(ui, "field"),
                a.field_id(ui, "field"),
                field_state::field_id(ui, "field"),
                TargetPage::keyed(("a", 1)).field_id(ui, "field"),
            ];
            assert_eq!(ids[0], ui.make_persistent_id(("field", hashed("a"))));
        });
        output.textures_delta.clear();
        assert_eq!(ids[0], ids[2], "same key, same field");
        assert_ne!(ids[0], ids[1], "two keys, two fields");
        assert_ne!(ids[0], ids[3], "an ordinary page has another one");
        assert_ne!(ids[0], ids[4]);

        type_unreadable(&ctx, "a");
        let (other, committed, _) = frame(&ctx, 0.3, vec![], ("b", false), Some(false));
        assert_eq!(committed, None);
        assert!(
            !painted(&other, "abc"),
            "the draft of `a` is not shown on `b`"
        );
    }
}
