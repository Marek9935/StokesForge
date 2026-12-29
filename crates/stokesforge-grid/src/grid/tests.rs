//! Grid tests, without a window: a bare `egui::Context`, injected events, and
//! reading what is **painted** (texts, positions) or the pushed actions —
//! never the source text.
//!
//! The bench paints the grid alone ([`grid_area`]) in a 700 x 420 frame, with the
//! scroll-bar strips computed by [`paint_grid`] and the [`GridInputs`] set by
//! hand: what the shell fills (a dialog, the Project Manager, the open graphs) is
//! proved on the shell's bench (`workbook_grid_tests.rs`). These are the tests that
//! name a private item of the grid, directly or through a helper; positions are
//! measured from the frame, with no tab strip above or below.

use stokesforge_ui_testkit::{frame_in_after, frame_of};

use super::*;
use stokesforge_core::{Column, Project};
use stokesforge_session::Session;
use stokesforge_widgets::theme;

/// A neighboring button ("before", the first focusable widget of the frame, so
/// the one egui would pick on a Tab) then a workbook of three columns of four
/// rows, values 101..104, 201..204, 301..304, in a 700 x 420 frame: no tab strip,
/// no Results pane, only the two strips of the scroll bars, computed here.
struct Bench {
    _session: Session,
    /// The preferences file of the bench: no test writes the user's.
    _preferences_dir: tempfile::TempDir,
    context: egui::Context,
    state: AppState,
    actions: Vec<Action>,
    book: NodeId,
    sheet: NodeId,
    columns: Vec<NodeId>,
    /// What the shell would put in the inputs record, set by hand.
    keyboard_elsewhere: bool,
    main_window_blocked: bool,
    graph_targets: Vec<GraphTarget>,
    clipboard: Option<String>,
    neighbor_focused: bool,
    last_frame: Option<egui::FullOutput>,
    /// How many `Action::SetColumnWidth` the grid emitted, all frames together
    /// (#325).
    widths_sent: usize,
    /// All the actions the grid pushed, all frames together (`actions` keeps only
    /// the last).
    seen: Vec<Action>,
    /// Size of the simulated window (700 x 420 by default); changing it enlarges
    /// the workbook in the next frame.
    size: egui::Vec2,
    /// The viewport the bench paints in (the root unless a test moves it
    /// to a detached window).
    viewport: egui::ViewportId,
    /// Seconds between two frames (`None`: egui's 1/60 s), for the drags that
    /// scroll with time (#535).
    step: Option<f64>,
    /// The time of the last timed frame.
    clock: f64,
    /// Paint the next frames as a measuring pass (`Ui::is_sizing_pass`), as the
    /// first frame of an `egui::Window` is (#337).
    sizing_pass: bool,
}

impl Bench {
    fn new() -> Self {
        Self::with_values(4, |c, r| f64::from(c * 100 + r))
    }

    /// Like `new`, with `rows` rows where the value of row `r` (1..=rows) of
    /// column `c` (1..=3) is given by `value`: wide numbers make the measured
    /// content of a cell grow beyond the default width.
    fn with_values(rows: u32, value: impl Fn(u32, u32) -> f64) -> Self {
        Self::with_shape(3, rows, value)
    }

    /// Like `with_values`, with `column_count` columns.
    fn with_shape(column_count: u32, rows: u32, value: impl Fn(u32, u32) -> f64) -> Self {
        Self::shaped(column_count, rows, value)
    }

    fn shaped(column_count: u32, rows: u32, value: impl Fn(u32, u32) -> f64) -> Self {
        let mut project = Project::new("Keyboard").unwrap();
        let root = project.root();
        let book = project.add_empty_workbook(root, None).unwrap();
        let sheet = project.add_worksheet(book, None).unwrap();
        let columns = (1..=column_count)
            .map(|c| {
                let values: Vec<f64> = (1..=rows).map(|r| value(c, r)).collect();
                project
                    .add_column(sheet, None, None, Column::from_f64(&values))
                    .unwrap()
            })
            .collect();
        let session = Session::spawn(project, None).unwrap();
        let preferences_dir = tempfile::tempdir().unwrap();
        let preferences = stokesforge_app_state::preferences::Preferences::load_from(Some(
            preferences_dir.path().join("preferences.json"),
        ));
        let mut state =
            AppState::new_with_preferences(session.handle(), "test.stf".to_string(), preferences)
                .unwrap();
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        theme::install(&context);
        // All the header rows, through the preferences new workbooks follow: the
        // layout under test is the full one.
        state.dispatch(Action::SetWorkbookHeaderDefaults {
            metadata: true,
            x_prime: true,
        });
        state.dispatch(Action::SetWorkbookResultsRowDefault(true));
        let mut bench = Bench {
            _session: session,
            _preferences_dir: preferences_dir,
            context,
            state,
            actions: Vec::new(),
            book,
            sheet,
            columns,
            keyboard_elsewhere: false,
            main_window_blocked: false,
            graph_targets: Vec::new(),
            clipboard: None,
            neighbor_focused: false,
            last_frame: None,
            widths_sent: 0,
            seen: Vec::new(),
            size: egui::vec2(700.0, 420.0),
            viewport: egui::ViewportId::ROOT,
            step: None,
            clock: 0.0,
            sizing_pass: false,
        };
        for _ in 0..3 {
            bench.image(Vec::new());
        }
        bench
    }

    fn image(&mut self, events: Vec<egui::Event>) {
        self.actions.clear();
        let (state, actions, sheet) = (&mut self.state, &mut self.actions, self.sheet);
        let mut neighbor = false;
        let sizing_pass = self.sizing_pass;
        let clipboard = self.clipboard.clone();
        let inputs = GridInputs {
            keyboard_elsewhere: self.keyboard_elsewhere,
            main_window_blocked: self.main_window_blocked,
            graph_targets: &self.graph_targets,
            clipboard_text: &|| clipboard.clone(),
        };
        // Each viewport keeps its own clock: the bench's one is monotone.
        let time = self.step.map(|step| {
            self.clock = self.clock.max(self.context.input(|input| input.time)) + step;
            self.clock
        });
        let output = frame_in_after(
            &self.context,
            self.viewport,
            self.size,
            events,
            time,
            |ui| {
                neighbor = ui.button("before").has_focus();
                let mut builder = egui::UiBuilder::new();
                if sizing_pass {
                    builder = builder.sizing_pass();
                }
                ui.scope_builder(builder, |ui| {
                    paint_grid(ui, state, actions, sheet, &inputs);
                });
            },
        );
        self.neighbor_focused = neighbor;
        self.last_frame = Some(output);
        self.seen.extend(self.actions.iter().cloned());
        self.widths_sent += self
            .actions
            .iter()
            .filter(|action| matches!(action, Action::SetColumnWidth { .. }))
            .count();
    }

    fn press_key(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        // Explicit `ModifiersChanged`: an `Event::Key` does not update
        // `InputState::modifiers`, which the grid reads for Shift.
        let press_key = |pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        self.image(vec![
            egui::Event::ModifiersChanged(modifiers),
            press_key(true),
        ]);
        self.image(vec![
            press_key(false),
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
        ]);
        // One more frame, without events: the focus given back to another widget by
        // `end_pass` would show here.
        self.image(Vec::new());
    }

    fn tab(&mut self) {
        self.press_key(egui::Key::Tab, egui::Modifiers::NONE);
    }

    /// Center of the painted text exactly equal to `text` in the last frame, if
    /// there is one.
    fn center_of(&self, text: &str) -> Option<egui::Pos2> {
        self.last_frame
            .as_ref()
            .unwrap()
            .shapes
            .iter()
            .find_map(|painted| match &painted.shape {
                egui::Shape::Text(shape) if shape.galley.job.text == text => {
                    Some(shape.pos + shape.galley.rect.center().to_vec2())
                }
                _ => None,
            })
    }

    /// All the texts painted in the last frame.
    fn texts(&self) -> Vec<String> {
        self.last_frame
            .as_ref()
            .unwrap()
            .shapes
            .iter()
            .filter_map(|painted| match &painted.shape {
                egui::Shape::Text(shape) => Some(shape.galley.job.text.clone()),
                _ => None,
            })
            .collect()
    }

    /// Click on the painted text `text`, as with the mouse, with button
    /// `button`.
    fn click_button(&mut self, text: &str, button: egui::PointerButton) {
        let position = self
            .center_of(text)
            .unwrap_or_else(|| panic!("no painted text carries {text:?}"));
        self.image(vec![egui::Event::PointerMoved(position)]);
        for pressed in [true, false] {
            self.image(vec![egui::Event::PointerButton {
                pos: position,
                button,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        // Let the fall-back frames pass (focus, release).
        self.image(Vec::new());
    }

    /// Left click on the painted cell carrying `text`.
    fn click_on(&mut self, text: &str) {
        self.click_button(text, egui::PointerButton::Primary);
    }

    fn cursor(&self) -> Option<GridCursor> {
        self.state
            .selection(self.sheet)
            .and_then(Selection::grid_cursor)
    }
}

/// What the workbook does around the grid, reduced to the two strips of the
/// scroll bars: the vertical one at the right edge, the horizontal one at the
/// bottom when the grid overflowed in width last frame. The bench computes them;
/// the shell's bench (`workbook_grid_tests.rs`) proves the same grid inside the
/// real workbook.
fn paint_grid(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    sheet: NodeId,
    inputs: &GridInputs,
) {
    let area = ui.available_rect_before_wrap();
    let bar_width = theme::scroll_bar_allocated_width();
    let (main_area, vertical_bar) =
        area.split_left_right_at_x(area.right() - bar_width.min(area.width()));
    let horizontal_bar_height = if horizontal_bar_reserved(ui) {
        bar_width
    } else {
        0.0
    };
    let (grid_rect, horizontal_bar) = main_area
        .split_top_bottom_at_y(main_area.bottom() - horizontal_bar_height.min(main_area.height()));
    let mut grid_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(grid_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    grid_ui.set_clip_rect(ui.clip_rect().intersect(grid_rect));
    grid_area(
        ui,
        &mut grid_ui,
        GridStrips {
            vertical_bar,
            horizontal_bar,
        },
        state,
        actions,
        sheet,
        inputs,
    );
    ui.advance_cursor_after_rect(area);
}

/// The grip bands border the **block** of selected columns — one on each side
/// —, and only it: a block that is not contiguous has two pairs, the
/// unselected columns none.
#[test]
fn grip_bands_border_each_block_of_selected_columns() {
    let ids: Vec<NodeId> = (1..=5).map(NodeId::from_raw).collect();
    let extents: Vec<ColumnExtent> = ids
        .iter()
        .enumerate()
        .map(|(i, &id)| (id, 100.0 * i as f32, 100.0 * (i + 1) as f32))
        .collect();
    let half = COLUMN_GRIP_HALF_WIDTH;

    let bands = column_grip_bands(&extents, &[ids[1], ids[2]], (false, false), 20.0, 200.0);
    assert_eq!(bands.len(), 2, "one block: its two edges");
    assert_eq!(
        (bands[0].left(), bands[0].right()),
        (100.0 - half, 100.0 + half)
    );
    assert_eq!(
        (bands[1].left(), bands[1].right()),
        (300.0 - half, 300.0 + half)
    );
    assert_eq!((bands[0].top(), bands[0].bottom()), (20.0, 200.0));

    let bands = column_grip_bands(
        &extents,
        &[ids[0], ids[3], ids[4]],
        (false, false),
        20.0,
        200.0,
    );
    assert_eq!(bands.len(), 4, "two non-contiguous blocks: two pairs");
    assert_eq!(bands[2].center().x, 300.0);
    assert_eq!(bands[3].center().x, 500.0);

    assert!(column_grip_bands(&extents, &[], (false, false), 20.0, 200.0).is_empty());
}

/// #166: the row grip bands border each **block** of selected rows — above the
/// first, below the last —, within the bounds of the table body; an edge exists
/// only if its row is painted AND it really borders the block.
#[test]
fn grip_bands_border_each_block_of_selected_rows() {
    let extents: Vec<RowExtent> = (3..8)
        .map(|row| (row, 20.0 * row as f32, 20.0 * (row + 1) as f32))
        .collect();
    let half = ROW_GRIP_HALF_HEIGHT;

    let bands = row_grip_bands(&extents, &[4, 5], 50.0, 400.0, 0.0, 1000.0);
    assert_eq!(bands.len(), 2, "one block: its two edges");
    assert_eq!(
        (bands[0].top(), bands[0].bottom()),
        (80.0 - half, 80.0 + half)
    );
    assert_eq!(
        (bands[1].top(), bands[1].bottom()),
        (120.0 - half, 120.0 + half)
    );
    assert_eq!((bands[0].left(), bands[0].right()), (50.0, 400.0));

    // Two non-contiguous blocks: two pairs.
    assert_eq!(
        row_grip_bands(&extents, &[3, 5, 6], 50.0, 400.0, 0.0, 1000.0).len(),
        4
    );
    // The block continues off screen (rows 1..=4, row 1 is not painted): no
    // invented top edge, only the real bottom edge.
    let bands = row_grip_bands(&extents, &[1, 2, 3, 4], 50.0, 400.0, 0.0, 1000.0);
    assert_eq!(bands.len(), 1);
    assert_eq!(bands[0].center().y, 100.0);
    // A band does not overflow onto the header (`top`) nor under the table.
    let bands = row_grip_bands(&extents, &[3], 50.0, 400.0, 61.0, 1000.0);
    assert_eq!(bands[0].top(), 61.0, "top edge clipped under the header");
    assert!(row_grip_bands(&extents, &[], 50.0, 400.0, 0.0, 1000.0).is_empty());
}

/// The inputs of a pass where nothing keeps the keyboard elsewhere, no dialog
/// blocks the main window, no graph is open and the clipboard is empty.
fn quiet_inputs() -> GridInputs<'static> {
    GridInputs {
        keyboard_elsewhere: false,
        main_window_blocked: false,
        graph_targets: &[],
        clipboard_text: &|| None,
    }
}

fn click_at(bench: &mut Bench, position: egui::Pos2) {
    bench.image(vec![egui::Event::PointerMoved(position)]);
    for pressed in [true, false] {
        bench.image(vec![egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]);
    }
    bench.image(Vec::new());
}

#[test]
fn f2_edits_each_header_field_like_a_double_click() {
    for field in [
        HeaderField::LongName,
        HeaderField::Unit,
        HeaderField::Comment,
        HeaderField::Formula,
    ] {
        let mut entries = Vec::new();
        for keyboard in [false, true] {
            let mut bench = Bench::new();
            let column = bench.columns[0];
            bench.state.begin_header_edit(column, field);
            bench.state.header_editing_mut().unwrap().buffer = "9".into();
            bench.state.commit_header_edit();
            bench.image(Vec::new());
            bench.click_on("9");
            if keyboard {
                bench.press_key(egui::Key::F2, egui::Modifiers::NONE);
            } else {
                bench.click_on("9");
            }
            let edit = bench
                .state
                .header_editing()
                .expect("the gesture opens the field");
            assert_eq!(
                (edit.column, edit.field, edit.buffer.as_str()),
                (column, field, "9")
            );
            assert!(bench.context.text_edit_focused());
            bench.image(vec![egui::Event::Text("7".into())]);
            let entry = bench.state.header_editing().unwrap().buffer.clone();
            assert_ne!(entry, "9");
            bench.press_key(egui::Key::Enter, egui::Modifiers::NONE);
            assert!(bench.state.header_editing().is_none());
            assert_eq!(header_field_text(&bench.state, column, field), entry);
            entries.push(entry.clone());
            // Enter may move the selection: go back to the validated field to then test
            // its cancellation, as with a double-click.
            bench.state.select_header_field(bench.sheet, column, field);
            bench.press_key(egui::Key::F2, egui::Modifiers::NONE);
            bench.image(vec![egui::Event::Text("8".into())]);
            assert_ne!(bench.state.header_editing().unwrap().buffer, entry);
            bench.press_key(egui::Key::Escape, egui::Modifiers::NONE);
            assert!(bench.state.header_editing().is_none());
            assert_eq!(header_field_text(&bench.state, column, field), entry);
        }
        assert_eq!(entries[0], entries[1], "same entry for {field:?}");
    }
}

/// #17: the grid stays painted under a dialog (Graph properties, import…); as
/// long as a text field there has the focus, Backspace and Delete belong to
/// it — the grid must neither consume them nor clear the selected cell.
/// Witness: the same bench without focus on the field does clear the cell
/// (without it, a grid deaf to Backspace would pass the test).
#[test]
fn a_focused_text_field_keeps_backspace_and_delete() {
    for field_focused in [true, false] {
        let mut project = Project::new("Keyboard").unwrap();
        let root = project.root();
        let book = project.add_empty_workbook(root, None).unwrap();
        let sheet = project.add_worksheet(book, None).unwrap();
        let column = project
            .add_column(sheet, None, None, Column::from_f64(&[1.0, 2.0]))
            .unwrap();
        let session = Session::spawn(project, None).unwrap();
        let mut state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        state.select_cell(sheet, column, 0);
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        let mut title = String::from("Title");
        let mut actions = Vec::new();
        for frame in 0..3 {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            };
            if frame == 2 {
                for key in [egui::Key::Backspace, egui::Key::Delete] {
                    input.events.push(egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
            let mut output = context.run_ui(input, |ui| {
                let field = egui::Id::new("dialog_field");
                egui::Area::new(egui::Id::new("dialog")).show(ui.ctx(), |ui| {
                    ui.add(egui::TextEdit::singleline(&mut title).id(field));
                });
                if field_focused {
                    ui.ctx().memory_mut(|memory| memory.request_focus(field));
                }
                actions.clear();
                grid_contents(ui, &mut state, &mut actions, sheet, None, &quiet_inputs());
            });
            output.textures_delta.clear();
        }
        let cleared = actions.iter().any(|action| {
            matches!(
                action,
                Action::ClearSelectedCells { .. } | Action::DeleteSelectedCells { .. }
            )
        });
        if field_focused {
            assert!(
                !cleared,
                "the grid stole Backspace/Delete from the text field: {actions:?}"
            );
        } else {
            assert!(
                cleared,
                "witness: without a focused field, Backspace clears the cell: {actions:?}"
            );
        }
    }
}

// --- Stacked header and gutter --------------------------------------

/// By default Metadata is shown and x' hidden; the setting is specific to each
/// workbook and the preference applies only to those that have not touched it.
/// The stacked header loses a sub-row per hidden row.
#[test]
fn header_rows_are_set_per_workbook() {
    let mut bench = Bench::new();
    let context = bench.context.clone();
    let (a, b) = (bench.book, NodeId::from_raw(999));
    bench.state.dispatch(Action::SetWorkbookHeaderDefaults {
        metadata: true,
        x_prime: false,
    });
    assert_eq!(
        header_rows(&context, &bench.state, Some(a)),
        HeaderRows {
            metadata: true,
            results: true,
            x_prime: false
        }
    );
    // The preference applies to workbooks with no setting…
    bench.state.dispatch(Action::SetWorkbookHeaderDefaults {
        metadata: false,
        x_prime: true,
    });
    assert_eq!(
        header_rows(&context, &bench.state, Some(b)),
        HeaderRows {
            metadata: false,
            results: true,
            x_prime: true
        }
    );
    // …but not to the one that has its own setting.
    let own = HeaderRows {
        metadata: true,
        results: true,
        x_prime: false,
    };
    set_header_rows(&context, a, own);
    bench.state.dispatch(Action::SetWorkbookHeaderDefaults {
        metadata: true,
        x_prime: true,
    });
    assert_eq!(header_rows(&context, &bench.state, Some(a)), own);
    assert!(header_rows(&context, &bench.state, Some(b)).x_prime);
    let all = HeaderRows {
        metadata: true,
        results: true,
        x_prime: true,
    };
    assert_eq!(
        stacked_header_height(all) - stacked_header_height(own),
        HEADER_SUBROW_HEIGHT
    );
    assert_eq!(
        stacked_header_height(all)
            - stacked_header_height(HeaderRows {
                metadata: false,
                results: false,
                x_prime: false
            }),
        3.0 * HEADER_SUBROW_HEIGHT
    );
}

/// #564: the Results row has no label while the sheet holds no result; once a
/// calculation with values concerns it, the label and the cell (the name of
/// the calculation) appear, a click on the cell opens the results window, and
/// the row can be hidden from the workbook setting.
#[test]
fn the_results_row_follows_the_results_of_the_sheet() {
    let mut bench = Bench::new();
    bench.image(Vec::new());
    assert!(bench.center_of(&tr!("common-results")).is_none());
    let height_without = painted_header_rows(&bench.context, &bench.state, bench.sheet);
    assert!(!height_without.results, "no result: no row");

    bench.state.dispatch(Action::OpenAnalysis {
        preset: stokesforge_app_state::analysis::Preset::Integrate,
        sheet: bench.sheet,
        columns: vec![bench.columns[0], bench.columns[1]],
    });
    bench.state.dispatch(Action::ApplyAnalysis);
    bench.image(Vec::new());
    bench.image(Vec::new());
    assert!(
        bench.center_of(&tr!("common-results")).is_some(),
        "{:?}",
        bench.texts()
    );
    let cell = bench
        .center_of(&tr!("analysis-kind-integrate"))
        .unwrap_or_else(|| panic!("no Results cell: {:?}", bench.texts()));
    click_at(&mut bench, cell);
    assert!(
        bench
            .seen
            .iter()
            .any(|action| matches!(action, Action::ViewColumnResults { .. })),
        "{:?}",
        bench.seen
    );

    set_header_rows(
        &bench.context,
        bench.book,
        HeaderRows {
            metadata: true,
            results: false,
            x_prime: true,
        },
    );
    bench.image(Vec::new());
    bench.image(Vec::new());
    assert!(bench.center_of(&tr!("common-results")).is_none());
    assert!(bench.center_of(&tr!("analysis-kind-integrate")).is_none());
}

/// The stacked header, as painted: the gutter carries "#" on the letter row,
/// then each field label at the height of its row (long name a bit taller than
/// the others), the column letter and its role on the same row as "#", the
/// first data row below. Hiding the "Metadata" row removes its label and moves
/// the data up by exactly one sub-row — the witness that the position read
/// follows the header height.
#[test]
fn the_stacked_header_aligns_its_labels_on_its_rows() {
    let mut bench = Bench::new();
    let letter = format!(
        "A({})",
        role_label(bench.state.column_meta(bench.columns[0]).role)
    );
    let labels = [
        "#".to_string(),
        tr!("column-x-prime"),
        tr!("column-long-name"),
        tr!("column-units"),
        tr!("column-comments"),
        tr!("workbook-header-formula"),
        tr!("common-metadata"),
        "1".to_string(),
    ];
    let y: Vec<f32> = labels
        .iter()
        .map(|label| {
            bench
                .center_of(label)
                .unwrap_or_else(|| panic!("{label:?} missing: {:?}", bench.texts()))
                .y
        })
        .collect();
    // Gap between the centers of two neighboring rows: half-height of one plus
    // half-height of the other.
    let gaps = [
        HEADER_SUBROW_HEIGHT,
        (HEADER_SUBROW_HEIGHT + HEADER_LONGNAME_HEIGHT) / 2.0,
        (HEADER_LONGNAME_HEIGHT + HEADER_SUBROW_HEIGHT) / 2.0,
        HEADER_SUBROW_HEIGHT,
        HEADER_SUBROW_HEIGHT,
        HEADER_SUBROW_HEIGHT,
    ];
    for (index, gap) in gaps.iter().enumerate() {
        let measured = y[index + 1] - y[index];
        assert!(
            (measured - gap).abs() <= 0.5,
            "{:?} → {:?}: gap {measured}, expected {gap}",
            labels[index],
            labels[index + 1]
        );
    }
    assert!(y[7] > y[6], "the first data row is under the header");
    let y_letter = bench
        .center_of(&letter)
        .unwrap_or_else(|| panic!("{letter:?} missing: {:?}", bench.texts()))
        .y;
    assert!(
        (y_letter - y[0]).abs() <= 0.5,
        "the letter {letter:?} and '#' share the letter row"
    );

    set_header_rows(
        &bench.context,
        bench.book,
        HeaderRows {
            metadata: false,
            results: true,
            x_prime: true,
        },
    );
    bench.image(Vec::new());
    bench.image(Vec::new());
    assert!(
        bench.center_of(&tr!("common-metadata")).is_none(),
        "the hidden 'Metadata' row no longer paints its label"
    );
    let y_data = bench.center_of("1").expect("first row").y;
    assert!(
        (y[7] - y_data - HEADER_SUBROW_HEIGHT).abs() <= 0.5,
        "the data moves up by one sub-row: {} → {y_data}",
        y[7]
    );
}

/// #125: long translations stay in their row, even when the gutter is
/// narrowed to its minimum width.
#[test]
fn gutter_labels_stay_on_a_single_line() {
    use stokesforge_app_state::i18n::{build_loader, Language};
    let mut bench = Bench::new();
    for language in [Language::English, Language::French, Language::PseudoEnglish] {
        let loader = build_loader(language);
        let labels = [
            tr!(in loader; "column-x-prime"),
            tr!(in loader; "column-long-name"),
            tr!(in loader; "column-units"),
            tr!(in loader; "column-comments"),
            tr!(in loader; "workbook-header-formula"),
            tr!(in loader; "common-metadata"),
        ];
        let refused = std::cell::Cell::new(false);
        let inputs = quiet_inputs();
        let pass = GridPass {
            sheet: bench.sheet,
            inputs: &inputs,
            refused: &refused,
        };
        for width in [ROW_NUMBER_COLUMN_WIDTH, MIN_ROW_NUMBER_COLUMN_WIDTH] {
            let mut output = bench.context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 500.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    ui.set_width(width);
                    row_number_header_widget(ui, &mut bench.state, &mut Vec::new(), pass);
                    // The field labels go through exactly the same widget.
                    for label in &labels {
                        header_row_label_widget(
                            ui,
                            &mut bench.state,
                            &mut Vec::new(),
                            pass,
                            HeaderField::LongName,
                            HEADER_LONGNAME_HEIGHT,
                            label,
                        );
                    }
                },
            );
            output.textures_delta.clear();
            let mut found = 0;
            for painted in &output.shapes {
                if let egui::Shape::Text(text) = &painted.shape {
                    if labels.contains(&text.galley.text().to_string())
                        || text.galley.text() == tr!("common-metadata")
                    {
                        found += 1;
                        assert_eq!(
                            text.galley.rows.len(),
                            1,
                            "{language:?}, {width} px: {:?}",
                            text.galley.text()
                        );
                    }
                }
            }
            assert!(
                found >= 6,
                "the five translations and the Metadata row are really painted"
            );
        }
    }
}

/// The gutter background has three distinct levels, and "selected" wins over
/// "concerned by the selection".
#[test]
fn the_gutter_background_has_three_levels() {
    let at_rest = gutter_fill(false, false);
    let touched = gutter_fill(false, true);
    let chosen = gutter_fill(true, false);
    assert_ne!(at_rest, touched);
    assert_ne!(at_rest, chosen);
    assert_ne!(touched, chosen);
    assert_eq!(gutter_fill(true, true), chosen);
}

/// Every type and every role offered by the letter row's menu has a non-empty
/// and distinct label: two entries with the same name would make the choice
/// ambiguous.
#[test]
fn type_and_role_labels_are_distinct() {
    let types: Vec<String> = [ColumnType::Numeric, ColumnType::DateTime, ColumnType::Mixed]
        .into_iter()
        .map(type_label)
        .collect();
    let roles: Vec<String> = ColumnRole::ALL.into_iter().map(role_label).collect();
    for labels in [&types, &roles] {
        let distinct: std::collections::HashSet<&String> = labels.iter().collect();
        assert_eq!(distinct.len(), labels.len(), "{labels:?}");
        assert!(labels.iter().all(|label| !label.is_empty()));
    }
    assert_eq!(stokesforge_core::spreadsheet_name(0), "A");
    assert_eq!(stokesforge_core::spreadsheet_name(26), "AA");
}

// --- Scroll bars ---------------------------------------------------

#[test]
fn the_grid_vertical_bar_is_scaled_to_the_table_body() {
    assert_eq!(grid_vertical_bar_scale(320.0, 160.0), 2.0);
    assert_eq!(grid_vertical_bar_scale(320.0, 0.0), 1.0);
}

/// Content width, visible width and horizontal offset of the scroll area
/// around a table of `columns` columns of 110 points, on a screen of 220,
/// `offset` being the one the detached bar would have requested in the
/// previous frame.
fn scrollable_area(columns: usize, offset: Option<f32>) -> (f32, f32, f32) {
    let context = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(220.0, 180.0),
        )),
        ..Default::default()
    };
    let mut scroll = None;
    let mut output = context.run_ui(input, |ui| {
        scroll = Some(show_horizontally_scrollable_grid(ui, offset, |ui| {
            TableBuilder::new(ui)
                .columns(TableColumn::initial(110.0).at_least(56.0), columns)
                .auto_shrink([false, false])
                .header(20.0, |mut header| {
                    for _ in 0..columns {
                        header.col(|ui| {
                            ui.label("Column");
                        });
                    }
                })
                .body(|_| {});
        }));
    });
    output.textures_delta.clear();
    let scroll = scroll.expect("the grid must be drawn");
    (
        scroll.content_size.x,
        scroll.inner_rect.width(),
        scroll.state.offset.x,
    )
}

/// Columns wider than the screen overflow in the scroll area; a single narrow
/// column does not (witness: the measure does tell the two cases apart).
#[test]
fn the_grid_overflows_horizontally_in_its_scrollable_area() {
    let (content, visible, _) = scrollable_area(5, None);
    assert!(
        content > visible,
        "the columns must be able to scroll in the visible rectangle: {content:?} > {visible:?}",
    );
    let (content, visible, _) = scrollable_area(1, None);
    assert!(
        content <= visible + 0.5,
        "witness: one column fits on the screen: {content:?} <= {visible:?}",
    );
}

/// The offset requested by the detached horizontal bar (under the sheet tabs)
/// is applied to the grid; without overflow, there is nothing to offset
/// (witness: the offset read is not a mere echo of the request).
#[test]
fn the_offset_of_the_moved_bar_applies_to_the_grid() {
    let (_, _, offset) = scrollable_area(5, Some(60.0));
    assert!(
        (offset - 60.0).abs() < 0.5,
        "the grid must scroll by 60 points: {offset}"
    );
    let (_, _, offset) = scrollable_area(1, Some(60.0));
    assert!(
        offset.abs() < 0.5,
        "witness: nothing to scroll, offset {offset}"
    );
}

/// A right-click inside a column range keeps it. A type change targets each of
/// these columns once, without touching the neighbor.
#[test]
fn the_type_in_the_letters_menu_targets_the_whole_selection() {
    let mut bench = Bench::new();
    bench.state.select_column(bench.sheet, bench.columns[0]);
    bench
        .state
        .extend_column_selection(bench.sheet, bench.columns[1]);
    bench.state.dispatch(Action::SetColumnType {
        column: bench.columns[0],
        column_type: ColumnType::Mixed,
    });
    bench.image(Vec::new());
    let letter = format!("B({})", role_label(ColumnRole::Y));
    bench.click_button(&letter, egui::PointerButton::Secondary);
    assert!(bench
        .state
        .is_column_selected(bench.sheet, bench.columns[0]));
    assert!(bench
        .state
        .is_column_selected(bench.sheet, bench.columns[1]));
    assert!(
        !bench
            .state
            .is_column_selected(bench.sheet, bench.columns[2]),
        "witness: the neighbor is not selected"
    );
    assert!(bench.center_of(&type_label(ColumnType::Numeric)).is_none());
    bench.click_on(&tr!("column-type"));
    let position = bench
        .center_of(&type_label(ColumnType::Numeric))
        .expect("type menu open");
    bench.image(vec![egui::Event::PointerMoved(position)]);
    for pressed in [true, false] {
        bench.image(vec![egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]);
    }
    assert_eq!(
        bench.actions,
        vec![Action::SetColumnsType {
            columns: bench.columns[..2].to_vec(),
            column_type: ColumnType::Numeric,
        }],
        "a single action, on the two selected columns, not the neighbor"
    );
}

// --- Multiple selection (#159) ------------------------------------------

fn letter(bench: &Bench, index: usize) -> String {
    let role = bench.state.column_meta(bench.columns[index]).role;
    format!(
        "{}({})",
        stokesforge_core::spreadsheet_name(index),
        role_label(role)
    )
}

// --- Column drag to a graph (#160) ---------------------------------------

/// Right edge of the block: a point 1 pt inside the last column (the grip
/// bands extend 3 pt on each side).
fn right_edge(bench: &Bench, last: usize, y: f32) -> egui::Pos2 {
    let letter = letter(bench, last);
    let center = bench.center_of(&letter).expect("letter painted");
    egui::pos2(center.x + DEFAULT_COLUMN_WIDTH / 2.0 - 1.0, y)
}

fn payload_set(bench: &Bench) -> bool {
    egui::DragAndDrop::has_payload_of_type::<ColumnDragPayload>(&bench.context)
}

/// Presses at `start` then drags 30 pt to the right.
fn drag_from(bench: &mut Bench, start: egui::Pos2) {
    bench.image(vec![egui::Event::PointerMoved(start)]);
    bench.image(vec![egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }]);
    for step in 1..=3 {
        bench.image(vec![egui::Event::PointerMoved(
            start + egui::vec2(10.0 * step as f32, 0.0),
        )]);
    }
}

#[test]
fn grabbing_the_edge_of_a_column_block_carries_the_whole_selection() {
    let mut bench = Bench::new();
    bench.state.select_column(bench.sheet, bench.columns[0]);
    bench
        .state
        .extend_column_selection(bench.sheet, bench.columns[1]);
    bench.image(Vec::new());
    let y = bench.center_of("101").expect("cell painted").y;
    let start = right_edge(&bench, 1, y);

    drag_from(&mut bench, start);

    assert!(payload_set(&bench), "the block edge starts the drag");
    let payload =
        egui::DragAndDrop::payload::<ColumnDragPayload>(&bench.context).expect("payload set");
    assert_eq!(payload.sheet, bench.sheet);
    assert_eq!(payload.columns, bench.columns[..2]);
}

#[test]
fn escape_cancels_the_column_drag() {
    let mut bench = Bench::new();
    bench.state.select_column(bench.sheet, bench.columns[0]);
    bench.image(Vec::new());
    let y = bench.center_of("101").unwrap().y;
    let start = right_edge(&bench, 0, y);
    drag_from(&mut bench, start);
    assert!(payload_set(&bench));

    bench.image(vec![egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);

    assert!(!payload_set(&bench));
}

#[test]
fn cells_or_the_middle_of_a_column_do_not_start_the_drag() {
    // A selection of cells does not offer the gesture, even at the edge.
    let mut bench = Bench::new();
    bench.click_on("101");
    let y = bench.center_of("101").unwrap().y;
    let start = right_edge(&bench, 0, y);
    drag_from(&mut bench, start);
    assert!(!payload_set(&bench), "selected cells");

    // A whole column, but far from its edge: the cell drag stays the
    // selection-extending one.
    let mut bench = Bench::new();
    bench.state.select_column(bench.sheet, bench.columns[0]);
    bench.image(Vec::new());
    let middle = bench.center_of("201").expect("cell painted");
    drag_from(&mut bench, middle);
    assert!(!payload_set(&bench), "column middle");
    assert!(
        bench.state.is_selected(bench.sheet, bench.columns[1], 0)
            || bench.state.selection(bench.sheet).is_some(),
        "the drag extended or placed a cell selection"
    );
}

#[test]
fn the_letter_row_keeps_resizing() {
    let mut bench = Bench::new();
    bench.state.select_column(bench.sheet, bench.columns[0]);
    bench.image(Vec::new());
    let letter = bench.center_of(&letter(&bench, 0)).expect("letter painted");
    let start = right_edge(&bench, 0, letter.y);
    drag_from(&mut bench, start);
    assert!(
        !payload_set(&bench),
        "the edge in the letter row resizes, it does not grab"
    );
}

// --- Column width by identifier (#325) ------------------------

/// The letter of the visible column of rank `index` (the list changes with
/// additions and deletions, `bench.columns` does not).
fn visible_letter(bench: &Bench, index: usize) -> String {
    let (id, _, _) = bench.state.visible_columns(bench.sheet)[index].clone();
    format!(
        "{}({})",
        stokesforge_core::spreadsheet_name(index),
        role_label(bench.state.column_meta(id).role)
    )
}

/// Painted width of the visible column of rank `index`: the fill of its
/// letter, which fills the whole cell.
fn painted_width(bench: &Bench, index: usize) -> f32 {
    let center = bench
        .center_of(&visible_letter(bench, index))
        .expect("letter painted");
    bench
        .last_frame
        .as_ref()
        .unwrap()
        .shapes
        .iter()
        .find_map(|painted| match &painted.shape {
            egui::Shape::Rect(rect)
                if (rect.rect.height() - HEADER_SUBROW_HEIGHT).abs() < 0.5
                    && rect.rect.contains(center) =>
            {
                Some(rect.rect.width())
            }
            _ => None,
        })
        .expect("fill of the letter")
}

fn painted_widths(bench: &Bench, count: usize) -> Vec<f32> {
    (0..count).map(|i| painted_width(bench, i)).collect()
}

fn let_frames_pass(bench: &mut Bench) {
    for _ in 0..3 {
        bench.image(Vec::new());
    }
}

/// Applies the actions of the last frame to the state, like the application.
fn apply(bench: &mut Bench) {
    for action in std::mem::take(&mut bench.actions) {
        bench.state.dispatch(action);
    }
}

fn seen_widths(bench: &Bench) -> Vec<Action> {
    bench
        .actions
        .iter()
        .filter(|action| matches!(action, Action::SetColumnWidth { .. }))
        .cloned()
        .collect()
}

/// Resizes the visible column `index` by `delta` points by dragging its right
/// edge, as with the mouse; applies the actions of each frame. Returns the
/// `SetColumnWidth`s seen **during** the drag, then those of the release frame.
fn resize(bench: &mut Bench, index: usize, delta: f32) -> (Vec<Action>, Vec<Action>) {
    let center = bench
        .center_of(&visible_letter(bench, index))
        .expect("letter painted");
    let edge = center.x
        + painted_width(bench, index) / 2.0
        + bench.context.global_style().spacing.item_spacing.x / 2.0;
    let start = egui::pos2(edge, center.y);
    let mut during = Vec::new();
    bench.image(vec![egui::Event::PointerMoved(start)]);
    bench.image(vec![egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }]);
    during.extend(seen_widths(bench));
    for step in 1..=3 {
        let x = start.x + delta * step as f32 / 3.0;
        bench.image(vec![egui::Event::PointerMoved(egui::pos2(x, start.y))]);
        during.extend(seen_widths(bench));
        apply(bench);
    }
    bench.image(vec![egui::Event::PointerButton {
        pos: egui::pos2(start.x + delta, start.y),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    let end = seen_widths(bench);
    apply(bench);
    let_frames_pass(bench);
    (during, end)
}

fn nearly_equal(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.6
}

/// The dragged edge of a column pushes its width only on release, and it is the
/// painted width.
#[test]
fn a_manual_resize_sends_the_width_at_the_end_only() {
    let mut bench = Bench::new();
    let before = painted_width(&bench, 1);
    let (during, end) = resize(&mut bench, 1, 30.0);
    assert!(during.is_empty(), "nothing during the drag: {during:?}");
    let [Action::SetColumnWidth { column, width }] = end.as_slice() else {
        panic!("one width on release, saw {end:?}");
    };
    assert_eq!(*column, bench.columns[1]);
    assert!(
        nearly_equal(*width, before + 30.0),
        "{width} for {}",
        before + 30.0
    );
    assert_eq!(bench.state.column_width(bench.columns[1]), Some(*width));
}

/// A width set on B, then Add Column: A, B and C keep theirs, the new one takes
/// the default width. Witness: storage by position.
#[test]
fn each_column_width_survives_adding_a_column() {
    let mut bench = Bench::new();
    resize(&mut bench, 1, 30.0);
    let before = painted_widths(&bench, 3);
    assert!(before[1] > before[0] + 20.0, "B is widened: {before:?}");

    bench
        .state
        .dispatch(Action::AddColumn { sheet: bench.sheet });
    let_frames_pass(&mut bench);

    let after = painted_widths(&bench, 4);
    for i in 0..3 {
        assert!(
            nearly_equal(after[i], before[i]),
            "column {i}: {after:?} / {before:?}"
        );
    }
    assert!(
        nearly_equal(after[3], DEFAULT_COLUMN_WIDTH),
        "the new column takes the default width: {after:?}"
    );
}

/// Delete B then Ctrl+Z: B and its neighbors get their width back; in between,
/// A and C keep theirs, even when a new column brings back the same number of
/// columns (the list, for its part, has changed).
#[test]
fn delete_then_undo_gives_the_column_and_its_neighbors_their_width_back() {
    let mut bench = Bench::new();
    resize(&mut bench, 0, 12.0);
    resize(&mut bench, 1, 30.0);
    let before = painted_widths(&bench, 3);

    bench.state.select_column(bench.sheet, bench.columns[1]);
    bench
        .state
        .dispatch(Action::DeleteSelectedCells { sheet: bench.sheet });
    let_frames_pass(&mut bench);
    let after = painted_widths(&bench, 2);
    assert!(
        nearly_equal(after[0], before[0]),
        "A: {after:?} / {before:?}"
    );
    assert!(
        nearly_equal(after[1], before[2]),
        "C: {after:?} / {before:?}"
    );

    // A new column: two columns become three, the same quantity as before the
    // deletion, but not the same list.
    bench
        .state
        .dispatch(Action::AddColumn { sheet: bench.sheet });
    let_frames_pass(&mut bench);
    let with_new_column = painted_widths(&bench, 3);
    assert!(
        nearly_equal(with_new_column[0], before[0]) && nearly_equal(with_new_column[1], before[2]),
        "{with_new_column:?}"
    );
    assert!(
        nearly_equal(with_new_column[2], DEFAULT_COLUMN_WIDTH),
        "{with_new_column:?}"
    );

    bench.state.dispatch(Action::Undo);
    bench.state.dispatch(Action::Undo);
    let_frames_pass(&mut bench);
    let restored = painted_widths(&bench, 3);
    for i in 0..3 {
        assert!(
            nearly_equal(restored[i], before[i]),
            "column {i}: {restored:?} / {before:?}"
        );
    }
}

// --- Reset to the default width (#330) ------------------------------

/// Painted width of the gutter: the fill of the "#".
fn painted_gutter_width(bench: &Bench) -> f32 {
    let center = bench.center_of("#").expect("'#' painted");
    bench
        .last_frame
        .as_ref()
        .unwrap()
        .shapes
        .iter()
        .find_map(|painted| match &painted.shape {
            egui::Shape::Rect(rect)
                if (rect.rect.height() - HEADER_SUBROW_HEIGHT).abs() < 0.5
                    && rect.rect.contains(center) =>
            {
                Some(rect.rect.width())
            }
            _ => None,
        })
        .expect("fill of '#'")
}

/// Drags the right edge of the gutter by `delta` points, as with the mouse.
fn resize_gutter(bench: &mut Bench, delta: f32) {
    let center = bench.center_of("#").expect("'#' painted");
    let edge = center.x
        + painted_gutter_width(bench) / 2.0
        + bench.context.global_style().spacing.item_spacing.x / 2.0;
    let start = egui::pos2(edge, center.y);
    bench.image(vec![egui::Event::PointerMoved(start)]);
    bench.image(vec![egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }]);
    for step in 1..=3 {
        let x = start.x + delta * step as f32 / 3.0;
        bench.image(vec![egui::Event::PointerMoved(egui::pos2(x, start.y))]);
        apply(bench);
    }
    bench.image(vec![egui::Event::PointerButton {
        pos: egui::pos2(start.x + delta, start.y),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    apply(bench);
    let_frames_pass(bench);
}

/// B widened by 40 then reset: it returns to 54, A and C keep theirs. Witness:
/// leaving the stored widths out of the layout key (`TableColumn::initial` is
/// then ignored, B stays wide).
#[test]
fn resetting_a_column_to_default_does_not_touch_the_others() {
    let mut bench = Bench::new();
    resize(&mut bench, 0, 12.0);
    resize(&mut bench, 1, 40.0);
    resize(&mut bench, 2, 20.0);
    let before = painted_widths(&bench, 3);
    assert!(before[1] > 90.0, "B is widened: {before:?}");

    bench.state.dispatch(Action::ResetColumnWidths {
        columns: vec![bench.columns[1]],
    });
    let_frames_pass(&mut bench);

    let after = painted_widths(&bench, 3);
    assert!(nearly_equal(after[1], DEFAULT_COLUMN_WIDTH), "B: {after:?}");
    assert!(
        nearly_equal(after[0], before[0]),
        "A: {after:?} / {before:?}"
    );
    assert!(
        nearly_equal(after[2], before[2]),
        "C: {after:?} / {before:?}"
    );
}

/// Widening a column by hand does not bring the gutter back to 90: it keeps
/// the width it had been given. Witness: not remembering the rendered width of
/// the gutter.
#[test]
fn a_column_drag_keeps_the_gutter_width() {
    let mut bench = Bench::new();
    resize_gutter(&mut bench, 30.0);
    let wide = painted_gutter_width(&bench);
    assert!(
        nearly_equal(wide, ROW_NUMBER_COLUMN_WIDTH + 30.0),
        "dragged gutter: {wide}"
    );
    resize(&mut bench, 1, 40.0);
    assert!(
        nearly_equal(painted_gutter_width(&bench), wide),
        "gutter after the drag: {}",
        painted_gutter_width(&bench)
    );
    // Resetting a column does not touch it either.
    bench.state.dispatch(Action::ResetColumnWidths {
        columns: vec![bench.columns[1]],
    });
    let_frames_pass(&mut bench);
    assert!(nearly_equal(painted_gutter_width(&bench), wide));
    // The whole worksheet brings it back to 90, without recording it.
    resize(&mut bench, 1, 40.0);
    forget_gutter_width(&bench.context, bench.sheet);
    bench.state.dispatch(Action::ResetColumnWidths {
        columns: bench.columns.clone(),
    });
    let_frames_pass(&mut bench);
    assert!(nearly_equal(
        painted_gutter_width(&bench),
        ROW_NUMBER_COLUMN_WIDTH
    ));
    assert!(bench.state.snapshot().column_widths.is_empty());
}

/// Opens the right-click of the letter `index` and returns the painted menu.
fn open_letter_menu(bench: &mut Bench, index: usize) -> Vec<MenuEntry> {
    bench.context.enable_accesskit();
    bench.image(Vec::new());
    bench.click_button(
        &visible_letter(bench, index),
        egui::PointerButton::Secondary,
    );
    read_menu(bench)
}

/// The entry follows Role ▸; grayed out as long as no targeted column has a
/// stored width, active afterwards, and pushes the action on the target.
/// Proven witness: `add_enabled(true, …)` (red).
#[test]
fn the_reset_entry_follows_role_and_is_grayed_out_without_a_width() {
    let mut bench = Bench::new();
    let menu = open_letter_menu(&mut bench, 1);
    let (_, active, _) = menu_entry(&menu, &tr!("action-reset-column-widths"));
    assert!(!active, "nothing to reset: grayed out");
    let y = |label: String| menu_entry(&menu, &label).2.y;
    assert!(
        y(tr!("column-role")) < y(tr!("action-reset-column-widths")),
        "{menu:#?}"
    );

    let mut bench = Bench::new();
    resize(&mut bench, 1, 30.0);
    let b = bench.columns[1];
    let menu = open_letter_menu(&mut bench, 1);
    assert!(menu_entry(&menu, &tr!("action-reset-column-widths")).1);
    bench.click_on(&tr!("action-reset-column-widths"));
    assert!(
        bench
            .seen
            .contains(&Action::ResetColumnWidths { columns: vec![b] }),
        "{:?}",
        bench.seen
    );
}

/// A selection of columns is handled as a whole: A and B, only one of which has
/// a width, go together. Proven witness: targeting only the clicked column
/// (red).
#[test]
fn the_reset_handles_the_whole_selection() {
    let mut bench = Bench::new();
    resize(&mut bench, 1, 30.0);
    let (sheet, a, b) = (bench.sheet, bench.columns[0], bench.columns[1]);
    bench.state.select_column(sheet, a);
    bench.state.toggle_column_selection(sheet, b);
    bench.image(Vec::new());
    open_letter_menu(&mut bench, 0);
    bench.click_on(&tr!("action-reset-column-widths"));
    assert!(
        bench.seen.contains(&Action::ResetColumnWidths {
            columns: vec![a, b]
        }),
        "{:?}",
        bench.seen
    );
}

fn read_menu(bench: &Bench) -> Vec<MenuEntry> {
    let update = bench
        .last_frame
        .as_ref()
        .unwrap()
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("accesskit enabled by `open_move`");
    update
        .nodes
        .iter()
        .filter_map(|(_, node)| {
            let label = node.label()?.to_string();
            let label = label.strip_suffix(" ⏵").unwrap_or(&label).to_string();
            let bounds = node.bounds()?;
            Some((
                label,
                !node.is_disabled(),
                egui::pos2(
                    ((bounds.x0 + bounds.x1) / 2.0) as f32,
                    ((bounds.y0 + bounds.y1) / 2.0) as f32,
                ),
            ))
        })
        .collect()
}

/// Right-click on the letter of the visible column `index`, then opening of
/// `Move ▸`: returns the painted menu (main and submenu).
fn open_move(bench: &mut Bench, index: usize) -> Vec<MenuEntry> {
    bench.context.enable_accesskit();
    bench.image(Vec::new());
    bench.click_button(
        &visible_letter(bench, index),
        egui::PointerButton::Secondary,
    );
    bench.click_on(&tr!("column-move"));
    read_menu(bench)
}

/// The width follows its column: B (set) and A (set) swap places, each keeps
/// its own. Witness: storage by position.
#[test]
fn the_width_follows_the_moved_column() {
    let mut bench = Bench::new();
    resize(&mut bench, 0, 12.0);
    resize(&mut bench, 1, 30.0);
    let before = painted_widths(&bench, 3);
    assert!(!nearly_equal(before[0], before[1]), "two distinct widths");

    open_move(&mut bench, 1);
    bench.click_on(&tr!("action-move-columns-left"));
    for action in std::mem::take(&mut bench.seen) {
        bench.state.dispatch(action);
    }
    let_frames_pass(&mut bench);

    let order: Vec<NodeId> = bench
        .state
        .visible_columns(bench.sheet)
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    assert_eq!(
        order,
        vec![bench.columns[1], bench.columns[0], bench.columns[2]]
    );
    let after = painted_widths(&bench, 3);
    assert!(
        nearly_equal(after[0], before[1]),
        "B first: {after:?} / {before:?}"
    );
    assert!(
        nearly_equal(after[1], before[0]),
        "A second: {after:?} / {before:?}"
    );
    assert!(
        nearly_equal(after[2], before[2]),
        "C: {after:?} / {before:?}"
    );
}

// --- Row drag to a graph (#166) ------------------------------------

fn row_payload_set(bench: &Bench) -> bool {
    egui::DragAndDrop::has_payload_of_type::<RowDragPayload>(&bench.context)
}

/// Gives an x' value to the first column of the bench.
fn set_x_prime(bench: &mut Bench, text: &str) {
    bench
        .state
        .begin_header_edit(bench.columns[0], HeaderField::XPrime);
    if let Some(edit) = bench.state.header_editing_mut() {
        edit.buffer = text.to_string();
    }
    bench.state.commit_header_edit();
}

/// A point 1 pt above the bottom edge of row `row`, in the middle of column
/// `column`.
fn bottom_edge(bench: &Bench, cell: &str) -> egui::Pos2 {
    let center = bench.center_of(cell).expect("cell painted");
    egui::pos2(center.x, center.y + ROW_HEIGHT / 2.0 - 1.0)
}

#[test]
fn grabbing_the_edge_of_a_row_block_carries_the_whole_selection() {
    let mut bench = Bench::new();
    set_x_prime(&mut bench, "5");
    bench.state.select_row(bench.sheet, 0);
    bench.state.extend_row_selection(bench.sheet, 1);
    bench.image(Vec::new());
    bench.image(Vec::new());
    let start = bottom_edge(&bench, "202");

    drag_from(&mut bench, start);

    assert!(row_payload_set(&bench), "the block edge starts the drag");
    assert!(!payload_set(&bench), "this is not a column drag");
    let payload =
        egui::DragAndDrop::payload::<RowDragPayload>(&bench.context).expect("payload set");
    assert_eq!(
        (payload.sheet, payload.rows.clone()),
        (bench.sheet, vec![0, 1])
    );
}

#[test]
fn escape_cancels_the_row_drag() {
    let mut bench = Bench::new();
    set_x_prime(&mut bench, "5");
    bench.state.select_row(bench.sheet, 0);
    bench.image(Vec::new());
    bench.image(Vec::new());
    let start = bottom_edge(&bench, "201");
    drag_from(&mut bench, start);
    assert!(row_payload_set(&bench));

    bench.image(vec![egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);

    assert!(!row_payload_set(&bench));
}

#[test]
fn without_an_x_prime_row_or_far_from_the_edge_the_row_drag_does_not_exist() {
    // Without an x' value: the gesture is not offered, even at the edge.
    let mut bench = Bench::new();
    bench.state.select_row(bench.sheet, 0);
    bench.image(Vec::new());
    bench.image(Vec::new());
    let start = bottom_edge(&bench, "201");
    drag_from(&mut bench, start);
    assert!(!row_payload_set(&bench), "without x'");

    // With x', but in the middle of the row: it is the selection extension.
    let mut bench = Bench::new();
    set_x_prime(&mut bench, "5");
    bench.state.select_row(bench.sheet, 0);
    bench.image(Vec::new());
    bench.image(Vec::new());
    let middle = bench.center_of("201").expect("cell painted");
    drag_from(&mut bench, middle);
    assert!(!row_payload_set(&bench), "row middle");
}

/// A fast drag: the pointer leaves the band and crosses other cells from the
/// first movement frame. The selection extension on hover must not undo the row
/// selection before the drag starts.
#[test]
fn a_fast_row_drag_keeps_the_selection_and_carries_the_rows() {
    let mut bench = Bench::new();
    set_x_prime(&mut bench, "5");
    bench.state.select_row(bench.sheet, 0);
    bench.image(Vec::new());
    bench.image(Vec::new());
    let start = bottom_edge(&bench, "201");
    bench.image(vec![egui::Event::PointerMoved(start)]);
    bench.image(vec![egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }]);
    for step in 1..=4 {
        bench.image(vec![egui::Event::PointerMoved(
            start + egui::vec2(60.0 * step as f32, 25.0 * step as f32),
        )]);
    }
    assert!(row_payload_set(&bench), "the fast drag started");
}

/// The user's complete gesture: click on the row number, then grab the bottom
/// edge of the selected row.
#[test]
fn click_on_the_row_number_then_grab_the_edge() {
    let mut bench = Bench::new();
    set_x_prime(&mut bench, "5");
    bench.click_on("2");
    assert!(bench.state.is_row_selected(bench.sheet, 1));
    bench.image(Vec::new());
    let start = bottom_edge(&bench, "202");
    drag_from(&mut bench, start);
    assert!(row_payload_set(&bench));
}

/// During the row drag, hovering other cells does not replace the row
/// selection by a cell selection.
#[test]
fn the_row_drag_keeps_the_row_selection() {
    let mut bench = Bench::new();
    set_x_prime(&mut bench, "5");
    bench.state.select_row(bench.sheet, 1);
    bench.image(Vec::new());
    bench.image(Vec::new());
    let start = bottom_edge(&bench, "202");
    bench.image(vec![egui::Event::PointerMoved(start)]);
    bench.image(vec![egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }]);
    let target = bench.center_of("303").expect("cell painted");
    for step in 1..=4 {
        let t = step as f32 / 4.0;
        bench.image(vec![egui::Event::PointerMoved(start.lerp(target, t))]);
        bench.image(Vec::new());
    }
    assert!(row_payload_set(&bench));
    assert!(
        bench.state.is_row_selected(bench.sheet, 1),
        "the row stays selected during the drag"
    );
}

/// Same guarantee for a column drag.
#[test]
fn the_column_drag_keeps_the_column_selection() {
    let mut bench = Bench::new();
    bench.state.select_column(bench.sheet, bench.columns[0]);
    bench.image(Vec::new());
    let y = bench.center_of("101").expect("cell painted").y;
    let start = right_edge(&bench, 0, y);
    bench.image(vec![egui::Event::PointerMoved(start)]);
    bench.image(vec![egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }]);
    let target = bench.center_of("303").expect("cell painted");
    for step in 1..=4 {
        let t = step as f32 / 4.0;
        bench.image(vec![egui::Event::PointerMoved(start.lerp(target, t))]);
        bench.image(Vec::new());
    }
    assert!(payload_set(&bench));
    assert!(bench
        .state
        .is_column_selected(bench.sheet, bench.columns[0]));
}

// --- "?" help of the F(x)= cell (#404) ---------------------------------

/// The centers of the images (icons) published through accesskit in the
/// last frame.
fn image_centers(bench: &Bench) -> Vec<egui::Pos2> {
    let update = bench
        .last_frame
        .as_ref()
        .unwrap()
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("accesskit enabled");
    update
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == egui::accesskit::Role::Image)
        .filter_map(|(_, node)| {
            let bounds = node.bounds()?;
            Some(egui::pos2(
                ((bounds.x0 + bounds.x1) / 2.0) as f32,
                ((bounds.y0 + bounds.y1) / 2.0) as f32,
            ))
        })
        .collect()
}

/// The bounds of the text field being edited, from the accessibility tree.
fn edited_field_bounds(bench: &Bench) -> egui::Rect {
    let update = bench
        .last_frame
        .as_ref()
        .unwrap()
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("accesskit enabled");
    let bounds = update
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == egui::accesskit::Role::TextInput)
        .filter_map(|(_, node)| node.bounds())
        .next()
        .expect("the edited field");
    egui::Rect::from_min_max(
        egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
        egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
    )
}

/// The painted fill of the letter of visible column `index`: the whole cell.
fn letter_fill(bench: &Bench, index: usize) -> egui::Rect {
    let center = bench
        .center_of(&visible_letter(bench, index))
        .expect("letter painted");
    bench
        .last_frame
        .as_ref()
        .unwrap()
        .shapes
        .iter()
        .find_map(|painted| match &painted.shape {
            egui::Shape::Rect(rect)
                if (rect.rect.height() - HEADER_SUBROW_HEIGHT).abs() < 0.5
                    && rect.rect.contains(center) =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
        .expect("fill of the letter")
}

/// The first column's F(x)= cell edited in a bench whose columns 0 and 1 were
/// resized by `widths`; returns the bench, the icon and the field's bounds.
fn formula_edit_with_widths(widths: [f32; 2]) -> (Bench, egui::Pos2, egui::Rect) {
    let mut bench = Bench::new();
    bench.context.enable_accesskit();
    resize(&mut bench, 0, widths[0]);
    resize(&mut bench, 1, widths[1]);
    let column = bench.columns[0];
    bench.state.begin_header_edit(column, HeaderField::Formula);
    for _ in 0..4 {
        bench.image(Vec::new());
    }
    let field = edited_field_bounds(&bench);
    let icon = image_centers(&bench)
        .into_iter()
        .find(|c| c.x > field.right() && (c.y - field.center().y).abs() < 6.0)
        .expect("the icon right of the cell");
    (bench, icon, field)
}

/// #410: the icon sits on the neighbouring cell, right after its left edge,
/// whatever the widths of the edited column and of the next one.
#[test]
fn the_help_icon_starts_at_the_left_edge_of_the_next_cell() {
    for widths in [[-10.0, 0.0], [20.0, 0.0], [0.0, 25.0], [30.0, -15.0]] {
        let (bench, icon, field) = formula_edit_with_widths(widths);
        let next = letter_fill(&bench, 1);
        let left = icon.x - stokesforge_widgets::icons::ICON_SIZE / 2.0;
        assert!(
            (left - (next.left() + crate::column_formula_help::GAP)).abs() < 1.0,
            "{widths:?}: icon left {left}, next cell {next:?}"
        );
        assert!(left > field.right() + 1.0, "off the separator: {widths:?}");
    }
}

/// #410: the icon is centred on the F(x)= row, in a layer above the grid.
#[test]
fn the_help_icon_is_centred_on_the_row_above_the_grid() {
    let (bench, icon, field) = formula_edit_with_widths([0.0, 0.0]);
    assert!(
        (icon.y - field.center().y).abs() <= 1.0,
        "{icon:?} {field:?}"
    );
    let layer = bench.context.layer_id_at(icon).expect("a layer");
    assert_eq!(layer.order, egui::Order::Foreground, "above the grid");
}

/// #410: the last column has no neighbour; the icon starts at its right edge.
#[test]
fn the_help_icon_of_the_last_column_starts_at_its_right_edge() {
    let mut bench = Bench::new();
    bench.context.enable_accesskit();
    let last = bench.columns.len() - 1;
    let column = bench.columns[last];
    bench.state.begin_header_edit(column, HeaderField::Formula);
    for _ in 0..4 {
        bench.image(Vec::new());
    }
    let cell = letter_fill(&bench, last);
    let field = edited_field_bounds(&bench);
    let icon = image_centers(&bench)
        .into_iter()
        .find(|c| c.x > cell.right() && (c.y - field.center().y).abs() < 6.0)
        .expect("the icon past the last column");
    let left = icon.x - stokesforge_widgets::icons::ICON_SIZE / 2.0;
    let spacing = bench.context.global_style().spacing.item_spacing.x;
    assert!(
        (left - (cell.right() + spacing + crate::column_formula_help::GAP)).abs() < 1.0,
        "icon left {left}, cell {cell:?}"
    );
}

fn wide_bench(columns: u32, all_header_rows: bool) -> Bench {
    let mut bench = Bench::with_shape(columns, 200, |c, r| f64::from(c * 100 + r));
    bench.size = egui::vec2(1920.0, 1080.0);
    bench.state.dispatch(Action::SetWorkbookHeaderDefaults {
        metadata: all_header_rows,
        x_prime: all_header_rows,
    });
    bench
        .state
        .dispatch(Action::SetWorkbookResultsRowDefault(all_header_rows));
    bench.image(Vec::new());
    bench
}

// ---- #534: column virtualization and keyboard follow ----

/// Ranks of the visible columns whose letter is painted in the last frame.
fn painted_letters(bench: &Bench) -> Vec<usize> {
    let texts: std::collections::HashSet<String> = bench.texts().into_iter().collect();
    let count = bench.state.visible_columns(bench.sheet).len();
    (0..count)
        .filter(|index| texts.contains(&visible_letter(bench, *index)))
        .collect()
}

/// Painted cell of the letter of the visible column `index`.
fn letter_rect(bench: &Bench, index: usize) -> Option<egui::Rect> {
    let center = bench.center_of(&visible_letter(bench, index))?;
    bench
        .last_frame
        .as_ref()
        .unwrap()
        .shapes
        .iter()
        .find_map(|painted| match &painted.shape {
            egui::Shape::Rect(rect)
                if (rect.rect.height() - HEADER_SUBROW_HEIGHT).abs() < 0.5
                    && rect.rect.contains(center) =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
}

/// Right edge of the grid's viewport in the bench: the vertical bar's strip is
/// reserved on the right.
fn viewport_right(bench: &Bench) -> f32 {
    bench.size.x - theme::scroll_bar_allocated_width()
}

/// Scrolls the grid horizontally by `delta` points (positive: towards the
/// last column) with the wheel, then lets the smooth scrolling finish.
fn scroll_right_by(bench: &mut Bench, delta: f32) {
    bench.image(vec![egui::Event::PointerMoved(egui::pos2(400.0, 300.0))]);
    bench.image(vec![egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(-delta, 0.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    }]);
    for _ in 0..60 {
        bench.image(Vec::new());
    }
}

/// #681: a header field edited in the right margin column (one column beyond
/// the viewport, under a positive clip, so out of sight) comes back when typed
/// into: the grid scrolls horizontally to its column and does not move
/// vertically. Witness: no `follow_edit`, or one that follows on a buffer
/// change only (the keys of the next test).
#[test]
fn typing_in_a_header_field_beyond_the_right_edge_brings_its_column_into_view() {
    let mut bench = wide_bench(1000, true);
    scroll_right_by(&mut bench, 2000.0);
    // The last column whose letter is painted straddles the right edge of the
    // viewport; the next one is the right margin column, wholly out of sight.
    let last = *painted_letters(&bench).last().expect("painted columns");
    let edge = letter_fill(&bench, last);
    assert!(edge.right() >= viewport_right(&bench), "{edge:?}");
    let margin = last + 1;
    bench
        .state
        .begin_header_edit(bench.columns[margin], HeaderField::XPrime);
    for _ in 0..4 {
        bench.image(Vec::new());
    }
    assert!(bench.state.header_editing().is_some(), "the edit is open");
    // A cell near the middle of the view: it moves with any vertical scroll
    // and stays painted after the small horizontal one.
    let probe = bench
        .texts()
        .into_iter()
        .filter(|text| text.len() >= 3 && text.chars().all(|c| c.is_ascii_digit()))
        .find(|text| {
            bench
                .center_of(text)
                .is_some_and(|at| at.x > 700.0 && at.x < 1000.0 && at.y > 100.0)
        })
        .expect("a cell near the middle of the view");
    let rows = bench.center_of(&probe).map(|at| at.y);
    assert!(rows.is_some(), "the probe cell is painted");
    bench.image(vec![egui::Event::Text("abc".to_owned())]);
    for _ in 0..10 {
        bench.image(Vec::new());
    }
    let typed = bench.state.header_editing().map(|edit| edit.buffer.clone());
    assert!(
        typed
            .as_deref()
            .is_some_and(|buffer| buffer.contains("abc")),
        "the keys reached the field: {typed:?}"
    );
    let cell = letter_fill(&bench, margin);
    assert!(
        cell.right() <= viewport_right(&bench) + 1.0
            && cell.right() > viewport_right(&bench) - 12.0,
        "the column ends on the right edge: {cell:?}"
    );
    assert_eq!(
        bench.center_of(&probe).map(|at| at.y),
        rows,
        "no vertical move"
    );
}

/// At offset 0 of a 1000-column worksheet only the visible columns (and one
/// margin column) are painted: no letter of column 1000. Not a witness of the
/// table's content (egui does not emit a text outside the clip rectangle, so
/// it stays green with every column in the table): the widget count below is.
#[test]
fn a_wide_sheet_paints_only_its_visible_columns() {
    let bench = wide_bench(1000, false);
    let painted = painted_letters(&bench);
    let visible = (bench.size.x / (DEFAULT_COLUMN_WIDTH + 8.0)) as usize;
    assert!(
        painted.len() > 10,
        "the visible columns are there: {painted:?}"
    );
    assert!(
        painted.len() <= visible + 3,
        "{} columns painted for about {visible} visible",
        painted.len()
    );
    assert_eq!(painted[0], 0);
    assert!(!painted.contains(&999), "column 1000 is not painted");
    // The cells follow: the first row of column 1000 is not painted either.
    assert!(bench.center_of("100001").is_none());
}

/// Scrolled to the far right: the last column is painted at the edge (the
/// content is exactly as wide as the sum of the widths), a double click on its
/// cell edits it, a click on its letter selects it. Witness: a window computed
/// without the offset, or a wrong spacer width.
#[test]
fn scrolled_to_the_far_right_the_last_column_is_reachable() {
    let mut bench = wide_bench(1000, false);
    scroll_right_by(&mut bench, 1.0e7);
    let painted = painted_letters(&bench);
    assert_eq!(painted.last(), Some(&999), "{painted:?}");
    assert!(!painted.contains(&0));
    let rect = letter_rect(&bench, 999).expect("fill of the last letter");
    assert!(
        (rect.right() - viewport_right(&bench)).abs() < 12.0,
        "the last column ends at the edge of the viewport: {} for {}",
        rect.right(),
        viewport_right(&bench)
    );
    bench.click_on("100001");
    bench.click_on("100001");
    let edit = bench.state.editing().expect("the cell opens its editor");
    assert_eq!((edit.column, edit.row), (bench.columns[999], 0));
    bench.click_on(&visible_letter(&bench, 999));
    assert!(bench
        .state
        .is_column_selected(bench.sheet, bench.columns[999]));
}

/// A column resized after a horizontal scroll sends its own width: the
/// table ranks are shifted by the window and the left spacer. Witness: ranks
/// taken from the first painted column.
#[test]
fn a_resize_after_a_horizontal_scroll_targets_the_right_column() {
    let mut bench = wide_bench(1000, false);
    scroll_right_by(&mut bench, 20000.0);
    let painted = painted_letters(&bench);
    assert!(painted[0] > 100, "scrolled: {painted:?}");
    let target = painted[3];
    let before = painted_width(&bench, target);
    let (during, end) = resize(&mut bench, target, 30.0);
    assert!(during.is_empty(), "nothing during the drag: {during:?}");
    let [Action::SetColumnWidth { column, width }] = end.as_slice() else {
        panic!("one width on release, saw {end:?}");
    };
    assert_eq!(*column, bench.columns[target]);
    assert!(nearly_equal(*width, before + 30.0), "{width}");
}

/// A selected block that runs past the painted window has no grip band at the
/// window's border, only at its real ends. Witness: extents taken as block
/// edges.
#[test]
fn a_selected_block_has_no_grip_band_at_the_edge_of_the_window() {
    let bench = Bench::with_shape(8, 0, |_, _| 0.0);
    let ids = &bench.columns;
    let extents: Vec<ColumnExtent> = ids[2..6]
        .iter()
        .enumerate()
        .map(|(i, id)| (*id, 100.0 * i as f32, 100.0 * i as f32 + 90.0))
        .collect();
    // Selected 0..=7: the block continues on both sides of the window.
    assert!(column_grip_bands(&extents, ids, (true, true), 20.0, 200.0).is_empty());
    // It ends inside the window on the right only.
    let bands = column_grip_bands(&extents, &ids[..4], (true, false), 20.0, 200.0);
    assert_eq!(bands.len(), 1);
    assert_eq!(bands[0].center().x, 190.0);
    // Not selected: nothing.
    assert!(column_grip_bands(&extents, &[], (false, false), 20.0, 200.0).is_empty());
}

/// The free area after the last column exists only when the last column is
/// painted. Witness: the right edge of the last painted column taken as the
/// last column's.
#[test]
fn the_blank_column_target_needs_the_last_column_painted() {
    let widths = [54.0; 10];
    let extents = [(NodeId::from_raw(1), 10.0, 64.0)];
    let inside = ColumnWindow::spanning(&widths, 8.0, 2, 5);
    assert_eq!(last_column_right(&inside, &extents, 0.0), None);
    let at_the_end = ColumnWindow::spanning(&widths, 8.0, 7, 10);
    assert_eq!(last_column_right(&at_the_end, &extents, 0.0), Some(64.0));
}

/// The window and the spacers: the row is as wide as with every column.
#[test]
fn the_window_and_its_spacers_keep_the_content_width() {
    let widths: Vec<f32> = (0..50).map(|i| 40.0 + i as f32).collect();
    let (spacing, gutter) = (8.0, 90.0);
    let whole = gutter + spacing + widths.iter().map(|w| w + spacing).sum::<f32>() - spacing;
    for view in [
        (0.0, 300.0),
        (500.0, 900.0),
        (1.0e6, 1.0e6 + 300.0),
        (-50.0, -10.0),
    ] {
        let window = column_window(&widths, spacing, gutter, view);
        assert!(window.end > window.start);
        let shown: f32 = widths[window.start..window.end].iter().sum::<f32>()
            + spacing * (window.end - window.start - 1) as f32;
        let mut total = gutter + spacing + shown;
        if window.start > 0 {
            total += spacing + window.left;
        }
        if window.end < window.total {
            total += spacing + window.right;
        }
        assert!(
            (total - whole).abs() < 0.01,
            "{view:?}: {total} for {whole}"
        );
    }
}

/// The least scroll that shows a range.
#[test]
fn follow_offset_scrolls_just_enough() {
    assert_eq!(follow_offset(100.0, 300.0, 150.0, 200.0), None);
    assert_eq!(follow_offset(100.0, 300.0, 350.0, 450.0), Some(150.0));
    assert_eq!(follow_offset(100.0, 300.0, 50.0, 90.0), Some(50.0));
    assert_eq!(follow_offset(100.0, 300.0, 100.0, 140.0), None);
    assert_eq!(follow_offset(0.0, 0.0, 10.0, 20.0), None);
}

/// Text of the first-row cell of the visible column `index` in `wide_bench`.
fn cell_text_of(index: usize) -> String {
    format!("{}", (index + 1) * 100 + 1)
}

/// → from the last fully visible column scrolls so that the next column is
/// fully visible. Witness: drop the call to `follow_cursor`.
#[test]
fn the_right_arrow_scrolls_to_the_next_column() {
    let mut bench = wide_bench(1000, false);
    let last = *painted_letters(&bench)
        .iter()
        .rfind(|index| {
            letter_rect(&bench, **index).is_some_and(|rect| rect.right() <= viewport_right(&bench))
        })
        .unwrap();
    bench.click_on(&cell_text_of(last));
    bench.press_key(egui::Key::ArrowRight, egui::Modifiers::NONE);
    for _ in 0..3 {
        bench.image(Vec::new());
    }
    assert_eq!(
        bench.cursor(),
        Some(GridCursor::Data(bench.columns[last + 1], 0))
    );
    let rect = letter_rect(&bench, last + 1).expect("the new active column is painted");
    assert!(
        rect.left() >= 0.0 && rect.right() <= viewport_right(&bench) + 0.5,
        "fully visible: {rect:?}"
    );
}

/// Tab on the last column adds a column and the grid scrolls to it. Witness:
/// same.
#[test]
fn tab_on_the_last_column_scrolls_to_the_new_column() {
    let mut bench = wide_bench(1000, false);
    scroll_right_by(&mut bench, 1.0e7);
    bench.click_on(&cell_text_of(999));
    for _ in 0..3 {
        bench.image(Vec::new());
    }
    bench.tab();
    let added: Vec<Action> = bench
        .seen
        .iter()
        .filter(|action| matches!(action, Action::AddColumnAndSelect { .. }))
        .cloned()
        .collect();
    assert_eq!(added.len(), 1, "Tab on the last column adds a column");
    bench.state.dispatch(added[0].clone());
    for _ in 0..6 {
        bench.image(Vec::new());
    }
    assert_eq!(bench.state.visible_columns(bench.sheet).len(), 1001);
    let rect = letter_rect(&bench, 1000).expect("the new column is painted");
    assert!(
        rect.left() >= 0.0 && rect.right() <= viewport_right(&bench) + 0.5,
        "fully visible: {rect:?}"
    );
}

/// A click on a partly visible column selects its cell and does not scroll.
/// Witness: follow whatever armed the move.
#[test]
fn a_click_does_not_scroll_the_grid() {
    let mut bench = wide_bench(1000, false);
    let partly = painted_letters(&bench)
        .into_iter()
        .find(|index| {
            letter_rect(&bench, *index).is_some_and(|rect| {
                rect.left() < viewport_right(&bench) - 6.0
                    && rect.right() > viewport_right(&bench) + 4.0
            })
        })
        .expect("a column cut by the right edge");
    let rect = letter_rect(&bench, partly).unwrap();
    let y = bench.center_of("101").unwrap().y;
    let first_before = bench.center_of(&visible_letter(&bench, 0)).unwrap();
    click_at(&mut bench, egui::pos2(rect.left() + 3.0, y));
    for _ in 0..4 {
        bench.image(Vec::new());
    }
    assert_eq!(
        bench.cursor(),
        Some(GridCursor::Data(bench.columns[partly], 0))
    );
    assert_eq!(
        bench.center_of(&visible_letter(&bench, 0)),
        Some(first_before),
        "no scroll"
    );
}

// ---- #535: dragging a selection past the edge of the grid ----------------

/// Table of `column_at` cases: widths 100 / 50 / 80, spacing 8, gutter 40.
/// The first column starts at 48 (gutter + spacing), the spacing after a
/// column belongs to it. Witness: spacing ignored moves every border by 8.
#[test]
fn column_at_is_the_inverse_of_column_x_range() {
    let widths = [100.0, 50.0, 80.0];
    let (gutter, spacing) = (40.0, 8.0);
    for (x, expected) in [
        (-5.0, 0),
        (0.0, 0),
        (30.0, 0),
        (48.0, 0),
        (155.9, 0),
        (156.0, 1),
        (213.9, 1),
        (214.0, 2),
        (301.9, 2),
        (302.0, 2),
        (1.0e6, 2),
        (f32::NAN, 0),
    ] {
        assert_eq!(column_at(&widths, spacing, gutter, x), expected, "x = {x}");
    }
    for index in 0..widths.len() {
        let (left, right) = column_x_range(&widths, spacing, gutter, index);
        assert_eq!(column_at(&widths, spacing, gutter, left + 0.5), index);
        assert_eq!(column_at(&widths, spacing, gutter, right - 0.5), index);
    }
    assert_eq!(
        column_at(&[], spacing, gutter, 10.0),
        0,
        "no column: no panic"
    );
}

fn press_event(pos: egui::Pos2) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }
}

/// Presses at `from` and moves to `to` in four steps (the pointer only).
fn press_and_drag(bench: &mut Bench, from: egui::Pos2, to: egui::Pos2) {
    bench.image(vec![egui::Event::PointerMoved(from)]);
    bench.image(vec![press_event(from)]);
    for step in 1..=4 {
        bench.image(vec![egui::Event::PointerMoved(
            from + (to - from) * (step as f32 / 4.0),
        )]);
    }
}

fn hold(bench: &mut Bench, frames: usize) {
    for _ in 0..frames {
        bench.image(Vec::new());
    }
}

fn release_at(bench: &mut Bench, pos: egui::Pos2) {
    bench.image(vec![egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    bench.image(Vec::new());
}

/// A wide bench whose frames are 0.1 s apart.
fn timed_wide_bench() -> Bench {
    let mut bench = wide_bench(1000, false);
    bench.step = Some(0.1);
    bench
}

fn first_painted(bench: &Bench) -> usize {
    painted_letters(bench)[0]
}

fn rank_of(bench: &Bench, column: NodeId) -> usize {
    bench.columns.iter().position(|id| *id == column).unwrap()
}

fn cursor_rank(bench: &Bench) -> usize {
    match bench.cursor() {
        Some(GridCursor::Data(column, _) | GridCursor::Header(column, _)) => rank_of(bench, column),
        other => panic!("no cursor: {other:?}"),
    }
}

fn cursor_row(bench: &Bench) -> usize {
    match bench.cursor() {
        Some(GridCursor::Data(_, row)) => row,
        other => panic!("no cell cursor: {other:?}"),
    }
}

fn repaint_requested(bench: &Bench) -> bool {
    bench
        .last_frame
        .as_ref()
        .and_then(|frame| frame.viewport_output.get(&bench.viewport))
        .is_some_and(|output| output.repaint_delay.is_zero())
}

/// #636: held past the right edge once the sheet is at its end, the grid stays
/// still and the selection stays on the last column: neither the scroll
/// offset nor the cursor goes back and forth. Witness: the scroll target
/// computed past the real maximum (the offset is pulled back each frame).
#[test]
fn a_cell_drag_held_at_the_right_end_does_not_jitter() {
    for (step, push, columns) in [(0.1, 40.0, 40), (0.016, 300.0, 33)] {
        let mut bench = wide_bench(columns, false);
        bench.step = Some(step);
        let from = bench.center_of(&cell_text_of(0)).unwrap();
        let to = egui::pos2(viewport_right(&bench) + push, from.y);
        press_and_drag(&mut bench, from, to);
        // Frame by frame until the last column is wholly shown (#749): a long blind
        // hold costs minutes. Geometry, not the repaint request: with the #636 bug
        // the repaint never stops.
        let end = viewport_right(&bench) + 0.5;
        let last = columns as usize - 1;
        let mut frames = 0;
        while !letter_rect(&bench, last).is_some_and(|r| r.right() <= end) {
            assert!(frames < 100, "end never reached");
            frames += 1;
            bench.image(Vec::new());
        }
        // The trailing spacing may still be scrolling.
        hold(&mut bench, 3);
        let mut trace = Vec::new();
        for _ in 0..12 {
            bench.image(Vec::new());
            trace.push((
                first_painted(&bench),
                cursor_rank(&bench),
                letter_rect(&bench, columns as usize - 1).map(|r| r.left()),
            ));
        }
        assert!(
            trace.windows(2).all(|pair| pair[0] == pair[1]),
            "the view moved while held at the end: {trace:?}"
        );
        assert_eq!(trace[0].1, last, "the selection is not on the last column");
        assert!(trace[0].2.is_some(), "the last column is not painted");
    }
}

/// From a column letter: horizontal only, whole columns. Witness: every zone
/// treated as cells (the pointer below the bottom scrolls down).
#[test]
fn a_letter_drag_scrolls_horizontally_only() {
    let mut bench = timed_wide_bench();
    let last_visible = *painted_letters(&bench).last().unwrap();
    let from = letter_rect(&bench, 0).unwrap().center();
    let to = egui::pos2(viewport_right(&bench) + 40.0, from.y);
    press_and_drag(&mut bench, from, to);
    hold(&mut bench, 10);
    assert!(first_painted(&bench) > 0);
    assert!(bench
        .state
        .is_column_selected(bench.sheet, bench.columns[last_visible + 1]));
    // Below the bottom: no vertical scroll, still columns.
    let mut bench = timed_wide_bench();
    let from = letter_rect(&bench, 0).unwrap().center();
    // Straight below the bottom, without crossing cells on the way.
    bench.image(vec![egui::Event::PointerMoved(from)]);
    bench.image(vec![press_event(from)]);
    bench.image(vec![egui::Event::PointerMoved(
        from + egui::vec2(12.0, 0.0),
    )]);
    bench.image(vec![egui::Event::PointerMoved(egui::pos2(
        from.x + 12.0,
        bench.size.y + 40.0,
    ))]);
    hold(&mut bench, 10);
    assert!(
        bench.center_of(&cell_text_of(0)).is_some(),
        "no vertical scroll"
    );
    assert!(bench.state.selection(bench.sheet).unwrap().is_columns());
}

/// #629: a drag started on a column letter keeps selecting whole columns when
/// the pointer goes down over the header fields and then the data cells.
/// Witness: drop the `letters_drag_over` branches of the header field and cell
/// widgets (the selection becomes header fields or a cell rectangle).
#[test]
fn a_letters_drag_keeps_selecting_whole_columns_below_the_letters() {
    let mut bench = wide_bench(8, true);
    let first = first_painted(&bench);
    let from = letter_rect(&bench, first).unwrap().center();
    let target = letter_rect(&bench, first + 2).unwrap().center();
    for dy in [ROW_HEIGHT * 1.5, ROW_HEIGHT * 8.0] {
        bench.image(vec![egui::Event::PointerMoved(from)]);
        bench.image(vec![press_event(from)]);
        let to = egui::pos2(target.x, from.y + dy);
        for step in 1..=4 {
            bench.image(vec![egui::Event::PointerMoved(
                from + (to - from) * (step as f32 / 4.0),
            )]);
        }
        hold(&mut bench, 2);
        let selection = bench.state.selection(bench.sheet).unwrap();
        assert!(selection.is_columns(), "whole columns at dy={dy}");
        assert!(
            bench
                .state
                .is_selected(bench.sheet, bench.columns[first + 2], 0),
            "reaches the third column at dy={dy}"
        );
        release_at(&mut bench, to);
    }
}

/// An upward cell drag over the header rows and the letters scrolls the grid
/// up and keeps a cell rectangle (no jump to row 0, no whole columns).
/// Witness: the header widgets without `cell_drag_marked`.
#[test]
fn an_upward_cell_drag_over_the_header_scrolls_up_and_stays_a_cell_rectangle() {
    let mut bench = timed_wide_bench();
    let from = bench.center_of(&cell_text_of(0)).unwrap();
    let to = egui::pos2(from.x, bench.size.y + 40.0);
    press_and_drag(&mut bench, from, to);
    hold(&mut bench, 8);
    let before = cursor_row(&bench);
    assert!(before > 20);
    let header = letter_rect(&bench, first_painted(&bench) + 1)
        .unwrap()
        .center();
    bench.image(vec![egui::Event::PointerMoved(header)]);
    hold(&mut bench, 4);
    let selection = bench.state.selection(bench.sheet).unwrap();
    assert!(!selection.is_columns(), "not whole columns");
    let after = cursor_row(&bench);
    assert!(
        bench.state.is_selected(bench.sheet, bench.columns[0], 0),
        "the rectangle keeps its anchor"
    );
    assert!(after > 0, "no jump to row 0");
    assert!(after < before, "scrolled up: {after} < {before}");
}

/// A column resize never autoscrolls. Witness: marker written by the resize.
#[test]
fn a_column_resize_does_not_scroll() {
    let mut bench = timed_wide_bench();
    let rect = letter_rect(&bench, 0).unwrap();
    let from = egui::pos2(rect.right() + 3.0, rect.center().y);
    let to = egui::pos2(viewport_right(&bench) + 40.0, from.y);
    press_and_drag(&mut bench, from, to);
    hold(&mut bench, 10);
    assert_eq!(first_painted(&bench), 0, "a resize never scrolls");
    release_at(&mut bench, from);
}

/// Coming back over the grid stops the scroll and the hovered cell extends
/// the selection as in a plain drag. Witness: the scroll not stopped (the
/// offset moves), or the extension not following the hover.
#[test]
fn coming_back_inside_stops_the_scroll_and_hover_selects() {
    let mut bench = timed_wide_bench();
    let from = bench.center_of(&cell_text_of(0)).unwrap();
    let to = egui::pos2(viewport_right(&bench) + 80.0, from.y);
    press_and_drag(&mut bench, from, to);
    hold(&mut bench, 10);
    let scrolled = first_painted(&bench);
    assert!(scrolled > 0);
    // Over the grid again: the scroll stops where it stands.
    let inside = egui::pos2(viewport_right(&bench) - 30.0, from.y);
    bench.image(vec![egui::Event::PointerMoved(inside)]);
    hold(&mut bench, 3);
    let stopped = first_painted(&bench);
    hold(&mut bench, 10);
    assert_eq!(first_painted(&bench), stopped, "the scroll stopped");
    assert!(!repaint_requested(&bench), "no repaint once stopped");
    // The hovered cell extends the selection, as in a plain drag.
    let target = stopped + 1;
    let rect = letter_rect(&bench, target).unwrap();
    bench.image(vec![egui::Event::PointerMoved(egui::pos2(
        rect.center().x,
        from.y,
    ))]);
    hold(&mut bench, 3);
    assert_eq!(first_painted(&bench), stopped, "still not scrolling");
    assert_eq!(cursor_rank(&bench), target, "the hovered cell is selected");
}

/// An entry of the painted menu, read through accesskit: `(label, active, center)`.
type MenuEntry = (String, bool, egui::Pos2);

fn menu_entry<'a>(menu: &'a [MenuEntry], label: &str) -> &'a MenuEntry {
    // A shortcut is written after the label ("Copy Ctrl+C").
    menu.iter()
        .find(|(text, _, _)| {
            text == label
                || text
                    .strip_prefix(label)
                    .is_some_and(|rest| rest.starts_with(" Ctrl+"))
        })
        .unwrap_or_else(|| panic!("entry {label:?} missing from {menu:#?}"))
}

/// One pass of a bare context with `modifiers` held at its end, reading the
/// paste modifiers `calls` times.
fn paste_modifiers_pass(
    context: &egui::Context,
    modifiers: egui::Modifiers,
    calls: usize,
) -> Vec<egui::Modifiers> {
    let mut read = Vec::new();
    frame_of(
        context,
        egui::vec2(100.0, 100.0),
        vec![egui::Event::ModifiersChanged(modifiers)],
        |ui| {
            for _ in 0..calls {
                read.push(held_paste_modifiers(ui.ctx()));
            }
        },
    );
    read
}

/// #495: only the pass just before counts: Alt held on pass N, a pass N+1 in
/// which nobody asks, then pass N+2 without Alt: no Alt (witness:
/// `stored.pass + 1 == pass` turned into `<`).
#[test]
fn an_alt_two_passes_old_is_forgotten() {
    let context = egui::Context::default();
    let alt = egui::Modifiers::COMMAND | egui::Modifiers::ALT;
    assert!(paste_modifiers_pass(&context, alt, 1)[0].alt);
    paste_modifiers_pass(&context, egui::Modifiers::COMMAND, 0);
    assert!(!paste_modifiers_pass(&context, egui::Modifiers::COMMAND, 1)[0].alt);
}

/// A second grid painted in the same pass reads the same answer: Alt held on
/// pass N, released in N+1, two reads in N+1 both have Alt (witness: remove
/// the `stored.pass == pass` branch).
#[test]
fn two_reads_in_one_pass_give_the_same_alt() {
    let context = egui::Context::default();
    let alt = egui::Modifiers::COMMAND | egui::Modifiers::ALT;
    paste_modifiers_pass(&context, alt, 1);
    let read = paste_modifiers_pass(&context, egui::Modifiers::COMMAND, 2);
    assert!(read[0].alt && read[1].alt, "{read:?}");
}

// --- Memory entries (#713) --------------------------------------------

/// #337: the frame after a measuring pass forgets the table's state, and the
/// stored widths come back. A measuring pass shrinks the columns; the next
/// normal frame paints the stored width again. Witness: the sizing-pass flag
/// never written (`Slot::<SizingPassKey>::set` removed): the shrunk width stays.
#[test]
fn the_frame_after_a_sizing_pass_gives_the_stored_widths_back() {
    let mut bench = Bench::new();
    let column = bench.columns[1];
    bench.state.dispatch(Action::SetColumnWidth {
        column,
        width: 120.0,
    });
    let_frames_pass(&mut bench);
    assert!(nearly_equal(painted_width(&bench, 1), 120.0));
    bench.sizing_pass = true;
    bench.image(Vec::new());
    bench.sizing_pass = false;
    let_frames_pass(&mut bench);
    assert!(
        nearly_equal(painted_width(&bench, 1), 120.0),
        "after the measuring pass: {:?}",
        painted_widths(&bench, 3)
    );
}

/// `forget_gutter_width` forgets the width of its sheet only. Witness: a key
/// without the sheet (the two sheets share one width, A's reset takes B's).
#[test]
fn forgetting_the_gutter_width_of_one_sheet_leaves_the_other() {
    let mut project = Project::new("Gutters").unwrap();
    let root = project.root();
    let book = project.add_empty_workbook(root, None).unwrap();
    let (a, b) = (
        project.add_worksheet(book, None).unwrap(),
        project.add_worksheet(book, None).unwrap(),
    );
    let context = egui::Context::default();
    Slot::<GutterWidthKey>::set(&context, gutter_width_id(a), 120.0);
    Slot::<GutterWidthKey>::set(&context, gutter_width_id(b), 140.0);
    forget_gutter_width(&context, a);
    assert_eq!(
        Slot::<GutterWidthKey>::get(&context, gutter_width_id(a)),
        None
    );
    assert_eq!(
        Slot::<GutterWidthKey>::get(&context, gutter_width_id(b)),
        Some(140.0)
    );
}

/// An autoscroll in the pass of a keyboard follow keeps both axes: the axis the
/// autoscroll gives replaces the kept one, the other stays. Witness: a plain
/// `set` instead of the merge in `add_follow_scroll` (the kept axis is lost).
#[test]
fn an_autoscroll_and_a_keyboard_follow_in_one_pass_keep_both_axes() {
    let mut project = Project::new("Follow").unwrap();
    let root = project.root();
    let book = project.add_empty_workbook(root, None).unwrap();
    let sheet = project.add_worksheet(book, None).unwrap();
    let context = egui::Context::default();
    let id = follow_scroll_id(sheet);
    Slot::<FollowScrollKey>::set(&context, id, (Some(10.0), None));
    add_follow_scroll(&context, sheet, None, Some(20.0));
    assert_eq!(
        Slot::<FollowScrollKey>::get(&context, id),
        Some((Some(10.0), Some(20.0)))
    );
    add_follow_scroll(&context, sheet, Some(30.0), None);
    assert_eq!(
        take_follow_scroll(&context, sheet),
        (Some(30.0), Some(20.0))
    );
    assert_eq!(
        take_follow_scroll(&context, sheet),
        (None, None),
        "taken once"
    );
}

/// The columns hidden by the horizontal scroll: a handle dragged in a scrolled
/// sheet, then released, sends a width that changes the layout, and the next
/// frames compute the column window again (fewer columns fit) instead of
/// keeping the one of the drag. Witness: `visible_column_window` keeping the
/// stored window whenever its columns are the same (the `dragged_id` and
/// `on_a_handle` conditions removed): the list of painted columns stays as before.
#[test]
fn a_layout_change_after_a_handle_drag_computes_the_column_window_again() {
    let mut bench = wide_bench(1000, false);
    scroll_right_by(&mut bench, 20000.0);
    let before = painted_letters(&bench);
    assert!(before[0] > 100, "scrolled: {before:?}");
    let (_, sent) = resize(&mut bench, before[3], 400.0);
    assert!(!sent.is_empty(), "the width is sent on release");
    let_frames_pass(&mut bench);
    let after = painted_letters(&bench);
    assert!(
        after.len() < before.len(),
        "a wider column leaves room for fewer: {} then {}",
        before.len(),
        after.len()
    );
}

/// While a resize handle of the table is dragged, the window of the previous
/// frame is kept even though the view moved: the stored window is really read.
/// Without a drag the window follows the view. Witness: the
/// `Slot::<ColumnWindowKey>::set` of `visible_column_window` removed (nothing
/// stored, the window follows the view during the drag).
#[test]
fn the_column_window_of_the_previous_frame_is_kept_while_a_handle_is_dragged() {
    let bench = Bench::with_shape(100, 2, |c, r| f64::from(c * 100 + r));
    let ids = bench.columns.clone();
    let widths = vec![54.0_f32; ids.len()];
    let context = egui::Context::default();
    frame_of(&context, egui::vec2(400.0, 300.0), Vec::new(), |ui| {
        let first = visible_column_window(ui, &ids, &widths, 8.0, 90.0, (0.0, 600.0));
        let moved = visible_column_window(ui, &ids, &widths, 8.0, 90.0, (2000.0, 2600.0));
        assert_ne!(
            first.start, moved.start,
            "no drag: the window follows the view"
        );
        // Store the first window again, then drag one of its handles.
        visible_column_window(ui, &ids, &widths, 8.0, 90.0, (0.0, 600.0));
        ui.ctx()
            .set_dragged_id(resize_handle_id(table_state_id(ui), 1));
        let kept = visible_column_window(ui, &ids, &widths, 8.0, 90.0, (2000.0, 2600.0));
        assert_eq!(
            (kept.start, kept.end),
            (first.start, first.end),
            "kept during the drag"
        );
    });
}

/// #778: a column of the last window is gone (an undo while another window was in
/// front) and something is being dragged: the grid paints the columns left.
/// Witness: read the previous window before checking that its columns exist.
#[test]
fn a_drag_after_a_painted_column_is_gone_paints_the_columns_left() {
    let ids: Vec<NodeId> = (1..=4).map(NodeId::from_raw).collect();
    let widths = [62.0; 4];
    egui::__run_test_ui(|ui| {
        visible_column_window(ui, &ids, &widths, 8.0, 90.0, (0.0, 600.0));
        ui.ctx().set_dragged_id(egui::Id::new("a scroll bar"));
        let left = visible_column_window(ui, &ids[..3], &widths[..3], 8.0, 90.0, (0.0, 600.0));
        assert_eq!((left.start, left.end, left.total), (0, 3, 3));
    });
}

/// #764: a header-row checkbox of the "#" menu toggles and leaves it open.
/// Witness: `CloseOnClick` in `menu_sections::context_menu`.
#[test]
fn a_header_row_checkbox_leaves_the_hash_menu_open() {
    let mut bench = Bench::new();
    bench.click_button("#", egui::PointerButton::Secondary);
    bench.image(Vec::new());
    let entry = tr!("menu-window-show-metadata-row");
    let ctx = bench.context.clone();
    let metadata = |bench: &Bench| header_rows(&ctx, &bench.state, Some(bench.book)).metadata;
    let before = metadata(&bench);
    bench.click_on(&entry);
    bench.image(Vec::new());
    assert_ne!(metadata(&bench), before, "toggled");
    assert!(bench.center_of(&entry).is_some(), "the menu stays open");
}

/// #764: an entry that acts closes the grid's menu. Witness: remove the
/// `ui.close()` of `add_column_entry`.
#[test]
fn an_action_of_the_grid_menu_closes_it() {
    let mut bench = Bench::new();
    bench.context.enable_accesskit();
    bench.image(Vec::new());
    bench.click_button(&visible_letter(&bench, 1), egui::PointerButton::Secondary);
    bench.image(Vec::new());
    let entry = tr!("workbook-column-add");
    bench.click_on(&entry);
    bench.image(Vec::new());
    let sheet = bench.sheet;
    assert!(
        bench.seen.contains(&Action::AddColumn { sheet }),
        "{:?}",
        bench.seen
    );
    assert!(bench.center_of(&entry).is_none(), "the menu closed");
}
