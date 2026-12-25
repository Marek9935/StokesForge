//! The rules of the mailboxes and of the pass-local values, as pure functions
//! over the stored entry (`&mut Option<…>`) and pass numbers: no UI library
//! involved, tested without a context. `lib.rs` runs them inside one write
//! access to the memory (`egui_store::edit`).

use crate::counters;

/// A mailbox entry: the value, the viewport and the pass of that viewport that
/// posted it, whether anybody read it. `W` is the viewport's identifier.
#[derive(Clone)]
pub(crate) struct Posted<V, W> {
    value: V,
    viewport: W,
    pass: u64,
    read: bool,
}

impl<V, W: Copy> Posted<V, W> {
    /// The viewport whose pass counter this entry ages by.
    pub(crate) fn viewport(&self) -> W {
        self.viewport
    }
}

/// A value posted at pass `posted` is still readable at pass `now` when at most
/// `within` passes went by (`<=`: read in the very pass it was posted, or
/// `within` passes later, it is live). A stamp from the future is live.
pub(crate) fn is_live(now: u64, posted: u64, within: u64) -> bool {
    now.saturating_sub(posted) <= within
}

/// Posts `value` from `viewport` at its pass `now` over whatever the entry held.
/// An earlier value that nobody read is counted as lost (debug builds).
pub(crate) fn post<V, W>(entry: &mut Option<Posted<V, W>>, value: V, viewport: W, now: u64) {
    if entry.as_ref().is_some_and(|old| !old.read) {
        counters::overwritten_unread();
    }
    *entry = Some(Posted {
        value,
        viewport,
        pass: now,
        read: false,
    });
}

/// The posted value if it is live within `within` passes, `now` being the current
/// pass counter of the viewport that posted it; marked read and kept; an expired
/// one is removed (and counted when nobody read it).
pub(crate) fn peek<V: Clone, W>(
    entry: &mut Option<Posted<V, W>>,
    now: u64,
    within: u64,
) -> Option<V> {
    let posted = entry.as_mut()?;
    if is_live(now, posted.pass, within) {
        posted.read = true;
        Some(posted.value.clone())
    } else {
        expire(entry);
        None
    }
}

/// Like [`peek`], and the entry is gone afterwards, live or not.
pub(crate) fn take<V, W>(entry: &mut Option<Posted<V, W>>, now: u64, within: u64) -> Option<V> {
    let posted = entry.take()?;
    if is_live(now, posted.pass, within) {
        Some(posted.value)
    } else {
        *entry = Some(posted);
        expire(entry);
        None
    }
}

fn expire<V, W>(entry: &mut Option<Posted<V, W>>) {
    if entry.take().is_some_and(|posted| !posted.read) {
        counters::expired_unread();
    }
}

/// A pass-local entry: the value, the viewport and the pass that stamped it.
#[derive(Clone)]
pub(crate) struct Stamped<V, W> {
    value: V,
    viewport: W,
    pass: u64,
}

impl<V, W: PartialEq> Stamped<V, W> {
    /// `value`, valid in pass `now` of `viewport` only.
    pub(crate) fn new(value: V, viewport: W, now: u64) -> Self {
        Self {
            value,
            viewport,
            pass: now,
        }
    }

    /// The value if it was stamped by this `viewport` in its pass `now`: two
    /// viewports at the same pass number do not share it.
    pub(crate) fn current(self, viewport: &W, now: u64) -> Option<V> {
        (self.pass == now && self.viewport == *viewport).then_some(self.value)
    }
}

/// The value of pass `now` of `viewport`: the stored one when it is from that
/// pass of that viewport, otherwise the default (an older value is dropped).
pub(crate) fn current_or_default<V: Default, W: PartialEq>(
    entry: Option<Stamped<V, W>>,
    viewport: &W,
    now: u64,
) -> V {
    entry
        .and_then(|stamped| stamped.current(viewport, now))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(debug_assertions)]
    use crate::counters::{read, reset, DebugCounters};

    fn posted(value: u32, pass: u64) -> Option<Posted<u32, u8>> {
        let mut entry = None;
        post(&mut entry, value, 0_u8, pass);
        entry
    }

    #[test]
    fn a_value_is_live_up_to_and_including_the_last_allowed_pass() {
        assert!(is_live(5, 5, 0));
        assert!(is_live(7, 5, 2));
        assert!(!is_live(8, 5, 2));
        assert!(!is_live(6, 5, 0));
    }

    #[test]
    fn a_stamp_from_the_future_is_live_not_an_underflow() {
        assert!(is_live(3, 9, 0));
    }

    #[test]
    fn peek_keeps_a_live_value_and_removes_an_expired_one() {
        let mut entry = posted(8, 10);
        assert_eq!(peek(&mut entry, 12, 2), Some(8));
        assert_eq!(peek(&mut entry, 12, 2), Some(8));
        assert_eq!(peek(&mut entry, 13, 2), None);
        assert!(entry.is_none());
        // Gone for good: a wider window finds nothing either.
        assert_eq!(peek(&mut entry, 13, 100), None);
    }

    #[test]
    fn take_consumes_a_live_value_and_clears_an_expired_one() {
        let mut entry = posted(3, 10);
        assert_eq!(take(&mut entry, 11, 2), Some(3));
        assert!(entry.is_none());
        let mut entry = posted(3, 10);
        assert_eq!(take(&mut entry, 13, 2), None);
        assert!(entry.is_none());
    }

    #[test]
    fn a_new_post_replaces_the_value_and_restarts_the_clock() {
        let mut entry = posted(1, 10);
        post(&mut entry, 2, 0_u8, 12);
        assert_eq!(peek(&mut entry, 14, 2), Some(2));
    }

    #[cfg(debug_assertions)]
    #[test]
    fn what_is_lost_unread_is_counted() {
        reset();
        let mut entry = posted(1, 10);
        post(&mut entry, 2, 0_u8, 10);
        assert_eq!(
            read(),
            DebugCounters {
                overwritten_unread: 1,
                expired_unread: 0
            }
        );
        assert_eq!(peek(&mut entry, 13, 2), None);
        let mut other = posted(5, 10);
        assert_eq!(take(&mut other, 13, 2), None);
        assert_eq!(
            read(),
            DebugCounters {
                overwritten_unread: 1,
                expired_unread: 2
            }
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_value_that_was_read_is_not_counted_when_it_goes() {
        reset();
        let mut entry = posted(1, 10);
        assert_eq!(peek(&mut entry, 10, 2), Some(1));
        post(&mut entry, 2, 0_u8, 10);
        assert_eq!(take(&mut entry, 10, 2), Some(2));
        post(&mut entry, 3, 0_u8, 10);
        assert_eq!(peek(&mut entry, 10, 2), Some(3));
        assert_eq!(peek(&mut entry, 13, 2), None);
        assert_eq!(read(), DebugCounters::default());
    }

    #[test]
    fn a_stamped_value_is_current_only_in_its_pass_and_viewport() {
        assert_eq!(Stamped::new(6, 1_u8, 4).current(&1, 4), Some(6));
        assert_eq!(Stamped::new(6, 1_u8, 4).current(&1, 5), None);
        assert_eq!(Stamped::new(6, 1_u8, 4).current(&1, 3), None);
        // Same pass number, another viewport: not shared.
        assert_eq!(Stamped::new(6, 1_u8, 4).current(&2, 4), None);
    }

    #[test]
    fn a_posted_entry_remembers_its_viewport() {
        let mut entry = None;
        post(&mut entry, 1_u32, 7_u8, 3);
        assert_eq!(entry.as_ref().map(Posted::viewport), Some(7));
    }

    #[test]
    fn the_value_of_a_pass_starts_from_the_default() {
        assert_eq!(
            current_or_default(Some(Stamped::new(6_u32, 1_u8, 4)), &1, 4),
            6
        );
        assert_eq!(
            current_or_default(Some(Stamped::new(6_u32, 1_u8, 4)), &1, 5),
            0
        );
        assert_eq!(current_or_default::<u32, u8>(None, &1, 5), 0);
    }
}
