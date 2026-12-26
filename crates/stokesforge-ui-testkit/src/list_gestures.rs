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
    /// The row grabbed and taken onto the upper half of the row `onto`, the
    /// pointer then held there: the list is observed in the middle of the
    /// drag.
    Hold { row: usize, onto: usize },
    /// The pointer held by [`Gesture::Hold`] taken onto the upper half of the
    /// row `onto`, as the list stands now (the rows moved under the pointer),
    /// and held there.
    HoverOn { onto: usize },
    /// The pointer held by [`Gesture::Hold`] is released where it is.
    Release,
    /// The row grabbed and dropped on « End of the list ».
    DragToEnd { row: usize },
    /// Escape pressed while the pointer is held by [`Gesture::Hold`]: the drag
    /// is abandoned.
    Cancel,
    /// Move Up of what is selected (a block moves one step together).
    MoveUp,
    /// Move Down of what is selected.
    MoveDown,
}

/// One line of the table: the gestures from a fresh list, then what must hold.
#[derive(Debug, Clone, Copy)]
struct Case {
    name: &'static str,
    gestures: &'static [Gesture],
    /// The selected rows, by number, in increasing order.
    selection: &'static [usize],
    /// The rows in list order, by number (`order[rank] = row`).
    order: &'static [usize],
    /// The badge on the floating row at the end of the gestures ("+3" for a row
    /// grabbed with three other selected ones), `None` for no badge.
    badge: Option<&'static str>,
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
const TABLE: &[Case] = &[
    Case {
        name: "a plain click selects the row",
        gestures: &[click(2)],
        selection: &[2],
        order: SAME,
        badge: None,
    },
    Case {
        name: "Ctrl+click adds a row",
        gestures: &[click(1), ctrl(3)],
        selection: &[1, 3],
        order: SAME,
        badge: None,
    },
    Case {
        name: "Ctrl+click on a selected row takes it out",
        gestures: &[click(1), ctrl(3), ctrl(3)],
        selection: &[1],
        order: SAME,
        badge: None,
    },
    Case {
        name: "Shift+click selects the range from the anchor",
        gestures: &[click(1), shift(3)],
        selection: &[1, 2, 3],
        order: SAME,
        badge: None,
    },
    Case {
        name: "Shift+click upward selects the range too",
        gestures: &[click(3), shift(1)],
        selection: &[1, 2, 3],
        order: SAME,
        badge: None,
    },
    Case {
        name: "a plain click replaces the selection",
        gestures: &[click(1), ctrl(3), click(2)],
        selection: &[2],
        order: SAME,
        badge: None,
    },
    Case {
        name: "a selected row dragged takes the selection along",
        gestures: &[click(1), ctrl(3), Gesture::Drag { row: 1, onto: 0 }],
        selection: &[1, 3],
        order: &[1, 3, 0, 2, 4],
        badge: None,
    },
    Case {
        name: "an unselected row dragged goes alone and is selected",
        gestures: &[click(1), ctrl(3), Gesture::Drag { row: 2, onto: 0 }],
        selection: &[2],
        order: &[2, 0, 1, 3, 4],
        badge: None,
    },
    Case {
        name: "during a block drag the others are not drawn, only the grabbed row has moved",
        gestures: &[click(1), ctrl(3), Gesture::Hold { row: 1, onto: 0 }],
        selection: &[1, 3],
        order: &[1, 0, 2, 4],
        badge: Some("+1"),
    },
    Case {
        name: "four selected rows: the grabbed one carries +3, the three others are not drawn",
        gestures: &[
            click(0),
            ctrl(1),
            ctrl(2),
            ctrl(3),
            Gesture::Hold { row: 3, onto: 4 },
        ],
        selection: &[0, 1, 2, 3],
        order: &[4, 3],
        badge: Some("+3"),
    },
    Case {
        name: "releasing a block drag brings the others back, gathered at the place of the grabbed row",
        gestures: &[
            click(1),
            ctrl(3),
            Gesture::Hold { row: 1, onto: 0 },
            Gesture::Release,
        ],
        selection: &[1, 3],
        order: &[1, 3, 0, 2, 4],
        badge: None,
    },
    Case {
        name: "a block dropped on the end of the list lands in list order, whichever row was grabbed (the last of the block)",
        gestures: &[click(0), ctrl(1), ctrl(3), Gesture::DragToEnd { row: 3 }],
        selection: &[0, 1, 3],
        order: &[2, 4, 0, 1, 3],
        badge: None,
    },
    Case {
        name: "a block dropped on the end of the list lands in list order, whichever row was grabbed (a middle row)",
        gestures: &[click(0), ctrl(1), ctrl(3), Gesture::DragToEnd { row: 1 }],
        selection: &[0, 1, 3],
        order: &[2, 4, 0, 1, 3],
        badge: None,
    },
    Case {
        name: "a block dropped on a row below it lands after that row",
        gestures: &[click(0), ctrl(1), Gesture::Drag { row: 0, onto: 2 }],
        selection: &[0, 1],
        order: &[2, 0, 1, 3, 4],
        badge: None,
    },
    Case {
        name: "a block taken past a row and brought back over it is released where it started: nothing moves",
        gestures: &[
            click(0),
            ctrl(1),
            Gesture::Hold { row: 0, onto: 2 },
            Gesture::HoverOn { onto: 2 },
            Gesture::Release,
        ],
        selection: &[0, 1],
        order: SAME,
        badge: None,
    },
    Case {
        name: "Escape during a block drag: the others come back, nothing moved, the selection kept",
        gestures: &[
            click(1),
            ctrl(3),
            Gesture::Hold { row: 1, onto: 0 },
            Gesture::Cancel,
        ],
        selection: &[1, 3],
        order: SAME,
        badge: None,
    },
    Case {
        name: "a drag of one row carries no badge",
        gestures: &[click(1), Gesture::Hold { row: 2, onto: 0 }],
        selection: &[2],
        order: &[2, 0, 1, 3, 4],
        badge: None,
    },
    Case {
        name: "Move Down moves the selection one step together",
        gestures: &[click(1), ctrl(3), Gesture::MoveDown],
        selection: &[1, 3],
        order: &[0, 2, 1, 4, 3],
        badge: None,
    },
    Case {
        name: "Move Up moves the selection one step together",
        gestures: &[click(1), ctrl(3), Gesture::MoveUp],
        selection: &[1, 3],
        order: &[1, 0, 3, 2, 4],
        badge: None,
    },
    Case {
        name: "nothing moves up if the first row is in the selection",
        gestures: &[click(0), ctrl(1), Gesture::MoveUp],
        selection: &[0, 1],
        order: SAME,
        badge: None,
    },
    Case {
        name: "nothing moves down if the last row is in the selection",
        gestures: &[click(3), ctrl(4), Gesture::MoveDown],
        selection: &[3, 4],
        order: SAME,
        badge: None,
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
    /// The rows in list order, by number; in the middle of a drag, the rows
    /// that are drawn, in the order the list shows them (the row being dragged
    /// at the place it will take, the rows grabbed along not drawn).
    fn order(&mut self) -> Vec<usize>;
    /// The badge of the floating row, as painted ("+3"), `None` if there is none.
    fn badge(&mut self) -> Option<String>;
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
            assert_eq!(
                surface.badge().as_deref(),
                case.badge,
                "{} / {kind:?} / {}: the badge",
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
            if matches!(case.gestures.last(), Some(Gesture::Hold { .. })) {
                // In the middle of a drag only the rows drawn are listed.
                order.dedup();
                assert_eq!(order.len(), case.order.len(), "{}", case.name);
                assert!(order.iter().all(|row| *row < ROWS), "{}", case.name);
            } else {
                assert_eq!(order, SAME, "{}", case.name);
            }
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
                    Gesture::Hold { row, onto } => {
                        assert!(*row < ROWS && *onto < ROWS && row != onto, "{}", case.name)
                    }
                    Gesture::DragToEnd { row } => assert!(*row < ROWS, "{}", case.name),
                    Gesture::HoverOn { onto } => assert!(*onto < ROWS, "{}", case.name),
                    Gesture::Release | Gesture::Cancel | Gesture::MoveUp | Gesture::MoveDown => {}
                }
            }
        }
    }
}
