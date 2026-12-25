//! The one module of this crate that names egui: the reads and writes of the
//! `IdTypeMap`, the pass counter, the `Context`, `Id` and `PanelState` types the
//! public API takes, and the egui-owned states the crate may touch. Porting to
//! another UI library means replacing this module; nothing else here names egui.
//!
//! Every entry of the crate's own is stored as a [`Tagged`] value: the `TypeId`
//! egui keys it by is that of a private wrapper over the owner's tag, so no code
//! outside this crate can name it. Temporary storage only: a `Tagged` is never
//! persisted.

use std::marker::PhantomData;

use egui::util::id_type_map::RawKey;
use egui::util::IdTypeMap;

/// The context whose memory is used.
pub(crate) type Ctx = egui::Context;
/// The identifier an entry is kept under.
pub(crate) type Id = egui::Id;
/// The state egui keeps for a panel (its outer rectangle).
pub(crate) type PanelState = egui::containers::panel::PanelState;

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

/// The number of the current pass of the current viewport (egui's
/// `cumulative_pass_nr`).
pub(crate) fn pass(ctx: &Ctx) -> u64 {
    ctx.cumulative_pass_nr()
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
