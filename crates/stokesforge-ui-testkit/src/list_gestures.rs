//! The gesture table of the multi-selection lists (#705): one table, run on
//! every surface that lists curves and series groups, so that a change made on
//! one side fails on the other.
//!
//! Two surfaces show the same rows and answer the same gestures: the Object
//! Manager (`stokesforge-app`) acts on the model through actions, the Series
//! list of Graph Properties (`stokesforge-graph-properties`) acts on its
//! draft. They share their pure rules (`click_select`, `object_drag`) but not
//! their code; this table is what keeps them level. A gesture added here runs
//! on both lists, for curves and for groups.
//!
//! The rows are numbered `0..ROWS` in the order they are first listed, and a
//! row keeps its number wherever it moves: a selection or an order is told in
//! those numbers, never in ranks. The crate depends on neither surface: each
//! one implements [`ListSurface`] in its own tests and calls [`run_table`].

/// What the rows of the list are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Single curves.
    Curve,
    /// Series groups (their headers; each holds two curves).
    Group,
}

/// A gesture of the table, on the rows by their number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    /// A click on a row with the given modifiers (Ctrl means Ctrl or Cmd).
    Click { row: usize, shift: bool, ctrl: bool },
    /// The row grabbed and dropped on the upper half of the row `onto`.
    Drag { row: usize, onto: usize },
    /// Move Up of what is selected (a block moves one step together).
    MoveUp,
    /// Move Down of what is selected.
    MoveDown,
}

/// One line of the table: the gestures from a fresh list, then what must hold.
#[derive(Debug, Clone, Copy)]
pub struct Case {
    pub name: &'static str,
    pub gestures: &'static [Gesture],
    /// The selected rows, by number, in increasing order.
    pub selection: &'static [usize],
    /// The rows in list order, by number (`order[rank] = row`).
    pub order: &'static [usize],
}

/// Number of rows of a list in the table.
pub const ROWS: usize = 5;

const fn click(row: usize) -> Gesture {
    Gesture::Click {
        row,
        shift: false,
        ctrl: false,
    }
}

const fn ctrl(row: usize) -> Gesture {
    Gesture::Click {
        row,
        shift: false,
        ctrl: true,
    }
}

const fn shift(row: usize) -> Gesture {
    Gesture::Click {
        row,
        shift: true,
        ctrl: false,
    }
}

const SAME: &[usize] = &[0, 1, 2, 3, 4];

/// The table. The click rule is the Project Manager's (`click_select`); a
/// selected row dragged takes the selection with it, an unselected one goes
/// alone and becomes the selection; the buttons move a block one step and
/// nothing moves if one row cannot.
pub const TABLE: &[Case] = &[
    Case {
        name: "a plain click selects the row",
        gestures: &[click(2)],
        selection: &[2],
        order: SAME,
    },
    Case {
        name: "Ctrl+click adds a row",
        gestures: &[click(1), ctrl(3)],
        selection: &[1, 3],
        order: SAME,
    },
    Case {
        name: "Ctrl+click on a selected row takes it out",
        gestures: &[click(1), ctrl(3), ctrl(3)],
        selection: &[1],
        order: SAME,
    },
    Case {
        name: "Shift+click selects the range from the anchor",
        gestures: &[click(1), shift(3)],
        selection: &[1, 2, 3],
        order: SAME,
    },
    Case {
        name: "Shift+click upward selects the range too",
        gestures: &[click(3), shift(1)],
        selection: &[1, 2, 3],
        order: SAME,
    },
    Case {
        name: "a plain click replaces the selection",
        gestures: &[click(1), ctrl(3), click(2)],
        selection: &[2],
        order: SAME,
    },
    Case {
        name: "a selected row dragged takes the selection along",
        gestures: &[click(1), ctrl(3), Gesture::Drag { row: 1, onto: 0 }],
        selection: &[1, 3],
        order: &[1, 3, 0, 2, 4],
    },
    Case {
        name: "an unselected row dragged goes alone and is selected",
        gestures: &[click(1), ctrl(3), Gesture::Drag { row: 2, onto: 0 }],
        selection: &[2],
        order: &[2, 0, 1, 3, 4],
    },
    Case {
        name: "Move Down moves the selection one step together",
        gestures: &[click(1), ctrl(3), Gesture::MoveDown],
        selection: &[1, 3],
        order: &[0, 2, 1, 4, 3],
    },
    Case {
        name: "Move Up moves the selection one step together",
        gestures: &[click(1), ctrl(3), Gesture::MoveUp],
        selection: &[1, 3],
        order: &[1, 0, 3, 2, 4],
    },
    Case {
        name: "nothing moves up if the first row is in the selection",
        gestures: &[click(0), ctrl(1), Gesture::MoveUp],
        selection: &[0, 1],
        order: SAME,
    },
    Case {
        name: "nothing moves down if the last row is in the selection",
        gestures: &[click(3), ctrl(4), Gesture::MoveDown],
        selection: &[3, 4],
        order: SAME,
    },
];

/// A list that answers the table's gestures.
pub trait ListSurface {
    /// The name of the surface, for the failure message.
    fn name(&self) -> &'static str;
    /// A fresh list of `ROWS` rows of `kind`, nothing selected.
    fn open(&mut self, kind: Kind);
    /// Performs the gesture the way a hand does, then lets the frames settle.
    fn act(&mut self, gesture: Gesture);
    /// The selected rows, by number, in increasing order.
    fn selection(&mut self) -> Vec<usize>;
    /// The rows in list order, by number.
    fn order(&mut self) -> Vec<usize>;
}

/// Runs the whole table on `surface`, for curves and for groups.
///
/// # Panics
///
/// On the first case whose selection or order differs from the table, naming
/// the surface, the kind and the case.
pub fn run_table<S: ListSurface>(surface: &mut S) {
    for kind in [Kind::Curve, Kind::Group] {
        for case in TABLE {
            surface.open(kind);
            for gesture in case.gestures {
                surface.act(*gesture);
            }
            let (selection, order) = (surface.selection(), surface.order());
            assert_eq!(
                selection,
                case.selection,
                "{} / {kind:?} / {}: the selection",
                surface.name(),
                case.name
            );
            assert_eq!(
                order,
                case.order,
                "{} / {kind:?} / {}: the order",
                surface.name(),
                case.name
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table is well formed: rows exist, orders are permutations. Witness:
    /// a row number past `ROWS` or a repeated row in an `order` fails.
    #[test]
    fn every_case_names_rows_that_exist() {
        for case in TABLE {
            let mut order = case.order.to_vec();
            order.sort_unstable();
            assert_eq!(order, SAME, "{}", case.name);
            assert!(
                case.selection.iter().all(|row| *row < ROWS),
                "{}",
                case.name
            );
            assert!(
                case.selection.windows(2).all(|w| w[0] < w[1]),
                "{}",
                case.name
            );
            for gesture in case.gestures {
                match gesture {
                    Gesture::Click { row, .. } => assert!(*row < ROWS, "{}", case.name),
                    Gesture::Drag { row, onto } => {
                        assert!(*row < ROWS && *onto < ROWS && row != onto, "{}", case.name)
                    }
                    Gesture::MoveUp | Gesture::MoveDown => {}
                }
            }
        }
    }
}
