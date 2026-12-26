//! The click rule of a multi-selection list, shared by the Project Manager and
//! the Object Manager (#705).
//!
//! Pure: the interface hands over the gesture (right click, Shift, Ctrl/Cmd)
//! and the order of the rows, the rule says what the selection becomes.
//!
//! - **right click**: keeps the selection if the row is in it, replaces it by
//!   the row otherwise (anchor and lead untouched);
//! - **Shift**: the range between the anchor and the row, in row order,
//!   replaces the selection (with Ctrl/Cmd it is added to it); the lead is the
//!   row, the anchor stays;
//! - **Ctrl/Cmd**: toggles the row; the anchor is the row, no lead;
//! - **plain click**: the row alone; the anchor is the row, no lead.

use std::collections::HashSet;
use std::hash::Hash;

/// What a selection list remembers besides the selected rows.
#[derive(Debug, Clone)]
pub struct ClickState<T> {
    pub selection: HashSet<T>,
    /// The row a Shift range starts from: the last one clicked without Shift.
    pub anchor: Option<T>,
    /// The row the last Shift range reached.
    pub lead: Option<T>,
    /// The selected rows in the order they were added, the last one last (#705):
    /// when Ctrl takes the lead out of the selection, the row added last
    /// before it takes over. Kept by [`apply`]; a list that rebuilds its
    /// selection by hand keeps it in step ([`ClickState::reset_to`],
    /// [`ClickState::remap`]).
    pub added: Vec<T>,
}

impl<T: Eq + Hash> PartialEq for ClickState<T> {
    fn eq(&self, other: &Self) -> bool {
        self.selection == other.selection && self.anchor == other.anchor && self.lead == other.lead
    }
}

impl<T> Default for ClickState<T> {
    fn default() -> Self {
        Self {
            selection: HashSet::new(),
            anchor: None,
            lead: None,
            added: Vec::new(),
        }
    }
}

impl<T: Copy + Eq + Hash> ClickState<T> {
    /// The selection is `row` alone, which is also the anchor.
    pub fn reset_to(&mut self, row: T) {
        self.selection.clear();
        self.selection.insert(row);
        self.anchor = Some(row);
        self.added = vec![row];
    }

    /// The row that leads once `gone` is out: the one added last before it.
    pub fn last_added(&self) -> Option<T> {
        self.added
            .iter()
            .rev()
            .find(|row| self.selection.contains(row))
            .copied()
    }

    /// Renames every row through `map` (the rows moved: `None` drops one), the
    /// selection, the anchor and the order of addition together.
    pub fn remap(&mut self, map: impl Fn(T) -> Option<T>) {
        self.selection = self.selection.iter().filter_map(|row| map(*row)).collect();
        self.anchor = self.anchor.and_then(&map);
        self.lead = self.lead.and_then(&map);
        self.added = self.added.iter().filter_map(|row| map(*row)).collect();
    }
}

/// The modifiers and the button of a click on a row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Click {
    pub secondary: bool,
    pub shift: bool,
    pub command: bool,
}

/// Applies a click on `entry` to `state`. `order` is the rows in reading order
/// (the whole list, also past the target).
pub fn apply<T: Copy + Eq + Hash>(state: &mut ClickState<T>, order: &[T], entry: T, click: Click) {
    if click.secondary {
        if !state.selection.contains(&entry) {
            state.selection.clear();
            state.selection.insert(entry);
            state.added = vec![entry];
        }
    } else if click.shift {
        let anchor = state.anchor.unwrap_or(entry);
        if let (Some(a), Some(b)) = (
            order.iter().position(|t| *t == anchor),
            order.iter().position(|t| *t == entry),
        ) {
            if !click.command {
                state.selection.clear();
                state.added.clear();
            }
            for row in order[a.min(b)..=a.max(b)].iter().copied() {
                if state.selection.insert(row) && row != entry {
                    state.added.push(row);
                }
            }
            state.added.retain(|row| *row != entry);
            state.added.push(entry);
            state.lead = Some(entry);
        }
    } else if click.command {
        if state.selection.remove(&entry) {
            state.added.retain(|row| *row != entry);
        } else {
            state.selection.insert(entry);
            state.added.retain(|row| *row != entry);
            state.added.push(entry);
        }
        state.anchor = Some(entry);
        state.lead = None;
    } else {
        state.reset_to(entry);
        state.lead = None;
    }
}

/// The rows a grab takes along (#705): `selection` (in list order) when it
/// holds several rows and `grabbed` is one of them, `grabbed` alone
/// otherwise. A block of one means the grab is on an unselected row: the row
/// goes alone and the caller makes it the selection.
pub fn grab_block<T: Copy + PartialEq>(selection: &[T], grabbed: T) -> Vec<T> {
    if selection.len() > 1 && selection.contains(&grabbed) {
        selection.to_vec()
    } else {
        vec![grabbed]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDER: [u8; 5] = [1, 2, 3, 4, 5];

    fn state(selected: &[u8], anchor: Option<u8>) -> ClickState<u8> {
        ClickState {
            selection: selected.iter().copied().collect(),
            anchor,
            lead: None,
            added: Vec::new(),
        }
    }

    fn set(items: &[u8]) -> HashSet<u8> {
        items.iter().copied().collect()
    }

    // Witness: the toggle branch replaced by the plain one: the second
    // assertion (Ctrl on a selected row removes it) fails.
    #[test]
    fn ctrl_toggles_and_moves_the_anchor() {
        let mut s = ClickState::default();
        let ctrl = Click {
            command: true,
            ..Click::default()
        };
        apply(&mut s, &ORDER, 2, ctrl);
        apply(&mut s, &ORDER, 4, ctrl);
        assert_eq!(s.selection, set(&[2, 4]));
        assert_eq!(s.anchor, Some(4));
        apply(&mut s, &ORDER, 2, ctrl);
        assert_eq!(s.selection, set(&[4]));
    }

    // Witness: `selection.clear()` removed from the Shift branch: the old row
    // 5 stays selected.
    #[test]
    fn shift_takes_the_range_from_the_anchor_in_either_direction() {
        let mut s = state(&[5], Some(2));
        let shift = Click {
            shift: true,
            ..Click::default()
        };
        apply(&mut s, &ORDER, 4, shift);
        assert_eq!(s.selection, set(&[2, 3, 4]));
        assert_eq!((s.anchor, s.lead), (Some(2), Some(4)));
        apply(&mut s, &ORDER, 1, shift);
        assert_eq!(s.selection, set(&[1, 2]));
    }

    // Witness: `command` ignored under Shift: the old row 5 is lost.
    #[test]
    fn ctrl_shift_adds_the_range() {
        let mut s = state(&[5], Some(1));
        apply(
            &mut s,
            &ORDER,
            2,
            Click {
                shift: true,
                command: true,
                ..Click::default()
            },
        );
        assert_eq!(s.selection, set(&[1, 2, 5]));
    }

    // Witness: the `selection.contains` test removed: a right click inside the
    // set collapses it to one row.
    #[test]
    fn a_right_click_keeps_a_set_it_is_inside_and_replaces_it_otherwise() {
        let mut s = state(&[1, 2], Some(1));
        let right = Click {
            secondary: true,
            ..Click::default()
        };
        apply(&mut s, &ORDER, 2, right);
        assert_eq!(s.selection, set(&[1, 2]));
        apply(&mut s, &ORDER, 4, right);
        assert_eq!(s.selection, set(&[4]));
        assert_eq!(s.anchor, Some(1), "a right click leaves the anchor");
    }

    // Witness: the plain branch not clearing: the old rows stay.
    #[test]
    fn a_plain_click_selects_the_row_alone() {
        let mut s = state(&[1, 2, 3], None);
        apply(&mut s, &ORDER, 5, Click::default());
        assert_eq!(s.selection, set(&[5]));
        assert_eq!(s.anchor, Some(5));
    }

    // Witness: the anchor lookup panicking or ranging over a missing row.
    #[test]
    fn shift_without_a_known_anchor_does_nothing_to_the_selection() {
        let mut s = state(&[1], Some(9));
        apply(
            &mut s,
            &ORDER,
            3,
            Click {
                shift: true,
                ..Click::default()
            },
        );
        assert_eq!(s.selection, set(&[1]));
    }

    // Witness: the `contains` test removed: a grab on an unselected row takes
    // the selection along.
    #[test]
    fn a_grab_takes_the_selection_only_from_a_selected_row() {
        assert_eq!(grab_block(&[1, 2, 4], 2), vec![1, 2, 4]);
        assert_eq!(grab_block(&[1, 2, 4], 3), vec![3]);
        // One selected row is not a block: the grab selects it.
        assert_eq!(grab_block(&[2], 2), vec![2]);
        assert_eq!(grab_block(&[], 2), vec![2]);
    }
}
