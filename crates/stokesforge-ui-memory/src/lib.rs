//! Typed access to egui's per-context memory (#702): the only crate allowed to
//! touch the `IdTypeMap` (`egui::Context::data`, `data_mut` and the map's
//! methods; the workspace `clippy.toml` refuses them everywhere else).
//!
//! # Why
//!
//! egui memory is a map from (`Id`, `TypeId`) to a value. Written directly, a key
//! is an `Id::new("some string")` that any other crate can rebuild, and a value
//! type like `bool` or `String` meets every other entry that has the same `Id`.
//! The rule of #702: **state that crosses crates goes through the signature of a
//! `pub fn`** (parameter, `&mut` borrow, return value); egui memory keeps only
//! state **private to one crate, under a type private to that crate**. This crate
//! makes the second half hold by construction.
//!
//! # How
//!
//! The owner crate declares one **private type per entry** and implements [`Key`]
//! for it, naming the value type (which may be public). The value is stored under
//! a private wrapper whose `TypeId` is the key's: another crate cannot name the
//! entry, even with the same `Id` and the same value type, and two keys with the
//! same value type never meet. A `pub fn` that exposes a `Slot<PrivateKey>` trips
//! the `private_interfaces` lint (an error under `-D warnings`).
//!
//! - [`Slot`]: state kept per `Id` across passes. A singleton uses
//!   `egui::Id::NULL`.
//! - [`Mailbox`]: a value stamped with the pass that posted it, read within a
//!   number of passes (`peek` keeps it until it expires, `take` consumes it).
//! - [`PassLocal`]: a value valid only in the pass that stamped it.
//!
//! The `Slot`, the `Mailbox` and the `PassLocal` of one key are three entries.
//! Temporary storage only: nothing of a key reaches disk. No per-viewport keying:
//! the stamp of a [`Mailbox`] or a [`PassLocal`] is the pass counter of the
//! viewport that posted it (egui's `cumulative_pass_nr`, as in the code this
//! crate replaces). A read from another viewport compares the stamp with the
//! counter of its own viewport, and the two counters are unrelated: that is kept
//! as it is, the font return focus relies on it (#554). Put the viewport in the
//! `Id` only for state that must be per viewport.
//!
//! Items with no caller yet, kept on purpose and tied to the issue that uses
//! them: [`Mailbox::take`] (the deferred end of the in-place edit, #708);
//! [`Slot::update`], [`Slot::remove_all`], [`forget_scroll_areas`] and
//! [`set_panel_state`] (the migration of the panel crates and of the shell,
//! package #712: #713 to #719). Each carries the same note in its own doc.
//!
//! The closures a caller gives ([`Slot::update`], [`PassLocal::update_or_default`])
//! run outside the memory lock, so they may use the context; the entry is out of
//! memory while they run.
//!
//! # egui's own state
//!
//! egui keeps state of its own in the same map, under its own public types. The
//! application sometimes has to act on it as a whole: [`forget_scroll_areas`]
//! when the project is replaced, [`set_panel_state`] to give a panel a size. These
//! are named functions, one per egui type and gesture, not a generic "any type"
//! access: each new need is a new function here, seen in review, each use is a
//! name the door guard can look for, and no crate can store a type of its own
//! through them. The
//! workspace enables neither egui's `persistence` nor its `serde` feature (eframe
//! does not save memory), so egui's "persisted" storage stays in memory;
//! [`set_panel_state`] still stores the way egui does (`insert_persisted`), so
//! egui's `PanelState::load` reads it back.
//!
//! # One module names egui
//!
//! `egui_store.rs` is the only module that names egui: the reads and writes of the
//! `IdTypeMap`, the pass counter, and the egui types of the public signatures. The
//! rules of the mailboxes and pass-local values (`rules.rs`, pure functions tested
//! without a context), the debug counters (`counters.rs`, what a mailbox lost
//! unread, read by this crate's tests) and the `Key` trait do not. Porting to
//! another UI library means replacing `egui_store.rs`.

#![allow(clippy::disallowed_methods)] // #702: this crate is the door itself

mod counters;
mod egui_store;
mod rules;

use std::marker::PhantomData;

use egui_store::{Ctx, Id, PanelState};
use rules::{Posted, Stamped};

/// An entry of egui memory: implement it on a private type of the owner crate
/// (one per entry, or a generic marker), naming the type of the value kept.
pub trait Key: 'static {
    /// The value kept under this key.
    type Value: Clone + Send + Sync + 'static;
}

/// State kept per `Id` across passes, until it is removed.
pub struct Slot<K: Key>(PhantomData<fn() -> K>);

impl<K: Key> Slot<K> {
    /// A clone of the value under `id`, if there is one.
    pub fn get(ctx: &Ctx, id: Id) -> Option<K::Value> {
        egui_store::get::<K, K::Value>(ctx, id)
    }

    /// Stores `value` under `id`, replacing the previous one.
    pub fn set(ctx: &Ctx, id: Id, value: K::Value) {
        egui_store::put::<K, K::Value>(ctx, id, value);
    }

    /// The value under `id`, removed from memory in the same access.
    pub fn take(ctx: &Ctx, id: Id) -> Option<K::Value> {
        egui_store::take::<K, K::Value>(ctx, id)
    }

    /// Forgets the value under `id`.
    pub fn remove(ctx: &Ctx, id: Id) {
        egui_store::remove::<K, K::Value>(ctx, id);
    }

    /// Forgets the values of this key under every `Id` (the mailbox and the
    /// pass-local value of the key are left). No caller yet: the migrations of
    /// package #712 (#713 to #719) need it.
    pub fn remove_all(ctx: &Ctx) {
        egui_store::remove_all::<K, K::Value>(ctx);
    }

    /// Runs `f` on the value under `id`, starting from `init()` when there is
    /// none, and stores the result. Both closures may use the context. No caller
    /// yet: the migrations of package #712 (#713 to #719) need it.
    pub fn update<R>(
        ctx: &Ctx,
        id: Id,
        init: impl FnOnce() -> K::Value,
        f: impl FnOnce(&mut K::Value) -> R,
    ) -> R {
        let mut value = Self::take(ctx, id).unwrap_or_else(init);
        let result = f(&mut value);
        Self::set(ctx, id, value);
        result
    }
}

/// A value stamped with the pass that posted it, readable while at most
/// `within` passes went by (`now - posted <= within`, `within` given by the
/// reader); an expired value is removed when it is looked at.
pub struct Mailbox<K: Key>(PhantomData<fn() -> K>);

impl<K: Key> Mailbox<K> {
    /// Posts `value` under `id`, stamped with the current pass; replaces a
    /// previous one.
    pub fn post(ctx: &Ctx, id: Id, value: K::Value) {
        let now = egui_store::pass(ctx);
        egui_store::edit::<K, Posted<K::Value>, ()>(ctx, id, |entry| {
            rules::post(entry, value, now);
        });
    }

    /// A clone of the value posted under `id` at most `within` passes ago, kept
    /// for the next look. An expired value is removed.
    pub fn peek(ctx: &Ctx, id: Id, within: u64) -> Option<K::Value> {
        let now = egui_store::pass(ctx);
        egui_store::edit::<K, Posted<K::Value>, _>(ctx, id, |entry| rules::peek(entry, now, within))
    }

    /// Like [`Mailbox::peek`], and consumes the value: expired or not, it is gone
    /// afterwards. No caller yet: the deferred end of the in-place edit (#708)
    /// replaces `defer_end`/`take_deferred` with it.
    pub fn take(ctx: &Ctx, id: Id, within: u64) -> Option<K::Value> {
        let now = egui_store::pass(ctx);
        egui_store::edit::<K, Posted<K::Value>, _>(ctx, id, |entry| rules::take(entry, now, within))
    }

    /// Forgets the value posted under `id`, read or not.
    pub fn remove(ctx: &Ctx, id: Id) {
        egui_store::remove::<K, Posted<K::Value>>(ctx, id);
    }
}

/// A value valid only in the pass that stamped it: the next pass finds nothing.
pub struct PassLocal<K: Key>(PhantomData<fn() -> K>);

impl<K: Key> PassLocal<K> {
    /// A clone of the value set in this pass under `id`.
    pub fn get(ctx: &Ctx, id: Id) -> Option<K::Value> {
        let now = egui_store::pass(ctx);
        egui_store::get::<K, Stamped<K::Value>>(ctx, id).and_then(|stamped| stamped.current(now))
    }

    /// Sets the value of this pass under `id`.
    pub fn set(ctx: &Ctx, id: Id, value: K::Value) {
        let now = egui_store::pass(ctx);
        egui_store::put::<K, Stamped<K::Value>>(ctx, id, Stamped::new(value, now));
    }

    /// Runs `f` on the value of this pass under `id`, starting from the default
    /// when the stored one is from another pass or missing. `f` may use the
    /// context.
    pub fn update_or_default<R>(ctx: &Ctx, id: Id, f: impl FnOnce(&mut K::Value) -> R) -> R
    where
        K::Value: Default,
    {
        let now = egui_store::pass(ctx);
        let stored = egui_store::take::<K, Stamped<K::Value>>(ctx, id);
        let mut value = rules::current_or_default(stored, now);
        let result = f(&mut value);
        Self::set(ctx, id, value);
        result
    }
}

/// Forgets the state egui keeps for every `ScrollArea` (offset, velocity): each
/// one starts again from its origin. For a replacement of the whole project. No
/// caller yet: the shell's migration (#719, package #712) replaces its direct access.
pub fn forget_scroll_areas(ctx: &Ctx) {
    egui_store::forget_scroll_areas(ctx);
}

/// Sets the state egui keeps for the panel `id` (its outer rectangle), stored the
/// way egui stores it, as if the user had resized the panel to it. No caller yet:
/// the shell's migration (#719, package #712) replaces its direct access.
pub fn set_panel_state(ctx: &Ctx, id: Id, state: PanelState) {
    egui_store::set_panel_state(ctx, id, state);
}

#[cfg(test)]
mod tests {
    //! Through a real egui context: the pure rules have their own tests without
    //! one.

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
    /// A generic marker, as a widget generic over its value declares one.
    struct Last<T>(PhantomData<T>);
    impl<T: Clone + Send + Sync + 'static> Key for Last<T> {
        type Value = T;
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
    fn a_slot_take_returns_the_value_and_forgets_it() {
        let ctx = Context::default();
        Slot::<Note>::set(&ctx, id(), "draft".to_owned());
        assert_eq!(Slot::<Note>::take(&ctx, id()).as_deref(), Some("draft"));
        assert_eq!(Slot::<Note>::get(&ctx, id()), None);
        assert_eq!(Slot::<Note>::take(&ctx, id()), None);
    }

    #[test]
    fn remove_all_forgets_one_key_under_every_id_and_nothing_else() {
        let ctx = Context::default();
        let other = Id::new("other");
        Slot::<Left>::set(&ctx, id(), 1);
        Slot::<Left>::set(&ctx, other, 2);
        Slot::<Right>::set(&ctx, id(), 3);
        Mailbox::<Left>::post(&ctx, id(), 4);
        Slot::<Left>::remove_all(&ctx);
        assert_eq!(Slot::<Left>::get(&ctx, id()), None);
        assert_eq!(Slot::<Left>::get(&ctx, other), None);
        assert_eq!(Slot::<Right>::get(&ctx, id()), Some(3));
        assert_eq!(Mailbox::<Left>::peek(&ctx, id(), 0), Some(4));
    }

    #[test]
    fn a_slot_update_inserts_once_then_changes_in_place() {
        let ctx = Context::default();
        let bump = |value: &mut u32| {
            *value += 1;
            *value
        };
        let first = Slot::<Count>::update(&ctx, id(), || 10, bump);
        let second = Slot::<Count>::update(&ctx, id(), || 10, bump);
        assert_eq!((first, second), (11, 12));
        assert_eq!(Slot::<Count>::get(&ctx, id()), Some(12));
    }

    #[test]
    fn the_closures_of_an_update_may_use_the_context() {
        // Run under the memory lock, these closures would dead-lock: the work runs
        // on a thread so the test fails instead of hanging.
        let ctx = Context::default();
        let (done, finished) = std::sync::mpsc::channel();
        let worker = ctx.clone();
        std::thread::spawn(move || {
            let read = Slot::<Count>::update(
                &worker,
                id(),
                || Slot::<Left>::get(&worker, id()).unwrap_or(5),
                |value| {
                    Slot::<Right>::set(&worker, id(), *value);
                    *value
                },
            );
            PassLocal::<Count>::update_or_default(&worker, id(), |value| {
                *value = Slot::<Right>::get(&worker, id()).unwrap_or(0) + 1;
            });
            done.send(read).ok();
        });
        let read = finished.recv_timeout(std::time::Duration::from_secs(20));
        assert_eq!(
            read,
            Ok(5),
            "an update closure that uses the context dead-locked"
        );
        assert_eq!(Slot::<Right>::get(&ctx, id()), Some(5));
        assert_eq!(PassLocal::<Count>::get(&ctx, id()), Some(6));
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
    fn a_generic_marker_is_its_own_entry_for_each_value_type() {
        let ctx = Context::default();
        Slot::<Last<u32>>::set(&ctx, id(), 1);
        Slot::<Last<u64>>::set(&ctx, id(), 2);
        Slot::<Count>::set(&ctx, id(), 3);
        assert_eq!(Slot::<Last<u32>>::get(&ctx, id()), Some(1));
        assert_eq!(Slot::<Last<u64>>::get(&ctx, id()), Some(2));
        assert_eq!(Slot::<Count>::get(&ctx, id()), Some(3));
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
    fn a_mailbox_remove_forgets_the_value() {
        let ctx = Context::default();
        Mailbox::<Count>::post(&ctx, id(), 3);
        Mailbox::<Count>::remove(&ctx, id());
        assert_eq!(Mailbox::<Count>::peek(&ctx, id(), 2), None);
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
        let bump = |value: &mut u32| {
            *value += 1;
            *value
        };
        PassLocal::<Count>::update_or_default(&ctx, id(), bump);
        assert_eq!(PassLocal::<Count>::update_or_default(&ctx, id(), bump), 2);
        next_pass(&ctx);
        assert_eq!(PassLocal::<Count>::update_or_default(&ctx, id(), bump), 1);
    }

    #[test]
    fn forgetting_the_scroll_areas_leaves_every_other_entry() {
        let ctx = Context::default();
        let panel = PanelState {
            outer_rect: egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 200.0)),
        };
        let mut scrolled = egui::scroll_area::State::default();
        scrolled.offset = egui::vec2(0.0, 40.0);
        scrolled.store(&ctx, id());
        set_panel_state(&ctx, id(), panel);
        Slot::<Count>::set(&ctx, id(), 1);
        forget_scroll_areas(&ctx);
        assert!(egui::scroll_area::State::load(&ctx, id()).is_none());
        assert!(PanelState::load(&ctx, id()).is_some());
        assert_eq!(Slot::<Count>::get(&ctx, id()), Some(1));
    }

    #[test]
    fn egui_reads_back_the_panel_state_that_was_set() {
        let ctx = Context::default();
        let size = egui::vec2(370.0, 800.0);
        let state = PanelState {
            outer_rect: egui::Rect::from_min_size(egui::Pos2::ZERO, size),
        };
        set_panel_state(&ctx, Id::new("panel"), state);
        assert_eq!(
            PanelState::load(&ctx, Id::new("panel")).map(|state| state.size()),
            Some(size)
        );
    }
}
