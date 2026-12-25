//! Debug-only counters of mailbox misuse, per thread so parallel tests do not see
//! each other. Nothing panics in the application. No UI library involved.

use std::cell::Cell;

/// What the mailboxes of this thread lost without anyone reading it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DebugCounters {
    /// Posted over a value nobody had read.
    pub overwritten_unread: u32,
    /// Expired, and removed, without anybody having read it.
    pub expired_unread: u32,
}

thread_local! {
    static COUNTERS: Cell<DebugCounters> = const { Cell::new(DebugCounters {
        overwritten_unread: 0,
        expired_unread: 0,
    }) };
}

pub(crate) fn bump(f: impl FnOnce(&mut DebugCounters)) {
    COUNTERS.with(|cell| {
        let mut value = cell.get();
        f(&mut value);
        cell.set(value);
    });
}

pub(crate) fn read() -> DebugCounters {
    COUNTERS.with(Cell::get)
}

pub(crate) fn reset() {
    COUNTERS.with(|cell| cell.set(DebugCounters::default()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bump_reads_and_reset() {
        reset();
        bump(|c| c.overwritten_unread += 2);
        bump(|c| c.expired_unread += 1);
        assert_eq!(
            read(),
            DebugCounters {
                overwritten_unread: 2,
                expired_unread: 1
            }
        );
        reset();
        assert_eq!(read(), DebugCounters::default());
    }
}
