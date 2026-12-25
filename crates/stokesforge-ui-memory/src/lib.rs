//! Typed access to egui's per-context memory (#702): the only crate allowed to
//! touch the `IdTypeMap` (`egui::Context::data`, `data_mut`, and the `get_temp`
//! family; the workspace `clippy.toml` refuses them everywhere else).
//!
//! # Why
//!
//! egui memory is a map from (`Id`, `TypeId`) to a value. Written directly, a
//! key is an `Id::new("some string")` that any other crate can rebuild, and a
//! value type like `bool` or `String` collides with every other entry that has
//! the same `Id`. The rule of #702: **state that crosses crates goes through the
//! signature of a `pub fn`** (parameter, `&mut` borrow, return value); the memory
//! keeps only state **private to one crate, under a type private to that crate**.
//! This crate makes the second half hold by construction.
//!
//! # How
//!
//! The owner crate declares one **private unit type per entry** and implements
//! [`Key`] for it, naming the value type. The value is stored under a private
//! wrapper whose `TypeId` is the key's: another crate cannot name the entry, even
//! with the same `Id` and the same value type, and two keys with the same value
//! type never collide. A `pub fn` that exposes a `Slot<PrivateKey>` trips the
//! `private_interfaces` lint (an error under `-D warnings`).
//!
//! - [`Slot`]: state kept per `Id` across passes (`get`, `set`, `remove`,
//!   `update`). A singleton uses `egui::Id::NULL`.
//! - [`Mailbox`]: a value stamped with the pass that posted it, read within a
//!   number of passes (`peek` keeps it until it expires, `take` consumes it).
//! - [`PassLocal`]: a value valid only in the pass that stamped it; the next pass
//!   sees nothing.
//!
//! Temporary storage only (nothing persisted to disk), and no per-viewport keying:
//! a caller that needs one puts the viewport in the `Id`.
//!
//! The closures given to [`Slot::update`] and [`PassLocal::update_or_default`] run
//! while the context's memory lock is held: they must not touch egui memory.
//!
//! # One module names egui
//!
//! `egui_store.rs` is the only module that names egui: the reads and writes of
//! the `IdTypeMap`, the pass counter, and the `Context` and `Id` types. The expiry
//! rules (`rules.rs`, pure functions over pass numbers), the debug counters and
//! the `Key` trait do not. Porting the kit to another UI library means replacing
//! `egui_store.rs`.

#![allow(clippy::disallowed_methods)] // #702: this crate is the door itself

mod counters;
mod egui_store;
mod rules;

use std::marker::PhantomData;

use egui_store::{Ctx, Id};

#[cfg(debug_assertions)]
pub use counters::DebugCounters;

/// An entry of egui memory: implement it on a private unit type of the owner
/// crate, naming the type of the value kept.
pub trait Key: 'static {
    /// The value kept under this key.
    type Value: Clone + Send + Sync + 'static;
}

/// What a [`Slot`] stores: the `TypeId` of this wrapper is the key's.
struct Stored<K: Key>(K::Value, PhantomData<fn() -> K>);

impl<K: Key> Clone for Stored<K> {
    fn clone(&self) -> Self {
        Self(self.0.clone(), PhantomData)
    }
}

/// State kept per `Id` across passes.
pub struct Slot<K: Key>(PhantomData<fn() -> K>);

impl<K: Key> Slot<K> {
    /// The value under `id`, if there is one.
    pub fn get(ctx: &Ctx, id: Id) -> Option<K::Value> {
        egui_store::get::<Stored<K>>(ctx, id).map(|stored| stored.0)
    }

    /// Stores `value` under `id`.
    pub fn set(ctx: &Ctx, id: Id, value: K::Value) {
        egui_store::put(ctx, id, Stored::<K>(value, PhantomData));
    }

    /// Forgets the value under `id`.
    pub fn remove(ctx: &Ctx, id: Id) {
        egui_store::remove::<Stored<K>>(ctx, id);
    }

    /// Runs `f` on the value under `id`, inserting `init()` first if there is none.
    pub fn update<R>(
        ctx: &Ctx,
        id: Id,
        init: impl FnOnce() -> K::Value,
        f: impl FnOnce(&mut K::Value) -> R,
    ) -> R {
        egui_store::modify::<Stored<K>, R>(
            ctx,
            id,
            || Stored(init(), PhantomData),
            |stored| f(&mut stored.0),
        )
    }
}

/// What a [`Mailbox`] stores.
struct Posted<K: Key> {
    value: K::Value,
    pass: u64,
    read: bool,
}

impl<K: Key> Clone for Posted<K> {
    fn clone(&self) -> Self {
        Self {
            value: self.value.clone(),
            pass: self.pass,
            read: self.read,
        }
    }
}

/// A value stamped with the pass that posted it, read within `within` passes
/// (`now - posted <= within`); an expired one is removed when it is looked at.
pub struct Mailbox<K: Key>(PhantomData<fn() -> K>);

impl<K: Key> Mailbox<K> {
    /// Posts `value` under `id`, stamped with the current pass; replaces a
    /// previous one.
    pub fn post(ctx: &Ctx, id: Id, value: K::Value) {
        #[cfg(debug_assertions)]
        if egui_store::get::<Posted<K>>(ctx, id).is_some_and(|old| !old.read) {
            counters::bump(|c| c.overwritten_unread += 1);
        }
        let pass = egui_store::pass(ctx);
        egui_store::put(
            ctx,
            id,
            Posted::<K> {
                value,
                pass,
                read: false,
            },
        );
    }

    /// The value posted under `id` at most `within` passes ago, kept for the
    /// next look. An expired value is removed.
    pub fn peek(ctx: &Ctx, id: Id, within: u64) -> Option<K::Value> {
        let now = egui_store::pass(ctx);
        let posted = egui_store::get::<Posted<K>>(ctx, id)?;
        if rules::is_live(now, posted.pass, within) {
            if !posted.read {
                egui_store::put(
                    ctx,
                    id,
                    Posted::<K> {
                        read: true,
                        ..posted.clone()
                    },
                );
            }
            Some(posted.value)
        } else {
            egui_store::remove::<Posted<K>>(ctx, id);
            Self::count_expired(&posted);
            None
        }
    }

    /// Like [`Mailbox::peek`], and consumes the value: whether it expired or not,
    /// it is gone afterwards.
    pub fn take(ctx: &Ctx, id: Id, within: u64) -> Option<K::Value> {
        let now = egui_store::pass(ctx);
        let posted = egui_store::get::<Posted<K>>(ctx, id)?;
        egui_store::remove::<Posted<K>>(ctx, id);
        if rules::is_live(now, posted.pass, within) {
            Some(posted.value)
        } else {
            Self::count_expired(&posted);
            None
        }
    }

    fn count_expired(posted: &Posted<K>) {
        #[cfg(debug_assertions)]
        if !posted.read {
            counters::bump(|c| c.expired_unread += 1);
        }
        #[cfg(not(debug_assertions))]
        let _ = posted;
    }
}

/// What a [`PassLocal`] stores.
struct Stamped<K: Key> {
    value: K::Value,
    pass: u64,
}

impl<K: Key> Clone for Stamped<K> {
    fn clone(&self) -> Self {
        Self {
            value: self.value.clone(),
            pass: self.pass,
        }
    }
}

/// A value valid only in the pass that stamped it: the next pass finds nothing.
pub struct PassLocal<K: Key>(PhantomData<fn() -> K>);

impl<K: Key> PassLocal<K> {
    /// The value set in this pass under `id`.
    pub fn get(ctx: &Ctx, id: Id) -> Option<K::Value> {
        let now = egui_store::pass(ctx);
        egui_store::get::<Stamped<K>>(ctx, id)
            .filter(|stamped| rules::is_current(now, stamped.pass))
            .map(|stamped| stamped.value)
    }

    /// Sets the value of this pass under `id`.
    pub fn set(ctx: &Ctx, id: Id, value: K::Value) {
        let pass = egui_store::pass(ctx);
        egui_store::put(ctx, id, Stamped::<K> { value, pass });
    }

    /// Runs `f` on the value of this pass under `id`, starting from the default
    /// when the stored one is from another pass or missing.
    pub fn update_or_default<R>(ctx: &Ctx, id: Id, f: impl FnOnce(&mut K::Value) -> R) -> R
    where
        K::Value: Default,
    {
        let pass = egui_store::pass(ctx);
        egui_store::modify::<Stamped<K>, R>(
            ctx,
            id,
            || Stamped {
                value: K::Value::default(),
                pass,
            },
            |stamped| {
                if !rules::is_current(pass, stamped.pass) {
                    stamped.value = K::Value::default();
                    stamped.pass = pass;
                }
                f(&mut stamped.value)
            },
        )
    }
}

/// The counters of this thread (debug builds only).
#[cfg(debug_assertions)]
pub fn debug_counters() -> DebugCounters {
    counters::read()
}

/// Zeroes the counters of this thread (debug builds only).
#[cfg(debug_assertions)]
pub fn reset_debug_counters() {
    counters::reset();
}

#[cfg(test)]
mod tests {
    //! Through a real egui context: the pure rules and counters have their own
    //! tests without one.

    use super::*;
    use egui::{Context, Id};

    struct Left;
    impl Key for Left {
        type Value = u32;
    }
    struct Right;
    impl Key for Right {
        type Value = u32;
    }
    struct Count;
    impl Key for Count {
        type Value = u32;
    }
    struct Note;
    impl Key for Note {
        type Value = String;
    }

    /// Runs one pass, which moves `cumulative_pass_nr` by one.
    fn next_pass(ctx: &Context) {
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
    }

    fn id() -> Id {
        Id::new("entry")
    }

    #[test]
    fn a_slot_sets_gets_and_removes() {
        let ctx = Context::default();
        assert_eq!(Slot::<Count>::get(&ctx, id()), None);
        Slot::<Count>::set(&ctx, id(), 4);
        assert_eq!(Slot::<Count>::get(&ctx, id()), Some(4));
        Slot::<Count>::set(&ctx, id(), 5);
        assert_eq!(Slot::<Count>::get(&ctx, id()), Some(5));
        assert_eq!(Slot::<Count>::get(&ctx, Id::new("other")), None);
        Slot::<Count>::remove(&ctx, id());
        assert_eq!(Slot::<Count>::get(&ctx, id()), None);
    }

    #[test]
    fn a_slot_survives_passes() {
        let ctx = Context::default();
        Slot::<Count>::set(&ctx, id(), 7);
        next_pass(&ctx);
        next_pass(&ctx);
        assert_eq!(Slot::<Count>::get(&ctx, id()), Some(7));
    }

    #[test]
    fn a_slot_update_inserts_once_then_changes_in_place() {
        let ctx = Context::default();
        let first = Slot::<Count>::update(
            &ctx,
            id(),
            || 10,
            |value| {
                *value += 1;
                *value
            },
        );
        let second = Slot::<Count>::update(
            &ctx,
            id(),
            || 10,
            |value| {
                *value += 1;
                *value
            },
        );
        assert_eq!((first, second), (11, 12));
        assert_eq!(Slot::<Count>::get(&ctx, id()), Some(12));
    }

    #[test]
    fn two_keys_of_the_same_value_type_do_not_collide() {
        let ctx = Context::default();
        Slot::<Left>::set(&ctx, id(), 1);
        Slot::<Right>::set(&ctx, id(), 2);
        assert_eq!(Slot::<Left>::get(&ctx, id()), Some(1));
        assert_eq!(Slot::<Right>::get(&ctx, id()), Some(2));
        Slot::<Left>::remove(&ctx, id());
        assert_eq!(Slot::<Right>::get(&ctx, id()), Some(2));
    }

    #[test]
    fn a_plain_value_of_the_same_type_does_not_reach_the_entry() {
        // What another crate could write with the same `Id` and the same value
        // type: it is a different entry from the slot's.
        let ctx = Context::default();
        Slot::<Left>::set(&ctx, id(), 1);
        ctx.data_mut(|data| data.insert_temp(id(), 99_u32));
        assert_eq!(Slot::<Left>::get(&ctx, id()), Some(1));
        assert_eq!(ctx.data(|data| data.get_temp::<u32>(id())), Some(99));
    }

    #[test]
    fn a_slot_a_mailbox_and_a_pass_local_of_one_key_are_three_entries() {
        let ctx = Context::default();
        Slot::<Count>::set(&ctx, id(), 1);
        Mailbox::<Count>::post(&ctx, id(), 2);
        PassLocal::<Count>::set(&ctx, id(), 3);
        assert_eq!(Slot::<Count>::get(&ctx, id()), Some(1));
        assert_eq!(Mailbox::<Count>::peek(&ctx, id(), 1), Some(2));
        assert_eq!(PassLocal::<Count>::get(&ctx, id()), Some(3));
    }

    #[test]
    fn a_mailbox_peek_keeps_the_value_until_it_expires() {
        let ctx = Context::default();
        Mailbox::<Count>::post(&ctx, id(), 8);
        next_pass(&ctx);
        next_pass(&ctx);
        // Two passes later, within 2: still there, and still there when asked again.
        assert_eq!(Mailbox::<Count>::peek(&ctx, id(), 2), Some(8));
        assert_eq!(Mailbox::<Count>::peek(&ctx, id(), 2), Some(8));
        next_pass(&ctx);
        // Three passes later: expired, reported as nothing and removed.
        assert_eq!(Mailbox::<Count>::peek(&ctx, id(), 2), None);
        assert_eq!(Mailbox::<Count>::peek(&ctx, id(), 100), None);
    }

    #[test]
    fn a_mailbox_take_consumes_the_value() {
        let ctx = Context::default();
        Mailbox::<Count>::post(&ctx, id(), 3);
        assert_eq!(Mailbox::<Count>::take(&ctx, id(), 2), Some(3));
        assert_eq!(Mailbox::<Count>::take(&ctx, id(), 2), None);
        assert_eq!(Mailbox::<Count>::peek(&ctx, id(), 2), None);
    }

    #[test]
    fn a_mailbox_take_of_an_expired_value_gives_nothing_and_clears_it() {
        let ctx = Context::default();
        Mailbox::<Count>::post(&ctx, id(), 3);
        next_pass(&ctx);
        next_pass(&ctx);
        next_pass(&ctx);
        assert_eq!(Mailbox::<Count>::take(&ctx, id(), 2), None);
        assert_eq!(Mailbox::<Count>::peek(&ctx, id(), 100), None);
    }

    #[test]
    fn a_mailbox_post_replaces_the_value_and_restarts_the_clock() {
        let ctx = Context::default();
        Mailbox::<Count>::post(&ctx, id(), 1);
        next_pass(&ctx);
        next_pass(&ctx);
        Mailbox::<Count>::post(&ctx, id(), 2);
        next_pass(&ctx);
        next_pass(&ctx);
        assert_eq!(Mailbox::<Count>::peek(&ctx, id(), 2), Some(2));
    }

    #[cfg(debug_assertions)]
    #[test]
    fn the_mailbox_counts_what_is_lost_unread() {
        reset_debug_counters();
        let ctx = Context::default();
        Mailbox::<Count>::post(&ctx, id(), 1);
        Mailbox::<Count>::post(&ctx, id(), 2);
        assert_eq!(
            debug_counters(),
            DebugCounters {
                overwritten_unread: 1,
                expired_unread: 0
            }
        );
        next_pass(&ctx);
        next_pass(&ctx);
        next_pass(&ctx);
        assert_eq!(Mailbox::<Count>::peek(&ctx, id(), 2), None);
        assert_eq!(
            debug_counters(),
            DebugCounters {
                overwritten_unread: 1,
                expired_unread: 1
            }
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_value_that_was_read_is_not_counted_when_it_goes() {
        reset_debug_counters();
        let ctx = Context::default();
        Mailbox::<Count>::post(&ctx, id(), 1);
        assert_eq!(Mailbox::<Count>::peek(&ctx, id(), 2), Some(1));
        Mailbox::<Count>::post(&ctx, id(), 2);
        assert_eq!(Mailbox::<Count>::take(&ctx, id(), 2), Some(2));
        Mailbox::<Count>::post(&ctx, id(), 3);
        assert_eq!(Mailbox::<Count>::peek(&ctx, id(), 2), Some(3));
        next_pass(&ctx);
        next_pass(&ctx);
        next_pass(&ctx);
        assert_eq!(Mailbox::<Count>::peek(&ctx, id(), 2), None);
        assert_eq!(debug_counters(), DebugCounters::default());
    }

    #[test]
    fn a_pass_local_is_empty_in_the_next_pass() {
        let ctx = Context::default();
        PassLocal::<Count>::set(&ctx, id(), 6);
        assert_eq!(PassLocal::<Count>::get(&ctx, id()), Some(6));
        next_pass(&ctx);
        assert_eq!(PassLocal::<Count>::get(&ctx, id()), None);
    }

    #[test]
    fn a_pass_local_update_starts_from_the_default_each_pass() {
        let ctx = Context::default();
        PassLocal::<Count>::update_or_default(&ctx, id(), |value| *value += 1);
        let same_pass = PassLocal::<Count>::update_or_default(&ctx, id(), |value| {
            *value += 1;
            *value
        });
        assert_eq!(same_pass, 2);
        next_pass(&ctx);
        let next = PassLocal::<Count>::update_or_default(&ctx, id(), |value| {
            *value += 1;
            *value
        });
        assert_eq!(next, 1);
    }

    #[test]
    fn a_value_type_that_is_not_copy_round_trips() {
        let ctx = Context::default();
        Slot::<Note>::set(&ctx, Id::NULL, "draft".to_owned());
        assert_eq!(Slot::<Note>::get(&ctx, Id::NULL).as_deref(), Some("draft"));
    }
}
