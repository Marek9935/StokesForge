//! The one place of this crate that names egui: reads and writes of the
//! `IdTypeMap` (temporary storage only), the pass counter, and the `Context` and
//! `Id` types the public API takes. Porting the kit to another UI library means
//! replacing this module; nothing else here names egui.

/// The context whose memory is used.
pub type Ctx = egui::Context;
/// The identifier an entry is kept under.
pub type Id = egui::Id;

/// The number of the current pass, counted since the context was created.
pub fn pass(ctx: &Ctx) -> u64 {
    ctx.cumulative_pass_nr()
}

/// The value of type `T` under `id`.
pub fn get<T: Clone + Send + Sync + 'static>(ctx: &Ctx, id: Id) -> Option<T> {
    ctx.data(|data| data.get_temp::<T>(id))
}

/// Stores `value` under `id`, replacing a value of the same type.
pub fn put<T: Clone + Send + Sync + 'static>(ctx: &Ctx, id: Id, value: T) {
    ctx.data_mut(|data| data.insert_temp(id, value));
}

/// Forgets the value of type `T` under `id`.
pub fn remove<T: Clone + Send + Sync + 'static>(ctx: &Ctx, id: Id) {
    ctx.data_mut(|data| data.remove::<T>(id));
}

/// Runs `f` on the value of type `T` under `id`, inserting `init()` first if
/// there is none. `f` runs under the memory lock: it must not touch the memory.
pub fn modify<T: Clone + Send + Sync + 'static, R>(
    ctx: &Ctx,
    id: Id,
    init: impl FnOnce() -> T,
    f: impl FnOnce(&mut T) -> R,
) -> R {
    ctx.data_mut(|data| f(data.get_temp_mut_or_insert_with::<T>(id, init)))
}
