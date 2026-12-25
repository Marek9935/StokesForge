//! Debug-only counters of what the mailboxes lose unread, per thread so parallel
//! tests do not see each other. Read by this crate's tests only; nothing panics
//! in the application, and a release build counts nothing. No UI library
//! involved.

/// A value was posted over one nobody had read.
pub(crate) fn overwritten_unread() {
    #[cfg(debug_assertions)]
    debug::bump(|counters| counters.overwritten_unread += 1);
}

/// A value expired, and was removed, without anybody having read it.
pub(crate) fn expired_unread() {
    #[cfg(debug_assertions)]
    debug::bump(|counters| counters.expired_unread += 1);
}

#[cfg(all(test, debug_assertions))]
pub(crate) use debug::{read, reset, DebugCounters};

#[cfg(debug_assertions)]
mod debug {
    use std::cell::Cell;

    /// What the mailboxes of this thread lost without anybody reading it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(crate) struct DebugCounters {
        pub(crate) overwritten_unread: u32,
        pub(crate) expired_unread: u32,
    }

    thread_local! {
        static COUNTERS: Cell<DebugCounters> = const {
            Cell::new(DebugCounters { overwritten_unread: 0, expired_unread: 0 })
        };
    }

    pub(super) fn bump(change: impl FnOnce(&mut DebugCounters)) {
        COUNTERS.with(|cell| {
            let mut counters = cell.get();
            change(&mut counters);
            cell.set(counters);
        });
    }

    /// The counters of this thread.
    #[cfg(test)]
    pub(crate) fn read() -> DebugCounters {
        COUNTERS.with(Cell::get)
    }

    /// Zeroes the counters of this thread.
    #[cfg(test)]
    pub(crate) fn reset() {
        COUNTERS.with(|cell| cell.set(DebugCounters::default()));
    }
}
