//! The one module of this crate that touches egui's memory: the reads and writes
//! of the `IdTypeMap`, the pass counters, the viewport identifier, the drag
//! payload and the egui-owned states the crate may touch. The public signatures of `lib.rs` take
//! egui's own `Context`, `Id`, `Response` and `PanelState`; the rules and the `Key` trait name
//! nothing of egui.
//!
//! Every entry of the crate's own is stored as a [`Tagged`] value: the `TypeId`
//! egui keys it by is that of a private wrapper over the owner's tag, so no code
//! outside this crate can name it. Temporary storage only: a `Tagged` is never
//! persisted.

use std::marker::PhantomData;
use std::sync::Arc;

use egui::util::id_type_map::RawKey;
use egui::util::IdTypeMap;

type Ctx = egui::Context;
type Id = egui::Id;
type PanelState = egui::containers::panel::PanelState;
type Response = egui::Response;

/// The identifier of a viewport (a window of the application).
pub(crate) type Viewport = egui::ViewportId;

/// A value of type `T` stored for the tag `Tag`: its `TypeId` is unique to the
/// pair, so two tags with the same value type, or code outside this crate that
/// writes a plain `T` under the same `Id`, never meet it.
struct Tagged<Tag, T>(T, PhantomData<fn() -> Tag>);

impl<Tag, T: Clone> Clone for Tagged<Tag, T> {
    fn clone(&self) -> Self {
        Self(self.0.clone(), PhantomData)
    }
}

/// What a stored value must be for egui to keep it.
pub(crate) trait Value: Clone + Send + Sync + 'static {}
impl<T: Clone + Send + Sync + 'static> Value for T {}

/// The viewport being drawn and the number of its current pass (egui's
/// `cumulative_pass_nr`).
pub(crate) fn clock(ctx: &Ctx) -> (Viewport, u64) {
    (ctx.viewport_id(), ctx.cumulative_pass_nr())
}

/// The current pass number of `viewport`. Never called under the memory lock
/// (`ctx.data_mut` holds the whole context lock).
pub(crate) fn pass_of(ctx: &Ctx, viewport: Viewport) -> u64 {
    ctx.cumulative_pass_nr_for(viewport)
}

/// A clone of the value of `Tag` under `id` (read lock only).
pub(crate) fn get<Tag: 'static, T: Value>(ctx: &Ctx, id: Id) -> Option<T> {
    ctx.data(|data| data.get_temp::<Tagged<Tag, T>>(id))
        .map(|tagged| tagged.0)
}

/// Stores `value` for `Tag` under `id`, replacing the previous one.
pub(crate) fn put<Tag: 'static, T: Value>(ctx: &Ctx, id: Id, value: T) {
    ctx.data_mut(|data| data.insert_temp(id, Tagged::<Tag, T>(value, PhantomData)));
}

/// Removes the value of `Tag` under `id` and returns it, moved out, not cloned.
pub(crate) fn take<Tag: 'static, T: Value>(ctx: &Ctx, id: Id) -> Option<T> {
    ctx.data_mut(|data| take_from::<Tag, T>(data, id))
}

/// Forgets the value of `Tag` under `id`.
pub(crate) fn remove<Tag: 'static, T: Value>(ctx: &Ctx, id: Id) {
    ctx.data_mut(|data| data.remove::<Tagged<Tag, T>>(id));
}

/// Forgets the values of `Tag` and type `T` under every `Id`.
pub(crate) fn remove_all<Tag: 'static, T: Value>(ctx: &Ctx) {
    ctx.data_mut(|data| data.remove_by_type::<Tagged<Tag, T>>());
}

/// Runs `rule` on the value of `Tag` under `id` (`None` when there is none) in
/// one write access: what `rule` leaves in the option is stored back, `None`
/// removes the entry. `rule` runs under the memory lock, so it is only ever one
/// of this crate's pure rules, never a caller's closure (which could use the
/// context and dead-lock).
pub(crate) fn edit<Tag: 'static, T: Value, R>(
    ctx: &Ctx,
    id: Id,
    rule: impl FnOnce(&mut Option<T>) -> R,
) -> R {
    ctx.data_mut(|data| {
        let mut slot = take_from::<Tag, T>(data, id);
        let result = rule(&mut slot);
        if let Some(value) = slot {
            data.insert_temp(id, Tagged::<Tag, T>(value, PhantomData));
        }
        result
    })
}

fn take_from<Tag: 'static, T: Value>(data: &mut IdTypeMap, id: Id) -> Option<T> {
    data.remove_temp_raw(RawKey::new::<Tagged<Tag, T>>(id))
        .and_then(|boxed| boxed.downcast::<Tagged<Tag, T>>().ok())
        .map(|tagged| tagged.0)
}

/// Forgets the state egui keeps for every `ScrollArea` (offset, velocity).
pub(crate) fn forget_scroll_areas(ctx: &Ctx) {
    ctx.data_mut(|data| data.remove_by_type::<egui::scroll_area::State>());
}

/// Stores the state of the panel `id` the way egui stores it itself
/// (`insert_persisted`), so `PanelState::load` reads it back.
pub(crate) fn set_panel_state(ctx: &Ctx, id: Id, state: PanelState) {
    ctx.data_mut(|data| data.insert_persisted(id, state));
}

/// Puts `payload` in egui's one drag-and-drop place, replacing any other.
pub(crate) fn set_drag<P: Send + Sync + 'static>(ctx: &Ctx, payload: P) {
    egui::DragAndDrop::set_payload(ctx, payload);
}

/// egui's own gesture for a drag handle: sets the payload on the pass the drag
/// starts, and the Grab cursor while the handle is hovered.
pub(crate) fn set_drag_from<P: Send + Sync + 'static>(handle: &Response, payload: P) {
    handle.dnd_set_drag_payload(payload);
}

/// The payload being dragged, if it is a `P`.
pub(crate) fn drag<P: Send + Sync + 'static>(ctx: &Ctx) -> Option<Arc<P>> {
    egui::DragAndDrop::payload::<P>(ctx)
}

/// The payload being dragged over `target`, if it is a `P`.
pub(crate) fn drag_over<P: Send + Sync + 'static>(target: &Response) -> Option<Arc<P>> {
    target.dnd_hover_payload::<P>()
}

/// Empties egui's drag-and-drop place, whatever the type it holds.
pub(crate) fn clear_drag(ctx: &Ctx) {
    egui::DragAndDrop::clear_payload(ctx);
}
