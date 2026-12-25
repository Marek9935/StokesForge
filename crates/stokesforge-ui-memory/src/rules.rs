//! The expiry rules of the mailboxes and of the pass-local values, as pure
//! functions over pass numbers: no UI library involved.

/// A value posted at pass `posted` is still readable at pass `now` when at most
/// `within` passes went by (`<=`: a value read in the very pass it was posted, or
/// `within` passes later, is live).
pub fn is_live(now: u64, posted: u64, within: u64) -> bool {
    now.saturating_sub(posted) <= within
}

/// A pass-local value stamped at pass `stamped` is valid only in that same pass.
pub fn is_current(now: u64, stamped: u64) -> bool {
    now == stamped
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_pass_local_value_is_current_only_in_its_pass() {
        assert!(is_current(4, 4));
        assert!(!is_current(5, 4));
        assert!(!is_current(3, 4));
    }
}
