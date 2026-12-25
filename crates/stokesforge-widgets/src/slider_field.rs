//! The slider of the extensions (#617), always drawn **beside** its number
//! field: the one exception to S-N12 ("no slider"), reserved to what an
//! extension declares as a range. The only file that names the egui slider
//! (guard `no_numeric_field_outside_the_building_block`).
//!
//! # What a gesture says
//!
//! [`slider_field`] returns what happened this frame as [`SliderEvent`]s; the
//! panel turns them into `Action::Extension*`. Nothing is written by a gesture
//! itself:
//!
//! - a drag is a preview, one [`SliderEvent::Drag`] each frame the value
//!   changes, and **one** [`SliderEvent::Release`] when the pointer is let go;
//! - a typed value (Enter, Tab or leaving the field) is **one**
//!   [`SliderEvent::SetValue`];
//! - Escape during a drag gives the value back, [`SliderEvent::CancelDrag`],
//!   and the release that follows writes nothing;
//! - the arrows of the slider and of the number field preview at each step and
//!   commit **once, when the focus leaves**, like the wheel of a number field
//!   (`number_field.rs`, § History).

use crate::keys;
use crate::number_field::number_field;
use stokesforge_app_state::quantities::Quantity;
use stokesforge_ui_memory::{Key, Slot};

/// What a frame of a [`slider_field`] says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SliderEvent {
    /// The value under the pointer or after a step: a preview.
    Drag(f64),
    /// The drag, or a series of steps, is over: one write.
    Release,
    /// A value typed and confirmed: set and written at once.
    SetValue(f64),
    /// Escape during a drag: the value goes back, nothing is written.
    CancelDrag,
}

/// What [`slider_field`] returns.
pub struct SliderFieldResponse {
    /// What happened this frame, in order.
    pub events: Vec<SliderEvent>,
    /// The slider itself (read by the tests).
    #[cfg(test)]
    pub(crate) slider: egui::Response,
    /// The text field of the number (read by the tests).
    #[cfg(test)]
    pub(crate) field: egui::Response,
}

struct GestureKey;
impl Key for GestureKey {
    type Value = Gesture;
}

/// Whether the number field of a range has a preview pending a commit.
struct PendingKey;
impl Key for PendingKey {
    type Value = bool;
}

/// The state kept between two frames, per slider.
#[derive(Clone, Copy, Debug, Default)]
struct Gesture {
    /// Escape cancelled the drag in progress: its release writes nothing.
    cancelled: bool,
    /// The pointer was dragging the slider at the end of the last frame: egui
    /// itself ends a drag on Escape, so the key is read against this.
    was_dragging: bool,
    /// Steps of the slider were previewed and wait for the focus to leave.
    steps_pending: bool,
}

/// A slider and its number field, in the current row, on `quantity` (see
/// `quantities::extension`). `value` is the one the application holds.
pub fn slider_field(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    value: f64,
    quantity: &Quantity,
) -> SliderFieldResponse {
    let ctx = ui.ctx().clone();
    let state_id = ui.id().with(("slider_field", id_salt));
    let mut gesture = Slot::<GestureKey>::get(&ctx, state_id).unwrap_or_default();
    let mut events = Vec::new();

    let mut shown = value.clamp(quantity.min, quantity.max);
    let slider = ui.add(
        egui::Slider::new(&mut shown, quantity.min..=quantity.max)
            .step_by(quantity.step)
            .clamping(egui::SliderClamping::Always)
            .show_value(false),
    );
    let pointer_gesture = slider.drag_started()
        || slider.dragged()
        || slider.drag_stopped()
        || slider.is_pointer_button_down_on();
    if slider.drag_started() {
        gesture.cancelled = false;
    }
    if (slider.dragged() || gesture.was_dragging)
        && ui.input_mut(|input| input.consume_shortcut(&keys::KEY_ESCAPE))
    {
        ctx.stop_dragging();
        gesture.cancelled = true;
        events.push(SliderEvent::CancelDrag);
    }
    // egui snaps a value that is off the step (a Ctrl+Z, notes written by an
    // older tool) and reports it as `changed`: only a change the user made this
    // frame is a gesture (the pointer, or a key with the focus: the egui slider
    // reads no wheel), or the snap alone would preview and write.
    let user_made = pointer_gesture
        || (slider.has_focus()
            && ui.input(|input| {
                input
                    .events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
            }));
    if slider.changed() && user_made && !gesture.cancelled {
        events.push(SliderEvent::Drag(shown));
        if !pointer_gesture {
            if slider.has_focus() {
                gesture.steps_pending = true;
            } else {
                // A change with no focus left to lose: written at once.
                events.push(SliderEvent::Release);
            }
        }
    }
    gesture.was_dragging = slider.dragged();
    if slider.drag_stopped() {
        if gesture.cancelled {
            gesture.cancelled = false;
        } else {
            events.push(SliderEvent::Release);
        }
        gesture.steps_pending = false;
    }
    if !ui.input(|input| input.pointer.any_down()) {
        // The pointer is up: a cancelled drag is over, whatever egui reported.
        gesture.cancelled = false;
    }
    if gesture.steps_pending && slider.lost_focus() {
        gesture.steps_pending = false;
        events.push(SliderEvent::Release);
    }

    let (field_events, field) = number_events(ui, (id_salt, "field"), shown, quantity);
    if events.is_empty() {
        events = field_events;
    }

    Slot::<GestureKey>::set(&ctx, state_id, gesture);
    // Only the tests read the two responses.
    #[cfg(not(test))]
    let _ = &field;
    SliderFieldResponse {
        events,
        #[cfg(test)]
        slider,
        #[cfg(test)]
        field,
    }
}

/// What the number field of a range says, with the commit rule of the slider
/// (#617): a confirmed entry (Enter, Tab, leaving) is one
/// [`SliderEvent::SetValue`]; the arrows preview at each step and commit once
/// when the focus leaves. Also the whole of an extension's plain number.
pub fn number_events(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    value: f64,
    quantity: &Quantity,
) -> (Vec<SliderEvent>, egui::Response) {
    let ctx = ui.ctx().clone();
    let state_id = ui.id().with(("number_events", id_salt));
    let pending = Slot::<PendingKey>::get(&ctx, state_id).unwrap_or(false);
    let mut typed = value;
    let field = number_field(ui, id_salt, &mut typed, quantity);
    let mut events = Vec::new();
    let mut still_pending = pending;
    if field.changed {
        if field.response.has_focus() {
            events.push(SliderEvent::Drag(typed));
            still_pending = true;
        } else {
            events.push(SliderEvent::SetValue(typed));
            still_pending = false;
        }
    } else if pending && field.response.lost_focus() {
        still_pending = false;
        events.push(SliderEvent::Release);
    }
    Slot::<PendingKey>::set(&ctx, state_id, still_pending);
    (events, field.response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_app_state::quantities;

    const SCREEN: egui::Vec2 = egui::vec2(500.0, 120.0);

    /// A frame by frame driver of one slider, held at `value`.
    struct Bench {
        ctx: egui::Context,
        quantity: Quantity,
        value: f64,
        slider: egui::Rect,
        field: egui::Rect,
        slider_id: egui::Id,
        events: Vec<SliderEvent>,
    }

    impl Bench {
        fn new(value: f64) -> Self {
            let ctx = egui::Context::default();
            ctx.set_fonts(stokesforge_render_egui::font_definitions());
            crate::theme::install(&ctx);
            let mut bench = Self {
                ctx,
                quantity: quantities::extension(0.0, 100.0, Some(1.0)),
                value,
                slider: egui::Rect::NOTHING,
                field: egui::Rect::NOTHING,
                slider_id: egui::Id::NULL,
                events: Vec::new(),
            };
            bench.frame(Vec::new());
            bench.frame(Vec::new());
            bench
        }

        /// One frame; the events of the frame are kept in `events`, and the
        /// value follows the previews, as the application does.
        fn frame(&mut self, events: Vec<egui::Event>) {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
                events,
                ..Default::default()
            };
            let mut got = Vec::new();
            let mut rects = None;
            let mut output = self.ctx.run_ui(input, |ui| {
                ui.spacing_mut().slider_width = 200.0;
                let response = slider_field(ui, "phase", self.value, &self.quantity);
                got = response.events;
                rects = Some((
                    response.slider.rect,
                    response.field.rect,
                    response.slider.id,
                ));
            });
            output.textures_delta.clear();
            if let Some((slider, field, id)) = rects {
                (self.slider, self.field, self.slider_id) = (slider, field, id);
            }
            for event in &got {
                if let SliderEvent::Drag(value) | SliderEvent::SetValue(value) = event {
                    self.value = *value;
                }
            }
            self.events = got;
        }

        fn at(&self, fraction: f32) -> egui::Pos2 {
            let rail = self
                .slider
                .shrink2(egui::vec2(self.slider.height() / 2.0, 0.0));
            egui::pos2(
                rail.left() + rail.width() * fraction,
                self.slider.center().y,
            )
        }

        fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }
        }

        fn key(key: egui::Key) -> Vec<egui::Event> {
            [true, false]
                .into_iter()
                .map(|pressed| egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                })
                .collect()
        }

        /// Presses at 10 %, then moves over `frames` frames to 90 %. Returns
        /// every event seen.
        fn drag(&mut self, frames: usize) -> Vec<SliderEvent> {
            let mut seen = Vec::new();
            self.frame(vec![egui::Event::PointerMoved(self.at(0.1))]);
            self.frame(vec![Self::pointer(self.at(0.1), true)]);
            seen.extend(self.events.clone());
            for step in 0..frames {
                let fraction = 0.1 + 0.8 * (step + 1) as f32 / frames as f32;
                self.frame(vec![egui::Event::PointerMoved(self.at(fraction))]);
                seen.extend(self.events.clone());
            }
            seen
        }
    }

    fn previews(events: &[SliderEvent]) -> usize {
        events
            .iter()
            .filter(|event| matches!(event, SliderEvent::Drag(_)))
            .count()
    }

    fn releases(events: &[SliderEvent]) -> usize {
        events
            .iter()
            .filter(|event| matches!(event, SliderEvent::Release))
            .count()
    }

    /// A drag over n frames is n previews and a single release at the end.
    /// Witness: committing at every change makes `releases` n.
    #[test]
    fn a_drag_over_n_frames_gives_n_previews_and_one_commit() {
        let mut bench = Bench::new(50.0);
        let mut seen = bench.drag(8);
        assert!(
            releases(&seen) == 0,
            "nothing is written while the pointer is down: {seen:?}"
        );
        assert!(previews(&seen) >= 7, "a preview per frame: {seen:?}");
        let preview_count = previews(&seen);
        bench.frame(vec![Bench::pointer(bench.at(0.9), false)]);
        seen.extend(bench.events.clone());
        assert_eq!(releases(&seen), 1, "one commit at the release: {seen:?}");
        assert_eq!(
            previews(&seen),
            preview_count,
            "the release adds no preview"
        );
        assert!(bench.value > 80.0, "the value followed the pointer");
    }

    /// Escape during a drag gives the value back and writes nothing, whatever
    /// the release that follows.
    #[test]
    fn escape_during_a_drag_cancels_it_and_its_release_writes_nothing() {
        let mut bench = Bench::new(50.0);
        let mut seen = bench.drag(3);
        bench.frame(Bench::key(egui::Key::Escape));
        seen.extend(bench.events.clone());
        assert!(seen.contains(&SliderEvent::CancelDrag), "{seen:?}");
        bench.frame(vec![egui::Event::PointerMoved(bench.at(0.95))]);
        seen.extend(bench.events.clone());
        bench.frame(vec![Bench::pointer(bench.at(0.95), false)]);
        seen.extend(bench.events.clone());
        assert_eq!(releases(&seen), 0, "{seen:?}");
    }

    /// A value off the step that the application sets (a Ctrl+Z puts the
    /// notes back) is shown, never previewed nor written, even with the focus
    /// on the slider. Witness: dropping `user_made` gives a Drag and a Release.
    #[test]
    fn a_value_off_the_step_set_by_the_application_is_no_gesture() {
        let mut bench = Bench::new(50.0);
        bench.value = 37.4;
        let mut seen = Vec::new();
        for _ in 0..3 {
            bench.frame(Vec::new());
            seen.extend(bench.events.clone());
        }
        bench
            .ctx
            .memory_mut(|memory| memory.request_focus(bench.slider_id));
        bench.value = 12.6;
        for _ in 0..3 {
            bench.frame(Vec::new());
            seen.extend(bench.events.clone());
        }
        bench
            .ctx
            .memory_mut(|memory| memory.surrender_focus(bench.slider_id));
        bench.frame(Vec::new());
        seen.extend(bench.events.clone());
        assert!(seen.is_empty(), "{seen:?}");
    }

    /// A typed value is one write, and no preview.
    #[test]
    fn a_typed_value_is_one_set_value() {
        let mut bench = Bench::new(50.0);
        let field = bench.field.center();
        bench.frame(vec![egui::Event::PointerMoved(field)]);
        bench.frame(vec![Bench::pointer(field, true)]);
        bench.frame(vec![Bench::pointer(field, false)]);
        bench.frame(vec![egui::Event::Text("73".into())]);
        let mut seen = bench.events.clone();
        bench.frame(Bench::key(egui::Key::Enter));
        seen.extend(bench.events.clone());
        for _ in 0..2 {
            bench.frame(Vec::new());
            seen.extend(bench.events.clone());
        }
        assert_eq!(seen, vec![SliderEvent::SetValue(73.0)], "{seen:?}");
    }

    /// Arrows preview at each step and commit once, when the focus leaves.
    #[test]
    fn the_arrows_commit_once_when_the_focus_leaves() {
        let mut bench = Bench::new(50.0);
        bench
            .ctx
            .memory_mut(|memory| memory.request_focus(bench.slider_id));
        bench.frame(Vec::new());
        let mut seen = Vec::new();
        for _ in 0..3 {
            bench.frame(Bench::key(egui::Key::ArrowRight));
            seen.extend(bench.events.clone());
        }
        assert!(previews(&seen) >= 3, "a preview per step: {seen:?}");
        assert_eq!(releases(&seen), 0, "no write while the focus is there");
        bench
            .ctx
            .memory_mut(|memory| memory.surrender_focus(bench.slider_id));
        for _ in 0..2 {
            bench.frame(Vec::new());
            seen.extend(bench.events.clone());
        }
        assert_eq!(releases(&seen), 1, "one write at the end: {seen:?}");
    }
}
