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
//! Temporary storage only: nothing of a key reaches disk. The stamp of a
//! [`Mailbox`] or a [`PassLocal`] holds the posting viewport and its pass counter
//! (`cumulative_pass_nr`), and an entry ages by the counter of the viewport that
//! posted it: a read from another viewport does not compare two unrelated
//! counters. A `PassLocal` is current only for the viewport and the pass that
//! stamped it. Within one viewport nothing changed from the direct code this
//! crate replaces (the font return focus, #554, reads from the viewport that
//! posted). Put the viewport in the `Id` only for a [`Slot`] that must be per
//! viewport.
//!
//! Item with no caller yet, kept on purpose and tied to the issue that uses it:
//! [`Mailbox::take`] (the deferred end of the in-place edit, #708). It carries
//! the same note in its own doc.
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
//! # Drag and drop
//!
//! egui holds **one** drag payload per context, of any type (#728). [`DragPayload`] is
//! the typed door to it: `DragPayload::<P>` names the payload type at every call, so the
//! guards can read which payload crosses crates. Unlike a [`Key`], a payload type
//! may be public: a drag from the grid to a graph window crosses crates by
//! nature, and `PANEL_DRAG_PAYLOADS` lists those. egui empties the place itself on
//! Escape and at the end of the pass of the release.
//!
//! # Where egui is named
//!
//! The implementation is confined to `egui_store.rs`: the reads and writes of the
//! `IdTypeMap`, the pass counters, the viewport identifier and the drag payload. The public API
//! takes egui's own `Context`, `Id`, `Response` and `PanelState` (the signatures name the real
//! types, so rustdoc and the IDE show what to pass). The rules of the mailboxes
//! and pass-local values (`rules.rs`, pure functions tested without a context),
//! and the `Key` trait name nothing of egui. Porting to another UI
//! library means replacing `egui_store.rs` and the egui types at the call sites.
//!
//! # Limits knowingly accepted
//!
//! - Wiping or listing `Memory::data` as a whole (`m.data = …`, `temp_keys`,
//!   `count`) is not fenced by clippy: only the access methods are.
//! - The privacy of a key is checked by text (`no_memory_key_type_is_bare_pub`): a
//!   key made public through a re-export of `Key` or a macro escapes it, and
//!   `private_interfaces` is a warning by default, an error only in the clippy
//!   `-D warnings` gate.
//! - Two exception mechanisms coexist: the named functions of this crate for
//!   egui's own types ([`forget_scroll_areas`], [`set_panel_state`]) and the
//!   listed item-level allows (`ITEM_MEMORY_ALLOWS` in `stokesforge-arch-guard`)
//!   for leftovers; after #719 only the named functions should remain.

#![allow(clippy::disallowed_methods)] // #702: this crate is the door itself

mod egui_store;
mod rules;

use std::marker::PhantomData;
use std::sync::Arc;

use egui::containers::panel::PanelState;
use egui::{Context as Ctx, Id, Response};
use egui_store::Viewport;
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
    /// pass-local value of the key are left).
    pub fn remove_all(ctx: &Ctx) {
        egui_store::remove_all::<K, K::Value>(ctx);
    }

    /// Runs `f` on the value under `id`, starting from `init()` when there is
    /// none, and stores the result. Both closures may use the context.
    ///
    /// Limit: the entry is out of memory while the closures run, so a `get` of the
    /// same key and `Id` inside them sees `None`, and a nested `update` or `set`
    /// of that key and `Id` is overwritten by this write-back (a `debug_assert!`
    /// catches it in debug builds). Other keys and other `Id`s are unaffected.
    pub fn update<R>(
        ctx: &Ctx,
        id: Id,
        init: impl FnOnce() -> K::Value,
        f: impl FnOnce(&mut K::Value) -> R,
    ) -> R {
        let mut value = Self::take(ctx, id).unwrap_or_else(init);
        let result = f(&mut value);
        debug_assert!(
            Self::get(ctx, id).is_none(),
            "a nested write of the same key under the same Id would be lost by this write-back"
        );
        Self::set(ctx, id, value);
        result
    }
}

/// A value stamped with the viewport and the pass that posted it, readable while
/// at most `within` passes of that viewport went by (`now - posted <= within`,
/// `within` given by the reader, `now` the posting viewport's counter); an
/// expired value is removed when it is looked at.
pub struct Mailbox<K: Key>(PhantomData<fn() -> K>);

impl<K: Key> Mailbox<K> {
    /// Posts `value` under `id`, stamped with the current pass; replaces a
    /// previous one.
    pub fn post(ctx: &Ctx, id: Id, value: K::Value) {
        let (viewport, now) = egui_store::clock(ctx);
        egui_store::edit::<K, Posted<K::Value, Viewport>, ()>(ctx, id, |entry| {
            rules::post(entry, value, viewport, now);
        });
    }

    /// A clone of the value posted under `id` at most `within` passes ago, kept
    /// for the next look. An expired value is removed.
    pub fn peek(ctx: &Ctx, id: Id, within: u64) -> Option<K::Value> {
        let now = Self::poster_pass(ctx, id);
        egui_store::edit::<K, Posted<K::Value, Viewport>, _>(ctx, id, |entry| {
            rules::peek(entry, now, within)
        })
    }

    /// Like [`Mailbox::peek`], and consumes the value: expired or not, it is gone
    /// afterwards. No caller yet: the deferred end of the in-place edit (#708)
    /// replaces `defer_end`/`take_deferred` with it.
    pub fn take(ctx: &Ctx, id: Id, within: u64) -> Option<K::Value> {
        let now = Self::poster_pass(ctx, id);
        egui_store::edit::<K, Posted<K::Value, Viewport>, _>(ctx, id, |entry| {
            rules::take(entry, now, within)
        })
    }

    /// Forgets the value posted under `id`, read or not.
    pub fn remove(ctx: &Ctx, id: Id) {
        egui_store::remove::<K, Posted<K::Value, Viewport>>(ctx, id);
    }

    /// The current pass counter of the viewport that posted the value under `id`
    /// (the current viewport's when there is none). Read before the write access:
    /// the counter cannot be asked under the memory lock.
    fn poster_pass(ctx: &Ctx, id: Id) -> u64 {
        match egui_store::get::<K, Posted<K::Value, Viewport>>(ctx, id) {
            Some(posted) => egui_store::pass_of(ctx, posted.viewport()),
            None => egui_store::clock(ctx).1,
        }
    }
}

/// A value valid only in the pass of the viewport that stamped it: the next pass,
/// and another viewport at the same pass number, find nothing.
pub struct PassLocal<K: Key>(PhantomData<fn() -> K>);

impl<K: Key> PassLocal<K> {
    /// A clone of the value set in this pass under `id`.
    pub fn get(ctx: &Ctx, id: Id) -> Option<K::Value> {
        let (viewport, now) = egui_store::clock(ctx);
        egui_store::get::<K, Stamped<K::Value, Viewport>>(ctx, id)
            .and_then(|stamped| stamped.current(&viewport, now))
    }

    /// Sets the value of this pass under `id`.
    pub fn set(ctx: &Ctx, id: Id, value: K::Value) {
        let (viewport, now) = egui_store::clock(ctx);
        egui_store::put::<K, Stamped<K::Value, Viewport>>(
            ctx,
            id,
            Stamped::new(value, viewport, now),
        );
    }

    /// Runs `f` on the value of this pass under `id`, starting from the default
    /// when the stored one is from another pass or missing. `f` may use the
    /// context.
    ///
    /// Limit: the entry is out of memory while `f` runs, so a `get` of the same
    /// key and `Id` inside it sees `None` and a nested write of it is overwritten
    /// by this write-back (a `debug_assert!` catches it in debug builds).
    pub fn update_or_default<R>(ctx: &Ctx, id: Id, f: impl FnOnce(&mut K::Value) -> R) -> R
    where
        K::Value: Default,
    {
        let (viewport, now) = egui_store::clock(ctx);
        let stored = egui_store::take::<K, Stamped<K::Value, Viewport>>(ctx, id);
        let mut value = rules::current_or_default(stored, &viewport, now);
        let result = f(&mut value);
        debug_assert!(
            egui_store::get::<K, Stamped<K::Value, Viewport>>(ctx, id).is_none(),
            "a nested write of the same key under the same Id would be lost by this write-back"
        );
        Self::set(ctx, id, value);
        result
    }
}

/// The drag in progress when it carries a `P`; a drag of another payload type is
/// invisible to it and untouched by it. Always written with its type
/// (`DragPayload::<P>::…`): the payload guard reads it there.
pub struct DragPayload<P>(PhantomData<fn() -> P>);

impl<P: Send + Sync + 'static> DragPayload<P> {
    /// Starts carrying `payload`, in place of whatever was dragged.
    pub fn begin(ctx: &Ctx, payload: P) {
        egui_store::set_drag(ctx, payload);
    }

    /// Makes `handle` a drag handle: `payload` is carried from the pass its drag
    /// starts. Also sets the Grab cursor while `handle` is hovered, unless it
    /// senses clicks too.
    pub fn begin_from(handle: &Response, payload: P) {
        egui_store::set_drag_from(handle, payload);
    }

    /// The payload, during the drag and on the pass of the release.
    pub fn get(ctx: &Ctx) -> Option<Arc<P>> {
        egui_store::drag(ctx)
    }

    /// Is a `P` being dragged (or released in this pass)?
    pub fn is_active(ctx: &Ctx) -> bool {
        Self::get(ctx).is_some()
    }

    /// Is a `P` being dragged over `target`?
    pub fn is_over(target: &Response) -> bool {
        egui_store::drag_over::<P>(target).is_some()
    }

    /// The payload, and the end of the drag. A payload of another type stays
    /// (egui's own `take_payload` would drop it).
    pub fn take(ctx: &Ctx) -> Option<Arc<P>> {
        let payload = Self::get(ctx)?;
        egui_store::clear_drag(ctx);
        Some(payload)
    }

    /// Ends the drag if it carries a `P`.
    pub fn cancel(ctx: &Ctx) {
        Self::take(ctx);
    }
}

/// Forgets the state egui keeps for every `ScrollArea` (offset, velocity): each
/// one starts again from its origin. For a replacement of the whole project (the
/// shell, #719).
pub fn forget_scroll_areas(ctx: &Ctx) {
    egui_store::forget_scroll_areas(ctx);
}

/// Sets the state egui keeps for the panel `id` (its outer rectangle), stored the
/// way egui stores it, as if the user had resized the panel to it (used by the shell's panel
/// tests, #719).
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

    /// Runs one pass of the viewport `name` (`"root"` for the root one); `inside`
    /// runs during it, with that viewport as the current one. Both viewports are
    /// listed in every pass, as egui forgets the ones a pass does not list.
    fn pass_of_viewport(ctx: &Context, name: &str, inside: impl FnOnce()) {
        let root = egui::ViewportId::ROOT;
        let second = egui::ViewportId(Id::new("second"));
        let current = if name == "root" { root } else { second };
        let input = egui::RawInput {
            viewport_id: current,
            viewports: [root, second]
                .into_iter()
                .map(|viewport| (viewport, egui::ViewportInfo::default()))
                .collect(),
            ..Default::default()
        };
        let mut inside = Some(inside);
        ctx.run_ui(input, |_| {
            if let Some(inside) = inside.take() {
                inside();
            }
        })
        .textures_delta
        .clear();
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

    #[test]
    fn a_mailbox_value_from_another_viewport_ages_by_its_poster_counter() {
        let ctx = Context::default();
        let other = Context::clone(&ctx);
        pass_of_viewport(&ctx, "second", || Mailbox::<Count>::post(&other, id(), 5));
        // The root viewport goes on for many passes: the poster's counter did not move.
        for _ in 0..5 {
            pass_of_viewport(&ctx, "root", || {});
        }
        assert_eq!(Mailbox::<Count>::peek(&ctx, id(), 2), Some(5));
        // The poster's own passes age it: three later, within 2, it is expired.
        for _ in 0..3 {
            pass_of_viewport(&ctx, "second", || {});
        }
        assert_eq!(Mailbox::<Count>::peek(&ctx, id(), 2), None);
    }

    #[test]
    fn a_pass_local_is_not_shared_between_viewports_at_the_same_pass_number() {
        let ctx = Context::default();
        let other = Context::clone(&ctx);
        let stamped_at = std::cell::Cell::new(u64::MAX);
        pass_of_viewport(&ctx, "second", || {
            PassLocal::<Count>::set(&other, id(), 4);
            stamped_at.set(other.cumulative_pass_nr());
        });
        // The root viewport is at the very pass number the value was stamped at.
        assert_eq!(ctx.cumulative_pass_nr(), stamped_at.get());
        assert_eq!(PassLocal::<Count>::get(&ctx, id()), None);
        // Inside its own pass the viewport that stamped it still finds it.
        let inside = std::cell::Cell::new(None);
        pass_of_viewport(&ctx, "second", || {
            PassLocal::<Count>::set(&other, id(), 4);
            inside.set(PassLocal::<Count>::get(&other, id()));
        });
        assert_eq!(inside.get(), Some(4));
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "nested write")]
    fn a_nested_write_of_the_same_slot_in_an_update_is_caught() {
        let ctx = Context::default();
        Slot::<Count>::update(&ctx, id(), || 0, |_| Slot::<Count>::set(&ctx, id(), 9));
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "nested write")]
    fn a_nested_write_of_the_same_pass_local_in_an_update_is_caught() {
        let ctx = Context::default();
        PassLocal::<Count>::update_or_default(&ctx, id(), |_| {
            PassLocal::<Count>::set(&ctx, id(), 9);
        });
    }

    #[test]
    fn a_get_inside_an_update_of_the_same_slot_sees_nothing() {
        let ctx = Context::default();
        Slot::<Count>::set(&ctx, id(), 3);
        let seen = Slot::<Count>::update(&ctx, id(), || 0, |_| Slot::<Count>::get(&ctx, id()));
        assert_eq!(seen, None);
        assert_eq!(Slot::<Count>::get(&ctx, id()), Some(3));
    }

    struct Rows(u32);
    struct Columns(u32);

    #[test]
    fn a_drag_is_seen_only_under_its_own_type() {
        let ctx = Context::default();
        assert!(!DragPayload::<Rows>::is_active(&ctx));
        DragPayload::<Rows>::begin(&ctx, Rows(3));
        assert_eq!(DragPayload::<Rows>::get(&ctx).map(|rows| rows.0), Some(3));
        assert!(!DragPayload::<Columns>::is_active(&ctx));
        // One place: a second drag replaces the first.
        DragPayload::<Columns>::begin(&ctx, Columns(4));
        assert!(!DragPayload::<Rows>::is_active(&ctx));
        assert_eq!(
            DragPayload::<Columns>::get(&ctx).map(|columns| columns.0),
            Some(4)
        );
    }

    /// Witness: `take` written with egui's `take_payload`, which empties the place
    /// before it looks at the type.
    #[test]
    fn taking_or_cancelling_another_type_leaves_the_drag() {
        let ctx = Context::default();
        DragPayload::<Rows>::begin(&ctx, Rows(3));
        assert!(DragPayload::<Columns>::take(&ctx).is_none());
        DragPayload::<Columns>::cancel(&ctx);
        assert_eq!(DragPayload::<Rows>::take(&ctx).map(|rows| rows.0), Some(3));
        assert!(!DragPayload::<Rows>::is_active(&ctx));
        DragPayload::<Rows>::begin(&ctx, Rows(5));
        DragPayload::<Rows>::cancel(&ctx);
        assert!(!DragPayload::<Rows>::is_active(&ctx));
    }
}
