//! The grid of a worksheet: virtualized table ([`grid_contents`]), stacked
//! header (letter, long name, unit, comment, formula, metadata), row-number
//! gutter, cells, edit menu shared by all its zones ([`grid_edit_menu`]),
//! keyboard focus (Tab, Shift+Tab and the arrows belong to the grid, #38:
//! [`GRID_KEYS`]), detached scroll bars and the grip that drags columns to a
//! graph, by the edge of a block of selected columns ([`column_grip_bands`],
//! #160).
//!
//! Moved out of `app.rs` as is (#120). The workbook around it (sheet tabs,
//! Workbook menu) lives in `workbook.rs`. The other modules read only
//! [`keyboard_focus_outside_grid`] from here (`app.rs` for the global shortcuts,
//! `dialogs.rs`, `graph_window.rs`) and the visibility of the "Metadata" row
//! (`workbook.rs`); [`role_label`] also serves the detached workbook test
//! (`window_detach.rs`).
//!
//! **Contract with the shell (#700).** The grid reads and writes no egui memory
//! the shell shares with it. [`grid_contents`] takes a [`GridInputs`] (another
//! surface owns the keyboard, a dialog blocks the main window, the open graphs as
//! [`GraphTarget`]s, the system clipboard as a closure), filled by
//! `workbook::grid_inputs` right before the call, and returns a [`GridReply`]
//! (table output, follow scroll, entry refused: the shell notes the refusal).
//! Kept as grid-owned keys behind grid functions, written by the grid alone: the
//! focus owner ([`keyboard_focus_outside_grid`]), the per-workbook header-row
//! choice ([`header_rows`], [`set_header_rows`]), the gutter width
//! ([`forget_gutter_width`]) and the held paste modifiers
//! ([`held_paste_modifiers`]). Column and row drag to a graph goes through egui
//! drag and drop (`ColumnDragPayload`, `RowDragPayload`), which no key guard
//! sees. Guards: `the_grid_calls_only_listed_shell_modules`,
//! `no_grid_memory_key_is_written_elsewhere`.
//!
//! The tests are at the end of the file: they paint the workbook without a
//! window, inject keyboard and mouse, and read what is painted (texts,
//! positions) or the pushed actions, never the source text.

use eframe::egui;
use egui_extras::{Column as TableColumn, TableBuilder};
use stokesforge_core::{ColumnRole, ColumnType, NodeId};
use stokesforge_plot::PlotType;

use stokesforge_app_state::column_move::{target_order, ColumnMove};
use stokesforge_app_state::grid_autoscroll::{push_past, scroll_step};
use stokesforge_app_state::selection::{GridCursor, Selection};
use stokesforge_app_state::state::{
    Action, AppState, ColumnDragPayload, ColumnTypeLock, GridMenu, GridZone, HeaderField,
    MoveDirection, RowDragPayload,
};
use stokesforge_app_state::tr;
use stokesforge_widgets::icons;

use super::graph_targets::{
    send_rows_to_graph_disabled, send_rows_to_graph_menu, send_to_graph_menu,
};
use super::shortcuts::{shortcut_text_backspace, shortcut_text_delete};
use stokesforge_widgets::empty_state::empty_state;
use stokesforge_widgets::inplace_edit;
use stokesforge_widgets::keys::{
    SHORTCUT_COPY, SHORTCUT_COPY_FULL_COLUMNS, SHORTCUT_CUT, SHORTCUT_EDIT_CELL, SHORTCUT_PASTE,
    SHORTCUT_PASTE_ABSOLUTE, SHORTCUT_PASTE_TRANSPOSED, SHORTCUT_SELECT_ALL,
};
use stokesforge_widgets::menu_sections::{menu_choice, MenuSections};

/// Height of a grid row, in points.
const ROW_HEIGHT: f32 = 20.0;
/// Default width of a data column in the docked grid. 54px (rather than the
/// historical 110px): explicit request, to fit more columns on screen — the user
/// can still resize with the mouse (`.resizable(true)`).
pub(super) const DEFAULT_COLUMN_WIDTH: f32 = 54.0;
/// Minimum width of a data column after a manual resize. Lower than the old
/// floor (56px) so as not to prevent a return to [`DEFAULT_COLUMN_WIDTH`] once it
/// has been widened then narrowed.
const MIN_COLUMN_WIDTH: f32 = 28.0;
/// Default width of the row-number gutter in the docked grid — widened (the old
/// value, 56px, already cut the "Long Name"/"Comments" header labels) and
/// resizable like the data columns rather than fixed (`TableColumn::exact`).
const ROW_NUMBER_COLUMN_WIDTH: f32 = 90.0;
/// Minimum width of the row-number gutter after a manual resize — enough to
/// keep `#` and a few digits readable.
const MIN_ROW_NUMBER_COLUMN_WIDTH: f32 = 32.0;
/// Height of a secondary row of the stacked header (letter, unit, comment,
/// formula).
const HEADER_SUBROW_HEIGHT: f32 = 18.0;
/// Height of the long-name row, slightly taller — it is the column's main name.
const HEADER_LONGNAME_HEIGHT: f32 = 20.0;
/// Total height of the stacked header of the docked grid with all its rows
/// (letter, x', long name, unit, comment, formula, metadata, results).
const HEADER_HEIGHT_STACKED: f32 = HEADER_LONGNAME_HEIGHT + 7.0 * HEADER_SUBROW_HEIGHT;

/// The optional rows of a workbook's header: "Metadata", "Results" and x'.
/// `results` is what the user asked for; the row is painted only when the sheet
/// also has a result ([`painted_header_rows`], #564).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HeaderRows {
    pub(super) metadata: bool,
    pub(super) results: bool,
    pub(super) x_prime: bool,
}

/// What the grid receives from the shell for one pass, filled by
/// `workbook::grid_inputs` just before the grid is painted (so no value lags a
/// frame behind): the grid reads no egui memory the shell writes (#700).
pub(super) struct GridInputs<'a> {
    /// Another surface owns the keyboard: a modal window, the Project Manager,
    /// a content-window field that had the keyboard last frame (#406, #548).
    pub(super) keyboard_elsewhere: bool,
    /// A dialog is open in the main window and this pass cannot write an entry
    /// (`window_band::refuse_entry`, #471).
    pub(super) main_window_blocked: bool,
    /// The open graphs "Send to Graph" offers, in menu order.
    pub(super) graph_targets: &'a [GraphTarget],
    /// The system clipboard, read on demand by the menu "Paste".
    pub(super) clipboard_text: &'a dyn Fn() -> Option<String>,
}

/// An open graph that "Send to Graph" offers: its menu title and its active layer.
pub(super) struct GraphTarget {
    pub(super) graph: NodeId,
    pub(super) title: String,
    pub(super) panel: usize,
}

/// What the grid hands back to the shell after a pass.
pub(super) struct GridReply {
    /// The scroll area output of the table (`None` for a sheet with no column).
    pub(super) table: Option<egui::scroll_area::ScrollAreaOutput<()>>,
    /// The offsets `(horizontal, vertical)` the grid asks the mirrored bars to
    /// take next frame, to follow its keyboard cursor (#534).
    pub(super) follow_scroll: (Option<f32>, Option<f32>),
    /// An entry was refused because a dialog is open in the main window: the
    /// shell notes it (`window_band::note_refusal`) once the grid returned.
    pub(super) entry_refused: bool,
}

/// The values every function of one grid pass shares: the sheet, what the shell
/// handed in, and the refusal the pass reports back.
#[derive(Clone, Copy)]
struct GridPass<'a> {
    sheet: NodeId,
    inputs: &'a GridInputs<'a>,
    refused: &'a std::cell::Cell<bool>,
}

impl GridPass<'_> {
    /// Whether an entry write is refused (a dialog is open in the main window):
    /// remembered for the reply.
    fn refuses_entry(self) -> bool {
        let blocked = self.inputs.main_window_blocked;
        if blocked {
            self.refused.set(true);
        }
        blocked
    }
}

/// Height of the stacked header according to the displayed rows.
fn stacked_header_height(rows: HeaderRows) -> f32 {
    let hidden =
        usize::from(!rows.metadata) + usize::from(!rows.results) + usize::from(!rows.x_prime);
    HEADER_HEIGHT_STACKED - hidden as f32 * HEADER_SUBROW_HEIGHT
}

/// The rows a sheet really paints: the workbook's setting, except that the
/// Results row exists only while a column of the sheet has a result (#564).
pub(super) fn painted_header_rows(
    ctx: &egui::Context,
    state: &AppState,
    sheet: NodeId,
) -> HeaderRows {
    let mut rows = header_rows(ctx, state, book_of(state.tree(), sheet));
    rows.results = rows.results && state.sheet_has_results(sheet);
    rows
}

/// The header rows of a workbook. A view setting **specific to the workbook**,
/// kept in egui's memory (one `Context` for all viewports: floating and detached
/// workbooks follow it together), never in the model or the history. As long as
/// the user has not touched it, it is the preferences setting at the moment they
/// look: the default is read from the state's preferences, never from a channel
/// the shell fills.
pub(super) fn header_rows(
    ctx: &egui::Context,
    state: &AppState,
    book: Option<NodeId>,
) -> HeaderRows {
    book.and_then(|book| ctx.data(|data| data.get_temp::<HeaderRows>(header_rows_id(book))))
        .unwrap_or_else(|| {
            let (metadata, x_prime) = state.workbook_header_defaults();
            HeaderRows {
                metadata,
                results: state.workbook_results_row_default(),
                x_prime,
            }
        })
}

fn header_rows_id(book: NodeId) -> egui::Id {
    egui::Id::new(("stokesforge_header_rows", book.raw()))
}

pub(super) fn set_header_rows(ctx: &egui::Context, book: NodeId, rows: HeaderRows) {
    ctx.data_mut(|data| data.insert_temp(header_rows_id(book), rows));
}

/// The workbook of a worksheet.
pub(super) fn book_of(tree: &stokesforge_core::Tree, sheet: NodeId) -> Option<NodeId> {
    tree.node(sheet).and_then(|node| node.parent())
}

/// Toggle of a row for the workbook `book` alone.
pub(super) fn toggle_header_row_menu(ui: &mut egui::Ui, state: &AppState, book: NodeId) {
    let ctx = ui.ctx().clone();
    let mut rows = header_rows(&ctx, state, Some(book));
    let before = rows;
    ui.checkbox(&mut rows.metadata, tr!("menu-window-show-metadata-row"))
        .on_hover_text(tr!("menu-window-show-metadata-row", "hint"));
    ui.checkbox(&mut rows.results, tr!("menu-workbook-show-results-row"))
        .on_hover_text(tr!("menu-workbook-show-results-row", "hint"));
    ui.checkbox(&mut rows.x_prime, tr!("menu-workbook-show-x-prime-row"))
        .on_hover_text(tr!("menu-workbook-show-x-prime-row", "hint"));
    if rows != before {
        set_header_rows(&ctx, book, rows);
    }
}

/// Half-width, in points, of the grip band for dragging columns: it extends on
/// both sides of the vertical edge of a block of selected columns (#160).
const COLUMN_GRIP_HALF_WIDTH: f32 = 3.0;

/// Horizontal extent of a grid column: `(column, left, right)`.
type ColumnExtent = (NodeId, f32, f32);

/// Vertical extent of a **painted** grid row: `(row, top, bottom)`. The table
/// paints only the visible rows (virtualization).
type RowExtent = (usize, f32, f32);

/// Half-height, in points, of the grip band for dragging rows (#166).
const ROW_GRIP_HALF_HEIGHT: f32 = 3.0;

/// Grip bands for dragging rows to a graph (#166): one above and one below each
/// **block** of consecutive selected rows, on its outer edge, from `left` to
/// `right` — the row-number gutter, which selects on click, is excluded by the
/// caller. Blocks are read from `selected` (ascending), not from what is
/// painted: an edge exists only if its row is visible AND is really the edge of
/// the block, never because the block continues off screen. The bands stay
/// within `top..bottom` (the table body, without the header).
fn row_grip_bands(
    extents: &[RowExtent],
    selected: &[usize],
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
) -> Vec<egui::Rect> {
    let mut bands = Vec::new();
    let mut index = 0;
    while index < selected.len() {
        let first = selected[index];
        while index + 1 < selected.len() && selected[index + 1] == selected[index] + 1 {
            index += 1;
        }
        let last = selected[index];
        index += 1;
        let edges = [
            extents.iter().find(|e| e.0 == first).map(|e| e.1),
            extents.iter().find(|e| e.0 == last).map(|e| e.2),
        ];
        for y in edges.into_iter().flatten() {
            let band = egui::Rect::from_min_max(
                egui::pos2(left, (y - ROW_GRIP_HALF_HEIGHT).max(top)),
                egui::pos2(right, (y + ROW_GRIP_HALF_HEIGHT).min(bottom)),
            );
            if band.height() > 0.0 {
                bands.push(band);
            }
        }
    }
    bands
}

/// Grip bands for dragging columns to a graph (#160): one on each side of each
/// **block** of consecutive selected columns, on its outer edge. They cover the
/// height `top..bottom` — the letter row, where column edges serve for
/// resizing, is excluded by the caller. Pure function: testable without a
/// window, like the rest of this module's decisions.
///
/// The table paints only a window of the columns (#534): `extents` is that
/// window, and `continues` says whether the column just before / just after it
/// is selected too. A block that runs past the painted columns has no edge at the
/// window's border, only at its real end.
fn column_grip_bands(
    extents: &[ColumnExtent],
    selected: &[NodeId],
    continues: (bool, bool),
    top: f32,
    bottom: f32,
) -> Vec<egui::Rect> {
    let mut bands = Vec::new();
    let mut index = 0;
    while index < extents.len() {
        if !selected.contains(&extents[index].0) {
            index += 1;
            continue;
        }
        let first = index;
        while index + 1 < extents.len() && selected.contains(&extents[index + 1].0) {
            index += 1;
        }
        let edges = [
            (first > 0 || !continues.0).then_some(extents[first].1),
            (index + 1 < extents.len() || !continues.1).then_some(extents[index].2),
        ];
        for x in edges.into_iter().flatten() {
            bands.push(egui::Rect::from_min_max(
                egui::pos2(x - COLUMN_GRIP_HALF_WIDTH, top),
                egui::pos2(x + COLUMN_GRIP_HALF_WIDTH, bottom),
            ));
        }
        index += 1;
    }
    bands
}

/// The two strips the workbook reserves for the grid's mirrored scroll bars: the
/// vertical one stuck to the window's right edge, the horizontal one under the
/// sheet tabs.
pub(super) struct GridStrips {
    pub(super) vertical_bar: egui::Rect,
    pub(super) horizontal_bar: egui::Rect,
}

/// Whether the horizontal bar's strip is reserved: the grid overflowed in width
/// last frame (#51). The state comes from the previous frame, because the
/// strip's height does not change the content's width (no oscillation). `ui` is
/// the workbook's parent `Ui`, the one [`grid_area`] receives.
pub(super) fn horizontal_bar_reserved(ui: &egui::Ui) -> bool {
    let id = ui.id().with("grid_horizontal_bar_present");
    ui.memory(|memory| memory.data.get_temp::<bool>(id))
        .unwrap_or(false)
}

/// The grid and its mirrored bars (#700): the horizontal scroll area with its
/// hidden bar, the grid inside it, the scroll the grid asks for to follow its
/// keyboard cursor (#534), then the two visible bars in their `strips`. `ui` is
/// the workbook's `Ui` (the bars' children are cut from it), `grid_ui` the one
/// bounded to the grid's rectangle. Returns whether an entry was refused because a
/// dialog is open in the main window ([`GridReply::entry_refused`]): the shell
/// notes it once, in the same pass.
pub(super) fn grid_area(
    ui: &mut egui::Ui,
    grid_ui: &mut egui::Ui,
    strips: GridStrips,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    sheet: NodeId,
    inputs: &GridInputs,
) -> bool {
    let horizontal_bar_present = horizontal_bar_reserved(ui);
    let horizontal_bar_present_id = ui.id().with("grid_horizontal_bar_present");
    let mut bounded = |rect: egui::Rect| {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(ui.clip_rect().intersect(rect));
        child
    };
    let vertical_bar_id = grid_ui.id().with("grid_vertical_bar");
    let horizontal_bar_id = grid_ui.id().with("grid_horizontal_bar");
    let pending_offset: Option<f32> =
        grid_ui.memory_mut(|memory| memory.data.remove_temp(vertical_bar_id));
    let pending_horizontal_offset: Option<f32> =
        grid_ui.memory_mut(|memory| memory.data.remove_temp(horizontal_bar_id));
    let mut reply = None;
    let scroll = show_horizontally_scrollable_grid(grid_ui, pending_horizontal_offset, |ui| {
        let grid = grid_contents(ui, state, actions, sheet, pending_offset, inputs);
        let table = grid.table;
        reply = Some((grid.follow_scroll, grid.entry_refused));
        table
    });
    let ((follow_horizontal, follow_vertical), entry_refused) = reply.unwrap_or_default();
    // #534: the grid asked to follow its keyboard cursor: the offsets go through
    // the on-hold slots of the mirrored bars, applied by the next frame.
    grid_ui.memory_mut(|memory| {
        if let Some(offset) = follow_horizontal {
            memory.data.insert_temp(horizontal_bar_id, offset);
        }
        if let Some(offset) = follow_vertical {
            memory.data.insert_temp(vertical_bar_id, offset);
        }
    });
    let overflows = scroll.content_size.x > scroll.inner_rect.width() + 0.5;
    if overflows != horizontal_bar_present {
        grid_ui.memory_mut(|memory| {
            memory
                .data
                .insert_temp(horizontal_bar_present_id, overflows)
        });
        grid_ui.ctx().request_repaint();
    }
    let mut horizontal_bar_ui = bounded(strips.horizontal_bar);
    show_grid_horizontal_bar(
        &mut horizontal_bar_ui,
        horizontal_bar_id,
        strips.horizontal_bar,
        &scroll,
    );
    if let Some(table) = scroll.inner {
        let mut bar_ui = bounded(strips.vertical_bar);
        show_grid_vertical_bar(&mut bar_ui, vertical_bar_id, strips.vertical_bar, &table);
    }
    entry_refused
}

/// Horizontal scroll area of the grid. Its own bar is hidden: the visible bar is
/// moved **under the sheet tabs** ([`show_grid_horizontal_bar`]), as in a
/// spreadsheet. Scrolling (wheel with Shift, drag) stays active; an offset
/// requested by the moved bar in the previous frame (`pending_offset`) is
/// applied here.
fn show_horizontally_scrollable_grid<R>(
    ui: &mut egui::Ui,
    pending_offset: Option<f32>,
    add_grid: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let mut area = egui::ScrollArea::horizontal()
        .auto_shrink([false, true])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    if let Some(offset) = pending_offset {
        area = area.horizontal_scroll_offset(offset);
    }
    area.show(ui, add_grid)
}

/// Horizontal scroll bar of the grid, moved into the strip reserved **under the
/// sheet tabs** (`strip`). Same principle as [`show_grid_vertical_bar`]: an
/// empty horizontal `ScrollArea`, as wide as the grid's content, that mirrors
/// its offset; a drag on this bar is put on hold (`pending_id`) and applied to
/// the grid in the next frame ([`show_horizontally_scrollable_grid`]). The strip
/// has the grid's width: no scaling.
fn show_grid_horizontal_bar<R>(
    ui: &mut egui::Ui,
    pending_id: egui::Id,
    strip: egui::Rect,
    grid: &egui::scroll_area::ScrollAreaOutput<R>,
) {
    if !strip.is_positive() {
        return;
    }
    let grid_offset = grid.state.offset.x;
    let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(strip));
    let bar = egui::ScrollArea::horizontal()
        .id_salt(pending_id)
        .auto_shrink([false, false])
        .horizontal_scroll_offset(grid_offset)
        .show(&mut bar_ui, |ui| {
            ui.allocate_exact_size(egui::vec2(grid.content_size.x, 0.0), egui::Sense::hover());
        });
    let dragged_offset = bar.state.offset.x;
    if (dragged_offset - grid_offset).abs() > 0.5 {
        ui.memory_mut(|memory| memory.data.insert_temp(pending_id, dragged_offset));
        ui.ctx().request_repaint();
    }
}

/// Scale ratio between the grid's vertical bar and the table body it drives:
/// the bar covers the whole window height (`bar_height`), while the body
/// scrolls only its own (`body_height`, under the frozen header). The bar's
/// content and offset are the table's multiplied by this ratio: the handle thus
/// keeps the same proportion (visible / total) and the same relative position as
/// if it covered only the body. `1.0` when the body has no height.
fn grid_vertical_bar_scale(bar_height: f32, body_height: f32) -> f32 {
    if body_height > 0.0 {
        bar_height / body_height
    } else {
        1.0
    }
}

/// Vertical scroll bar of the grid (B10), stuck to the right edge of the window
/// rather than to the right edge of the table, and over the whole window height
/// (`strip`, header and sheet tabs included).
///
/// The table (`TableBuilder`) scrolls vertically itself — that is what freezes
/// its header — but, drawn in the horizontal scroll area, its own bar would
/// follow the width of its columns. Its bar is therefore hidden, and this one
/// mirrors it: an empty vertical `ScrollArea`, placed in the reserved strip,
/// whose content height is the table body's scaled to the bar
/// ([`grid_vertical_bar_scale`]). The offset follows the table (wheel, drag in
/// the table); conversely, a drag on this bar is put on hold in memory
/// (`pending_id`), scaled back to the table, and applied to it in the next frame
/// (`grid_contents`, `pending_vertical_offset`).
fn show_grid_vertical_bar(
    ui: &mut egui::Ui,
    pending_id: egui::Id,
    strip: egui::Rect,
    table: &egui::scroll_area::ScrollAreaOutput<()>,
) {
    if !strip.is_positive() {
        return;
    }
    let scale = grid_vertical_bar_scale(strip.height(), table.inner_rect.height());
    let bar_offset = table.state.offset.y * scale;
    let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(strip));
    // RAW-SCROLL(#347): mirror bar, its height is computed by grid_vertical_bar_scale
    let bar = egui::ScrollArea::vertical()
        .id_salt(pending_id)
        .auto_shrink([false, false])
        .vertical_scroll_offset(bar_offset)
        .show(&mut bar_ui, |ui| {
            ui.allocate_exact_size(
                egui::vec2(0.0, table.content_size.y * scale),
                egui::Sense::hover(),
            );
        });
    let dragged_offset = bar.state.offset.y;
    if (dragged_offset - bar_offset).abs() > 0.5 {
        let table_offset = dragged_offset / scale;
        ui.memory_mut(|memory| memory.data.insert_temp(pending_id, table_offset));
        ui.ctx().request_repaint();
    }
}

/// An icon followed by a name (a folder or window name, chosen by the user:
/// never translated, R15).
fn icon_label(icon: &str, name: &str) -> String {
    format!("{icon} {name}")
}

/// Name of a column type, as offered by the menu of the letter row.
fn type_label(column_type: ColumnType) -> String {
    match column_type {
        ColumnType::Numeric => tr!("column-type-numeric"),
        ColumnType::DateTime => tr!("column-type-datetime"),
        ColumnType::Mixed => tr!("column-type-mixed"),
    }
}

/// Name of the role, shown in parentheses after the column letter to recall its
/// plot role and in the "Role" submenu ([`stokesforge_core::ColumnRole`]) —
/// `A(x)`, `B(y)`… For now this role is read by nothing but persistence
/// (`stokesforge-persistence`): no series resolution uses it yet (see
/// `stokesforge_core::resolve`, which determines X/Y otherwise) — showing it
/// and making it editable here therefore has, for now, only informative value,
/// ahead of its wiring to rendering.
pub(super) fn role_label(role: ColumnRole) -> String {
    match role {
        ColumnRole::X => tr!("workbook-role-x"),
        ColumnRole::Y => tr!("workbook-role-y"),
        ColumnRole::X2 => tr!("workbook-role-x2"),
        ColumnRole::Y2 => tr!("workbook-role-y2"),
        ColumnRole::X3 => tr!("workbook-role-x3"),
        ColumnRole::Y3 => tr!("workbook-role-y3"),
        ColumnRole::X4 => tr!("workbook-role-x4"),
        ColumnRole::Y4 => tr!("workbook-role-y4"),
        ColumnRole::Z => tr!("workbook-role-z"),
        ColumnRole::XError => tr!("column-role-x-error"),
        ColumnRole::YError => tr!("column-role-y-error"),
        ColumnRole::Label => tr!("workbook-role-label"),
        ColumnRole::None => tr!("workbook-role-none"),
    }
}

/// Spreadsheet-style column letter, in base 26: `0 → "A"`, `25 → "Z"`,
/// `26 → "AA"`, `701 → "ZZ"`… — the order in the worksheet, not a name stored in
/// the model.
///
/// Simple alias of [`stokesforge_core::spreadsheet_name`], which already held
/// this algorithm (it names columns created without an explicit name). This
/// module had its own copy, so the letter shown in the header and the one used
/// as the default name of a new column came from two distinct implementations —
/// and, since history labels also designate a column by its letter
/// (`stokesforge_commands::Command::label`), a third would have been needed.
fn column_letter(index: usize) -> String {
    stokesforge_core::spreadsheet_name(index)
}

/// True if `column` is the last visible column of `sheet` — a condition shared
/// by the two places where Tab must add a column rather than return to the start
/// of the next row (see `Action::AddColumnAndSelect`): the global keyboard
/// shortcut of `grid_contents` and the edit validation of `cell_widget`.
fn is_last_visible_column(state: &AppState, sheet: NodeId, column: NodeId) -> bool {
    state
        .visible_columns(sheet)
        .last()
        .is_some_and(|(last, ..)| *last == column)
}

/// Edit block shared by all the grid's context menus: the keyboard shortcuts of
/// [`grid_contents`], contextualized to what the current selection really
/// touches (see [`AppState::grid_menu`] and [`GridMenu`]).
///
/// The same block, in the same order, on the three zones — data cell, header
/// field, letter row: only the labels change, and "Delete and shift" disappears
/// in the header, where Delete has nothing to bring up. The letter row's menu
/// then adds what is its own (column type and role, see
/// [`column_header_widget`]).
///
/// Opens nothing if [`AppState::grid_menu`] returns `None` (no valid selection
/// left): the caller must then refrain from placing a menu, rather than placing
/// an empty one.
fn grid_edit_menu(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
    menu: &GridMenu,
) {
    let sheet = pass.sheet;
    let mut sections = MenuSections::new();
    grid_clipboard_section(ui, &mut sections, state, actions, pass, menu);
    grid_erase_section(ui, &mut sections, state, actions, sheet, menu);
}

/// Grid clipboard, **a single group** (#152): Cut · Copy · Copy with Header ·
/// Paste · Paste in Place. No Undo/Redo on right-click: Edit and the keyboard
/// are enough.
fn grid_clipboard_section(
    ui: &mut egui::Ui,
    sections: &mut MenuSections,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
    menu: &GridMenu,
) {
    let sheet = pass.sheet;
    let ctx = ui.ctx().clone();
    sections.section(ui, true, |ui| {
        if ui
            .add_enabled(
                menu.copy_enabled,
                egui::Button::new(tr!("action-cut"))
                    .shortcut_text(ctx.format_shortcut(&SHORTCUT_CUT)),
            )
            .on_disabled_hover_text(tr!("action-copy", "disabled"))
            .clicked()
        {
            // Cut = copy then clear, exactly like the keyboard block: `copy_selection`
            // sets the internal clipboard *and* returns the text to push to the system
            // clipboard.
            if let Some(text) = state.copy_selection(sheet) {
                ctx.copy_text(text);
            }
            state.forget_delete_repeat(sheet);
            actions.push(Action::ClearSelectedCells { sheet });
            ui.close();
        }
        if ui
            .add_enabled(
                menu.copy_enabled,
                egui::Button::new(tr!("action-copy"))
                    .shortcut_text(ctx.format_shortcut(&SHORTCUT_COPY)),
            )
            .on_disabled_hover_text(tr!("action-copy", "disabled"))
            .clicked()
        {
            if let Some(text) = state.copy_selection(sheet) {
                ctx.copy_text(text);
            }
            ui.close();
        }
        if ui
            .add(
                egui::Button::new(tr!("action-copy-with-header"))
                    .shortcut_text(ctx.format_shortcut(&SHORTCUT_COPY_FULL_COLUMNS)),
            )
            .on_hover_text(tr!("action-copy-with-header", "hint"))
            .clicked()
        {
            if let Some(text) = state.copy_full_columns(sheet) {
                ctx.copy_text(text);
            }
            ui.close();
        }
        if ui
            .add_enabled(
                menu.paste_enabled,
                egui::Button::new(tr!("action-paste"))
                    .shortcut_text(ctx.format_shortcut(&SHORTCUT_PASTE)),
            )
            .on_disabled_hover_text(tr!("action-paste", "disabled"))
            .clicked()
        {
            state.forget_delete_repeat(sheet);
            match (pass.inputs.clipboard_text)() {
                Some(text) => actions.push(Action::Paste { sheet, text }),
                None => state.warn(tr!("status-clipboard-unreadable")),
            }
            ui.close();
        }
        if ui
            .add_enabled(
                menu.paste_enabled && menu.paste_absolute_enabled,
                egui::Button::new(tr!("action-paste-in-place"))
                    .shortcut_text(ctx.format_shortcut(&SHORTCUT_PASTE_ABSOLUTE)),
            )
            .on_hover_text(tr!("action-paste-in-place", "hint"))
            .on_disabled_hover_text(if menu.paste_enabled {
                tr!("action-paste-in-place", "disabled")
            } else {
                tr!("action-paste", "disabled")
            })
            .clicked()
        {
            state.forget_delete_repeat(sheet);
            actions.push(Action::PasteAbsolute { sheet });
            ui.close();
        }
        if ui
            .add_enabled(
                menu.paste_enabled,
                egui::Button::new(tr!("action-paste-transposed"))
                    .shortcut_text(ctx.format_shortcut(&SHORTCUT_PASTE_TRANSPOSED)),
            )
            .on_hover_text(tr!("action-paste-transposed", "hint"))
            .on_disabled_hover_text(tr!("action-paste-transposed", "disabled"))
            .clicked()
        {
            state.forget_delete_repeat(sheet);
            match (pass.inputs.clipboard_text)() {
                Some(text) => actions.push(Action::PasteTransposed { sheet, text }),
                None => state.warn(tr!("status-clipboard-unreadable")),
            }
            ui.close();
        }
    });
}

/// Clear and delete: Remove Formula, Keep Data (if a formula is selected, #236)
/// · Clear · Delete (Shift Up).
fn grid_erase_section(
    ui: &mut egui::Ui,
    sections: &mut MenuSections,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    sheet: NodeId,
    menu: &GridMenu,
) {
    // A range of whole columns has nothing to "bring up": Delete removes the
    // columns themselves (`AppState::delete_selected_cells`).
    let columns = menu.zone == GridZone::Columns;
    sections.section(ui, true, |ui| {
        if menu.offers_keep_formula_data
            && ui
                .add(egui::Button::new(tr!("action-remove-formula-keep-data")))
                .on_hover_text(tr!("action-remove-formula-keep-data", "hint"))
                .clicked()
        {
            state.forget_delete_repeat(sheet);
            actions.push(Action::RemoveFormulaKeepData { sheet });
            ui.close();
        }
        if ui
            .add(egui::Button::new(tr!("action-clear")).shortcut_text(shortcut_text_backspace()))
            .on_hover_text(tr!("action-clear", "hint"))
            .clicked()
        {
            state.forget_delete_repeat(sheet);
            actions.push(Action::ClearSelectedCells { sheet });
            ui.close();
        }
        if menu.offers_delete_shift
            && ui
                .add(
                    egui::Button::new(if columns {
                        tr!("action-delete-columns")
                    } else {
                        tr!("action-delete-shift-up")
                    })
                    .shortcut_text(shortcut_text_delete()),
                )
                .on_hover_text(if columns {
                    tr!("action-delete-columns", "hint")
                } else {
                    tr!("action-delete-shift-up", "hint")
                })
                .clicked()
        {
            // Go through the action directly, without `consume_delete_key`: a context menu
            // is an explicit, designated gesture, whereas the double press on Delete exists
            // only to protect against a reflex keystroke. The running counter is forgotten
            // all the same, so that a press on Delete right after does not start from the
            // wrong time.
            state.forget_delete_repeat(sheet);
            actions.push(Action::DeleteSelectedCells { sheet });
            ui.close();
        }
    });
}

/// Stacked header of a column: letter (click → selects the whole column), then
/// long name, unit, comment and formula — the four fields of
/// [`stokesforge_core::ColumnMeta`], until now stored without ever being shown
/// in the UI. Each toggles display/edit on double-click, like [`cell_widget`].
///
/// The letter row has a distinct background
/// ([`stokesforge_widgets::theme::header_letter_row_fill`]) — it alone selects the column on
/// click; the four field rows that follow show only a grayed label repeated per
/// column (their field name lives once in the row-number gutter, see
/// [`row_number_header_widget`]): they show only the field **value**, empty if
/// the field is.
fn column_header_widget(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
    column: NodeId,
    column_index: usize,
) {
    let sheet = pass.sheet;
    ui.vertical(|ui| {
        // Without this, egui's default spacing between children of a `vertical`
        // (`Spacing::item_spacing.y`) leaves a thin white line between each stacked
        // row — the background color then does not really fill the cell, it floats
        // in it.
        ui.spacing_mut().item_spacing.y = 0.0;
        let is_column_selected =
            column_letter_widget(ui, state, actions, pass, column, column_index);
        let rows = painted_header_rows(ui.ctx(), state, sheet);
        if rows.x_prime {
            header_field_widget(
                ui,
                state,
                actions,
                pass,
                column,
                HeaderField::XPrime,
                HEADER_SUBROW_HEIGHT,
                is_column_selected,
            );
        }
        header_field_widget(
            ui,
            state,
            actions,
            pass,
            column,
            HeaderField::LongName,
            HEADER_LONGNAME_HEIGHT,
            is_column_selected,
        );
        header_field_widget(
            ui,
            state,
            actions,
            pass,
            column,
            HeaderField::Unit,
            HEADER_SUBROW_HEIGHT,
            is_column_selected,
        );
        header_field_widget(
            ui,
            state,
            actions,
            pass,
            column,
            HeaderField::Comment,
            HEADER_SUBROW_HEIGHT,
            is_column_selected,
        );
        header_field_widget(
            ui,
            state,
            actions,
            pass,
            column,
            HeaderField::Formula,
            HEADER_SUBROW_HEIGHT,
            is_column_selected,
        );
        if rows.metadata {
            metadata_cell_widget(ui, state, actions, column);
        }
        if rows.results {
            results_cell_widget(ui, state, actions, column);
        }
    });
}

/// Letter row: column selection, then menu on the selection.
fn column_letter_widget(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
    column: NodeId,
    column_index: usize,
) -> bool {
    let sheet = pass.sheet;
    let letter = column_letter(column_index);
    let is_column_selected = state.is_column_selected(sheet, column);
    let touched = state.column_touched_by_selection(sheet, column);
    let role = state.column_meta(column).role;
    ui.scope(|ui| {
        ui.set_min_height(HEADER_SUBROW_HEIGHT);
        ui.set_max_height(HEADER_SUBROW_HEIGHT);
        let rect = ui.available_rect_before_wrap();
        ui.painter().rect_filled(
            rect,
            0.0,
            column_gutter_fill(state, column, is_column_selected, touched),
        );
        header_row_separator(ui, rect);
        // The whole row width selects the column — not only the letter —, dragging or
        // Shift-click extends to several columns (same logic as the multi-selection of
        // data cells, see `cell_widget`), on the primary click as on the secondary
        // click (`response.secondary_clicked()` also covers
        // `Sense::click_and_drag()`): a right-click must be able to select *and* open
        // the context menu in a single gesture, without requiring the column to be
        // already selected beforehand.
        let id = ui
            .id()
            .with(("stokesforge_column_letter_row", column.raw()));
        let response = ui.interact(rect, id, egui::Sense::click_and_drag());
        let letter_text = format!("{letter}({})", role_label(role));
        // Column of an out-of-date calculation (#181, M9 a): tinted letter, the reason
        // in the tooltip.
        let stale_text = state.column_stale_text(column);
        let letter_color = if stale_text.is_some() {
            stokesforge_widgets::theme::stale_color(ui.visuals().dark_mode)
        } else {
            stokesforge_widgets::theme::gutter_text_color()
        };
        ui.put(
            rect,
            egui::Label::new(egui::RichText::new(letter_text).color(letter_color))
                .selectable(false),
        );
        let corrected = state
            .tree()
            .correction_traces()
            .values()
            .any(|trace| trace.series.iter().any(|source| source.y == column));
        // A single marker in the margin: the out-of-date calculation warning keeps
        // priority, the trace of the corrections stays in the bubble.
        if corrected {
            if stale_text.is_none() && rect.width() >= 3.0 * stokesforge_widgets::icons::ICON_SIZE {
                let size = egui::Vec2::splat(stokesforge_widgets::icons::ICON_SIZE);
                let at = egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 2.0, rect.center().y - size.y / 2.0),
                    size,
                );
                stokesforge_widgets::icons::icon_image(
                    stokesforge_widgets::icons::Icon::ModifiedData,
                    stokesforge_widgets::icons::IconRole::Neutral,
                )
                .paint_at(ui, at);
            }
            response.clone().on_hover_text(tr!("grid-column-modified"));
        }
        if let Some(text) = stale_text {
            // The warning icon to the left of the letter (#200), if the column is wide
            // enough not to bite into it.
            if rect.width() >= 3.0 * stokesforge_widgets::icons::ICON_SIZE {
                let size = egui::Vec2::splat(stokesforge_widgets::icons::ICON_SIZE);
                let at = egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 2.0, rect.center().y - size.y / 2.0),
                    size,
                );
                stokesforge_widgets::icons::icon_image(
                    stokesforge_widgets::icons::Icon::Stale,
                    stokesforge_widgets::icons::IconRole::Neutral,
                )
                .paint_at(ui, at);
            }
            response.clone().on_hover_text(text);
        }
        let modifiers = ui.input(|i| i.modifiers);
        let press_here = press_started_in(ui, rect);
        if response.drag_started() {
            mark_drag(ui.ctx(), sheet, DragZone::Letters);
        }
        if response.clicked() || response.drag_started() {
            // Ctrl+click toggles the column, Shift+click takes the anchor → column range,
            // Ctrl+Shift+click adds it to the selection (#159).
            match (modifiers.command, modifiers.shift) {
                (true, true) => state.extend_column_selection(sheet, column),
                (true, false) => state.toggle_column_selection(sheet, column),
                (false, true) => state.extend_column_selection_replacing(sheet, column),
                (false, false) => state.select_column(sheet, column),
            }
        } else if response.secondary_clicked() && !is_column_selected {
            // `&& !is_column_selected`: a right-click *inside* the selection (even a
            // non-contiguous one) leaves it intact and the menu acts on the whole
            // selection; outside the selection, it replaces it with the targeted column
            // (#152, #159).
            state.select_column(sheet, column);
        } else if response.contains_pointer()
            && !press_here
            && !grid_drag_in_progress(ui.ctx())
            && !cell_drag_marked(ui.ctx(), sheet)
            && ui.input(|i| i.pointer.primary_down())
            && state.selection(sheet).is_some()
        {
            // Drag started from another letter: extend on hover. A press started on this
            // letter does not belong here — otherwise a Ctrl+click, which toggles on
            // release, would already have added the anchor → column range during the press.
            state.extend_column_selection(sheet, column);
        }
        // Columns targeted by the context menu: the whole selected range if `column`
        // is part of it (menu opened on an already placed multiple selection), else
        // `column` alone — a right-click outside the selected range has already reduced
        // it to itself above.
        let target_columns: Vec<NodeId> = state
            .selection(sheet)
            .map(|selection| selection.columns(state.tree(), sheet))
            .filter(|columns| columns.contains(&column))
            .unwrap_or_else(|| vec![column]);
        response.context_menu(|ui| {
            column_properties_menu(ui, state, actions, pass, &target_columns);
        });
    });
    is_column_selected
}

/// Menu of the letter row (#152): plot and add, clipboard, column type and role,
/// then clear — flat, without a "Columns ▸" wrapper. Lazy computation of
/// [`AppState::grid_menu`], for the same reason as in `cell_widget`.
fn column_properties_menu(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
    target_columns: &[NodeId],
) {
    let sheet = pass.sheet;
    let menu = state.grid_menu(sheet);
    let mut sections = MenuSections::new();
    sections.section(ui, true, |ui| {
        plot_menu(ui, actions, sheet, target_columns);
        send_to_graph_menu(
            ui,
            pass.inputs.graph_targets,
            actions,
            sheet,
            target_columns,
        );
        add_column_entry(ui, sheet, actions);
        super::analysis_menu::analysis_entry(
            ui,
            state,
            actions,
            super::analysis_menu::AnalysisTarget::Columns {
                sheet,
                columns: target_columns,
            },
        );
    });
    if let Some(menu) = &menu {
        grid_clipboard_section(ui, &mut sections, state, actions, pass, menu);
    }
    sections.section(ui, true, |ui| {
        column_type_role_menus(ui, state, actions, target_columns);
    });
    super::analysis_menu::calculation_section(ui, &mut sections, state, actions, target_columns);
    if let Some(menu) = &menu {
        grid_erase_section(ui, &mut sections, state, actions, sheet, menu);
    }
    // Last, like the properties of an object (#565): the metadata of the
    // column, hidden by default, one column at a time.
    sections.section(ui, true, |ui| {
        let single = (target_columns.len() == 1).then(|| target_columns[0]);
        let response = ui
            .add_enabled(
                single.is_some(),
                egui::Button::new(tr!("column-show-metadata")),
            )
            .on_hover_text(tr!("column-show-metadata", "hint"))
            .on_disabled_hover_text(tr!("column-show-metadata", "disabled"));
        if let (true, Some(column)) = (response.clicked(), single) {
            actions.push(Action::ViewColumnMetadata { column });
            ui.close();
        }
    });
}

/// Menu of a selection of **whole rows** of an x' sheet (#166): Plot and Send to
/// plot the rows (one series per row, against the x'), then clipboard and clear
/// as for columns. `plottable` is false on a sheet with no x' (#493): Plot and
/// Send to stay, grayed out with their reason; only Analysis acts.
fn row_properties_menu(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
    payload: &RowDragPayload,
    plottable: bool,
) {
    let sheet = payload.sheet;
    let menu = state.grid_menu(sheet);
    let mut sections = MenuSections::new();
    sections.section(ui, true, |ui| {
        if plottable {
            plot_rows_menu(ui, actions, payload);
            send_rows_to_graph_menu(ui, pass.inputs.graph_targets, actions, payload);
        } else {
            ui.add_enabled(false, egui::Button::new(tr!("workbook-plot-menu")))
                .on_disabled_hover_text(tr!("row-plot-needs-x-prime"));
            send_rows_to_graph_disabled(ui, pass.inputs.graph_targets);
        }
        let rows: Vec<(NodeId, usize)> = payload.rows.iter().map(|row| (sheet, *row)).collect();
        super::analysis_menu::analysis_entry(
            ui,
            state,
            actions,
            super::analysis_menu::AnalysisTarget::Rows { rows: &rows },
        );
    });
    if let Some(menu) = &menu {
        grid_clipboard_section(ui, &mut sections, state, actions, pass, menu);
        grid_erase_section(ui, &mut sections, state, actions, sheet, menu);
    }
}

/// "Plot" of a selection of rows: the same plot types as [`plot_menu`], pushing
/// [`Action::PlotRows`].
pub(super) fn plot_rows_menu(
    ui: &mut egui::Ui,
    actions: &mut Vec<Action>,
    payload: &RowDragPayload,
) {
    ui.menu_button(tr!("workbook-plot-menu"), |ui| {
        for (label, plot_type) in [
            (tr!("plot-type-line"), PlotType::Line),
            (tr!("plot-type-scatter"), PlotType::Scatter),
            (tr!("plot-type-line-symbol"), PlotType::LineScatter),
            (tr!("plot-type-bar"), PlotType::Bar),
        ] {
            if ui.button(label).clicked() {
                actions.push(Action::PlotRows {
                    sheet: payload.sheet,
                    rows: payload.rows.clone(),
                    plot_type,
                });
                ui.close();
            }
        }
    });
}

/// The right-click on a grid box (cell, row number, header field, corner). On a
/// selection of **whole columns or rows**, it is the menu of the column letters
/// — Plot, Send to, clipboard, type and role, clear — applied to the columns of
/// the selection; on a range of cells or fields, clipboard and clear only.
fn selection_context_menu(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
) {
    let sheet = pass.sheet;
    let whole = state
        .selection(sheet)
        .filter(|selection| selection.is_columns() || selection.is_full_rows())
        .map(|selection| selection.columns(state.tree(), sheet));
    // Whole rows on an x' sheet (#166): plot the **rows**, not all the columns
    // they cross.
    if let Some(payload) = state.row_drag_payload(sheet) {
        row_properties_menu(ui, state, actions, pass, &payload, true);
        return;
    }
    // Whole rows with no x' (#493): the rows menu all the same, to analyze them.
    if let Some(payload) = state.analysis_rows_target(sheet) {
        row_properties_menu(ui, state, actions, pass, &payload, false);
        return;
    }
    match whole {
        Some(columns) if !columns.is_empty() => {
            column_properties_menu(ui, state, actions, pass, &columns);
        }
        _ => {
            if let Some(menu) = state.grid_menu(sheet) {
                grid_edit_menu(ui, state, actions, pass, &menu);
            }
        }
    }
}

/// Add available even without a selection, shared by the workbook and the empty
/// part of the grid.
fn add_column_entry(ui: &mut egui::Ui, sheet: NodeId, actions: &mut Vec<Action>) {
    if ui.button(tr!("workbook-column-add")).clicked() {
        actions.push(Action::AddColumn { sheet });
        ui.close();
    }
}

/// `Move ▸` submenu (#319): four entries that move the targeted columns within
/// their worksheet (never elsewhere). Painted by `column_type_role_menus`, so a
/// single implementation for the right-click on letters and the Columns menu of
/// the bar. An entry is **grayed out**, reason in a tooltip, when the gesture
/// would change nothing — all or nothing: a single column that cannot move
/// grays out Left or Right for all (`column_move::target_order`, the same
/// decision as the one that executes).
fn move_columns_menu(
    ui: &mut egui::Ui,
    state: &AppState,
    actions: &mut Vec<Action>,
    target_columns: &[NodeId],
) {
    let sheet = target_columns
        .first()
        .and_then(|column| state.tree().node(*column)?.parent());
    let order: Vec<NodeId> = sheet
        .map(|sheet| {
            state
                .visible_columns(sheet)
                .into_iter()
                .map(|(id, _, _)| id)
                .collect()
        })
        .unwrap_or_default();
    ui.menu_button(tr!("column-move"), |ui| {
        let entries = [
            (
                ColumnMove::First,
                tr!("action-move-columns-first"),
                tr!("action-move-columns-first", "hint"),
                tr!("action-move-columns-first", "disabled"),
            ),
            (
                ColumnMove::Left,
                tr!("action-move-columns-left"),
                tr!("action-move-columns-left", "hint"),
                tr!("action-move-columns-left", "disabled"),
            ),
            (
                ColumnMove::Right,
                tr!("action-move-columns-right"),
                tr!("action-move-columns-right", "hint"),
                tr!("action-move-columns-right", "disabled"),
            ),
            (
                ColumnMove::Last,
                tr!("action-move-columns-last"),
                tr!("action-move-columns-last", "hint"),
                tr!("action-move-columns-last", "disabled"),
            ),
        ];
        for (to, label, hint, disabled) in entries {
            let available = target_order(&order, target_columns, to).is_some();
            let clicked = ui
                .add_enabled(available, egui::Button::new(label))
                .on_hover_text(hint)
                .on_disabled_hover_text(disabled)
                .clicked();
            if let (true, Some(sheet)) = (clicked, sheet) {
                actions.push(Action::MoveColumns {
                    sheet,
                    columns: target_columns.to_vec(),
                    to,
                });
                ui.close();
            }
        }
    });
}

/// Type and role of the targeted columns: same target and same actions in the
/// Workbook menu and on right-click. A heterogeneous selection ticks no choice.
pub(super) fn column_type_role_menus(
    ui: &mut egui::Ui,
    state: &AppState,
    actions: &mut Vec<Action>,
    target_columns: &[NodeId],
) {
    let columns: Vec<_> = target_columns
        .iter()
        .filter_map(|id| state.tree().node(*id)?.as_column())
        .collect();
    let first = columns.first();
    let column_type = first
        .map(|column| column.column_type())
        .filter(|kind| columns.iter().all(|column| column.column_type() == *kind));
    let role = first
        .map(|column| column.meta().role)
        .filter(|role| columns.iter().all(|column| column.meta().role == *role));
    ui.add_enabled_ui(!target_columns.is_empty(), |ui| {
        move_columns_menu(ui, state, actions, target_columns);
        // Manual choice of the column type — destructive conversion accepted
        // (`Action::SetColumnType`/`Command::
        // SetColumnType`, `stokesforge-core::Column::set_column_type`):
        // non-numeric text cleared when switching to `Numeric`, as for any
        // direct entry in a numeric column.
        ui.menu_button(tr!("column-type"), |ui| {
            // Greyed, with its reason, only when no targeted column can change
            // type; otherwise the action skips the ones that cannot (#431).
            let lock = state.column_type_lock(target_columns);
            for candidate in [ColumnType::Numeric, ColumnType::Mixed] {
                let selected = column_type == Some(candidate);
                let label = type_label(candidate);
                let clicked = match lock {
                    None => menu_choice(ui, selected, label).clicked(),
                    Some(lock) => {
                        let reason = match lock {
                            ColumnTypeLock::Formula => tr!("disabled-column-type-formula"),
                            ColumnTypeLock::Calculated => tr!("disabled-column-type-calculated"),
                        };
                        ui.add_enabled(false, |ui: &mut egui::Ui| menu_choice(ui, selected, label))
                            .on_disabled_hover_text(reason)
                            .clicked()
                    }
                };
                if clicked {
                    if Some(candidate) != column_type {
                        actions.push(Action::SetColumnsType {
                            columns: target_columns.to_vec(),
                            column_type: candidate,
                        });
                    }
                    ui.close();
                }
            }
        });
        // The role describes the columns, and stays shared with the Workbook menu
        // like the type.
        ui.menu_button(tr!("column-role"), |ui| {
            for candidate in ColumnRole::ALL {
                if menu_choice(ui, role == Some(candidate), role_label(candidate)).clicked() {
                    if Some(candidate) != role {
                        actions.push(Action::SetColumnsRole {
                            columns: target_columns.to_vec(),
                            role: candidate,
                        });
                    }
                    ui.close();
                }
            }
        });
        // View setting (#330): not undoable, no confirmation, like setting a width.
        // Grayed out when no targeted column has a stored width — the selection is
        // handled as a whole.
        let resettable = !state.columns_with_width(target_columns).is_empty();
        if ui
            .add_enabled(
                resettable,
                egui::Button::new(tr!("action-reset-column-widths")),
            )
            .on_hover_text(tr!("action-reset-column-widths", "hint"))
            .on_disabled_hover_text(tr!("action-reset-column-widths", "disabled"))
            .clicked()
        {
            actions.push(Action::ResetColumnWidths {
                columns: target_columns.to_vec(),
            });
            ui.close();
        }
    });
}

/// "Reset Column Widths" entry of a sheet (#330): Workbook ▸ Sheet and the tab's
/// right-click (on the tab side, the tab strip has no state: see
/// `TabEvent::ResetColumnWidths`). All the columns of the sheet; the row-number
/// gutter also returns to its default width, without being recorded.
pub(super) fn reset_sheet_widths_entry(
    ui: &mut egui::Ui,
    state: &AppState,
    actions: &mut Vec<Action>,
    sheet: NodeId,
) {
    let columns = state.sheet_column_ids(sheet);
    let resettable = !state.columns_with_width(&columns).is_empty();
    if ui
        .add_enabled(
            resettable,
            egui::Button::new(tr!("action-reset-sheet-column-widths")),
        )
        .on_hover_text(tr!("action-reset-sheet-column-widths", "hint"))
        .on_disabled_hover_text(tr!("action-reset-sheet-column-widths", "disabled"))
        .clicked()
    {
        forget_gutter_width(ui.ctx(), sheet);
        actions.push(Action::ResetColumnWidths { columns });
        ui.close();
    }
}

/// Create a graph from the targeted columns — work package "plot from a
/// workbook". The X/Y pairing rule (each Y takes the nearest X column to its
/// left) lives in `AppState::plot_columns`/`series_from_columns`; this menu only
/// chooses the plot type and pushes the action on `target_columns`. First level
/// of the right-click on letters as well as of the Workbook menu (#152).
pub(super) fn plot_menu(
    ui: &mut egui::Ui,
    actions: &mut Vec<Action>,
    sheet: NodeId,
    target_columns: &[NodeId],
) {
    ui.add_enabled_ui(!target_columns.is_empty(), |ui| {
        ui.menu_button(tr!("workbook-plot-menu"), |ui| {
            for (label, plot_type) in [
                (tr!("plot-type-line"), PlotType::Line),
                (tr!("plot-type-scatter"), PlotType::Scatter),
                (tr!("plot-type-line-symbol"), PlotType::LineScatter),
                (tr!("plot-type-bar"), PlotType::Bar),
            ] {
                if ui.button(label).clicked() {
                    actions.push(Action::PlotColumns {
                        sheet,
                        columns: target_columns.to_vec(),
                        plot_type,
                    });
                    ui.close();
                }
            }
        });
    });
}

/// Columns menu of the Workbook bar: Add Column, then Type and Role.
pub(super) fn columns_menu_contents(
    ui: &mut egui::Ui,
    state: &AppState,
    actions: &mut Vec<Action>,
    sheet: NodeId,
    target_columns: &[NodeId],
) {
    let mut sections = MenuSections::new();
    sections.section(ui, true, |ui| add_column_entry(ui, sheet, actions));
    sections.section(ui, true, |ui| {
        column_type_role_menus(ui, state, actions, target_columns);
    });
    sections.section(ui, true, |ui| {
        if ui
            .add_enabled(
                state.any_formula(target_columns),
                egui::Button::new(tr!("action-remove-formula-keep-data")),
            )
            .on_hover_text(tr!("action-remove-formula-keep-data", "hint"))
            .on_disabled_hover_text(tr!("action-remove-formula-keep-data", "disabled"))
            .clicked()
        {
            actions.push(Action::RemoveColumnsFormulaKeepData {
                columns: target_columns.to_vec(),
            });
            ui.close();
        }
    });
}

/// "Metadata" box of the header: the summary of the metadata of the original
/// file ("23 keys"), read-only. A click opens the window that lists them
/// ([`column_metadata_window`](crate::app::plot_settings::column_metadata_window)).
/// Outside field selection: there is nothing to copy, clear or edit.
fn metadata_cell_widget(
    ui: &mut egui::Ui,
    state: &AppState,
    actions: &mut Vec<Action>,
    column: NodeId,
) {
    ui.scope(|ui| {
        ui.set_min_height(HEADER_SUBROW_HEIGHT);
        ui.set_max_height(HEADER_SUBROW_HEIGHT);
        let rect = ui.available_rect_before_wrap();
        header_row_separator(ui, rect);
        let summary = state.file_metadata_summary(column);
        if summary.is_empty() {
            return;
        }
        let response = ui.interact(
            rect,
            ui.id().with(("stokesforge_metadata_cell", column.raw())),
            egui::Sense::click(),
        );
        ui.put(
            rect,
            egui::Label::new(
                egui::RichText::new(icon_label("📋", &summary))
                    .color(stokesforge_widgets::theme::gutter_text_color()),
            )
            .selectable(false)
            .truncate(),
        );
        if response.clicked() {
            actions.push(Action::ViewColumnMetadata { column });
        }
        response.on_hover_text(tr!("workbook-metadata-summary", "hint"));
    });
}

/// "Results" box of the header (#564): the title of the latest calculation of
/// the column, then "+N" for N other ones; empty when none. A click opens the
/// column-results window
/// ([`column_results_window`](crate::app::window_column_results::column_results_window)).
fn results_cell_widget(
    ui: &mut egui::Ui,
    state: &AppState,
    actions: &mut Vec<Action>,
    column: NodeId,
) {
    ui.scope(|ui| {
        ui.set_min_height(HEADER_SUBROW_HEIGHT);
        ui.set_max_height(HEADER_SUBROW_HEIGHT);
        let rect = ui.available_rect_before_wrap();
        header_row_separator(ui, rect);
        let summary = state.column_results_summary(column);
        if summary.is_empty() {
            return;
        }
        let response = ui.interact(
            rect,
            ui.id().with(("stokesforge_results_cell", column.raw())),
            egui::Sense::click(),
        );
        ui.put(
            rect,
            egui::Label::new(
                egui::RichText::new(summary.as_str())
                    .color(stokesforge_widgets::theme::gutter_text_color()),
            )
            .selectable(false)
            .truncate(),
        );
        if response.clicked() {
            actions.push(Action::ViewColumnResults { column });
        }
        // A narrow column cuts the text (and its "+N"): the tooltip has it whole.
        response.on_hover_text(format!(
            "{summary}\n{}",
            tr!("column-results-summary", "hint")
        ));
    });
}

/// Thin separator line under a row of the stacked header (letter, or one of the
/// four fields): without it, the four field rows had no fill of their own and
/// blended visually into one another (unlike the data rows, striped by
/// `TableBuilder::striped`).
fn header_row_separator(ui: &egui::Ui, rect: egui::Rect) {
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
}

/// The refusal tint of a header cell (#410): fills the cell **between** its
/// horizontal grid lines (the lines are centred on the top and bottom edges of
/// the cell), so a translucent fill never darkens a line.
fn paint_refusal_tint(ui: &egui::Ui, cell: egui::Rect) {
    ui.painter().rect_filled(
        refusal_tint_rect(ui, cell),
        0.0,
        stokesforge_widgets::theme::field_refused_fill(),
    );
}

/// The orange state of a formula the field just rewrote (a range written with a
/// comma, #433, S-R17): the app state hands the sentence over once, the cell
/// stays orange with a bubble for [`stokesforge_widgets::field_state::REWRITTEN_SECONDS`].
fn rewritten_formula_state(
    ui: &egui::Ui,
    state: &mut AppState,
    column: NodeId,
    id: egui::Id,
    rect: egui::Rect,
    response: &egui::Response,
    shown: Option<&str>,
) {
    let now = ui.input(|i| i.time);
    // The orange lives only while the column holds the rewritten formula: red,
    // undone, replaced or removed, a running flag and a pending sentence go.
    if !state.formula_rewrite_holds(column) {
        stokesforge_widgets::field_state::clear(ui.ctx(), id);
        state.forget_formula_rewrite(column);
        return;
    }
    if let Some(message) = state.take_formula_warning(column) {
        stokesforge_widgets::field_state::flag(
            ui.ctx(),
            id,
            stokesforge_widgets::field_state::FieldIssue::Clamped { message },
            now,
            stokesforge_widgets::field_state::REWRITTEN_SECONDS,
        );
    }
    if let Some(issue) = stokesforge_widgets::field_state::active(ui.ctx(), id, now) {
        ui.painter().rect_filled(
            refusal_tint_rect(ui, rect),
            0.0,
            stokesforge_widgets::theme::field_clamped_fill(),
        );
        stokesforge_widgets::field_state::show_bubble(response, &issue, shown);
    }
}

/// True if `text` does not fit on one line of `rect` (the label elides it).
fn text_is_elided(ui: &egui::Ui, text: &str, rect: egui::Rect) -> bool {
    let font = egui::TextStyle::Body.resolve(ui.style());
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
        .size()
        .x
        > rect.width()
}

fn refusal_tint_rect(ui: &egui::Ui, cell: egui::Rect) -> egui::Rect {
    let line = ui.visuals().widgets.noninteractive.bg_stroke.width;
    cell.shrink2(egui::vec2(0.0, line))
}

/// Background of a gutter box of the grid, in three levels — see
/// [`stokesforge_widgets::theme::header_letter_row_fill`]/[`stokesforge_widgets::theme::
/// header_letter_row_touched_fill`]/[`stokesforge_widgets::theme::
/// header_letter_row_selected_fill`]: rest, concerned by the current selection
/// without being so directly, or selected itself (the strongest level wins).
/// Shared by [`column_header_widget`], [`row_number_
/// widget`], [`header_row_label_widget`] and the "#" of [`row_number_header_
/// widget`].
fn gutter_fill(selected: bool, touched: bool) -> egui::Color32 {
    if selected {
        stokesforge_widgets::theme::header_letter_row_selected_fill()
    } else if touched {
        stokesforge_widgets::theme::header_letter_row_touched_fill()
    } else {
        stokesforge_widgets::theme::header_letter_row_fill()
    }
}

/// [`gutter_fill`] of a column letter: the column the pick mode selected (#630)
/// is painted like a selected one, in [`stokesforge_widgets::theme::pick_mode_color`] instead
/// of the accent. Only that column: a selection made before the pick keeps its
/// own colours (#644, trial 644-1), so do the row and header-row gutters, which
/// call [`gutter_fill`] directly.
fn column_gutter_fill(
    state: &AppState,
    column: NodeId,
    selected: bool,
    touched: bool,
) -> egui::Color32 {
    if state.pick_selects(column) {
        stokesforge_widgets::theme::pick_mode_color().gamma_multiply(0.42)
    } else {
        gutter_fill(selected, touched)
    }
}

/// The fill of a selected cell or header field of `column`: the selection
/// colour, or the pick mode's colour for the column the pick selected (#630),
/// painted the same way. A selection made before the pick keeps the selection
/// colour (#644, trial 644-1).
fn selection_fill(ui: &egui::Ui, state: &AppState, column: NodeId) -> egui::Color32 {
    let base = if state.pick_selects(column) {
        stokesforge_widgets::theme::pick_mode_color()
    } else {
        ui.visuals().selection.bg_fill
    };
    base.linear_multiply(0.35)
}

/// An editable row of the stacked header, for a single field of
/// [`stokesforge_core::ColumnMeta`] — the same selection/edit scheme as
/// [`cell_widget`] for a data cell: a single click selects (identical
/// highlight), double-click edits; driven by [`AppState::
/// header_editing`]/[`AppState::select_header_field`] rather than by
/// [`AppState::editing`]/[`AppState::select_cell`].
///
/// Shows only the field **value**, empty if the field is — no placeholder
/// repeated per column: the field label ("Long Name", "Units", "Comments",
/// "F(x)=") lives once in the row-number gutter, see
/// [`row_number_header_widget`].
#[allow(clippy::too_many_arguments)]
fn header_field_widget(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
    column: NodeId,
    field: HeaderField,
    height: f32,
    column_selected: bool,
) {
    let sheet = pass.sheet;
    // `actions` is not used to validate the entry — that goes through
    // `AppState::commit_header_edit`, called directly (transient mutation, like
    // `commit_edit`) — but it is used by the context menu below, which pushes
    // actions as everywhere else.
    ui.scope(|ui| {
        ui.set_min_height(height);
        ui.set_max_height(height);
        let rect = ui.available_rect_before_wrap();
        header_row_separator(ui, rect);
        let editing_here = state
            .header_editing()
            .is_some_and(|edit| edit.column == column && edit.field == field);
        if editing_here {
            // What the Formula row says while typing (unknown letter, column that reads
            // itself, modified `#REF`) is decided in `app-state`: the grid paints it. The
            // field always writes what is typed (#433), so it never stays open.
            let visible = ui.is_rect_visible(rect);
            let refusal = state.header_edit_issue();
            let help = visible && field == HeaderField::Formula && state.show_column_formula_help();
            mark_edit_painted(ui.ctx());
            let Some(edit) = state.header_editing_mut() else {
                return;
            };
            let opening = if edit.typed {
                inplace_edit::Opening::KeepCursor
            } else {
                inplace_edit::Opening::SelectAll
            };
            // The shared in-place edit contract (#224); it consumes Enter, Tab and Escape,
            // which the shortcut block further down must not see again (#38).
            // The "?" of the F(x)= cell (#404, S-T6, #410): only while it is edited,
            // painted just right of the cell in a layer above the grid, over the
            // neighbouring column, so the field keeps the whole width of the cell.
            // The icon never takes the focus whose loss ends the edit.
            let id = stable_edit_id(ui.ctx(), ("header_edit", column.raw(), field as u8));
            let mut paint = |ui: &mut egui::Ui, width: f32| {
                inplace_edit::show(
                    ui,
                    id,
                    egui::TextEdit::singleline(&mut edit.buffer)
                        .frame(egui::Frame::NONE)
                        .desired_width(width),
                    opening,
                    inplace_edit::FocusLoss::Ends,
                    None,
                )
            };
            // A text that will not compute tints the cell itself (#410): the fill
            // follows the cell and never crosses its grid lines, unlike a frame.
            // The bubble with the reason stays.
            if refusal.is_some() && visible {
                paint_refusal_tint(ui, rect);
            }
            let shown = paint(ui, f32::INFINITY);
            if let Some(message) = refusal.as_deref().filter(|_| visible) {
                stokesforge_widgets::field_state::show_bubble(
                    &shown.response,
                    &stokesforge_widgets::field_state::FieldIssue::refused(message),
                    None,
                );
            }
            if help {
                // The icon sits on the neighbouring cell, whose edge is only known
                // once the header row is laid out: remember this cell, the table
                // paints the icon afterwards (#410).
                ui.ctx().data_mut(|data| {
                    data.insert_temp(formula_help_cell_id(sheet), Some((column, rect)));
                });
            }
            match shown.end {
                None => {}
                Some(inplace_edit::EditEnd::Cancel) => state.cancel_header_edit(),
                Some(end) => {
                    // A dialog is open in the main window: the write would be
                    // refused, so the field stays open with its text (#471).
                    if pass.refuses_entry() {
                        inplace_edit::keep_open(ui.ctx(), id);
                        return;
                    }
                    // Enter, Tab and a click elsewhere always write (#433): a text that does
                    // not read is kept and framed once the field is closed. Escape cancels.
                    let write = match inplace_edit::resolve(end, false, false) {
                        inplace_edit::Resolution::Stay => return,
                        inplace_edit::Resolution::Close { write, .. } => write,
                    };
                    if !write {
                        state.cancel_header_edit();
                        return;
                    }
                    let (tab, shift) = match end {
                        inplace_edit::EditEnd::Tab { shift } => (true, shift),
                        _ => (false, false),
                    };
                    state.commit_header_edit();
                    if tab && !shift && is_last_visible_column(state, sheet, column) {
                        // Tab validates on any header field of the last column (#52): same gesture as
                        // Tab on the last column of a data row — adds a column rather than entering
                        // the data (see `Action::AddColumnAndSelectHeaderField`).
                        actions.push(Action::AddColumnAndSelectHeaderField { sheet, field });
                    } else if tab {
                        state.move_selection_tab(sheet, shift);
                    }
                }
            }
            return;
        }
        let text = header_field_text(state, column, field);
        let id = ui.id().with((column.raw(), field as u8));
        let response = ui.interact(rect, id, egui::Sense::click_and_drag());
        // Highlighted if this exact field is selected, or if the whole column is
        // (selection made from the letter row, see `column_header_widget`): the
        // selection of a column must show on its 5 header rows, not only on the letter
        // row.
        let selected = column_selected || state.is_header_field_selected(sheet, column, field);
        if selected {
            ui.painter()
                .rect_filled(rect, 0.0, selection_fill(ui, state, column));
        }
        // The tint goes under the text.
        let issue = (field == HeaderField::Formula)
            .then(|| state.formula_issue(column))
            .flatten();
        if issue.is_some() {
            paint_refusal_tint(ui, rect);
        }
        // egui's own tooltip of an elided label is off: the bubble below shows
        // the full text itself, so only one bubble ever opens (#433).
        let elided = field == HeaderField::Formula && text_is_elided(ui, &text, rect);
        ui.put(
            rect,
            egui::Label::new(egui::RichText::new(text.clone()))
                .selectable(false)
                .truncate()
                .show_tooltip_when_elided(field != HeaderField::Formula),
        );
        // A formula that does not compute (`#REF`, a letter that names no column, a
        // syntax error, a loop) shows its tinted cell and bubble (#321, #410, #433).
        // The sentence comes from `app-state`.
        if field == HeaderField::Formula {
            let shown = elided.then_some(text.as_str());
            if let Some(message) = issue {
                stokesforge_widgets::field_state::show_bubble(
                    &response,
                    &stokesforge_widgets::field_state::FieldIssue::refused(message),
                    shown,
                );
            } else {
                rewritten_formula_state(ui, state, column, id, rect, &response, shown);
            }
        }
        if response.double_clicked() {
            state.begin_header_edit(column, field);
            return;
        }
        // Same mouse multi-selection logic as for data cells (click/drag/Shift-click)
        // — see the detailed comment of `cell_widget`.
        let modifiers = ui.input(|i| i.modifiers);
        let (command, shift) = (modifiers.command, modifiers.shift);
        if response.drag_started() {
            mark_drag(ui.ctx(), sheet, DragZone::HeaderField);
        }
        let dragging = response.contains_pointer()
            && !press_started_in(ui, rect)
            && !grid_drag_in_progress(ui.ctx())
            && !cell_drag_marked(ui.ctx(), sheet)
            && !letters_drag_marked(ui.ctx(), sheet)
            && ui.input(|i| i.pointer.primary_down())
            && state.selection(sheet).is_some();
        if response.drag_started() && command {
            state.add_header_field_selection(sheet, column, field);
        } else if response.clicked() && command && !shift {
            state.toggle_header_field_selection(sheet, column, field);
        } else if response.drag_started() || (response.clicked() && !shift) {
            state.select_header_field(sheet, column, field);
        } else if letters_drag_over(ui, &response, sheet) {
            state.extend_column_selection(sheet, column);
        } else if (response.clicked() && shift) || dragging {
            state.extend_header_field_selection(sheet, column, field);
        } else if response.secondary_clicked() && !selected {
            // Same rule as the letter row: a right-click *inside* the selection opens the
            // menu on it without touching it; a right-click outside first reduces it to
            // the targeted box, so that the menu acts on what was just designated and not
            // on a selection forgotten elsewhere.
            state.select_header_field(sheet, column, field);
        }
        // Lazy computation, for the same reason as in `cell_widget`.
        response.context_menu(|ui| selection_context_menu(ui, state, actions, pass));
    });
}

/// Row-number gutter, stacked-header side: the "#" on the letter row — a click
/// selects the whole table (see [`AppState::select_all`]), the same gesture as a
/// click on a column letter or a row number but for the whole — then, aligned
/// with each of the four field rows of [`column_header_widget`], the **label**
/// of the field concerned ("Long Name", "Units", "Comments", "F(x)=", taken
/// from the old Qt UI), once rather than repeated grayed out in each column.
/// The per-column cells now show only the value (see [`header_field_widget`]).
///
/// Consistent from top to bottom with the rest of the gutter: each row has the
/// same background as the "#" ([`gutter_fill`]) — the four label rows used to
/// stay transparent, only the "#" above breaking the column background. Each
/// label now selects its field for **all** the visible columns of the worksheet
/// (drag/Shift-click extends to several fields), symmetric to
/// [`row_number_widget`] on the data side — see [`header_row_label_widget`].
/// Long labels stay on one line (#125): egui truncates them and shows the full
/// text on hover, without overflowing into a neighboring row.
fn row_number_header_widget(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
) {
    let sheet = pass.sheet;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.scope(|ui| {
            ui.set_min_height(HEADER_SUBROW_HEIGHT);
            ui.set_max_height(HEADER_SUBROW_HEIGHT);
            let selected = state.is_all_selected(sheet);
            let rect = ui.available_rect_before_wrap();
            ui.painter()
                .rect_filled(rect, 0.0, gutter_fill(selected, false));
            header_row_separator(ui, rect);
            let id = ui.id().with("stokesforge_select_all");
            let response = stokesforge_widgets::cursors::clickable(
                ui.interact(rect, id, egui::Sense::click())
                    .on_hover_text(tr!("action-select-all")),
            );
            ui.put(
                rect,
                egui::Label::new(
                    egui::RichText::new("#").color(stokesforge_widgets::theme::gutter_text_color()),
                )
                .selectable(false),
            );
            if response.clicked() && selected {
                // A second click deselects (#159).
                state.deselect_all(sheet);
            } else if response.clicked() || (response.secondary_clicked() && !selected) {
                // `&& !selected`: a right-click when everything is already selected opens the
                // menu without touching it — same rule as in the other gutter boxes (see
                // `column_header_widget`).
                state.select_all(sheet);
            }
            response.context_menu(|ui| {
                let mut sections = MenuSections::new();
                sections.section(ui, true, |ui| {
                    selection_context_menu(ui, state, actions, pass);
                });
                if let Some(book) = book_of(state.tree(), sheet) {
                    sections.section(ui, true, |ui| toggle_header_row_menu(ui, state, book));
                }
            });
        });
        let book = book_of(state.tree(), sheet);
        let rows = painted_header_rows(ui.ctx(), state, sheet);
        if rows.x_prime {
            header_row_label_widget(
                ui,
                state,
                actions,
                pass,
                HeaderField::XPrime,
                HEADER_SUBROW_HEIGHT,
                &tr!("column-x-prime"),
            );
        }
        header_row_label_widget(
            ui,
            state,
            actions,
            pass,
            HeaderField::LongName,
            HEADER_LONGNAME_HEIGHT,
            &tr!("column-long-name"),
        );
        header_row_label_widget(
            ui,
            state,
            actions,
            pass,
            HeaderField::Unit,
            HEADER_SUBROW_HEIGHT,
            &tr!("column-units"),
        );
        header_row_label_widget(
            ui,
            state,
            actions,
            pass,
            HeaderField::Comment,
            HEADER_SUBROW_HEIGHT,
            &tr!("column-comments"),
        );
        header_row_label_widget(
            ui,
            state,
            actions,
            pass,
            HeaderField::Formula,
            HEADER_SUBROW_HEIGHT,
            &tr!("workbook-header-formula"),
        );
        let ctx = ui.ctx().clone();
        if rows.metadata {
            static_row_label(
                ui,
                &tr!("common-metadata"),
                &tr!("workbook-metadata-hide"),
                || {
                    if let Some(book) = book {
                        set_header_rows(
                            &ctx,
                            book,
                            HeaderRows {
                                metadata: false,
                                ..rows
                            },
                        );
                    }
                },
            );
        }
        if rows.results {
            static_row_label(
                ui,
                &tr!("common-results"),
                &tr!("workbook-results-hide"),
                || {
                    if let Some(book) = book {
                        set_header_rows(
                            &ctx,
                            book,
                            HeaderRows {
                                results: false,
                                ..rows
                            },
                        );
                    }
                },
            );
        }
    });
}

/// The gutter label of a read-only header row (Metadata, Results): its name,
/// and in the right-click the entry that hides the row (`on_hide`).
fn static_row_label(ui: &mut egui::Ui, label: &str, hide: &str, on_hide: impl FnOnce()) {
    ui.scope(|ui| {
        ui.set_min_height(HEADER_SUBROW_HEIGHT);
        ui.set_max_height(HEADER_SUBROW_HEIGHT);
        let rect = ui.available_rect_before_wrap();
        ui.painter()
            .rect_filled(rect, 0.0, gutter_fill(false, false));
        header_row_separator(ui, rect);
        let response = ui.put(
            rect,
            egui::Label::new(
                egui::RichText::new(label).color(stokesforge_widgets::theme::gutter_text_color()),
            )
            .selectable(false)
            .truncate()
            .sense(egui::Sense::click()),
        );
        // Mirror of the Workbook menu: nothing is reachable by right-click alone.
        response.context_menu(|ui| {
            if ui.button(hide).clicked() {
                on_hide();
                ui.close();
            }
        });
    });
}

/// A row of the gutter, header side (see [`row_number_header_widget`]): the
/// label of a field, at the exact height of the row of
/// [`column_header_widget`] it runs along — and, since whole-field selection
/// exists, a real selection gesture, exact mirror of [`row_number_widget`] for
/// the data rows and of [`column_header_widget`] for the columns: the whole
/// width of the label selects the field for **all** the visible columns of the
/// worksheet (drag/Shift-click extends to several fields), the right-click opens
/// the same edit context menu ([`grid_edit_menu`]).
fn header_row_label_widget(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
    field: HeaderField,
    height: f32,
    label: &str,
) {
    let sheet = pass.sheet;
    ui.scope(|ui| {
        ui.set_min_height(height);
        ui.set_max_height(height);
        let selected = state.is_header_row_selected(sheet, field);
        let rect = ui.available_rect_before_wrap();
        ui.painter()
            .rect_filled(rect, 0.0, gutter_fill(selected, false));
        header_row_separator(ui, rect);
        let id = ui.id().with(("stokesforge_header_row_label", field as u8));
        let response = ui.interact(rect, id, egui::Sense::click_and_drag());
        ui.put(
            rect,
            egui::Label::new(
                egui::RichText::new(label).color(stokesforge_widgets::theme::gutter_text_color()),
            )
            .selectable(false)
            .truncate(),
        );
        let shift = ui.input(|i| i.modifiers.shift);
        if response.drag_started() || (response.clicked() && !shift) {
            state.select_header_row(sheet, field);
        } else if response.clicked() && shift {
            state.extend_header_row_selection(sheet, field);
        } else if response.contains_pointer()
            && !cell_drag_marked(ui.ctx(), sheet)
            && !letters_drag_marked(ui.ctx(), sheet)
            && ui.input(|i| i.pointer.primary_down())
            && state.selection(sheet).is_some()
        {
            // Same gesture as for data cells and the letter row — extend during the drag,
            // not only on the starting click (see the detailed comment of `cell_widget`).
            state.extend_header_row_selection(sheet, field);
        } else if response.secondary_clicked() && !selected {
            // Right-click outside the selection: reduce it to this field before opening
            // the menu — same rule as in the other three zones.
            state.select_header_row(sheet, field);
        }
        // `grid_menu` **inside** the closure, never before — same reason as in
        // `cell_widget`/`row_number_widget`: computed outside, it would be recomputed
        // on every frame for each of the 4 rows.
        response.context_menu(|ui| selection_context_menu(ui, state, actions, pass));
    });
}

/// Current value of a header field, as displayed outside editing.
fn header_field_text(state: &AppState, column: NodeId, field: HeaderField) -> String {
    state.header_field_display_text(column, field)
}

/// Keys that the grid claims from egui as long as it has keyboard focus (#38):
/// Tab and the arrows. egui handles them at the **start** of the frame
/// (`Focus::begin_pass`) to move its own focus from widget to widget, unless the
/// focused widget claims them through this filter — reading them afterwards
/// with `key_pressed`, as the grid used to, removes nothing: the selection
/// advanced (or not), and the focus left anyway for the rest of the interface.
/// Escape stays with egui: it gives the focus back.
const GRID_KEYS: egui::EventFilter = egui::EventFilter {
    tab: true,
    horizontal_arrows: true,
    vertical_arrows: true,
    escape: false,
};

/// egui memory key of the last focus anchor that a grid claimed
/// ([`claim_grid_focus`]) — a way to recognize, from the rest of the
/// application, that keyboard focus is on the grid and not on a text field.
fn grid_focus_owner_key() -> egui::Id {
    egui::Id::new("stokesforge_grid_focus_owner")
}

/// Identifier of the grid's focus anchor widget for `sheet` — one per worksheet
/// and per `Ui`, so that the floating workbook and its detached copy do not
/// fight over the same identifier.
fn grid_focus_id(ui: &egui::Ui, sheet: NodeId) -> egui::Id {
    ui.id().with(("grid_focus", sheet.raw()))
}

/// The grid takes keyboard focus: its selection now receives Tab and the arrows
/// (see [`GRID_KEYS`]).
fn claim_grid_focus(ctx: &egui::Context, anchor: egui::Id) {
    ctx.memory_mut(|memory| memory.request_focus(anchor));
    ctx.data_mut(|data| data.insert_temp(grid_focus_owner_key(), anchor));
}

/// True if a widget **other than a grid** has keyboard focus — typically a text
/// field, which then keeps Enter, Delete, Tab… Replaces the
/// `focused().is_some()` test wherever the grid can legitimately hold the focus
/// (#38): without it, a focused grid would make its neighbors pass for fields
/// being typed in.
pub(super) fn keyboard_focus_outside_grid(ctx: &egui::Context) -> bool {
    let Some(focused) = ctx.memory(|memory| memory.focused()) else {
        return false;
    };
    let owner: Option<egui::Id> = ctx.data(|data| data.get_temp(grid_focus_owner_key()));
    owner != Some(focused)
}

/// The grid, in **virtualized** rows: only the visible rows are built, without
/// which a worksheet of a million rows would block every frame. Scoped to
/// `sheet` — see [`book_contents`](crate::app::workbook::book_contents), its
/// only caller.
///
/// Stacked header (letter A/B/C, long name, unit, comment, formula — see
/// [`column_header_widget`]), mouse selection of cells/columns (see
/// [`cell_widget`]), and Ctrl+C/X/V/Delete/Backspace shortcuts scoped to this
/// grid: they are consumed only if no cell and no header field is being edited,
/// **nor the import window open**, so as never to steal the native copy/paste of
/// a `TextEdit` being typed in — the import window is a floating modal dialog
/// painted over this grid, which is always present underneath as long as it is
/// open (see the guard further down, in the function body).
pub(super) fn grid_contents(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    sheet: NodeId,
    pending_vertical_offset: Option<f32>,
    inputs: &GridInputs<'_>,
) -> GridReply {
    let refused = std::cell::Cell::new(false);
    let pass = GridPass {
        sheet,
        inputs,
        refused: &refused,
    };
    let table = grid_pass(ui, state, actions, pass, pending_vertical_offset);
    GridReply {
        table,
        follow_scroll: take_follow_scroll(ui.ctx(), sheet),
        entry_refused: refused.get(),
    }
}

/// The body of [`grid_contents`], up to the table output.
fn grid_pass(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
    pending_vertical_offset: Option<f32>,
) -> Option<egui::scroll_area::ScrollAreaOutput<()>> {
    let sheet = pass.sheet;
    let columns = state.visible_columns(sheet);
    let row_count = state.row_count(sheet);
    if columns.is_empty() {
        let empty = ui.scope(|ui| {
            ui.set_min_height(ui.available_height());
            empty_state(ui, tr!("workbook-grid-no-columns"));
        });
        empty
            .response
            .context_menu(|ui| add_column_entry(ui, sheet, actions));
        return None;
    }
    let (grid_rect, focus_anchor, origin) = prepare_grid(ui, sheet);
    let was_editing = state.editing().is_some() || state.header_editing().is_some();
    let mut extents: Vec<ColumnExtent> = Vec::new();
    let mut row_extents: Vec<RowExtent> = Vec::new();
    let header_rows = painted_header_rows(ui.ctx(), state, sheet);
    let header_height = stacked_header_height(header_rows);
    // #325: the width of a column is a fact of the **column** (`NodeId`, in the
    // actor and the `.stf`), not of its position. egui_extras keeps its own by
    // position and discards them as soon as the number of columns changes
    // (`TableState::load`): so every frame we give it back the width of each
    // column, and we make it forget its state when the ordered list of columns is
    // no longer the previous frame's (add, delete, undo, move, another worksheet,
    // another project). Never a variable `id_salt`: the identifier of the vertical
    // scroll area derives from it, and the scrolling would be lost.
    let column_ids: Vec<NodeId> = columns.iter().map(|(id, _, _)| *id).collect();
    // #534: the table holds only the columns that meet the horizontal viewport
    // (plus one margin column on each side), between two exact spacer columns that
    // stand for the others: the content width, hence the scroll bar and the
    // offset, stay those of the whole worksheet, but a frame costs the visible
    // columns, not the sheet's. Geometry comes from the stored widths (`NodeId`),
    // never from what was painted.
    let spacing_x = ui.spacing().item_spacing.x;
    let nominal: Vec<f32> = column_ids
        .iter()
        .map(|id| state.column_width(*id).unwrap_or(DEFAULT_COLUMN_WIDTH))
        .collect();
    // `ui` is the content of the horizontal scroll area: its clip rectangle is the
    // viewport, and `origin` (the left edge of the gutter) is left of it once scrolled.
    let clip = ui.clip_rect();
    let viewport = ColumnViewport {
        left: clip.left() - origin,
        width: clip.width(),
    };
    // `TableBuilder::reset` puts **all** the columns back to their initial width,
    // gutter included: the gutter gives back the one it had in the previous frame
    // (temporary memory, per worksheet), otherwise every drag of a column would
    // bring it back to 90.
    let gutter_width = ui
        .ctx()
        .data(|data| data.get_temp::<f32>(gutter_width_id(sheet)))
        .unwrap_or(ROW_NUMBER_COLUMN_WIDTH);
    let window = visible_column_window(
        ui,
        &column_ids,
        &nominal,
        spacing_x,
        gutter_width,
        viewport.range(),
    );
    let shown = window.start..window.end;
    // #330: the stored widths of the visible columns enter the key, otherwise
    // putting a column back to the default (its key leaves the table) would change
    // nothing on screen — `TableColumn::initial` is read only after a `reset`.
    // Their value, not just their state: a width set by hand redoes the layout with
    // the value sent. The key follows the **painted** columns: the table keeps its
    // widths by position, so a window that moves is a new list of columns.
    let widths: Vec<Option<u32>> = column_ids[shown.clone()]
        .iter()
        .map(|id| state.column_width(*id).map(f32::to_bits))
        .collect();
    let layout_key = (
        state.snapshot().epoch,
        column_ids[shown.clone()].to_vec(),
        widths,
        (window.start > 0, window.end < window.total),
    );
    let layout_memory = ui.id().with("stokesforge_grid_layout");
    // #337: the first frame of an `egui::Window` is a measuring pass
    // (`Ui::is_sizing_pass`) during which egui_extras shrinks each column to the
    // width its content used (50 instead of 54), then keeps that value. The table
    // therefore forgets its state on the frame that follows a measuring pass, and
    // `TableColumn::initial` gives back the stored widths.
    let sizing_memory = ui.id().with("stokesforge_grid_sizing_pass");
    let after_sizing_pass = ui.data(|data| data.get_temp::<bool>(sizing_memory)) == Some(true);
    ui.data_mut(|data| data.insert_temp(sizing_memory, ui.is_sizing_pass()));
    type LayoutKey = (u64, Vec<NodeId>, Vec<Option<u32>>, (bool, bool));
    let layout_changed = after_sizing_pass
        || ui.data(|data| data.get_temp::<LayoutKey>(layout_memory)) != Some(layout_key.clone());
    if layout_changed {
        ui.data_mut(|data| data.insert_temp(layout_memory, layout_key));
    }
    arm_follow(ui, sheet);
    let mut table = TableBuilder::new(ui)
        .id_salt(GRID_TABLE_SALT)
        .striped(true)
        .resizable(true)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(TableColumn::initial(gutter_width).at_least(MIN_ROW_NUMBER_COLUMN_WIDTH));
    if window.start > 0 {
        table = table.column(TableColumn::exact(window.left).resizable(false));
    }
    for width in &nominal[shown.clone()] {
        table = table.column(TableColumn::initial(*width).at_least(MIN_COLUMN_WIDTH));
    }
    if window.end < window.total {
        table = table.column(TableColumn::exact(window.right).resizable(false));
    }
    if layout_changed {
        table.reset();
    }
    let mut table = table
        .min_scrolled_height(0.0)
        // The table takes the space left by the tab panel, even when its worksheet
        // holds few rows: the grid thus keeps its height and its vertical scrolling.
        .auto_shrink([false, false])
        // Its vertical bar is not drawn here: in the horizontal scroll area, it would
        // follow the right edge of the table and leave the view on a wide grid (B10).
        // Scrolling (wheel, drag) stays active; the visible bar is carried by
        // [`show_grid_vertical_bar`], stuck to the right edge of the window.
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    if let Some(offset) = pending_vertical_offset {
        table = table.vertical_scroll_offset(offset);
    }
    let table_output = table
        .header(header_height, |header| {
            grid_table_header(
                header,
                state,
                actions,
                pass,
                &columns[shown.clone()],
                window,
                &mut extents,
            );
        })
        .body(|body| {
            grid_table_body(
                body,
                state,
                actions,
                pass,
                (&columns[shown.clone()], window),
                row_count,
                &mut row_extents,
            );
        });

    // #534: an entry whose cell the table did not build (scrolled out of the
    // window, horizontally or vertically) is still typed in, before the keyboard.
    paint_unpainted_edit(ui, state, actions, pass, &column_ids);

    // A width is pushed only at the **end of a resize done by hand**: pushing the
    // rendered width on every frame would mark the project modified on every
    // opening (#325).
    for (column, width) in finished_column_resizes(
        ui,
        &column_ids[shown.clone()],
        window.first_rank(),
        &extents,
    ) {
        actions.push(Action::SetColumnWidth { column, width });
    }

    paint_formula_help_icon(ui, actions, sheet, &extents);

    if state.picking() {
        // The pick mode (#630): one surface over the table takes every click,
        // so that a column is picked and nothing is selected, edited, resized or
        // dragged. No keyboard either: typing would start an entry.
        super::pick_mode::grid_overlay(ui, state, actions, sheet, grid_rect, &extents);
    } else {
        // The free area after the last column exists only when the last column is
        // painted: otherwise the right spacer covers the viewport.
        grid_blank_column_target(
            ui,
            actions,
            sheet,
            grid_rect,
            last_column_right(&window, &extents, grid_rect.left()),
        );
        let beyond = (
            window.start.checked_sub(1).map(|index| column_ids[index]),
            column_ids.get(window.end).copied(),
        );
        grid_column_drag_source(ui, state, sheet, grid_rect, &extents, beyond);
        grid_row_drag_source(
            ui,
            state,
            sheet,
            (grid_rect.right(), grid_rect.top() + header_height),
            grid_rect.bottom(),
            &extents,
            &row_extents,
        );
        grid_keyboard(
            ui,
            state,
            actions,
            pass,
            grid_rect,
            focus_anchor,
            was_editing,
        );
    }
    let geometry = FollowGeometry {
        column_ids: &column_ids,
        widths: &nominal,
        spacing: spacing_x,
        gutter: gutter_width,
        viewport,
        body_offset: table_output.state.offset.y,
        body_height: table_output.inner_rect.height(),
    };
    // #534: after the keyboard, so that a move made in this very frame is seen.
    follow_cursor(ui, state, sheet, geometry);
    // #535: last, so that a scroll asked by a drag wins over the keyboard's.
    grid_autoscroll(
        ui,
        state,
        sheet,
        geometry,
        &AutoscrollView {
            body: table_output.inner_rect,
            content_height: table_output.content_size.y,
            content_width: table_output.content_size.x,
            row_count,
        },
    );
    Some(table_output)
}

/// Identifier of an in-place editor of the grid (#534). It names the edited cell or
/// header field and the viewport, never the position in the table: the editor
/// keeps its focus, caret and selection when it scrolls out of the painted window
/// and back, where the table's cell identifiers (row and column index) would change.
fn stable_edit_id(ctx: &egui::Context, key: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
    egui::Id::new(("stokesforge_grid_edit", ctx.viewport_id(), key))
}

fn edit_painted_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("stokesforge_grid_edit_painted", ctx.viewport_id()))
}

/// Notes that the open editor was drawn by the table in this pass.
fn mark_edit_painted(ctx: &egui::Context) {
    let (pass, id) = (ctx.cumulative_pass_nr(), edit_painted_id(ctx));
    ctx.data_mut(|data| data.insert_temp(id, pass));
}

fn edit_painted(ctx: &egui::Context) -> bool {
    let (pass, id) = (ctx.cumulative_pass_nr(), edit_painted_id(ctx));
    ctx.data(|data| data.get_temp::<u64>(id)) == Some(pass)
}

/// An open cell or header editor that the table did not build this pass (its row
/// or column is outside the painted window) is drawn all the same, by the same
/// code, in a Ui whose clip is empty (#534): egui keeps the focus of a widget
/// that is registered each frame, so typing, Backspace, Enter, Tab and Escape act
/// as in a visible editor and nothing is lost. An empty clip draws nothing and
/// makes the `TextEdit` skip its scroll-to-cursor, so typing never moves the grid;
/// only the cursor that Enter or Tab moves does (`follow_cursor`).
fn paint_unpainted_edit(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
    column_ids: &[NodeId],
) {
    if edit_painted(ui.ctx()) {
        return;
    }
    let cell = state
        .editing()
        .filter(|edit| column_ids.contains(&edit.column))
        .map(|edit| (edit.column, edit.row));
    let header = state
        .header_editing()
        .filter(|edit| column_ids.contains(&edit.column))
        .map(|edit| (edit.column, edit.field));
    if cell.is_none() && header.is_none() {
        return;
    }
    let rect = egui::Rect::from_min_size(
        ui.clip_rect().min,
        egui::vec2(DEFAULT_COLUMN_WIDTH, HEADER_SUBROW_HEIGHT),
    );
    let mut hidden = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    hidden.set_clip_rect(egui::Rect::NOTHING);
    if let Some((column, row)) = cell {
        cell_widget(&mut hidden, state, actions, pass, column, row);
    } else if let Some((column, field)) = header {
        header_field_widget(
            &mut hidden,
            state,
            actions,
            pass,
            column,
            field,
            HEADER_SUBROW_HEIGHT,
            false,
        );
    }
}

/// The data columns the table paints (#534) and the two spacers that stand for the
/// others.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ColumnWindow {
    /// Rank of the first painted data column.
    start: usize,
    /// One past the last painted data column.
    end: usize,
    /// Number of data columns of the worksheet.
    total: usize,
    /// Width of the spacer column of the `start` columns before the window
    /// (meaningful only when `start > 0`).
    left: f32,
    /// Width of the spacer column of the columns after the window.
    right: f32,
}

impl ColumnWindow {
    /// The window `start..end` of columns of the given widths. A spacer is as wide
    /// as the columns it replaces **with the spacing that separated them**, minus
    /// the one spacing the table already puts between the spacer and its
    /// neighbour: the whole row is as wide as with every column.
    fn spanning(widths: &[f32], spacing: f32, start: usize, end: usize) -> Self {
        let stand_in = |columns: &[f32]| {
            if columns.is_empty() {
                0.0
            } else {
                columns.iter().map(|width| width + spacing).sum::<f32>() - spacing
            }
        };
        Self {
            start,
            end,
            total: widths.len(),
            left: stand_in(&widths[..start]),
            right: stand_in(&widths[end..]),
        }
    }

    /// Rank, in the table, of the first painted data column: after the gutter and
    /// the left spacer.
    fn first_rank(&self) -> usize {
        1 + usize::from(self.start > 0)
    }

    /// Number of columns of the table.
    fn table_columns(&self) -> usize {
        self.first_rank() + (self.end - self.start) + usize::from(self.end < self.total)
    }
}

/// Horizontal viewport of the grid, in content coordinates (the origin is the
/// left edge of the row-number gutter).
#[derive(Clone, Copy, Debug)]
struct ColumnViewport {
    left: f32,
    width: f32,
}

impl ColumnViewport {
    fn range(&self) -> (f32, f32) {
        (self.left, self.left + self.width)
    }
}

/// The columns that meet `view` (content coordinates), widened by one column on
/// each side so that a cell grown a little by its content, or a scroll of one
/// frame, never shows a hole. Never empty: a view past the end (or an unusable
/// one) keeps the last (or the first) column. Pure function.
fn column_window(widths: &[f32], spacing: f32, gutter: f32, view: (f32, f32)) -> ColumnWindow {
    let total = widths.len();
    let (mut first, mut last, mut cut_short) = (None, None, false);
    let mut x = gutter + spacing;
    for (index, width) in widths.iter().enumerate() {
        let (left, right) = (x, x + width);
        if left > view.1 {
            cut_short = true;
            break;
        }
        if right >= view.0 {
            first.get_or_insert(index);
            last = Some(index);
        }
        x = right + spacing;
    }
    let (first, last) = match (first, last) {
        (Some(first), Some(last)) => (first, last),
        _ if cut_short => (0, 0),
        _ => (total.saturating_sub(1), total.saturating_sub(1)),
    };
    ColumnWindow::spanning(
        widths,
        spacing,
        first.saturating_sub(1),
        (last + 2).min(total),
    )
}

/// The window to paint this frame. While a resize handle of the table is being
/// dragged, the window of the previous frame is kept (when its columns are still
/// the same): the handle identifiers are the table's **ranks**, and a window that
/// moved under the pointer would hand the drag to another column.
fn visible_column_window(
    ui: &egui::Ui,
    column_ids: &[NodeId],
    widths: &[f32],
    spacing: f32,
    gutter: f32,
    view: (f32, f32),
) -> ColumnWindow {
    let memory = ui.id().with("stokesforge_grid_window");
    let previous = ui.data(|data| data.get_temp::<(usize, Vec<NodeId>)>(memory));
    let mut window = column_window(widths, spacing, gutter, view);
    if let (Some((start, ids)), Some(dragged)) = (previous, ui.ctx().dragged_id()) {
        let end = start + ids.len();
        let same = end <= column_ids.len() && column_ids[start..end] == ids[..];
        let previous_window = ColumnWindow::spanning(widths, spacing, start, end);
        let state_id = table_state_id(ui);
        let on_a_handle = (0..previous_window.table_columns())
            .any(|rank| resize_handle_id(state_id, rank) == dragged);
        if same && !ids.is_empty() && on_a_handle {
            window = previous_window;
        }
    }
    ui.data_mut(|data| {
        data.insert_temp(
            memory,
            (window.start, column_ids[window.start..window.end].to_vec()),
        );
    });
    window
}

/// Right edge of the last column of the worksheet, for the free area after it:
/// known only when that column is painted (#534).
fn last_column_right(
    window: &ColumnWindow,
    extents: &[ColumnExtent],
    fallback: f32,
) -> Option<f32> {
    (window.end == window.total).then(|| extents.last().map_or(fallback, |&(_, _, right)| right))
}

/// Horizontal range, in content coordinates, of the data column of rank `index`.
/// The first column starts at 0: reaching it brings the gutter back into view.
fn column_x_range(widths: &[f32], spacing: f32, gutter: f32, index: usize) -> (f32, f32) {
    let left = gutter
        + spacing
        + widths[..index]
            .iter()
            .map(|width| width + spacing)
            .sum::<f32>();
    (if index == 0 { 0.0 } else { left }, left + widths[index])
}

/// Rank of the data column under the content x coordinate `x`: the inverse of
/// [`column_x_range`]. The gutter and anything left of the first column give 0,
/// the spacing after a column belongs to it, anything past the end gives the
/// last. Never panics: `widths` empty gives 0, a NaN `x` gives 0.
fn column_at(widths: &[f32], spacing: f32, gutter: f32, x: f32) -> usize {
    if x.is_nan() {
        return 0;
    }
    let mut left = gutter + spacing;
    for (index, width) in widths.iter().enumerate() {
        let next = left + width + spacing;
        if x < next {
            return index;
        }
        left = next;
    }
    widths.len().saturating_sub(1)
}

/// The scroll offset that brings `start..end` into the view `offset..offset + len`
/// with the least movement, or `None` when it is already inside. A range wider
/// than the view is aligned on its start. Pure function.
fn follow_offset(offset: f32, len: f32, start: f32, end: f32) -> Option<f32> {
    if len.is_nan() || len <= 0.0 {
        return None;
    }
    let target = if start < offset || end - start > len {
        start
    } else if end > offset + len {
        end - len
    } else {
        return None;
    };
    let target = target.max(0.0);
    ((target - offset).abs() > 0.5).then_some(target)
}

/// How many frames a keyboard move stays armed (#534): the cursor may be moved by
/// an action applied a few frames after the key (a column added by Tab).
const FOLLOW_ARMED_FRAMES: u8 = 30;

/// What the grid remembers between frames to follow its keyboard cursor.
#[derive(Clone, Copy, Default)]
struct FollowMemory {
    cursor: Option<GridCursor>,
    armed: u8,
}

fn follow_memory_id(sheet: NodeId) -> egui::Id {
    egui::Id::new(("stokesforge_grid_follow", sheet.raw()))
}

fn follow_scroll_id(sheet: NodeId) -> egui::Id {
    egui::Id::new(("stokesforge_grid_follow_scroll", sheet.raw()))
}

/// Arms the follow on a keyboard move key and disarms it on any press or release
/// of the mouse: a click never scrolls (#534). Read **before** the grid consumes
/// the keys.
fn arm_follow(ui: &egui::Ui, sheet: NodeId) {
    let (key, pointer) = ui.input(|input| {
        let key = input.events.iter().any(|event| {
            matches!(
                event,
                egui::Event::Key {
                    pressed: true,
                    key: egui::Key::ArrowUp
                        | egui::Key::ArrowDown
                        | egui::Key::ArrowLeft
                        | egui::Key::ArrowRight
                        | egui::Key::Tab
                        | egui::Key::Enter,
                    ..
                }
            )
        });
        (
            // A key during a mouse drag is not a keyboard move (#535).
            key && !input.pointer.primary_down(),
            input.pointer.any_pressed() || input.pointer.any_released(),
        )
    });
    let id = follow_memory_id(sheet);
    let mut memory = ui
        .data(|data| data.get_temp::<FollowMemory>(id))
        .unwrap_or_default();
    memory.armed = if pointer {
        0
    } else if key {
        FOLLOW_ARMED_FRAMES
    } else {
        memory.armed.saturating_sub(1)
    };
    ui.data_mut(|data| data.insert_temp(id, memory));
}

/// Everything [`follow_cursor`] needs to place a cell.
#[derive(Clone, Copy)]
struct FollowGeometry<'a> {
    column_ids: &'a [NodeId],
    widths: &'a [f32],
    spacing: f32,
    gutter: f32,
    viewport: ColumnViewport,
    /// Vertical offset and height of the table body.
    body_offset: f32,
    body_height: f32,
}

/// When the cursor moved after a keyboard key, asks for the scroll that shows its
/// cell, once (#534). The offsets are left in memory for the workbook, which
/// hands them to the scroll areas through the same on-hold mechanism as the
/// mirrored bars ([`take_follow_scroll`]).
fn follow_cursor(ui: &egui::Ui, state: &AppState, sheet: NodeId, geometry: FollowGeometry<'_>) {
    let cursor = state.selection(sheet).and_then(Selection::grid_cursor);
    let id = follow_memory_id(sheet);
    let mut memory = ui
        .data(|data| data.get_temp::<FollowMemory>(id))
        .unwrap_or_default();
    if memory.cursor == cursor {
        return;
    }
    memory.cursor = cursor;
    let follow = memory.armed > 0;
    if follow {
        memory.armed = 0;
    }
    ui.data_mut(|data| data.insert_temp(id, memory));
    let Some(cursor) = cursor.filter(|_| follow) else {
        return;
    };
    let (column, row) = match cursor {
        GridCursor::Data(column, row) => (column, Some(row)),
        GridCursor::Header(column, _) => (column, None),
    };
    let Some(index) = geometry.column_ids.iter().position(|id| *id == column) else {
        return;
    };
    let (left, right) = column_x_range(geometry.widths, geometry.spacing, geometry.gutter, index);
    let horizontal = follow_offset(geometry.viewport.left, geometry.viewport.width, left, right);
    let vertical = row.and_then(|row| {
        follow_offset(
            geometry.body_offset,
            geometry.body_height,
            row as f32 * ROW_HEIGHT,
            (row + 1) as f32 * ROW_HEIGHT,
        )
    });
    if horizontal.is_some() || vertical.is_some() {
        ui.data_mut(|data| data.insert_temp(follow_scroll_id(sheet), (horizontal, vertical)));
        ui.ctx().request_repaint();
    }
}

/// The scroll `(horizontal, vertical)` the grid of `sheet` asked for to follow the
/// keyboard cursor, taken once (#534).
fn take_follow_scroll(ctx: &egui::Context, sheet: NodeId) -> (Option<f32>, Option<f32>) {
    ctx.data_mut(|data| data.remove_temp::<(Option<f32>, Option<f32>)>(follow_scroll_id(sheet)))
        .unwrap_or_default()
}

/// Part of the grid a selection drag started in (#535): it decides which axes
/// scroll and what the selection extends to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DragZone {
    /// A data cell: both axes, a cell rectangle.
    Cells,
    /// A column letter: horizontal only, whole columns.
    Letters,
    /// A header field of a column: horizontal only.
    HeaderField,
    /// A row number: vertical only, whole rows.
    Rows,
}

impl DragZone {
    fn scrolls_horizontally(self) -> bool {
        !matches!(self, Self::Rows)
    }

    fn scrolls_vertically(self) -> bool {
        matches!(self, Self::Cells | Self::Rows)
    }
}

/// Where the zone of the drag in progress is kept (per viewport and sheet:
/// never `dragged_id`, the origin widget leaves the painted window once the grid
/// scrolls).
fn drag_marker_id(ctx: &egui::Context, sheet: NodeId) -> egui::Id {
    egui::Id::new(("stokesforge_grid_drag_zone", ctx.viewport_id(), sheet.raw()))
}

/// A selection drag has just started in `zone`.
fn mark_drag(ctx: &egui::Context, sheet: NodeId, zone: DragZone) {
    let marker = drag_marker_id(ctx, sheet);
    ctx.data_mut(|data| data.insert_temp(marker, zone));
}

fn drag_zone(ctx: &egui::Context, sheet: NodeId) -> Option<DragZone> {
    let marker = drag_marker_id(ctx, sheet);
    ctx.data(|data| data.get_temp::<DragZone>(marker))
}

/// A drag that started on the column letters is in progress (#629): wherever the
/// pointer goes, it keeps selecting whole columns until the release, so the
/// header fields, the cells, the row numbers and the header row labels must not
/// extend their own kind of selection.
fn letters_drag_marked(ctx: &egui::Context, sheet: NodeId) -> bool {
    drag_zone(ctx, sheet) == Some(DragZone::Letters)
}

/// The pointer is held down over `column` during a letters drag: the column joins
/// the whole-column selection (#629).
fn letters_drag_over(ui: &egui::Ui, response: &egui::Response, sheet: NodeId) -> bool {
    response.contains_pointer()
        && letters_drag_marked(ui.ctx(), sheet)
        && ui.input(|i| i.pointer.primary_down())
}

/// A drag that started in a data cell is in progress: the header rows, the
/// letters and the row numbers then act as edges of the grid and must not turn
/// the cell rectangle into whole columns, rows or header fields (#535).
fn cell_drag_marked(ctx: &egui::Context, sheet: NodeId) -> bool {
    drag_zone(ctx, sheet) == Some(DragZone::Cells)
}

/// The table's rectangles that [`grid_autoscroll`] needs.
struct AutoscrollView {
    /// The body of the table (rows), on screen.
    body: egui::Rect,
    content_height: f32,
    /// Width of the table's content as egui laid it out: the real scroll range
    /// (#636), not a sum rebuilt from the column widths.
    content_width: f32,
    row_count: usize,
}

/// Scroll room left in the direction of `push` on an axis at `offset`, whose
/// largest offset is `max`.
fn has_room(push: f32, offset: f32, max: f32) -> bool {
    (push > 0.0 && offset < max - 0.5) || (push < 0.0 && offset > 0.5)
}

/// Keeps scrolling a selection drag whose pointer is past an edge of the grid
/// (#535), as a spreadsheet does.
///
/// Marked by the zone the drag started in ([`mark_drag`]), cleared at the button
/// up, on focus loss, and for a drag of columns or rows onto a graph. The
/// pointer is never held: it may leave the grid and even the window (egui keeps
/// the position during a press), and the system cursor is untouched. The signed
/// distance of the pointer past each edge of the viewport (0 inside) sets the
/// scroll speed (`grid_autoscroll` of app-state), and the grid keeps scrolling
/// with the hand still. Back over the grid the scroll stops and the hovered
/// cell extends the selection as before. The scroll goes through the follow
/// path of #534 (`take_follow_scroll`); the selection extends to the cell at
/// the clamped pointer through the same `AppState::extend_*` the widgets call,
/// app-state decides how far. Headers and row numbers are edges of a cell drag.
fn grid_autoscroll(
    ui: &egui::Ui,
    state: &mut AppState,
    sheet: NodeId,
    geometry: FollowGeometry<'_>,
    view: &AutoscrollView,
) {
    let ctx = ui.ctx();
    let zone = drag_zone(ctx, sheet);
    let (down, focused, pointer, dt) = ui.input(|input| {
        (
            input.pointer.primary_down(),
            input.focused,
            input.pointer.latest_pos(),
            input.stable_dt,
        )
    });
    let alive = zone.is_some() && down && focused && !grid_drag_in_progress(ctx);
    let (Some(zone), true) = (zone, alive) else {
        let marker = drag_marker_id(ctx, sheet);
        ctx.data_mut(|data| data.remove::<DragZone>(marker));
        return;
    };
    let Some(pos) = pointer else {
        return;
    };

    // Edges of the grid on screen. A cell drag takes the header rows as its top
    // edge (the body starts under them) and the row numbers as its left edge.
    let clip = ui.clip_rect();
    let origin = clip.left() - geometry.viewport.left;
    let left = if zone == DragZone::Cells {
        clip.left().max(origin + geometry.gutter)
    } else {
        clip.left()
    };
    let (horizontal, vertical) = ((left, clip.right()), (view.body.top(), view.body.bottom()));
    let max_x = (view.content_width - geometry.viewport.width).max(0.0);
    let max_y = (view.content_height - view.body.height()).max(0.0);
    let (offset_x, offset_y) = (geometry.viewport.left, geometry.body_offset);
    let (use_x, use_y) = (zone.scrolls_horizontally(), zone.scrolls_vertically());
    let room = |push: egui::Vec2| {
        (
            use_x && has_room(push.x, offset_x, max_x),
            use_y && has_room(push.y, offset_y, max_y),
        )
    };
    let inside = |pos: egui::Pos2| {
        egui::pos2(
            pos.x
                .clamp(horizontal.0, (horizontal.1 - 0.5).max(horizontal.0)),
            pos.y.clamp(vertical.0, (vertical.1 - 0.5).max(vertical.0)),
        )
    };

    let push = egui::vec2(
        if use_x {
            push_past(pos.x, horizontal.0, horizontal.1)
        } else {
            0.0
        },
        if use_y {
            push_past(pos.y, vertical.0, vertical.1)
        } else {
            0.0
        },
    );
    let (room_x, room_y) = room(push);
    if push == egui::Vec2::ZERO {
        return;
    }

    // The selection goes to the cell at the clamped pointer.
    let at = inside(pos);
    let index = column_at(
        geometry.widths,
        geometry.spacing,
        geometry.gutter,
        at.x - origin,
    );
    let row = ((at.y - view.body.top() + offset_y) / ROW_HEIGHT)
        .floor()
        .max(0.0) as usize;
    if let Some(column) = geometry.column_ids.get(index).copied() {
        match zone {
            DragZone::Cells => state.extend_selection(sheet, column, row),
            DragZone::Letters => state.extend_column_selection(sheet, column),
            DragZone::HeaderField => {
                if let Some(GridCursor::Header(_, field)) =
                    state.selection(sheet).and_then(Selection::grid_cursor)
                {
                    state.extend_header_field_selection(sheet, column, field);
                }
            }
            DragZone::Rows => {}
        }
    }
    if zone == DragZone::Rows && view.row_count > 0 {
        state.extend_row_selection(sheet, row.min(view.row_count - 1));
    }

    // The scroll, through the follow path of #534.
    let horizontal_to = (room_x)
        .then(|| (offset_x + scroll_step(push.x, dt)).clamp(0.0, max_x))
        .filter(|to| (to - offset_x).abs() > 0.01);
    let vertical_to = (room_y)
        .then(|| (offset_y + scroll_step(push.y, dt)).clamp(0.0, max_y))
        .filter(|to| (to - offset_y).abs() > 0.01);
    if horizontal_to.is_some() || vertical_to.is_some() {
        let slot = follow_scroll_id(sheet);
        ctx.data_mut(|data| {
            let (kept_x, kept_y) = data
                .get_temp::<(Option<f32>, Option<f32>)>(slot)
                .unwrap_or_default();
            data.insert_temp(slot, (horizontal_to.or(kept_x), vertical_to.or(kept_y)));
        });
    }
    if room_x || room_y {
        ctx.request_repaint();
    }
}

/// Where the grid keeps, in egui's temporary memory, the rendered width of the
/// row-number gutter of `sheet` (#330).
fn gutter_width_id(sheet: NodeId) -> egui::Id {
    egui::Id::new(("stokesforge_gutter_width", sheet.raw()))
}

/// Forgets the gutter width of `sheet`: the next layout brings it back to its
/// default width (reset of the whole worksheet, #330).
pub(super) fn forget_gutter_width(ctx: &egui::Context, sheet: NodeId) {
    ctx.data_mut(|data| data.remove::<f32>(gutter_width_id(sheet)));
}

/// Salt of the grid table: fixed, so without effect on the identifier of its
/// vertical scroll area. `finished_column_resizes` rebuilds from it the
/// identifiers of the resize handles.
const GRID_TABLE_SALT: &str = "stokesforge_grid_table";

/// Identifier of the grid table's state, the one egui_extras derives its resize
/// handles from.
fn table_state_id(ui: &egui::Ui) -> egui::Id {
    ui.id().with(egui::IdSalt::new(GRID_TABLE_SALT))
}

/// The identifier egui_extras gives the resize handle of the table column of rank
/// `rank` (`table.rs`, `state_id.with("resize_column")`).
fn resize_handle_id(state_id: egui::Id, rank: usize) -> egui::Id {
    state_id.with("resize_column").with(rank)
}

/// The columns whose manual resize has just ended (button released this frame),
/// with their rendered width: `(column, width)`. `shown` are the painted data
/// columns, whose first has rank `first_rank` in the table (after the row-number
/// gutter, rank 0, and the left spacer if any, #534): this is the one place that
/// maps a column to its handle.
fn finished_column_resizes(
    ui: &egui::Ui,
    shown: &[NodeId],
    first_rank: usize,
    extents: &[ColumnExtent],
) -> Vec<(NodeId, f32)> {
    let state_id = table_state_id(ui);
    shown
        .iter()
        .enumerate()
        .filter_map(|(index, id)| {
            let handle = resize_handle_id(state_id, first_rank + index);
            let finished = ui
                .ctx()
                .read_response(handle)
                .is_some_and(|response| response.drag_stopped());
            let (_, left, right) = extents.iter().find(|(extent_id, _, _)| extent_id == id)?;
            finished.then_some((*id, right - left))
        })
        .collect()
}

/// Prepares the spacings and the focusable anchor, without creating a new Ui.
fn prepare_grid(ui: &mut egui::Ui, sheet: NodeId) -> (egui::Rect, egui::Id, f32) {
    // Without this, egui's default vertical spacing between the table rows
    // (`Spacing::item_spacing.y`, which `TableBuilder` uses internally to separate
    // the lines) leaves a thin white line between each — the gutter's background
    // color then does not really fill the cell, it floats in it (row numbers in
    // particular, noticeable to the eye because painted as a solid fill rather than
    // plain text). `item_spacing.x` stays intact: it carries the spacing between
    // columns, on which the resize handles depend.
    ui.spacing_mut().item_spacing.y = 0.0;
    // Captured *before* the table, whose `.auto_shrink([false, false])` occupies
    // exactly all this available space: serves as the reference for the column
    // drag grip area further down ([`column_grip_bands`]).
    //
    // The content of the horizontal scroll area starts at `origin`, left of the
    // viewport once scrolled: the rectangle is the **viewport's** (#534; a press
    // had to be inside the rectangle at the content origin to take the focus, so a
    // scrolled grid lost its keyboard).
    let content = ui.available_rect_before_wrap();
    let origin = content.left();
    let grid_rect = content.translate(egui::vec2(ui.clip_rect().left() - origin, 0.0));
    // Focus anchor of the grid's keyboard focus (#38): a focusable widget
    // **only while it has the focus** (otherwise a Tab arriving while nothing
    // has focus would make the focus enter it by itself). It carries the event filter
    // [`GRID_KEYS`] — see the doc of this constant. The grid claims it through
    // [`claim_grid_focus`] after a press in its rectangle or the end of an edit
    // (further down); egui removes it by itself on a press elsewhere or if the grid
    // stops being painted. The filter is taken into account only in the frame that
    // follows the focus grab (`set_focus_lock_filter` requires
    // `had_focus_last_frame`): a Tab in the very frame of the click is not a
    // realistic keystroke.
    let focus_anchor = grid_focus_id(ui, sheet);
    let anchor_focused = ui.memory(|memory| memory.has_focus(focus_anchor));
    ui.interact(
        grid_rect,
        focus_anchor,
        if anchor_focused {
            egui::Sense::focusable_noninteractive()
        } else {
            egui::Sense::hover()
        },
    );
    if anchor_focused {
        ui.memory_mut(|memory| memory.set_focus_lock_filter(focus_anchor, GRID_KEYS));
    }
    (grid_rect, focus_anchor, origin)
}

/// Where [`header_field_widget`] leaves the edited `F(x)=` cell of `sheet` (and
/// its column) for [`paint_formula_help_icon`], for this frame only.
fn formula_help_cell_id(sheet: NodeId) -> egui::Id {
    egui::Id::new("formula_help_cell").with(sheet)
}

/// Paints the "?" of the edited `F(x)=` cell (#410) on the **neighbouring** cell:
/// at the left edge of the next column, whatever the widths, vertically centred
/// on the row. The last column has no neighbour: the icon starts one column
/// spacing after its right edge (past the separator), in the empty area.
fn paint_formula_help_icon(
    ui: &egui::Ui,
    actions: &mut Vec<Action>,
    sheet: NodeId,
    extents: &[ColumnExtent],
) {
    let id = formula_help_cell_id(sheet);
    let Some((column, cell)) = ui.ctx().data_mut(|data| {
        data.remove_temp::<Option<(NodeId, egui::Rect)>>(id)
            .flatten()
    }) else {
        return;
    };
    let Some(index) = extents.iter().position(|(extent, _, _)| *extent == column) else {
        return;
    };
    let left = extents
        .get(index + 1)
        .map_or(extents[index].2 + ui.spacing().item_spacing.x, |next| {
            next.1
        });
    super::column_formula_help::show_beside(
        ui.ctx(),
        id.with("icon"),
        left,
        cell.center().y,
        actions,
    );
}

/// The header lays out the columns and records the bound of the free area.
fn grid_table_header(
    mut header: egui_extras::TableRow<'_, '_>,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
    columns: &[(NodeId, String, ColumnType)],
    window: ColumnWindow,
    extents: &mut Vec<ColumnExtent>,
) {
    let sheet = pass.sheet;
    header.col(|ui| {
        let width = ui.max_rect().width();
        // Not during a measuring pass (#337): its width is not the gutter's.
        if width > 0.0 && !ui.is_sizing_pass() {
            ui.ctx()
                .data_mut(|data| data.insert_temp(gutter_width_id(sheet), width));
        }
        row_number_header_widget(ui, state, actions, pass);
    });
    if window.start > 0 {
        header.col(|_| {});
    }
    for (offset, (id, _, _)) in columns.iter().enumerate() {
        header.col(|ui| {
            let rect = ui.max_rect();
            extents.push((*id, rect.left(), rect.right()));
            column_header_widget(ui, state, actions, pass, *id, window.start + offset);
        });
    }
    if window.end < window.total {
        header.col(|_| {});
    }
}

/// The body keeps the row virtualization in the same place in the table; the
/// columns are the window of #534.
fn grid_table_body(
    body: egui_extras::TableBody<'_>,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
    (columns, window): (&[(NodeId, String, ColumnType)], ColumnWindow),
    row_count: usize,
    row_extents: &mut Vec<RowExtent>,
) {
    // One more row than the model has: the entry row (`AppState::entry_row`).
    body.rows(ROW_HEIGHT, row_count + 1, |mut row| {
        let index = row.index();
        row.col(|ui| {
            if index == row_count {
                entry_row_number_widget(ui);
                return;
            }
            let rect = ui.max_rect();
            row_extents.push((index, rect.top(), rect.bottom()));
            row_number_widget(ui, state, actions, pass, index);
        });
        if window.start > 0 {
            row.col(|_| {});
        }
        for (id, _, _) in columns {
            row.col(|ui| {
                cell_widget(ui, state, actions, pass, *id, index);
            });
        }
        if window.end < window.total {
            row.col(|_| {});
        }
    });
}

fn grid_blank_column_target(
    ui: &mut egui::Ui,
    actions: &mut Vec<Action>,
    sheet: NodeId,
    grid_rect: egui::Rect,
    last_column_right: Option<f32>,
) {
    // The free portion after the last column is a target distinct from the cells
    // and their menus. The bound comes from the header actually laid out
    // (including resized widths), not from the default widths. `None` when the
    // last column is not painted (#534): there is no free portion in the viewport.
    let Some(last_column_right) = last_column_right else {
        return;
    };
    if last_column_right < grid_rect.right() {
        let rect = egui::Rect::from_min_max(
            egui::pos2(last_column_right, grid_rect.top()),
            grid_rect.right_bottom(),
        );
        let response = ui.interact(
            rect,
            ui.id().with(("add_column_blank", sheet)),
            egui::Sense::click(),
        );
        response.context_menu(|ui| add_column_entry(ui, sheet, actions));
    }
}

/// Drag a selection of **whole columns** to a graph (#160), by grabbing the
/// outer edge of a block of selected columns, like Excel's selection: "hand"
/// cursor on hover, "closed hand" during the drag. The bands
/// ([`column_grip_bands`]) are placed **after** the table, so above the cells
/// and the resize handles: they exist only on the edges of the selected
/// columns, outside the letter row, so that the selection-extending drag of the
/// cells and the resizing keep all the rest of the surface.
///
/// The payload ([`AppState::column_drag_payload`]) carries all the selected
/// columns, in the worksheet's order. Escape cancels the drag; a marker (number
/// of columns) follows the pointer.
fn grid_column_drag_source(
    ui: &mut egui::Ui,
    state: &AppState,
    sheet: NodeId,
    grid_rect: egui::Rect,
    extents: &[ColumnExtent],
    beyond: (Option<NodeId>, Option<NodeId>),
) {
    let ctx = ui.ctx().clone();
    let dragging = egui::DragAndDrop::payload::<ColumnDragPayload>(&ctx)
        .filter(|payload| payload.sheet == sheet);
    if let Some(payload) = &dragging {
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            egui::DragAndDrop::clear_payload(&ctx);
        } else {
            stokesforge_widgets::cursors::grabbing(&ctx);
            column_drag_marker(&ctx, sheet, payload.columns.len());
        }
        return;
    }
    let Some(payload) = state.column_drag_payload(sheet) else {
        return;
    };
    // The columns just outside the painted window (#534): a selected block that
    // runs past it has no edge there.
    let continues = (
        beyond.0.is_some_and(|id| payload.columns.contains(&id)),
        beyond.1.is_some_and(|id| payload.columns.contains(&id)),
    );
    // Under the letter row: its column edges resize.
    let top = grid_rect.top() + HEADER_SUBROW_HEIGHT;
    for (index, band) in column_grip_bands(
        extents,
        &payload.columns,
        continues,
        top,
        grid_rect.bottom(),
    )
    .into_iter()
    .enumerate()
    {
        let response = ui.interact(
            band,
            ui.id().with(("column_grip", sheet, index)),
            egui::Sense::drag(),
        );
        if response.hovered() {
            stokesforge_widgets::cursors::grab(&ctx);
        }
        if response.drag_started() {
            response.dnd_set_drag_payload(payload.clone());
        }
    }
}

/// Drag a selection of **whole rows** to a graph (#166), by the top or bottom
/// edge of a block of selected rows — same cursors, same marker and same Escape
/// as for columns ([`grid_column_drag_source`]). Offered only when the worksheet
/// has an x' row (see [`AppState::row_drag_payload`]): without x', a row has no
/// abscissa. `body_top`/`right` bound the table (under the header); the
/// row-number gutter, to the left of the first column, stays free for selecting.
fn grid_row_drag_source(
    ui: &mut egui::Ui,
    state: &AppState,
    sheet: NodeId,
    (right, body_top): (f32, f32),
    bottom: f32,
    columns: &[ColumnExtent],
    rows: &[RowExtent],
) {
    let ctx = ui.ctx().clone();
    let dragging =
        egui::DragAndDrop::payload::<RowDragPayload>(&ctx).filter(|payload| payload.sheet == sheet);
    if let Some(payload) = &dragging {
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            egui::DragAndDrop::clear_payload(&ctx);
        } else {
            stokesforge_widgets::cursors::grabbing(&ctx);
            row_drag_marker(&ctx, sheet, payload.rows.len());
        }
        return;
    }
    let Some(payload) = state.row_drag_payload(sheet) else {
        return;
    };
    let Some(left) = columns.first().map(|column| column.1) else {
        return;
    };
    for (index, band) in row_grip_bands(rows, &payload.rows, left, right, body_top, bottom)
        .into_iter()
        .enumerate()
    {
        let response = ui.interact(
            band,
            ui.id().with(("row_grip", sheet, index)),
            egui::Sense::drag(),
        );
        if response.hovered() {
            stokesforge_widgets::cursors::grab(&ctx);
        }
        if response.drag_started() {
            response.dnd_set_drag_payload(payload.clone());
        }
    }
}

/// Marker that follows the pointer during the row drag.
fn row_drag_marker(ctx: &egui::Context, sheet: NodeId, count: usize) {
    let Some(pointer) = ctx.pointer_latest_pos() else {
        return;
    };
    egui::Area::new(egui::Id::new(("row_drag_marker", sheet)))
        .order(egui::Order::Tooltip)
        .fixed_pos(pointer + egui::vec2(14.0, 14.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(icons::icon_image(
                        icons::Icon::PlotLine,
                        icons::IconRole::Neutral,
                    ));
                    ui.label(tr!("grid-drag-rows", count = count));
                });
            });
        });
}

/// Marker that follows the pointer during the column drag: an icon from the
/// icon component and the number of columns carried.
fn column_drag_marker(ctx: &egui::Context, sheet: NodeId, count: usize) {
    let Some(pointer) = ctx.pointer_latest_pos() else {
        return;
    };
    egui::Area::new(egui::Id::new(("column_drag_marker", sheet)))
        .order(egui::Order::Tooltip)
        .fixed_pos(pointer + egui::vec2(14.0, 14.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(icons::icon_image(
                        icons::Icon::PlotLine,
                        icons::IconRole::Neutral,
                    ));
                    ui.label(tr!("grid-drag-columns", count = count));
                });
            });
        });
}

/// After painting and the drop: focus recovery, then typing, navigation and editing.
fn grid_keyboard(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
    grid_rect: egui::Rect,
    focus_anchor: egui::Id,
    was_editing: bool,
) {
    let sheet = pass.sheet;
    // Taking keyboard focus (#38), **before** the shortcut block, so that the key
    // following a click is already the grid's. Two cases: a press in the grid's
    // rectangle (click, drag, context menu), unless it opens or continues an
    // edit, whose text field claims the focus itself; and the end of an edit that
    // gave the focus back to nobody (Enter, Tab — see [`cell_widget`] —, Escape):
    // without it, the next Tab would go off into the rest of the interface. A focus
    // held by another widget (click in another field) is never taken back.
    let editing_now = state.editing().is_some() || state.header_editing().is_some();
    // Press **or** release: egui gives the anchor's focus back on click
    // (`SurrenderFocusOn::Clicks`, its default setting), so on release, because
    // the anchor is not under the cursor; the press alone is not enough for a
    // simple click.
    let pressed_in_grid = ui
        .input(|input| input.pointer.any_pressed() || input.pointer.any_released())
        && ui.rect_contains_pointer(grid_rect);
    let edit_just_ended =
        was_editing && !editing_now && ui.ctx().memory(|memory| memory.focused()).is_none();
    if !editing_now && (pressed_in_grid || edit_just_ended) {
        claim_grid_focus(ui.ctx(), focus_anchor);
    }
    let focus_free = ui
        .ctx()
        .memory(|memory| memory.focused())
        .is_none_or(|focused| focused == focus_anchor);

    // Keyboard shortcuts of the grid — see the head doc of this function for the
    // edit guard.
    //
    // `state.import_state().is_none()` is the third condition of this guard, added
    // with the redesign of the import window: `consume_key` below acts on the
    // `InputState` of the whole `Context`, not on that of a `Ui` — so not only on
    // this grid. As long as the import window (a floating `egui::Window`, painted
    // *after* the floating content windows — see `StokesForgeApp::ui`) is open,
    // this grid keeps being painted underneath on every frame; without this
    // condition, Backspace/Delete typed in a text field of the import window were
    // removed from here before that field could even see them: no more character
    // deletion possible without going through a selection (which replaces the
    // selected text through the insertion of `Event::Text`, never consumed here) —
    // that was the known bug of the import module's text field, fixed here rather
    // than in the window itself because it was born here.
    //
    // #17: same theft, this time in the graph properties dialog — the per-window
    // list of conditions could only miss the next one. `focus_free` (no widget has
    // keyboard focus, or it is the anchor of **this** grid — see `GRID_KEYS`, #38;
    // `egui_wants_keyboard_input` did not tell it from a text field) covers this
    // dialog, the import and any future dialog at once; `import_state` stays for
    // the case of an open import with no focused field.
    //
    // #406: same theft for Esc, typing, arrows and Ctrl+A under **any** modal
    // window. egui drops the focus on Esc at the start of the pass, so
    // `focus_free` is always true on that frame and the grid, painted before the
    // dialogs, took the Esc that closes them. `dialogs::modal_shown` (a modal
    // painted this frame or the previous one) closes this hole for all of them;
    // the one-frame lag after a close is intended.
    //
    // #548: same theft for a text field of a content window painted after this
    // grid (Script Settings): the Esc that gives the field back must reach it,
    // so a field that had the keyboard a frame ago (S-F7) blocks the grid too.
    if state.editing().is_none()
        && state.header_editing().is_none()
        && state.import_state().is_none()
        && focus_free
        && !pass.inputs.keyboard_elsewhere
    {
        // #143: F2 belongs only to the focused grid. The other shortcuts keep their
        // fallback without focus, but F2 must stay available for the managers. Reuse
        // the double-click editor.
        if ui.ctx().memory(|memory| memory.focused()) == Some(focus_anchor)
            && ui.input_mut(|input| input.consume_shortcut(&SHORTCUT_EDIT_CELL))
        {
            let target = state.selection(sheet).and_then(|selection| {
                let rank = selection.full_rank_range()?.0;
                let column = *selection.columns(state.tree(), sheet).first()?;
                Some((column, rank))
            });
            if let Some((column, rank)) = target {
                if rank < 0 {
                    state.begin_header_edit(column, HeaderField::from_rank(rank));
                } else {
                    state.begin_edit(column, rank as usize);
                }
            }
            return;
        }
        // Ctrl+A: same effect as the corner box (#159). Escape lifts the selection,
        // like a second click on the corner box.
        if ui.input_mut(|input| input.consume_shortcut(&SHORTCUT_SELECT_ALL)) {
            actions.push(Action::SelectAll { sheet });
        } else if ui
            .input_mut(|input| input.consume_shortcut(&stokesforge_widgets::keys::KEY_ESCAPE))
        {
            state.deselect_all(sheet);
        }
        if start_grid_typing(ui, state, sheet) {
            // The keys of this batch belong to the edit just opened (deferred to
            // its first frame), not to the selection.
            return;
        }
        navigate_grid_selection(ui, state, actions, sheet);
        grid_clipboard_shortcuts(ui, state, actions, sheet);
    }
}

/// Returns whether typing opened an edit this frame.
fn start_grid_typing(ui: &egui::Ui, state: &mut AppState, sheet: NodeId) -> bool {
    // Typing on a selected cell or header field (single click, not yet
    // being edited) starts the edit by replacing all its content with what is
    // typed — standard spreadsheet behavior, the same for both. Triggers only for
    // a selection reduced to a single cell ([`Selection::single_cell`]) on the
    // data side: typing on a range must never overwrite several cells at once — a
    // header field, for its part, is never a range. `egui::Event::Text` carries
    // only printable text — never a control or navigation key, which appears only
    // in `events` as an `Event::Key` — so no extra filtering to do here.
    let typed: String = ui.input(|input| {
        input
            .events
            .iter()
            .filter_map(|event| match event {
                egui::Event::Text(text) => Some(text.as_str()),
                _ => None,
            })
            .collect()
    });
    if typed.is_empty() {
        return false;
    }
    let opened =
        if let Some((column, row)) = state.selection(sheet).and_then(Selection::single_cell) {
            state.begin_edit(column, row);
            if let Some(edit) = state.editing_mut() {
                edit.buffer = typed;
                edit.typed = true;
            }
            true
        } else if let Some((column, field)) = state.selected_header_field(sheet) {
            state.begin_header_edit(column, field);
            if let Some(edit) = state.header_editing_mut() {
                edit.buffer = typed;
                edit.typed = true;
            }
            true
        } else {
            false
        };
    if opened {
        // Enter or Tab pressed in the same batch as the character (a fast typist,
        // a slow frame): the field is painted only next frame, which applies the
        // key as if it came later (#440).
        let (enter, tab, shift) = ui.input(|input| {
            (
                input.key_pressed(egui::Key::Enter),
                input.key_pressed(egui::Key::Tab),
                input.modifiers.shift,
            )
        });
        if enter {
            inplace_edit::defer_end(ui.ctx(), inplace_edit::EditEnd::Enter { shift });
        } else if tab {
            inplace_edit::defer_end(ui.ctx(), inplace_edit::EditEnd::Tab { shift });
        }
    }
    opened
}

fn navigate_grid_selection(
    ui: &egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    sheet: NodeId,
) {
    // Keyboard move of an already selected cell, with no edit in progress (during
    // editing, these same keys are handled by `cell_widget`, which validates *then*
    // moves: see its doc). Arrow keys + Shift to extend the rectangle; Tab/
    // Shift+Tab with wrap at the edges; Enter/Shift+Enter as non-editing
    // equivalents of Down/Up. No effect if the current selection is not a
    // rectangle of cells (whole column or header field) — see `Selection::cursor`.
    let shift = ui.input(|i| i.modifiers.shift);
    let (up, down, left, right, tab, enter) = ui.input(|input| {
        (
            input.key_pressed(egui::Key::ArrowUp),
            input.key_pressed(egui::Key::ArrowDown),
            input.key_pressed(egui::Key::ArrowLeft),
            input.key_pressed(egui::Key::ArrowRight),
            input.key_pressed(egui::Key::Tab),
            input.key_pressed(egui::Key::Enter),
        )
    });
    if up {
        state.move_selection(sheet, MoveDirection::Up, shift);
    }
    if down {
        state.move_selection(sheet, MoveDirection::Down, shift);
    }
    if left {
        state.move_selection(sheet, MoveDirection::Left, shift);
    }
    if right {
        state.move_selection(sheet, MoveDirection::Right, shift);
    }
    if tab && !shift {
        // Tab on the last column of a data row, or on any header field of the last
        // column: same gesture — adds a column rather than returning to the start of
        // the next row or entering the data, then immediately selects the box that
        // will correspond to it (see `Action::AddColumnAndSelect`/
        // `Action::AddColumnAndSelectHeaderField`, which can place it only once the
        // column is really created, unlike a row). Applied only to Formula before #52
        // (Tab used to go column by column first for the same field); decision lifted
        // by the user.
        let cursor = state.selection(sheet).and_then(Selection::grid_cursor);
        let needs_new_column = match cursor {
            Some(GridCursor::Data(column, _) | GridCursor::Header(column, _)) => {
                is_last_visible_column(state, sheet, column)
            }
            None => false,
        };
        if needs_new_column {
            match cursor {
                Some(GridCursor::Data(_, row)) => {
                    actions.push(Action::AddColumnAndSelect { sheet, row });
                }
                Some(GridCursor::Header(_, field)) => {
                    actions.push(Action::AddColumnAndSelectHeaderField { sheet, field });
                }
                None => {}
            }
        } else {
            state.move_selection_tab(sheet, false);
        }
    } else if tab {
        state.move_selection_tab(sheet, true);
    }
    if enter && shift {
        state.move_selection(sheet, MoveDirection::Up, false);
    } else if enter {
        // Down is bounded to the entry row (`AppState::entry_row`): on the last data
        // row, Enter moves onto it and creates nothing.
        state.move_selection(sheet, MoveDirection::Down, false);
    }
}

/// Shift and Alt held for a paste of this pass: held now **or** at the end of
/// the previous pass of this viewport (#495). `Event::Paste` carries no
/// modifiers, and `egui-winit` reads the clipboard while handling the V key: a
/// slow clipboard owner (LibreOffice) blocks it long enough for the key
/// releases to land in the same pass, so the end-of-pass modifiers alone would
/// turn Ctrl+Alt+V into a plain paste. The value is remembered once per pass,
/// so a second grid painted in the same pass reads the same answer.
pub(super) fn held_paste_modifiers(ctx: &egui::Context) -> egui::Modifiers {
    #[derive(Clone, Copy, Default)]
    struct Held {
        pass: u64,
        now: egui::Modifiers,
        before: egui::Modifiers,
    }
    let id = egui::Id::new(("grid_paste_modifiers", ctx.viewport_id()));
    let (pass, now) = (ctx.cumulative_pass_nr(), ctx.input(|i| i.modifiers));
    let stored: Held = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    // Only the pass just before counts: a value read many passes ago (the grid
    // was not focused meanwhile) says nothing about the keys held now.
    let before = if stored.pass == pass {
        stored.before
    } else if stored.pass + 1 == pass {
        stored.now
    } else {
        egui::Modifiers::NONE
    };
    ctx.data_mut(|d| d.insert_temp(id, Held { pass, now, before }));
    egui::Modifiers {
        shift: now.shift || before.shift,
        alt: now.alt || before.alt,
        ..now
    }
}

fn grid_clipboard_shortcuts(
    ui: &egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    sheet: NodeId,
) {
    // Ctrl+C/X/V **never** appear as an ordinary `egui::Event::Key` (so never via
    // `consume_key`/`consume_shortcut`): `egui-winit` intercepts them itself when
    // translating the window events and pushes instead an `Event::Copy`/
    // `Event::Cut`/`Event::Paste(String)` (the latter already carries the content
    // of the system clipboard, read by `egui-winit` through `arboard` internally —
    // no need to reread it ourselves). This also holds for Ctrl+Shift+C/Ctrl+Shift+V:
    // `egui-winit::is_copy_command`/`is_paste_command` test only
    // `modifiers.command`, never `shift` (see `egui-winit/src/lib.rs`), so Shift
    // held or not produces the **same** `Event::Copy`/`Event::Paste` — never an
    // `Event::Key` to capture with a separate shortcut (an earlier attempt wrongly
    // assumed so: `consume_shortcut` on a Ctrl+Shift+C/V shortcut never matched).
    // The two are therefore told apart by the Shift (and Alt, #495) held for the
    // pass, `held_paste_modifiers`: held now or at the end of the previous pass,
    // since a slow clipboard read lets the key releases land in the same pass
    // as the paste. Backspace/Delete, for their part, have
    // no modifier and stay ordinary `Event::Key`s, captured via `consume_key` as
    // before. Delete is the only one of the two that does not dispatch a fixed
    // action: `AppState::consume_delete_key` decides whether it is a clear or a
    // deletion depending on whether it is the second consecutive press on the same
    // selection (see its doc).
    let (mut copy, mut cut, mut paste_text, mut copy_full_columns, mut paste_absolute) =
        (false, false, None, false, false);
    let mut paste_transposed_text = None;
    let held = held_paste_modifiers(ui.ctx());
    ui.input(|input| {
        let (shift, alt) = (held.shift, held.alt);
        for event in &input.events {
            match event {
                egui::Event::Copy if shift => copy_full_columns = true,
                egui::Event::Copy => copy = true,
                egui::Event::Cut => cut = true,
                // Ctrl+Alt+V and Ctrl+Shift+Alt+V: Alt is read first (#495).
                egui::Event::Paste(text) if alt => paste_transposed_text = Some(text.clone()),
                egui::Event::Paste(_) if shift => paste_absolute = true,
                egui::Event::Paste(text) => paste_text = Some(text.clone()),
                _ => {}
            }
        }
    });
    let (delete, backspace) = ui.input_mut(|input| {
        (
            input.consume_shortcut(&stokesforge_widgets::keys::KEY_DELETE),
            input.consume_shortcut(&stokesforge_widgets::keys::KEY_BACKSPACE),
        )
    });
    // The whole behavior matrix (a single copied box becomes plain text, a
    // rectangle becomes relative, Ctrl+Shift+C promotes the touched columns in
    // full, a paste shifts onto the anchor or replays its original ranks…) lives
    // in `AppState` — see its head doc, copy/paste section. This layer only
    // translates keyboard/mouse into calls, the same way whatever the kind of
    // current selection: no separate branch any more for a selected header field,
    // `AppState::copy_selection`/`AppState::paste`/`Action::ClearSelectedCells`/
    // `Action::DeleteSelectedCells` all already tell header and data apart by
    // themselves.
    if copy_full_columns {
        if let Some(text) = state.copy_full_columns(sheet) {
            ui.ctx().copy_text(text);
        }
    } else if copy || cut {
        match state.copy_selection(sheet) {
            Some(text) => ui.ctx().copy_text(text),
            // Ambiguous copy (#159): Cut clears nothing, it copied nothing.
            None => cut = false,
        }
    }
    if cut || backspace {
        // Another grid mutation slips in between two presses on Delete: the second
        // must start again at the first step (clear), not delete by surprise — see
        // the doc of `AppState::consume_delete_key`.
        state.forget_delete_repeat(sheet);
        actions.push(Action::ClearSelectedCells { sheet });
    }
    if delete {
        if let Some(action) = state.consume_delete_key(sheet) {
            actions.push(action);
        }
    }
    if let Some(text) = paste_transposed_text {
        state.forget_delete_repeat(sheet);
        actions.push(Action::PasteTransposed { sheet, text });
    } else if paste_absolute {
        state.forget_delete_repeat(sheet);
        actions.push(Action::PasteAbsolute { sheet });
    } else if let Some(text) = paste_text {
        state.forget_delete_repeat(sheet);
        actions.push(Action::Paste { sheet, text });
    }
}

/// Box of the row-number gutter, in the table **body** — exact mirror of the
/// column letter row ([`column_header_widget`]) but for rows: the whole width
/// of the box selects **the whole row** (drag/Shift-click extends to several
/// rows, same multi-selection logic as [`cell_widget`]/
/// [`column_header_widget`]) and opens the same edit context menu
/// ([`grid_edit_menu`]).
///
/// Background in three levels like the letter row ([`gutter_fill`]) — rest,
/// touched by a data selection without being selected itself
/// ([`AppState::row_touched_by_selection`]), or directly selected — so that the
/// gutter is recognized as a control area at first glance, and the row of a
/// selected cell is noticed even without having clicked the gutter itself.
/// Consistent with the choice already made for `column_header_widget` and for
/// the "#" of [`row_number_header_widget`] just above.
fn row_number_widget(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
    row: usize,
) {
    let sheet = pass.sheet;
    let selected = state.is_row_selected(sheet, row);
    let touched = state.row_touched_by_selection(sheet, row);
    let rect = ui.available_rect_before_wrap();
    ui.painter()
        .rect_filled(rect, 0.0, gutter_fill(selected, touched));
    let id = ui.id().with(("stokesforge_row_number", row));
    let response = stokesforge_widgets::cursors::clickable(ui.interact(
        rect,
        id,
        egui::Sense::click_and_drag(),
    ));
    ui.put(
        rect,
        egui::Label::new(
            egui::RichText::new(format!("{}", row + 1))
                .color(stokesforge_widgets::theme::gutter_text_color()),
        )
        .selectable(false),
    );
    let modifiers = ui.input(|i| i.modifiers);
    if response.drag_started() {
        mark_drag(ui.ctx(), sheet, DragZone::Rows);
    }
    if response.clicked() || response.drag_started() {
        // Ctrl+click toggles the row, Shift+click takes the anchor → row range,
        // Ctrl+Shift+click adds it to the selection (#159) — like the letters.
        match (modifiers.command, modifiers.shift) {
            (true, true) => state.extend_row_selection(sheet, row),
            (true, false) => state.toggle_row_selection(sheet, row),
            (false, true) => state.extend_row_selection_replacing(sheet, row),
            (false, false) => state.select_row(sheet, row),
        }
    } else if response.contains_pointer()
        && !press_started_in(ui, rect)
        && !grid_drag_in_progress(ui.ctx())
        && !cell_drag_marked(ui.ctx(), sheet)
        && !letters_drag_marked(ui.ctx(), sheet)
        && ui.input(|i| i.pointer.primary_down())
        && state.selection(sheet).is_some()
    {
        // Same gesture as for data cells and the letter row — extend during the drag,
        // not only on the starting click (see the detailed comment of `cell_widget`).
        state.extend_row_selection(sheet, row);
    } else if response.secondary_clicked() && !selected {
        // Right-click outside the selection: reduce it to this row before opening the
        // menu — same rule as for a cell or a header field (see
        // `cell_widget`/`header_field_widget`).
        state.select_row(sheet, row);
    }
    // `grid_menu` **inside** the closure, never before — same reason as in
    // `cell_widget`: computed outside, it would be recomputed on every frame for
    // each visible row.
    response.context_menu(|ui| selection_context_menu(ui, state, actions, pass));
}

/// Gutter cell of the entry row: a dimmed `*` and a tooltip, inert — no row
/// selection, no drag, no context menu, not part of the row extents.
fn entry_row_number_widget(ui: &mut egui::Ui) {
    let rect = ui.available_rect_before_wrap();
    ui.painter()
        .rect_filled(rect, 0.0, gutter_fill(false, false));
    let response = ui.interact(
        rect,
        ui.id().with("stokesforge_entry_row_number"),
        egui::Sense::hover(),
    );
    ui.put(
        rect,
        egui::Label::new(
            egui::RichText::new(tr!("grid-entry-row-marker"))
                .color(stokesforge_widgets::theme::gutter_dim_text_color()),
        )
        .selectable(false),
    );
    response.on_hover_text(tr!("grid-entry-row-hint"));
}

/// Paints a cell and collects the actions it produces.
///
/// Only one cell at a time carries a real buffer (the one of
/// [`AppState::editing`]); all the others are painted as a `Label` highlighted
/// if selected, never grabbing keyboard focus — which keeps the grid's memory
/// cost independent of the number of rows, and leaves the single click to
/// selection rather than to editing.
///
/// - Single click (or drag starting here): selects this cell, anchor of a
///   future rectangle.
/// - Shift-click, or hover while a drag is in progress elsewhere in the grid:
///   extends the selection to here.
/// - Double-click: opens the edit.
///
/// The content is sent to the model only on **loss of focus** of the edit —
/// which the Enter key also causes — never on each keystroke: otherwise the
/// history would count one entry per character. Losing focus through Enter
/// pushes [`Action::CommitCellAndAdvance`] rather than [`Action::
/// CommitCell`]: it moves the cursor down once the commit is accepted. In the
/// entry row ([`AppState::entry_row`]) the commit creates the row.
fn cell_widget(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
    column: NodeId,
    row: usize,
) {
    // The identifier is anchored on (column, row) and not on the position on
    // screen: with virtualized rows, scrolling would otherwise move the focus from
    // one cell to another.
    ui.push_id((column.raw(), row), |ui| {
        let editing_here = state
            .editing()
            .is_some_and(|edit| edit.column == column && edit.row == row);

        if editing_here {
            edit_cell_widget(ui, state, actions, pass, column, row);
            return;
        }
        display_cell_widget(ui, state, actions, pass, column, row);
    });
}

/// Input field: validation consumes Tab/Enter before the grid keyboard.
fn edit_cell_widget(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
    column: NodeId,
    row: usize,
) {
    let sheet = pass.sheet;
    // A number that an f64 cannot hold (`1e400`, `1e-400`) is refused where it is
    // typed (#429): decided in `app-state`, the grid tints the cell and keeps it open.
    let rect = ui.available_rect_before_wrap();
    // Not visible: scrolled out of the painted window, the editor is drawn in a
    // clipped Ui (`paint_unpainted_edit`): it types and ends like any other, but
    // draws no tint and no bubble (#534).
    let visible = ui.is_rect_visible(rect);
    let refusal = state.cell_edit_refusal();
    let id = stable_edit_id(ui.ctx(), ("cell_edit", column.raw(), row));
    mark_edit_painted(ui.ctx());
    let Some(edit) = state.editing_mut() else {
        return;
    };
    let opening = if edit.typed {
        inplace_edit::Opening::KeepCursor
    } else {
        inplace_edit::Opening::SelectAll
    };
    if refusal.is_some() && visible {
        paint_refusal_tint(ui, rect);
    }
    // The shared in-place edit contract (#224): focus and selection on opening,
    // Enter, Tab and Escape **consumed** here (before the shortcut block of
    // `grid_contents`, which would reread them and move the selection a second
    // time: Enter on row 2 landed on row 4). Escape closes without writing
    // anything; any other end validates, and Enter/Shift+Enter/Tab/Shift+Tab also
    // move the selection, as in any spreadsheet.
    let shown = inplace_edit::show(
        ui,
        id,
        egui::TextEdit::singleline(&mut edit.buffer)
            .frame(egui::Frame::NONE)
            .desired_width(f32::INFINITY),
        opening,
        inplace_edit::FocusLoss::Ends,
        None,
    );
    if let Some(message) = refusal.as_deref().filter(|_| visible) {
        stokesforge_widgets::field_state::show_bubble(
            &shown.response,
            &stokesforge_widgets::field_state::FieldIssue::refused(message),
            None,
        );
    }
    let Some(end) = shown.end else {
        return;
    };
    if end == inplace_edit::EditEnd::Cancel {
        state.cancel_edit();
        return;
    }
    // A dialog is open in the main window (seen from a detached window only):
    // the write would be refused, so the cell stays open with its text and the
    // cursor where it was (#471).
    if pass.refuses_entry() {
        inplace_edit::keep_open(ui.ctx(), shown.response.id);
        return;
    }
    // Enter or Tab on a refused number: the cell stays open. A click elsewhere
    // closes without writing anything (as the header does).
    match inplace_edit::resolve(end, false, refusal.is_some()) {
        inplace_edit::Resolution::Stay => return,
        inplace_edit::Resolution::Close { write: false, .. } => {
            state.cancel_edit();
            return;
        }
        inplace_edit::Resolution::Close { .. } => {}
    }
    let (enter, tab, shift) = match end {
        inplace_edit::EditEnd::Enter { shift } => (true, false, shift),
        inplace_edit::EditEnd::Tab { shift } => (false, true, shift),
        _ => (false, false, false),
    };
    let pending = state
        .editing()
        .filter(|edit| edit.column == column && edit.row == row)
        .map(|edit| edit.buffer.clone());
    if let Some(text) = pending {
        if matches!(end, inplace_edit::EditEnd::Elsewhere) {
            // Through the state, not an action: a blocking dialog that took the
            // focus empties the actions of the frame (#465, T1).
            state.commit_edit();
            return;
        }
        state.cancel_edit();
        if enter && !shift {
            // The handler of `CommitCellAndAdvance` selects the row below once the
            // commit is accepted: a refused commit leaves the cursor where it was.
            actions.push(Action::CommitCellAndAdvance {
                column,
                row,
                text,
                sheet,
            });
        } else {
            actions.push(Action::CommitCell { column, row, text });
            if enter {
                // Shift+Enter: goes up one row, never adds.
                state.move_selection(sheet, MoveDirection::Up, false);
            } else if tab && !shift && is_last_visible_column(state, sheet, column) {
                // Same gesture as in the shortcut block outside editing: Tab validating on the
                // last column adds a column rather than returning to the start of the next row
                // (see `Action::AddColumnAndSelect`).
                actions.push(Action::AddColumnAndSelect { sheet, row });
            } else if tab {
                state.move_selection_tab(sheet, shift);
            }
        }
    }
}

/// Resting cell: display, selection and lazy context menu.
fn display_cell_widget(
    ui: &mut egui::Ui,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    pass: GridPass<'_>,
    column: NodeId,
    row: usize,
) {
    let sheet = pass.sheet;
    let text = state.cell_display(column, row);
    let stale = state.column_staleness(column).is_some();
    let selected = state.is_selected(sheet, column, row);
    let rect = ui.available_rect_before_wrap();
    let response = ui.interact(rect, ui.id().with("cell"), egui::Sense::click_and_drag());
    if selected {
        ui.painter()
            .rect_filled(rect, 0.0, selection_fill(ui, state, column));
    }
    // `.truncate()` rather than the default line wrapping of a `Label`: a value
    // too wide for its column is cut on the right (with a slight fade), never sent
    // onto a second line that would break the uniform height of the table rows.
    //
    // Spreadsheet-style alignment, in the **body** only (never the gutter nor the
    // header, which carry no column value): numbers on the right, text on the left
    // — `AppState::cell_is_numeric` decides per cell, not per column, so that a
    // `Mixed` column aligns each row according to its own value.
    //
    // `Label::halign` alone is not enough here: `ui.put` places the widget in a
    // `Layout::centered_and_justified`, which justifies the text (stretches it to
    // fill the width) before `halign` has a say — the result stayed visually
    // centered. A real directional `Layout` (`right_to_left`/`left_to_right`), like
    // the one already placed on the whole table (`cell_layout` of the
    // `TableBuilder`), really aligns the text against the wanted edge.
    let layout = if state.cell_is_numeric(column, row) {
        egui::Layout::right_to_left(egui::Align::Center)
    } else {
        egui::Layout::left_to_right(egui::Align::Center)
    };
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(egui::vec2(4.0, 0.0)))
            .layout(layout),
        |ui| {
            // A column that is not up to date is entirely grayed out (#181, M9 a).
            let text = if stale {
                egui::RichText::new(text).color(ui.visuals().weak_text_color())
            } else {
                egui::RichText::new(text)
            };
            ui.add(egui::Label::new(text).selectable(false).truncate());
        },
    );

    if response.double_clicked() {
        state.begin_edit(column, row);
        return;
    }
    let modifiers = ui.input(|i| i.modifiers);
    // The entry row is a place to type, not a cell to build a selection from: Ctrl
    // acts as a plain click there. Shift extends a range anchored on a data row
    // (`AppState::extend_selection` stops it at the last data row and never selects
    // the entry row); anchored on the entry row it does nothing.
    let in_entry_row = row >= state.entry_row(sheet);
    let command = modifiers.command && !in_entry_row;
    let shift = modifiers.shift;
    if response.drag_started() {
        mark_drag(ui.ctx(), sheet, DragZone::Cells);
    }
    if response.drag_started() && command {
        // Ctrl+drag: a new rectangle, the previous ones stay (#159).
        state.add_cell_selection(sheet, column, row);
    } else if response.clicked() && command && !shift {
        state.toggle_cell_selection(sheet, column, row);
    } else if response.drag_started() || (response.clicked() && !shift) {
        state.select_cell(sheet, column, row);
    } else if response.clicked() && shift {
        state.extend_selection(sheet, column, row);
    } else if letters_drag_over(ui, &response, sheet) {
        state.extend_column_selection(sheet, column);
    } else if response.contains_pointer()
        && !press_started_in(ui, rect)
        && !grid_drag_in_progress(ui.ctx())
        && ui.input(|i| i.pointer.primary_down())
        && state.selection(sheet).is_some()
    {
        // `response.dragged()` triggers only on the widget that *started* the drag —
        // never on cells merely hovered afterwards —, hence this manual test rather
        // than `dragged()` to extend the selection while dragging.
        //
        // `response.hovered()` is not suitable either: as long as a drag is in
        // progress *elsewhere* (on the starting cell), egui considers only that
        // original widget "hovered" — no other cell becomes `hovered()` again during
        // the whole drag, even under the cursor (`egui::
        // Context::interact`, doc of `InteractionSnapshot::hovered`:
        // "While dragging or clicking something, nothing else is hovered").
        // `contains_pointer()` stays true regardless of what is being dragged
        // elsewhere — that is the test needed here.
        state.extend_selection(sheet, column, row);
    } else if response.secondary_clicked() && !selected {
        // Right-click outside the selection: reduce it to this cell before opening
        // the menu — same rule as in the header and on the letter row (see
        // `header_field_widget`).
        state.select_cell(sheet, column, row);
    }
    // `grid_menu` **inside** the closure, never before: it runs only while the
    // menu is open. Computed outside, it would be recomputed on every frame for
    // *every visible cell* — and it walks the tree (`Selection::columns`), which
    // would make it a cost quadratic in the number of columns on a grid that only
    // displays.
    response.context_menu(|ui| selection_context_menu(ui, state, actions, pass));
}

/// Is a drag of columns or rows to a graph in progress? As long as it lasts,
/// hovering other boxes no longer extends the selection: otherwise it would be
/// replaced "on the fly" by a cell selection (#160, #166).
fn grid_drag_in_progress(ctx: &egui::Context) -> bool {
    egui::DragAndDrop::has_payload_of_type::<ColumnDragPayload>(ctx)
        || egui::DragAndDrop::has_payload_of_type::<RowDragPayload>(ctx)
}

/// True if the current press started in `rect`. The selection extension on
/// hover concerns only the boxes where the drag did **not** start: on the
/// origin box, a Ctrl+click (which toggles on release) would otherwise already
/// have extended the selection during the press (#159).
fn press_started_in(ui: &egui::Ui, rect: egui::Rect) -> bool {
    ui.input(|i| i.pointer.press_origin())
        .is_some_and(|origin| rect.contains(origin))
}

#[cfg(test)]
mod tests {
    //! Grid tests, without a window: a bare `egui::Context`, injected events, and
    //! reading what is **painted** (texts, positions) or the pushed actions —
    //! never the source text.
    //!
    //! The bench paints the whole workbook ([`book_contents`]) rather than the grid
    //! alone: it is the content shared by the floating workbook and the detached
    //! workbook, hence the path the user takes in both windows.
    use stokesforge_ui_testkit::frame_in_after;

    use super::super::workbook::book_contents;
    use super::*;
    use stokesforge_core::{Column, Project};
    use stokesforge_session::Session;
    use stokesforge_widgets::theme;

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

    /// A neighboring button ("before", the first focusable widget of the frame, so
    /// the one egui would pick on a Tab) then a workbook of three columns of four
    /// rows, values 101..104, 201..204, 301..304.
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
        /// The graph of a [`Bench::with_graph`] project.
        graph: Option<NodeId>,
        /// Runs inside each frame, right before the workbook is painted: what a
        /// surface painted earlier in the same pass (the Project Manager) does.
        in_frame: Option<fn(&egui::Context)>,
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
        /// A modal window painted after the workbook, in the same frame, as in
        /// `StokesForgeApp::ui` (#406).
        modal: Option<TestModal>,
        /// How many frames the modal answered Cancel / Close.
        cancels: usize,
        /// The viewport the bench paints in (the root unless a test moves it
        /// to a detached window).
        viewport: egui::ViewportId,
        /// Seconds between two frames (`None`: egui's 1/60 s), for the drags that
        /// scroll with time (#535).
        step: Option<f64>,
        /// The time of the last timed frame.
        clock: f64,
    }

    /// The natures of modal window the bench can paint under the workbook.
    #[derive(Clone, Copy, Debug)]
    enum TestModal {
        /// The real Formula Functions window (a read-only modal).
        FormulaFunctions,
        Settings,
        Draft,
        Wizard,
        LiveSettings,
        ReadOnly,
        Confirm,
    }

    impl TestModal {
        /// Paints the window; true when it answered Cancel (or Close).
        fn paint(self, ctx: &egui::Context, state: &AppState, actions: &mut Vec<Action>) -> bool {
            use super::super::dialogs::{
                modal_confirm, modal_dialog, modal_dialog_with, modal_live_settings,
                modal_read_only, modal_wizard, ConfirmOutcome, DialogFooter, DialogNature,
                DialogOutcome, InteractiveSize, PlainSize,
            };
            let id = egui::Id::new("grid_test_modal");
            let mut text = String::from("abc");
            let field = |ui: &mut egui::Ui| {
                ui.text_edit_singleline(&mut text);
            };
            let footer = DialogFooter::always("Go", "Go hint");
            let size = InteractiveSize::Free(egui::vec2(300.0, 200.0));
            let outcome = match self {
                Self::FormulaFunctions => {
                    super::super::formula_functions_window::formula_functions_window(
                        ctx, state, actions,
                    );
                    return false;
                }
                Self::Settings => modal_dialog(ctx, id, "Modal", size, field),
                Self::Draft => modal_dialog_with(
                    ctx,
                    id,
                    "Modal",
                    DialogNature::Draft(size),
                    footer,
                    |_| {},
                    field,
                ),
                Self::Wizard => modal_wizard(ctx, id, "Modal", size, footer, |_| {}, field),
                Self::LiveSettings => modal_live_settings(ctx, id, "Modal", size, field),
                Self::ReadOnly => modal_read_only(
                    ctx,
                    id,
                    "Modal",
                    PlainSize::Content(egui::vec2(300.0, 200.0)),
                    |ui| {
                        ui.label("content");
                    },
                ),
                Self::Confirm => {
                    let outcome = modal_confirm(
                        ctx,
                        id,
                        "Modal",
                        PlainSize::Content(egui::vec2(300.0, 200.0)),
                        "Delete",
                        "Delete hint",
                        |ui| {
                            ui.label("content");
                        },
                    );
                    return outcome == ConfirmOutcome::Cancel;
                }
            };
            outcome == DialogOutcome::Cancel
        }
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
            Self::shaped(column_count, rows, value, false)
        }

        /// A bench whose project also holds an empty graph ([`Bench::graph`]).
        fn with_graph() -> Self {
            Self::shaped(3, 4, |c, r| f64::from(c * 100 + r), true)
        }

        fn shaped(
            column_count: u32,
            rows: u32,
            value: impl Fn(u32, u32) -> f64,
            with_graph: bool,
        ) -> Self {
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
            let graph = with_graph.then(|| {
                project
                    .add_graph(root, None, stokesforge_plot::PlotSpec::empty("Plot A"))
                    .unwrap()
            });
            let session = Session::spawn(project, None).unwrap();
            let preferences_dir = tempfile::tempdir().unwrap();
            let preferences = stokesforge_app_state::preferences::Preferences::load_from(Some(
                preferences_dir.path().join("preferences.json"),
            ));
            let mut state = AppState::new_with_preferences(
                session.handle(),
                "test.stf".to_string(),
                preferences,
            )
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
                graph,
                in_frame: None,
                neighbor_focused: false,
                last_frame: None,
                widths_sent: 0,
                seen: Vec::new(),
                size: egui::vec2(700.0, 420.0),
                modal: None,
                cancels: 0,
                viewport: egui::ViewportId::ROOT,
                step: None,
                clock: 0.0,
            };
            for _ in 0..3 {
                bench.image(Vec::new());
            }
            bench
        }

        fn image(&mut self, events: Vec<egui::Event>) {
            self.actions.clear();
            let (state, actions, book) = (&mut self.state, &mut self.actions, self.book);
            let modal = self.modal;
            let in_frame = self.in_frame;
            let mut neighbor = false;
            let mut cancelled = false;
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
                    if let Some(earlier) = in_frame {
                        earlier(ui.ctx());
                    }
                    book_contents(ui, state, actions, book);
                    if let Some(modal) = modal {
                        cancelled |= modal.paint(ui.ctx(), state, actions);
                    }
                },
            );
            self.cancels += usize::from(cancelled);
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

        fn shift_tab(&mut self) {
            self.press_key(egui::Key::Tab, egui::Modifiers::SHIFT);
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

        /// Left click on the painted text `text`, `modifiers` held down (explicit
        /// `ModifiersChanged`: the grid reads `InputState::modifiers`).
        fn click_with(&mut self, text: &str, modifiers: egui::Modifiers) {
            let position = self
                .center_of(text)
                .unwrap_or_else(|| panic!("no painted text carries {text:?}"));
            self.image(vec![
                egui::Event::PointerMoved(position),
                egui::Event::ModifiersChanged(modifiers),
            ]);
            for pressed in [true, false] {
                self.image(vec![egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers,
                }]);
            }
            self.image(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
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

    // --- Entry row (#440) ---------------------------------------------------

    /// Vertical distance between two painted rows.
    fn row_pitch(bench: &Bench) -> f32 {
        bench.center_of("104").unwrap().y - bench.center_of("103").unwrap().y
    }

    /// Centre of the entry cell of the first column (nothing is painted in it):
    /// one row below the last painted value.
    fn entry_cell_of_first_column(bench: &Bench) -> egui::Pos2 {
        let last = bench.center_of("104").unwrap();
        egui::pos2(last.x, last.y + row_pitch(bench))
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

    /// The grid pushed `CommitCellAndAdvance` for the first column at `row` (the
    /// bench applies no action: the effect on the model is tested in `shell.rs`).
    fn assert_commit_pushed(bench: &Bench, row: usize, text: &str) {
        assert!(
            bench.seen.iter().any(|action| matches!(action,
                Action::CommitCellAndAdvance { column, row: r, text: t, .. }
                if *column == bench.columns[0] && *r == row && t == text)),
            "seen: {:?}",
            bench.seen
        );
    }

    /// Enter pressed in the open editor.
    fn enter(bench: &mut Bench) {
        bench.image(Vec::new());
        bench.image(vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        bench.image(Vec::new());
    }

    #[test]
    fn the_entry_row_shows_a_star_in_the_gutter_below_the_last_row() {
        let bench = Bench::new();
        let star = bench.center_of("*").expect("the entry gutter shows a star");
        let last = bench.center_of("4").expect("gutter of the last row");
        assert!(star.y > last.y, "the star is below the last row number");
    }

    /// Typing in the entry cell and pressing Enter creates the row; the cursor lands
    /// on the new entry row.
    #[test]
    fn typing_in_the_entry_row_creates_the_row() {
        let mut bench = Bench::new();
        let position = entry_cell_of_first_column(&bench);
        click_at(&mut bench, position);
        assert_eq!(
            bench.cursor(),
            Some(GridCursor::Data(bench.columns[0], 4)),
            "the click selects the entry cell"
        );
        bench.image(vec![egui::Event::Text("7".into())]);
        assert!(bench.state.editing().is_some(), "typing opens the editor");
        enter(&mut bench);
        assert_commit_pushed(&bench, 4, "7");
    }

    fn enter_key() -> egui::Event {
        egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// A character and Enter in the same input batch (a fast typist, a slow frame)
    /// or in the next frame (the field's opening frame): Enter still validates and
    /// advances, on a data cell and on the entry row (#440).
    #[test]
    fn enter_typed_right_after_a_character_commits_and_advances() {
        for (same_batch, entry_row) in [(true, false), (false, false), (true, true), (false, true)]
        {
            let mut bench = Bench::new();
            let row = if entry_row {
                let position = entry_cell_of_first_column(&bench);
                click_at(&mut bench, position);
                4
            } else {
                bench.click_on("101");
                0
            };
            if same_batch {
                bench.image(vec![egui::Event::Text("7".into()), enter_key()]);
            } else {
                bench.image(vec![egui::Event::Text("7".into())]);
                bench.image(vec![enter_key()]);
            }
            bench.image(Vec::new());
            assert_commit_pushed(&bench, row, "7");
            assert!(
                bench.state.editing().is_none(),
                "no edit left open (same batch: {same_batch}, entry row: {entry_row})"
            );
        }
    }

    /// Shift+click on an entry cell, from a data row: the range stops at the last
    /// data row, the anchor stays and nothing is selected in the entry row (#440).
    #[test]
    fn shift_click_on_the_entry_row_extends_to_the_last_data_row() {
        let mut bench = Bench::new();
        bench.click_on("102");
        let position = entry_cell_of_first_column(&bench);
        let shift = egui::Modifiers::SHIFT;
        bench.image(vec![
            egui::Event::PointerMoved(position),
            egui::Event::ModifiersChanged(shift),
        ]);
        for pressed in [true, false] {
            bench.image(vec![egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: shift,
            }]);
        }
        bench.image(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
        bench.image(Vec::new());
        let selection = bench.state.selection(bench.sheet).expect("a selection");
        let tree = bench.state.tree();
        let first = bench.columns[0];
        let rows: Vec<usize> = (0..=4)
            .filter(|&row| selection.contains(tree, bench.sheet, first, row))
            .collect();
        assert_eq!(rows, [1, 2, 3]);
    }

    /// #495: egui sends Ctrl+V, Ctrl+Shift+V and Ctrl+Alt+V as the same
    /// `Event::Paste`; Alt is read before Shift, so Ctrl+Alt+V and
    /// Ctrl+Shift+Alt+V paste transposed, the other two are unchanged.
    #[test]
    fn alt_turns_a_paste_event_into_a_transposed_paste() {
        let mut bench = Bench::new();
        bench.click_on("102");
        let mut pressed = |modifiers: egui::Modifiers| -> Vec<Action> {
            bench.image(vec![egui::Event::ModifiersChanged(modifiers)]);
            bench.image(vec![egui::Event::Paste("1\t2".to_string())]);
            let actions = bench.actions.clone();
            bench.image(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
            actions
        };
        let ctrl = egui::Modifiers::COMMAND;
        let plain = pressed(ctrl);
        assert!(
            matches!(plain.as_slice(), [Action::Paste { .. }]),
            "{plain:?}"
        );
        let absolute = pressed(ctrl.plus(egui::Modifiers::SHIFT));
        assert!(
            matches!(absolute.as_slice(), [Action::PasteAbsolute { .. }]),
            "{absolute:?}"
        );
        for modifiers in [
            ctrl.plus(egui::Modifiers::ALT),
            ctrl.plus(egui::Modifiers::ALT).plus(egui::Modifiers::SHIFT),
        ] {
            let transposed = pressed(modifiers);
            assert!(
                matches!(transposed.as_slice(), [Action::PasteTransposed { text, .. }] if text == "1\t2"),
                "{transposed:?}"
            );
        }
        // A slow clipboard owner: the paste and the key releases land in the
        // same pass, so Alt is no longer held at its end; held at the end of
        // the pass before, it still counts.
        bench.image(vec![egui::Event::ModifiersChanged(
            ctrl.plus(egui::Modifiers::ALT),
        )]);
        bench.image(vec![
            egui::Event::Paste("1\t2".to_string()),
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
        ]);
        assert!(
            matches!(bench.actions.as_slice(), [Action::PasteTransposed { .. }]),
            "{:?}",
            bench.actions
        );
    }

    /// An empty sheet (a new workbook) is editable: its entry row is row 0.
    #[test]
    fn an_empty_sheet_shows_and_takes_an_entry_row() {
        let mut bench = Bench::with_shape(2, 0, |_, _| 0.0);
        let star = bench.center_of("*").expect("star on an empty sheet");
        assert!(bench.state.row_count(bench.sheet) == 0);
        let position = egui::pos2(
            bench.center_of("A(Y)").expect("header of column A").x,
            star.y,
        );
        click_at(&mut bench, position);
        assert_eq!(bench.cursor(), Some(GridCursor::Data(bench.columns[0], 0)));
        bench.image(vec![egui::Event::Text("7".into())]);
        enter(&mut bench);
        bench.image(Vec::new());
        assert_commit_pushed(&bench, 0, "7");
    }

    /// Ctrl+A selects the data, never the entry row.
    #[test]
    fn select_all_does_not_paint_the_entry_row() {
        let mut bench = Bench::new();
        bench.state.select_all(bench.sheet);
        bench.image(Vec::new());
        let fill = bench
            .context
            .global_style()
            .visuals
            .selection
            .bg_fill
            .linear_multiply(0.35);
        let star_y = bench.center_of("*").unwrap().y;
        let last_y = bench.center_of("104").unwrap().y;
        let filled_at = |y: f32| {
            bench
                .last_frame
                .as_ref()
                .unwrap()
                .shapes
                .iter()
                .any(|painted| match &painted.shape {
                    egui::Shape::Rect(rect) => {
                        rect.fill == fill && (rect.rect.center().y - y).abs() < 2.0
                    }
                    _ => false,
                })
        };
        assert!(filled_at(last_y), "control: the last data row is filled");
        assert!(!filled_at(star_y), "the entry row is not selected");
    }

    #[test]
    fn clicking_the_entry_gutter_changes_nothing() {
        let mut bench = Bench::new();
        bench.click_on("102");
        let before = bench.cursor();
        bench.click_on("*");
        assert_eq!(bench.cursor(), before);
        assert!(!bench.state.is_row_selected(bench.sheet, 4));
        assert!(bench
            .state
            .selection(bench.sheet)
            .is_some_and(|s| !s.is_full_rows()));
    }

    #[test]
    fn a_sheet_without_columns_keeps_its_empty_state_and_has_no_entry_row() {
        let bench = Bench::with_shape(0, 0, |_, _| 0.0);
        assert!(bench.texts().iter().any(|t| t.contains("No columns")));
        assert!(bench.center_of("*").is_none());
    }

    /// Enter (not editing) on the last data row goes to the entry row and inserts
    /// no row.
    #[test]
    fn enter_on_the_last_row_moves_to_the_entry_row_without_inserting() {
        let mut bench = Bench::new();
        bench.click_on("104");
        enter(&mut bench);
        assert!(!bench
            .seen
            .iter()
            .any(|action| matches!(action, Action::InsertRows { .. })));
        assert_eq!(bench.state.row_count(bench.sheet), 4);
        assert_eq!(bench.cursor(), Some(GridCursor::Data(bench.columns[0], 4)));
    }

    // --- Keyboard focus (#38) ---------------------------------------------
    //
    // Tab and the arrows belong to the grid. egui handles them at the start of
    // the frame (`Focus::begin_pass`) to move **its** focus, unless the focused
    // widget claims them through an `EventFilter` ([`GRID_KEYS`]): without a
    // filter, Tab made the focus leave the table for the rest of the interface
    // instead of advancing the selection from cell to cell.

    #[test]
    fn f2_edits_the_cell_like_a_double_click() {
        let mut entries = Vec::new();
        for keyboard in [false, true] {
            let mut bench = Bench::new();
            bench.click_on("101");
            if keyboard {
                bench.press_key(egui::Key::F2, egui::Modifiers::NONE);
            } else {
                bench.click_on("101");
            }
            let edit = bench
                .state
                .editing()
                .unwrap_or_else(|| panic!("the gesture opens the editor (keyboard: {keyboard})"));
            assert_eq!(
                (edit.column, edit.row, edit.buffer.as_str()),
                (bench.columns[0], 0, "101")
            );
            assert!(
                keyboard_focus_outside_grid(&bench.context),
                "the field has the focus"
            );
            bench.image(vec![egui::Event::Text("7".into())]);
            let entry = bench.state.editing().unwrap().buffer.clone();
            assert_ne!(entry, "101");
            entries.push(entry.clone());
            bench.image(vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }]);
            assert!(bench.state.editing().is_none());
            assert!(bench.actions.iter().any(|action| matches!(action,
                Action::CommitCellAndAdvance { column, row: 0, text, .. }
                if *column == bench.columns[0] && text == &entry)));
        }
        assert_eq!(entries[0], entries[1], "same focus and same entry cursor");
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

    #[test]
    fn f2_edits_the_top_left_corner_of_a_reversed_header_range() {
        let mut bench = Bench::new();
        bench.click_on("303");
        bench
            .state
            .select_header_field(bench.sheet, bench.columns[2], HeaderField::Comment);
        bench.state.extend_header_field_selection(
            bench.sheet,
            bench.columns[0],
            HeaderField::LongName,
        );
        bench.press_key(egui::Key::F2, egui::Modifiers::NONE);
        let edit = bench.state.header_editing().unwrap();
        assert_eq!(
            (edit.column, edit.field),
            (bench.columns[0], HeaderField::LongName)
        );
        assert!(bench.state.editing().is_none());
    }

    #[test]
    fn f2_edits_the_top_left_corner_of_a_reversed_range() {
        let mut bench = Bench::new();
        bench.click_on("303");
        bench
            .state
            .extend_selection(bench.sheet, bench.columns[0], 0);
        bench.press_key(egui::Key::F2, egui::Modifiers::NONE);
        let edit = bench.state.editing().unwrap();
        assert_eq!(
            (edit.column, edit.row, edit.buffer.as_str()),
            (bench.columns[0], 0, "101")
        );
    }

    #[test]
    fn f2_cancels_without_writing_and_does_not_steal_the_neighbor_focus() {
        let mut bench = Bench::new();
        bench.click_on("101");
        bench.press_key(egui::Key::F2, egui::Modifiers::NONE);
        assert!(bench.state.editing().is_some());
        bench.image(vec![egui::Event::Text("7".into())]);
        bench.image(vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert!(bench.actions.is_empty(), "Escape submits no command");
        assert!(bench.state.editing().is_none());
        assert_eq!(bench.state.cell_text(bench.columns[0], 0), "101");
        bench.click_on("before");
        bench.press_key(egui::Key::F2, egui::Modifiers::NONE);
        assert!(bench.state.editing().is_none());
    }

    #[test]
    fn tab_outside_editing_advances_the_selection_without_leaving_the_grid() {
        let mut bench = Bench::new();
        bench.click_on("101");
        assert_eq!(
            bench.cursor(),
            Some(GridCursor::Data(bench.columns[0], 0)),
            "the click selects the cell"
        );
        bench.tab();
        assert_eq!(
            bench.cursor(),
            Some(GridCursor::Data(bench.columns[1], 0)),
            "Tab advances by one column"
        );
        assert!(
            !bench.neighbor_focused,
            "Tab made the focus leave the grid for the neighboring widget"
        );
        bench.tab();
        assert_eq!(bench.cursor(), Some(GridCursor::Data(bench.columns[2], 0)));
        bench.shift_tab();
        assert_eq!(
            bench.cursor(),
            Some(GridCursor::Data(bench.columns[1], 0)),
            "Shift+Tab goes back"
        );
        assert!(!bench.neighbor_focused);
    }

    #[test]
    fn the_arrows_move_the_selection_and_keep_the_focus_in_the_grid() {
        let mut bench = Bench::new();
        bench.click_on("102");
        for (key, expected) in [
            (egui::Key::ArrowRight, GridCursor::Data(bench.columns[1], 1)),
            (egui::Key::ArrowDown, GridCursor::Data(bench.columns[1], 2)),
            (egui::Key::ArrowLeft, GridCursor::Data(bench.columns[0], 2)),
            (egui::Key::ArrowUp, GridCursor::Data(bench.columns[0], 1)),
        ] {
            bench.press_key(key, egui::Modifiers::NONE);
            assert_eq!(bench.cursor(), Some(expected), "{key:?}");
            assert!(!bench.neighbor_focused, "{key:?} moved the egui focus");
        }
    }

    #[test]
    fn tab_during_editing_validates_and_keeps_the_focus_in_the_grid() {
        let mut bench = Bench::new();
        bench.click_on("101");
        // A keystroke on a selected cell opens the edit.
        bench.image(vec![egui::Event::Text("7".to_string())]);
        bench.image(Vec::new());
        bench.image(Vec::new());
        assert!(
            bench.state.editing().is_some(),
            "the keystroke opens the edit"
        );
        bench.tab();
        assert!(bench.state.editing().is_none(), "Tab validates the entry");
        assert_eq!(
            bench.cursor(),
            Some(GridCursor::Data(bench.columns[1], 0)),
            "Tab validates *and* advances"
        );
        // And the grid keeps control for the following Tabs, outside editing.
        bench.tab();
        assert_eq!(
            bench.cursor(),
            Some(GridCursor::Data(bench.columns[2], 0)),
            "after validation, Tab keeps advancing in the grid"
        );
        assert!(!bench.neighbor_focused);
    }

    /// Tab validated in a cell puts the entry in the model in the very frame of
    /// the key: the typed value is not lost along the way. The focus loss that
    /// Tab causes ends the entry through the state (#465, T1).
    #[test]
    fn tab_during_editing_commits_the_entry_in_the_frame_of_the_key() {
        let mut bench = Bench::new();
        bench.click_on("101");
        bench.image(vec![egui::Event::Text("7".to_string())]);
        bench.image(Vec::new());
        bench.image(vec![
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        assert_eq!(
            bench.state.cell_text(bench.columns[0], 0),
            "7",
            "the entry must go to the model: {:?}",
            bench.actions
        );
    }

    /// #465, T1: a click elsewhere ends the entry through the state, in the frame
    /// of the click. An action would be emptied by a blocking dialog that took
    /// the focus (`blocking_confirmations`) and the typed value would be lost.
    /// (Opening Properties also commits what is still open, #533.)
    #[test]
    fn a_click_elsewhere_commits_the_cell_through_the_state() {
        let mut bench = Bench::new();
        bench.click_on("101");
        bench.image(vec![egui::Event::Text("7".to_string())]);
        bench.image(Vec::new());
        assert!(
            bench.state.editing().is_some(),
            "witness: the entry is open"
        );
        bench.seen.clear();
        click_at(&mut bench, egui::pos2(690.0, 410.0));
        assert!(bench.state.editing().is_none(), "the entry ended");
        assert_eq!(bench.state.cell_text(bench.columns[0], 0), "7");
        assert!(
            !bench
                .seen
                .iter()
                .any(|action| matches!(action, Action::CommitCell { .. })),
            "no action to lose: {:?}",
            bench.seen
        );
    }

    /// #52: Tab on the last column adds a column whatever the header field,
    /// outside editing as in editing — no longer only Formula.
    #[test]
    fn tab_on_the_last_column_adds_a_column_for_each_header_field() {
        for edit in [false, true] {
            for field in [
                HeaderField::LongName,
                HeaderField::Unit,
                HeaderField::Comment,
                HeaderField::Formula,
            ] {
                let mut bench = Bench::new();
                let (sheet, last) = (bench.sheet, bench.columns[2]);
                // The click gives the focus to the grid (otherwise Tab is not its own).
                bench.click_on("301");
                bench.state.select_header_field(sheet, last, field);
                if edit {
                    bench.state.begin_header_edit(last, field);
                }
                for _ in 0..3 {
                    bench.image(Vec::new());
                }
                bench.image(vec![
                    egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                    egui::Event::Key {
                        key: egui::Key::Tab,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]);
                assert!(
                    bench.actions.iter().any(|action| matches!(
                        action,
                        Action::AddColumnAndSelectHeaderField { field: f, .. } if *f == field
                    )),
                    "Tab on {field:?} (edit: {edit}) must add a column"
                );
            }
        }
    }

    #[test]
    fn tab_during_a_header_field_edit_validates_and_stays_in_the_grid() {
        let mut bench = Bench::new();
        let (sheet, first_column) = (bench.sheet, bench.columns[0]);
        bench
            .state
            .select_header_field(sheet, first_column, HeaderField::LongName);
        bench
            .state
            .begin_header_edit(first_column, HeaderField::LongName);
        for _ in 0..3 {
            bench.image(Vec::new());
        }
        assert!(bench.state.header_editing().is_some());
        bench.tab();
        assert!(
            bench.state.header_editing().is_none(),
            "Tab validates the field"
        );
        assert_eq!(
            bench.cursor(),
            Some(GridCursor::Header(bench.columns[1], HeaderField::LongName)),
            "Tab validates *and* moves to the next column"
        );
        bench.tab();
        assert_eq!(
            bench.cursor(),
            Some(GridCursor::Header(bench.columns[2], HeaderField::LongName)),
            "then continues outside editing"
        );
        assert!(!bench.neighbor_focused);
    }

    /// The grid's focus is not retained: a click elsewhere gives it back, and Tab
    /// then takes back its egui role (move the focus), without touching the grid's
    /// selection.
    #[test]
    fn a_click_outside_the_grid_takes_tab_away_from_it() {
        let mut bench = Bench::new();
        bench.click_on("101");
        assert!(!keyboard_focus_outside_grid(&bench.context));
        assert!(
            bench.context.memory(|memory| memory.focused()).is_some(),
            "a click in the grid gives it keyboard focus"
        );
        bench.click_on("before");
        let before = bench.cursor();
        bench.tab();
        assert_eq!(
            bench.cursor(),
            before,
            "Tab, outside the grid, does not move its selection"
        );
    }

    /// The grid's focus is not a text field for the rest of the application (Enter
    /// of a dialog, Delete of an annotation): only another focused widget is.
    #[test]
    fn the_grid_focus_is_not_a_field_being_typed_in() {
        let mut bench = Bench::new();
        assert!(!keyboard_focus_outside_grid(&bench.context), "no focus");
        bench.click_on("101");
        assert!(!keyboard_focus_outside_grid(&bench.context), "grid focus");
        bench
            .context
            .memory_mut(|memory| memory.request_focus(egui::Id::new("foreign_field")));
        assert!(keyboard_focus_outside_grid(&bench.context), "foreign focus");
    }

    /// The keyboard focus of a field foreign to the grid (here a text field of a
    /// dialog) stays its own: neither Tab nor arrow moves the selection. The
    /// witness is `the_arrows_move_the_selection_…` and `tab_outside_editing_…`:
    /// same keys, focused grid, selection moved.
    #[test]
    fn a_focused_foreign_field_keeps_tab_and_the_arrows() {
        let mut bench = Bench::new();
        bench.click_on("101");
        let field_id = egui::Id::new("foreign_field");
        let before = bench.cursor();
        let mut text = String::new();
        for key in [egui::Key::ArrowRight, egui::Key::Tab] {
            // Three frames so that the field is placed and focused, then the key.
            for frame in 0..4 {
                let events = if frame == 3 {
                    vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }]
                } else {
                    Vec::new()
                };
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(700.0, 420.0),
                    )),
                    events,
                    ..Default::default()
                };
                let (state, actions, book) = (&mut bench.state, &mut bench.actions, bench.book);
                let mut output = bench.context.run_ui(input, |ui| {
                    egui::Area::new(egui::Id::new("dialog")).show(ui.ctx(), |ui| {
                        ui.add(egui::TextEdit::singleline(&mut text).id(field_id));
                    });
                    if frame < 3 {
                        ui.ctx().memory_mut(|memory| memory.request_focus(field_id));
                    }
                    book_contents(ui, state, actions, book);
                });
                output.textures_delta.clear();
            }
            assert_eq!(
                bench.cursor(),
                before,
                "{key:?}: the grid stole the key from the focused text field"
            );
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
        assert_eq!(column_letter(0), "A");
        assert_eq!(column_letter(26), "AA");
    }

    // --- Edit menu ---------------------------------------------------

    /// The same edit block on right-click on a cell and on a field label of the
    /// gutter, with one difference: "Delete (Shift Up)" does not exist in the
    /// header, where Delete has nothing to bring up. A right-click outside the
    /// selection first reduces it to the targeted box.
    #[test]
    fn the_edit_menu_is_the_same_on_cell_and_header_except_delete_and_shift() {
        let common = [
            tr!("action-cut"),
            tr!("action-copy"),
            tr!("action-copy-with-header"),
            tr!("action-paste"),
            tr!("action-paste-in-place"),
            tr!("action-clear"),
        ];
        let shift_up = tr!("action-delete-shift-up");

        let mut cell_bench = Bench::new();
        cell_bench.click_button("102", egui::PointerButton::Secondary);
        let texts = cell_bench.texts();
        for entry in common.iter().chain([&shift_up]) {
            assert!(
                texts.contains(entry),
                "cell: {entry:?} missing from {texts:?}"
            );
        }
        for missing_entry in [tr!("history-undo"), tr!("history-redo")] {
            assert!(
                !texts.contains(&missing_entry),
                "Undo and Redo stay with Edit and the keyboard: {texts:?}"
            );
        }
        assert_eq!(
            cell_bench.cursor(),
            Some(GridCursor::Data(cell_bench.columns[0], 1)),
            "the right-click selects the targeted cell"
        );

        let mut header_bench = Bench::new();
        header_bench.click_button(&tr!("column-units"), egui::PointerButton::Secondary);
        let texts = header_bench.texts();
        for entry in &common {
            assert!(
                texts.contains(entry),
                "header: {entry:?} missing from {texts:?}"
            );
        }
        assert!(
            !texts.contains(&shift_up),
            "'Delete (Shift Up)' does not belong in the header: {texts:?}"
        );
    }

    /// On a selection of whole columns (or rows), the right-click of a cell is the
    /// letters' one: Plot, type and role included; on a lone cell, it stays the
    /// edit one (witness).
    #[test]
    fn the_right_click_of_a_column_or_row_selection_is_the_letters_one() {
        let letter_specific = [tr!("workbook-plot-menu"), tr!("column-type")];

        let mut columns_bench = Bench::new();
        columns_bench
            .state
            .select_column(columns_bench.sheet, columns_bench.columns[0]);
        columns_bench.image(Vec::new());
        columns_bench.click_button("102", egui::PointerButton::Secondary);
        let texts = columns_bench.texts();
        for entry in letter_specific.iter().chain([
            &tr!("action-copy"),
            &tr!("action-clear"),
            &tr!("menu-analysis"),
        ]) {
            assert!(
                texts.contains(entry),
                "selected column: {entry:?} missing from {texts:?}"
            );
        }
        assert!(
            columns_bench
                .state
                .is_column_selected(columns_bench.sheet, columns_bench.columns[0]),
            "a right-click inside the selection leaves it intact"
        );

        let mut rows_bench = Bench::new();
        rows_bench.state.select_row(rows_bench.sheet, 1);
        rows_bench.image(Vec::new());
        rows_bench.click_button("102", egui::PointerButton::Secondary);
        let texts = rows_bench.texts();
        // Whole rows have their own menu (#166, #493): Plot and Analysis, not
        // the type and role of the columns they cross.
        for entry in [tr!("workbook-plot-menu"), tr!("menu-analysis")] {
            assert!(
                texts.contains(&entry),
                "selected row: {entry:?} missing from {texts:?}"
            );
        }
        assert!(
            !texts.contains(&tr!("column-type")),
            "selected rows: no column type in {texts:?}"
        );

        let mut cell_bench = Bench::new();
        cell_bench.click_button("102", egui::PointerButton::Secondary);
        let texts = cell_bench.texts();
        for entry in &letter_specific {
            assert!(
                !texts.contains(entry),
                "witness: a lone cell does not have {entry:?}: {texts:?}"
            );
        }
    }

    /// The header of a column produced by an out-of-date calculation carries a
    /// warning icon (#200); up to date, it carries none (witness).
    #[test]
    fn the_header_of_a_stale_column_carries_the_warning_icon() {
        use stokesforge_app_state::analysis::Preset;
        let mut bench = Bench::new();
        egui_extras::install_image_loaders(&bench.context);
        let icons = |bench: &mut Bench| {
            bench.image(Vec::new());
            bench.image(Vec::new());
            crate::app::window_chrome::tests::find_icon_centers(
                &bench.last_frame.as_ref().unwrap().shapes,
            )
            .len()
        };
        bench.state.dispatch(Action::OpenAnalysis {
            preset: Preset::Integrate,
            sheet: bench.sheet,
            columns: vec![bench.columns[0]],
        });
        {
            let form = bench.state.analysis_form_mut().unwrap();
            form.setup.integrate.cumulative = true;
            form.auto_recalc = false;
            form.auto_recalc_chosen = true;
        }
        bench.state.dispatch(Action::ApplyAnalysis);
        let up_to_date = icons(&mut bench);
        bench.state.dispatch(Action::CommitCell {
            column: bench.columns[0],
            row: 0,
            text: "999".to_string(),
        });
        assert_eq!(bench.state.stale_calculations().len(), 1);
        let stale = icons(&mut bench);
        assert_eq!(stale, up_to_date + 1, "one more warning icon");
    }

    /// Choosing "Clear" in a cell's menu pushes the clearing of the selection,
    /// like Backspace.
    #[test]
    fn clear_in_a_cell_menu_clears_the_selection() {
        let mut bench = Bench::new();
        bench.click_button("102", egui::PointerButton::Secondary);
        let position = bench.center_of(&tr!("action-clear")).expect("menu open");
        let sheet = bench.sheet;
        bench.image(vec![egui::Event::PointerMoved(position)]);
        bench.image(vec![egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }]);
        bench.image(vec![egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert!(
            bench.actions.iter().any(
                |action| matches!(action, Action::ClearSelectedCells { sheet: s } if *s == sheet)
            ),
            "{:?}",
            bench.actions
        );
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
        format!("{}({})", column_letter(index), role_label(role))
    }

    #[test]
    fn ctrl_click_on_the_letters_places_a_non_contiguous_selection() {
        let mut bench = Bench::new();
        let (a, c) = (letter(&bench, 0), letter(&bench, 2));
        bench.click_on(&a);
        bench.click_with(&c, egui::Modifiers::COMMAND);
        let sheet = bench.sheet;
        assert!(bench.state.is_column_selected(sheet, bench.columns[0]));
        assert!(!bench.state.is_column_selected(sheet, bench.columns[1]));
        assert!(bench.state.is_column_selected(sheet, bench.columns[2]));
        // A second Ctrl+click removes the column.
        bench.click_with(&c, egui::Modifiers::COMMAND);
        assert!(!bench.state.is_column_selected(sheet, bench.columns[2]));
        assert!(bench.state.is_column_selected(sheet, bench.columns[0]));
        // A simple click replaces everything.
        bench.click_with(&c, egui::Modifiers::COMMAND);
        bench.click_on(&letter(&bench, 1));
        assert!(!bench.state.is_column_selected(sheet, bench.columns[0]));
        assert!(bench.state.is_column_selected(sheet, bench.columns[1]));
    }

    /// #457: after a detached window handed a gesture to the OS, the release
    /// is played for egui, so hovering a letter does not extend the selection
    /// as if the button were still held.
    #[test]
    fn hovering_a_letter_after_an_os_gesture_does_not_extend_the_selection() {
        let mut bench = Bench::new();
        let sheet = bench.sheet;
        let (a, c) = (letter(&bench, 0), letter(&bench, 2));
        bench.click_on(&a);
        assert!(bench.state.is_column_selected(sheet, bench.columns[0]));
        // The press of a window title outside the grid, taken over by the OS.
        let title = bench.center_of("before").unwrap();
        let at_c = bench.center_of(&c).unwrap();
        bench.image(vec![
            egui::Event::PointerMoved(title),
            egui::Event::PointerButton {
                pos: title,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        super::super::os_gesture::start_drag(&bench.context);
        bench.image(Vec::new());
        bench.image(vec![egui::Event::PointerMoved(at_c)]);
        bench.image(Vec::new());
        assert!(bench.state.is_column_selected(sheet, bench.columns[0]));
        assert!(!bench.state.is_column_selected(sheet, bench.columns[2]));
    }

    #[test]
    fn shift_click_replaces_and_ctrl_shift_click_adds_a_range() {
        let mut bench = Bench::new();
        let sheet = bench.sheet;
        let (a, b, c) = (letter(&bench, 0), letter(&bench, 1), letter(&bench, 2));
        bench.click_on(&a);
        bench.click_with(&b, egui::Modifiers::COMMAND);
        // Shift+click: anchor (B) → C range, A disappears.
        bench.click_with(&c, egui::Modifiers::SHIFT);
        assert!(!bench.state.is_column_selected(sheet, bench.columns[0]));
        assert!(bench.state.is_column_selected(sheet, bench.columns[1]));
        assert!(bench.state.is_column_selected(sheet, bench.columns[2]));
        // Ctrl+Shift+click: adds it to the columns already placed.
        bench.click_on(&a);
        bench.click_with(&c, egui::Modifiers::COMMAND);
        bench.click_with(&b, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
        for column in &bench.columns {
            assert!(bench.state.is_column_selected(sheet, *column));
        }
    }

    #[test]
    fn the_corner_box_selects_all_then_deselects() {
        let mut bench = Bench::new();
        let sheet = bench.sheet;
        bench.click_on("#");
        assert!(bench.state.is_all_selected(sheet));
        bench.click_on("#");
        assert!(bench.state.selection(sheet).is_none());
    }

    #[test]
    fn ctrl_a_in_the_grid_pushes_select_all_and_escape_deselects() {
        let mut bench = Bench::new();
        bench.click_on("101");
        bench.image(vec![
            egui::Event::ModifiersChanged(egui::Modifiers::COMMAND),
            egui::Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            },
        ]);
        assert!(bench
            .actions
            .contains(&Action::SelectAll { sheet: bench.sheet }));
        bench.image(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
        bench.press_key(egui::Key::Escape, egui::Modifiers::NONE);
        assert!(bench.state.selection(bench.sheet).is_none());
    }

    /// #406: a modal window painted after the workbook gets the Esc, the typing
    /// and the other keys: the grid behind stands aside. Here the real Formula
    /// Functions window. Witness: remove `!modal_shown` from the grid guard.
    #[test]
    fn escape_closes_the_formula_functions_window_over_a_workbook() {
        let mut bench = Bench::new();
        bench.click_on("101");
        bench.state.dispatch(Action::OpenFormulaFunctions);
        bench.modal = Some(TestModal::FormulaFunctions);
        bench.image(Vec::new());
        bench.image(Vec::new());
        bench.seen.clear();
        bench.press_key(egui::Key::Escape, egui::Modifiers::NONE);
        assert!(bench.seen.contains(&Action::CloseFormulaFunctions));
        assert!(
            bench.state.selection(bench.sheet).is_some(),
            "the grid behind keeps its selection"
        );
    }

    /// #406: typing under a modal does not start a cell edit behind it.
    #[test]
    fn typing_under_a_modal_does_not_edit_the_cell_behind() {
        let mut bench = Bench::new();
        bench.click_on("101");
        bench.state.dispatch(Action::OpenFormulaFunctions);
        bench.modal = Some(TestModal::FormulaFunctions);
        bench.image(Vec::new());
        bench.image(Vec::new());
        bench.image(vec![egui::Event::Text("7".to_string())]);
        bench.image(Vec::new());
        assert!(bench.state.editing().is_none());
    }

    /// #406, S-F7: Esc closes every nature of modal window over a workbook the
    /// grid had focused: twice when the window put the focus in a field (the
    /// first Esc leaves the field), once otherwise.
    #[test]
    fn escape_cancels_every_modal_nature_over_a_focused_workbook() {
        for (modal, escapes) in [
            (TestModal::Settings, 2),
            (TestModal::Draft, 2),
            (TestModal::Wizard, 2),
            (TestModal::LiveSettings, 2),
            (TestModal::ReadOnly, 1),
            (TestModal::Confirm, 1),
        ] {
            let mut bench = Bench::new();
            bench.click_on("101");
            bench.modal = Some(modal);
            for _ in 0..4 {
                bench.image(Vec::new());
            }
            for pressed in 1..=escapes {
                assert_eq!(
                    bench.cancels, 0,
                    "{modal:?}: not cancelled before Esc {pressed}"
                );
                bench.press_key(egui::Key::Escape, egui::Modifiers::NONE);
            }
            assert!(bench.cancels >= 1, "{modal:?}: Esc x{escapes} cancels");
            assert!(
                bench.state.selection(bench.sheet).is_some(),
                "{modal:?}: the grid keeps its selection"
            );
        }
    }

    /// #423: while the Project Manager has the keyboard, a workbook in front
    /// neither pastes nor moves its selection; the keys come back once the
    /// panel's focus is gone. Witness: remove `project_manager::has_focus` from
    /// the grid key guard.
    #[test]
    fn a_focused_project_manager_keeps_paste_and_arrows() {
        let mut bench = Bench::new();
        bench.click_on("101");
        bench.image(Vec::new());
        super::super::project_manager::set_focus_for_test(&bench.context, true);
        bench.seen.clear();
        bench.image(vec![egui::Event::Paste("1\t2".into())]);
        bench.press_key(egui::Key::ArrowDown, egui::Modifiers::NONE);
        assert!(
            !bench
                .seen
                .iter()
                .any(|action| matches!(action, Action::Paste { .. })),
            "no cell paste: {:?}",
            bench.seen
        );
        super::super::project_manager::set_focus_for_test(&bench.context, false);
        bench.image(vec![egui::Event::Paste("1\t2".into())]);
        assert!(
            bench
                .seen
                .iter()
                .any(|action| matches!(action, Action::Paste { .. })),
            "witness: without the panel focus the grid pastes"
        );
    }

    /// #406: the grid answers again once the modal has been gone for two
    /// frames (the one-frame lag after a close is intended, no more).
    /// Witness: make `modal_shown` ignore the frame number.
    #[test]
    fn escape_deselects_again_two_frames_after_the_modal_closed() {
        let mut bench = Bench::new();
        bench.click_on("101");
        bench.modal = Some(TestModal::ReadOnly);
        bench.image(Vec::new());
        bench.image(Vec::new());
        bench.modal = None;
        bench.image(Vec::new());
        bench.image(Vec::new());
        bench.press_key(egui::Key::Escape, egui::Modifiers::NONE);
        assert!(bench.state.selection(bench.sheet).is_none());
    }

    /// #548: the Esc that gives a text field of a content window back (Script
    /// Settings, painted after the grid) is not the Esc that lifts the selection.
    /// Witness: remove `field_had_focus` from the grid guard.
    #[test]
    fn escape_that_gives_a_field_back_keeps_the_selection() {
        let mut bench = Bench::new();
        bench.click_on("101");
        bench.image(Vec::new());
        let id = super::super::page_layout::field_focus_id(&bench.context);
        bench.context.data_mut(|data| data.insert_temp(id, true));
        bench.press_key(egui::Key::Escape, egui::Modifiers::NONE);
        assert!(bench.state.selection(bench.sheet).is_some());
    }

    /// #700: the Project Manager, painted before the workbook in the same pass,
    /// takes the keyboard in frame N: the grid ignores the key of frame N, not
    /// only that of frame N+1. Witness: build the inputs record before the
    /// Project Manager is painted (or from the last frame's value).
    #[test]
    fn a_project_manager_that_takes_focus_this_frame_stops_the_grid_this_frame() {
        let mut bench = Bench::new();
        bench.click_on("101");
        bench.image(Vec::new());
        bench.seen.clear();
        bench.in_frame = Some(|ctx| {
            super::super::project_manager::set_focus_for_test(ctx, true);
        });
        bench.image(vec![egui::Event::Paste("1\t2".into())]);
        assert!(
            !bench
                .seen
                .iter()
                .any(|action| matches!(action, Action::Paste { .. })),
            "the grid pasted in the frame the panel took the keyboard: {:?}",
            bench.seen
        );
        bench.in_frame = Some(|ctx| {
            super::super::project_manager::set_focus_for_test(ctx, false);
        });
        bench.image(vec![egui::Event::Paste("1\t2".into())]);
        assert!(
            bench
                .seen
                .iter()
                .any(|action| matches!(action, Action::Paste { .. })),
            "witness: once the panel gives the keyboard back the grid pastes"
        );
    }

    /// #700: with no choice of the workbook, the x' row follows the preference in
    /// the frame it changes (the default is read from the state, not from a value
    /// published a frame earlier). Witness: `header_rows` ignoring the state.
    #[test]
    fn the_x_prime_row_follows_the_preference_in_the_same_frame() {
        let mut bench = Bench::new();
        bench.state.dispatch(Action::SetWorkbookHeaderDefaults {
            metadata: true,
            x_prime: false,
        });
        bench.image(Vec::new());
        let label = tr!("column-x-prime");
        assert!(
            bench.center_of(&label).is_none(),
            "x' hidden by the preference: {:?}",
            bench.texts()
        );
        bench.state.dispatch(Action::SetWorkbookHeaderDefaults {
            metadata: true,
            x_prime: true,
        });
        bench.image(Vec::new());
        assert!(
            bench.center_of(&label).is_some(),
            "x' shown in the frame after the change: {:?}",
            bench.texts()
        );
    }

    /// #700: "Send to" a graph whose active layer is the second one carries that
    /// layer: the shell fills it into the target. Witness: `panel: 0` in
    /// `graph_targets::targets`.
    #[test]
    fn send_to_graph_carries_the_active_layer_of_the_graph() {
        let mut bench = Bench::with_graph();
        let graph = bench.graph.expect("the bench holds a graph");
        super::super::graph_targets::publish(
            &bench.context,
            &[super::super::tab::Tab::Graph(graph)],
            [].iter(),
        );
        bench.context.data_mut(|data| {
            data.insert_temp(super::super::graph_window::active_panel_id(graph), 1usize);
        });
        bench.image(Vec::new());
        let letter = letter(&bench, 0);
        bench.click_button(&letter, egui::PointerButton::Primary);
        bench.click_button(&letter, egui::PointerButton::Secondary);
        let title = super::super::graph_targets::targets(&bench.context, bench.state.tree())
            .remove(0)
            .title;
        let entry = tr!("workbook-send-to-graph", graph = title);
        bench.click_button(&entry, egui::PointerButton::Primary);
        assert!(
            bench.seen.iter().any(|action| matches!(
                action,
                Action::AddSeriesToGraph { graph: g, panel: 1, .. } if *g == graph
            )),
            "seen: {:?}",
            bench.seen
        );
    }

    #[test]
    fn ctrl_click_on_cells_and_rows_composes_a_multiple_selection() {
        let mut bench = Bench::new();
        let sheet = bench.sheet;
        bench.click_on("101");
        bench.click_with("303", egui::Modifiers::COMMAND);
        assert!(bench.state.is_selected(sheet, bench.columns[0], 0));
        assert!(bench.state.is_selected(sheet, bench.columns[2], 2));
        assert!(!bench.state.is_selected(sheet, bench.columns[1], 1));
        // Ctrl+click on an already selected cell removes it.
        bench.click_with("101", egui::Modifiers::COMMAND);
        assert!(!bench.state.is_selected(sheet, bench.columns[0], 0));
        assert!(bench.state.is_selected(sheet, bench.columns[2], 2));
        // The row numbers: a single kind at a time.
        bench.click_on("1");
        bench.click_with("3", egui::Modifiers::COMMAND);
        assert!(bench.state.is_row_selected(sheet, 0));
        assert!(!bench.state.is_row_selected(sheet, 1));
        assert!(bench.state.is_row_selected(sheet, 2));
        assert!(!bench.state.is_selected(sheet, bench.columns[2], 1));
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
            column_letter(index),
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

    /// Open the worksheet and paint it: no width sent, the project is not marked
    /// modified. Witness: pushing the rendered width on every frame.
    #[test]
    fn opening_the_worksheet_sends_no_width() {
        let mut bench = Bench::new();
        let_frames_pass(&mut bench);
        assert_eq!(bench.widths_sent, 0);
        let actor = bench._session.handle().snapshot().unwrap();
        assert!(actor.column_widths.is_empty());
        assert_eq!(actor.geometry_revision, 0, "the project is not modified");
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
            nearly_equal(with_new_column[0], before[0])
                && nearly_equal(with_new_column[1], before[2]),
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

    /// Right-click on the worksheet's tab: the worksheet entry, grayed out without
    /// a width, active with one, pushes all the columns of the worksheet. Proven
    /// witnesses: an always active entry, or a single targeted column (red).
    #[test]
    fn the_tab_right_click_resets_the_whole_sheet() {
        let mut bench = Bench::new();
        bench.context.enable_accesskit();
        let name = bench.state.worksheets_of(bench.book)[0].1.clone();
        bench.image(Vec::new());
        bench.click_button(&name, egui::PointerButton::Secondary);
        let menu = read_menu(&bench);
        assert!(!menu_entry(&menu, &tr!("action-reset-sheet-column-widths")).1);

        let mut bench = Bench::new();
        resize(&mut bench, 1, 30.0);
        bench.context.enable_accesskit();
        bench.image(Vec::new());
        bench.click_button(&name, egui::PointerButton::Secondary);
        let menu = read_menu(&bench);
        assert!(menu_entry(&menu, &tr!("action-reset-sheet-column-widths")).1);
        bench.click_on(&tr!("action-reset-sheet-column-widths"));
        assert!(
            bench.seen.contains(&Action::ResetColumnWidths {
                columns: bench.columns.clone()
            }),
            "{:?}",
            bench.seen
        );
    }

    // --- Move ▸ submenu of the column letters (#319) -----------------------

    /// An entry of the painted menu, read through accesskit: `(label, active, center)`.
    type MenuEntry = (String, bool, egui::Pos2);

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

    /// Labels of the four entries of `Move ▸`, in the menu's order.
    fn move_entries() -> [String; 4] {
        [
            tr!("action-move-columns-first"),
            tr!("action-move-columns-left"),
            tr!("action-move-columns-right"),
            tr!("action-move-columns-last"),
        ]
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

    /// `Move ▸` between the clipboard and `Type ▸`, with its four entries in the
    /// submenu's order.
    #[test]
    fn move_sits_between_the_clipboard_and_type_with_four_entries() {
        let mut bench = Bench::new();
        let menu = open_move(&mut bench, 1);
        let y = |label: String| menu_entry(&menu, &label).2.y;
        assert!(y(tr!("action-copy")) < y(tr!("column-move")), "{menu:#?}");
        assert!(y(tr!("action-paste")) < y(tr!("column-move")), "{menu:#?}");
        assert!(y(tr!("column-move")) < y(tr!("column-type")), "{menu:#?}");
        assert!(y(tr!("column-type")) < y(tr!("column-role")), "{menu:#?}");
        let ys: Vec<f32> = move_entries().into_iter().map(y).collect();
        assert!(ys.windows(2).all(|pair| pair[0] < pair[1]), "{ys:?}");
        assert_eq!(
            menu.iter()
                .filter(|(text, _, _)| text.starts_with("Move"))
                .count(),
            5,
            "Move and its four entries, nothing more: {menu:#?}"
        );
    }

    /// Graying out: all or nothing, by the same computation as the execution.
    #[test]
    fn move_entries_are_grayed_out_when_the_gesture_would_change_nothing() {
        let actives = |menu: &[MenuEntry]| -> Vec<bool> {
            move_entries()
                .iter()
                .map(|label| menu_entry(menu, label).1)
                .collect()
        };
        // A alone: already first, neither First nor Left.
        let mut bench = Bench::new();
        let menu = open_move(&mut bench, 0);
        assert_eq!(actives(&menu), [false, false, true, true], "A alone");
        // B alone: everything is possible.
        let mut bench = Bench::new();
        let menu = open_move(&mut bench, 1);
        assert_eq!(actives(&menu), [true, true, true, true], "B alone");
        // C alone: already last.
        let mut bench = Bench::new();
        let menu = open_move(&mut bench, 2);
        assert_eq!(actives(&menu), [true, true, false, false], "C alone");
        // A and C (non-contiguous): A blocks Left, C blocks Right, all or nothing.
        let mut bench = Bench::new();
        let (sheet, a, c) = (bench.sheet, bench.columns[0], bench.columns[2]);
        bench.state.select_column(sheet, a);
        bench.state.toggle_column_selection(sheet, c);
        bench.image(Vec::new());
        let menu = open_move(&mut bench, 0);
        assert_eq!(actives(&menu), [true, false, false, true], "A and C");
        // Whole rows have their own menu (#493): no `Move ▸` at all.
        let mut bench = Bench::new();
        bench.context.enable_accesskit();
        bench.state.select_row(bench.sheet, 1);
        bench.image(Vec::new());
        bench.click_button("102", egui::PointerButton::Secondary);
        assert!(!bench.texts().contains(&tr!("column-move")), "whole rows");
    }

    /// #493: whole rows of a sheet with no x' have the rows menu, Analysis
    /// active, Plot grayed out (a click on it pushes nothing). Witness: with
    /// the old fall-back the menu is the columns' one (it has `Type`).
    #[test]
    fn whole_rows_without_x_prime_offer_analysis_and_a_grayed_out_plot() {
        let mut bench = Bench::new();
        bench.context.enable_accesskit();
        bench.state.select_row(bench.sheet, 1);
        bench.image(Vec::new());
        bench.click_button("102", egui::PointerButton::Secondary);
        let menu = read_menu(&bench);
        assert!(
            menu_entry(&menu, &tr!("menu-analysis")).1,
            "Analysis active"
        );
        let plot = menu_entry(&menu, &tr!("workbook-plot-menu"));
        assert!(!plot.1, "Plot grayed out");
        let position = plot.2;
        bench.actions.clear();
        bench.image(vec![
            egui::Event::PointerMoved(position),
            egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        assert!(
            !bench
                .actions
                .iter()
                .any(|a| matches!(a, Action::PlotRows { .. } | Action::PlotColumns { .. })),
            "{:?}",
            bench.actions
        );
        assert!(!bench.texts().contains(&tr!("column-type")));
    }

    /// The active entry pushes `MoveColumns` on the selection, the grayed one does not.
    #[test]
    fn a_move_entry_pushes_the_action_on_the_selection() {
        let mut bench = Bench::new();
        let (sheet, b) = (bench.sheet, bench.columns[1]);
        open_move(&mut bench, 1);
        bench.click_on(&tr!("action-move-columns-left"));
        assert_eq!(
            bench
                .seen
                .iter()
                .filter(|action| matches!(action, Action::MoveColumns { .. }))
                .cloned()
                .collect::<Vec<_>>(),
            vec![Action::MoveColumns {
                sheet,
                columns: vec![b],
                to: ColumnMove::Left
            }]
        );
        // A grayed-out entry pushes nothing.
        let mut bench = Bench::new();
        open_move(&mut bench, 0);
        bench.click_on(&tr!("action-move-columns-left"));
        assert!(
            !bench
                .seen
                .iter()
                .any(|action| matches!(action, Action::MoveColumns { .. })),
            "{:?}",
            bench.seen
        );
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

    /// The icons painted while `field` of the first column is edited, with the
    /// column-formula help preference at `help`.
    fn icons_while_editing(field: HeaderField, help: bool) -> (Bench, Vec<egui::Pos2>) {
        let mut bench = Bench::new();
        bench.context.enable_accesskit();
        bench
            .context
            .all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
        bench.state.dispatch(Action::SetShowColumnFormulaHelp(help));
        let column = bench.columns[0];
        bench.state.begin_header_edit(column, field);
        for _ in 0..4 {
            bench.image(Vec::new());
        }
        assert!(bench.state.header_editing().is_some());
        let icons = image_centers(&bench);
        (bench, icons)
    }

    /// The "?" icon of the F(x)= cell is the one image that appears with the
    /// preference on, only for the Formula field.
    fn help_icon(field: HeaderField, help: bool) -> (Bench, Option<egui::Pos2>) {
        let (bench, with) = icons_while_editing(field, help);
        let (_, without) = icons_while_editing(field, false);
        let icon = with.into_iter().find(|center| {
            !without
                .iter()
                .any(|other| (*other - *center).length() < 1.0)
        });
        (bench, icon)
    }

    #[test]
    fn the_formula_cell_shows_the_help_icon_only_while_edited_and_when_the_preference_is_on() {
        let (_, icon) = help_icon(HeaderField::Formula, true);
        assert!(icon.is_some(), "edited F(x)= cell: the icon");
        // Preference off: nothing more than without it.
        let (_, off) = icons_while_editing(HeaderField::Formula, false);
        let (_, on) = icons_while_editing(HeaderField::Formula, true);
        assert_eq!(on.len(), off.len() + 1);
        // Not edited: no icon either way.
        let mut bench = Bench::new();
        bench.context.enable_accesskit();
        for _ in 0..3 {
            bench.image(Vec::new());
        }
        let idle = image_centers(&bench).len();
        assert_eq!(idle, off.len(), "the edited cell without help adds nothing");
    }

    #[test]
    fn the_other_header_fields_have_no_formula_help_icon() {
        for field in [
            HeaderField::LongName,
            HeaderField::Unit,
            HeaderField::Comment,
        ] {
            let (_, icon) = help_icon(field, true);
            assert!(icon.is_none(), "{field:?}");
        }
    }

    /// A press on the icon asks for the Formula Functions window (#402); the
    /// pointer merely resting on it asks for nothing.
    #[test]
    fn pressing_the_help_icon_opens_the_formula_functions_window() {
        let (mut bench, icon) = help_icon(HeaderField::Formula, true);
        let icon = icon.expect("the icon");
        for _ in 0..3 {
            bench.image(vec![egui::Event::PointerMoved(icon)]);
        }
        assert!(
            !bench.seen.contains(&Action::OpenFormulaFunctions),
            "hovering opens nothing"
        );
        bench.image(vec![egui::Event::PointerButton {
            pos: icon,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert!(bench.seen.contains(&Action::OpenFormulaFunctions));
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

    /// #410: the field keeps the whole width of the cell, as without the icon.
    #[test]
    fn the_help_icon_leaves_the_field_the_whole_cell_width() {
        let (with, _) = icons_while_editing(HeaderField::Formula, true);
        let (without, _) = icons_while_editing(HeaderField::Formula, false);
        let (with, without) = (edited_field_bounds(&with), edited_field_bounds(&without));
        assert!(
            (with.width() - without.width()).abs() < 0.5,
            "with the icon {with:?}, without {without:?}"
        );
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
                (left - (next.left() + super::super::column_formula_help::GAP)).abs() < 1.0,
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
            (left - (cell.right() + spacing + super::super::column_formula_help::GAP)).abs() < 1.0,
            "icon left {left}, cell {cell:?}"
        );
    }

    /// #410: a refused entry tints the whole cell and paints no red frame.
    #[test]
    fn a_refused_grid_entry_tints_the_cell_and_draws_no_frame() {
        let mut bench = Bench::new();
        bench.context.enable_accesskit();
        let column = bench.columns[0];
        bench.state.begin_header_edit(column, HeaderField::Formula);
        bench.state.header_editing_mut().expect("editing").buffer = "Q+1".to_string();
        for _ in 0..4 {
            bench.image(Vec::new());
        }
        assert!(bench.state.header_edit_issue().is_some(), "refused text");
        let field = edited_field_bounds(&bench);
        let shapes = &bench.last_frame.as_ref().unwrap().shapes;
        let fill = theme::field_refused_fill();
        let tint = shapes.iter().find_map(|painted| match &painted.shape {
            egui::Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
            _ => None,
        });
        let tint = tint.expect("the tint of the cell");
        assert!(
            (tint.left() - field.left()).abs() < 0.5 && (tint.right() - field.right()).abs() < 0.5,
            "tint {tint:?}, cell {field:?}"
        );
        let framed = shapes.iter().any(|painted| match &painted.shape {
            egui::Shape::Rect(rect) => {
                rect.stroke.color == theme::field_refused_color() && rect.stroke.width > 0.0
            }
            _ => false,
        });
        assert!(!framed, "no red frame in the grid");
        assert_no_grid_line_under(&bench, tint);
    }

    /// #433: Enter on a text the field cannot read closes the field and writes
    /// it; the cell keeps its red tint outside the edit. Escape writes nothing.
    #[test]
    fn enter_on_an_unreadable_formula_closes_the_field_and_keeps_the_tint() {
        let mut bench = Bench::new();
        bench.context.enable_accesskit();
        let column = bench.columns[0];
        bench.state.begin_header_edit(column, HeaderField::Formula);
        bench.state.header_editing_mut().expect("editing").buffer = "Q+1".to_string();
        for _ in 0..4 {
            bench.image(Vec::new());
        }
        bench.press_key(egui::Key::Enter, egui::Modifiers::NONE);
        assert!(bench.state.header_editing().is_none(), "the field closed");
        assert_eq!(
            bench.state.tree().formula_letters(column).as_deref(),
            Some("Q+1"),
            "the text is kept"
        );
        for _ in 0..3 {
            bench.image(Vec::new());
        }
        let fill = theme::field_refused_fill();
        let shapes = &bench.last_frame.as_ref().unwrap().shapes;
        assert!(
            shapes.iter().any(
                |painted| matches!(&painted.shape, egui::Shape::Rect(rect) if rect.fill == fill)
            ),
            "the cell stays tinted outside the edit"
        );

        let other = bench.columns[1];
        bench.state.begin_header_edit(other, HeaderField::Formula);
        bench.state.header_editing_mut().expect("editing").buffer = "Q+2".to_string();
        for _ in 0..3 {
            bench.image(Vec::new());
        }
        bench.press_key(egui::Key::Escape, egui::Modifiers::NONE);
        assert!(bench.state.header_editing().is_none());
        assert_eq!(
            bench.state.tree().formula_letters(other),
            None,
            "Esc cancels"
        );
    }

    /// #433: a comma range rewritten by the field paints the cell orange, not
    /// red. Witness: without the orange branch the grid paints nothing.
    #[test]
    fn a_rewritten_comma_range_paints_the_cell_orange() {
        let mut bench = Bench::new();
        bench.context.enable_accesskit();
        let (x, column) = (bench.columns[0], bench.columns[2]);
        bench.state.dispatch(Action::SetColumnRole {
            column: x,
            role: stokesforge_core::ColumnRole::X,
        });
        bench.state.begin_header_edit(column, HeaderField::Formula);
        bench.state.header_editing_mut().expect("editing").buffer = "max(B,101,103)".to_string();
        for _ in 0..4 {
            bench.image(Vec::new());
        }
        bench.press_key(egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(
            bench.state.tree().formula_letters(column).as_deref(),
            Some("max(B, 101, 103)")
        );
        for _ in 0..3 {
            bench.image(Vec::new());
        }
        let shapes = &bench.last_frame.as_ref().unwrap().shapes;
        let orange = theme::field_clamped_fill();
        let red = theme::field_refused_fill();
        let has = |fill| {
            shapes.iter().any(
                |painted| matches!(&painted.shape, egui::Shape::Rect(rect) if rect.fill == fill),
            )
        };
        assert!(
            has(orange),
            "orange cell; issue {:?}; status {:?}",
            bench.state.formula_issue(column),
            bench.state.status().map(|s| s.text.clone())
        );
        assert!(!has(red), "not red");
    }

    /// Frames until the comma rewrite of column `column` shows (or not).
    fn orange_after(bench: &mut Bench, frames: usize) -> bool {
        for _ in 0..frames {
            bench.image(Vec::new());
        }
        let orange = theme::field_clamped_fill();
        bench
            .last_frame
            .as_ref()
            .unwrap()
            .shapes
            .iter()
            .any(|painted| matches!(&painted.shape, egui::Shape::Rect(rect) if rect.fill == orange))
    }

    /// #433: the orange lives only while the column holds the rewritten
    /// formula. Undone while it still runs, it goes at once; typed while the
    /// cell was red and undone, it never appears. Witness: without the
    /// `formula_rewrite_holds` guard in `rewritten_formula_state` the flag
    /// stays for its 10 s.
    #[test]
    fn the_orange_goes_with_the_formula_it_was_about() {
        let mut bench = Bench::new();
        bench.context.enable_accesskit();
        let (x, column) = (bench.columns[0], bench.columns[2]);
        bench.state.dispatch(Action::SetColumnRole {
            column: x,
            role: stokesforge_core::ColumnRole::X,
        });
        let type_formula = |bench: &mut Bench, text: &str| {
            bench.state.begin_header_edit(column, HeaderField::Formula);
            bench.state.header_editing_mut().expect("editing").buffer = text.to_string();
            bench.state.commit_header_edit();
        };
        type_formula(&mut bench, "max(B,101,103)");
        assert!(orange_after(&mut bench, 4), "orange while it holds");
        bench.state.dispatch(Action::Undo);
        assert!(!orange_after(&mut bench, 3), "undone: no orange");

        // Red first (A is the X of nothing here: reading A as a column fails),
        // then undone before the cell is ever valid.
        type_formula(&mut bench, "max(A,1,5)");
        bench.image(Vec::new());
        bench.state.dispatch(Action::Undo);
        assert!(!orange_after(&mut bench, 4), "never appears later");
    }

    /// #433: type `max(B,1,5)`, Enter, retype it, Enter, Ctrl+Z at once: undo
    /// returns to the same stored formula, yet the orange goes (the first
    /// warning was about the gesture now undone); Redo shows none either.
    /// Witness: without `clear_formula_rewrite` in Undo the orange stays.
    #[test]
    fn undo_right_after_a_retyped_rewrite_ends_the_orange() {
        let mut bench = Bench::new();
        bench.context.enable_accesskit();
        let (x, column) = (bench.columns[0], bench.columns[2]);
        bench.state.dispatch(Action::SetColumnRole {
            column: x,
            role: stokesforge_core::ColumnRole::X,
        });
        for _ in 0..2 {
            bench.state.begin_header_edit(column, HeaderField::Formula);
            bench.state.header_editing_mut().expect("editing").buffer =
                "max(B,101,103)".to_string();
            bench.state.commit_header_edit();
            assert!(orange_after(&mut bench, 3), "orange after the rewrite");
        }
        bench.state.dispatch(Action::Undo);
        assert!(!orange_after(&mut bench, 3), "undone: no orange");
        bench.state.dispatch(Action::Redo);
        assert!(!orange_after(&mut bench, 3), "redone: no orange");
    }

    /// #429: a number an f64 cannot hold, typed in a data cell (or in the entry
    /// row), tints the cell like a refused header entry; Enter keeps it open and
    /// sends nothing, so no row is created.
    #[test]
    fn a_refused_number_in_a_cell_tints_it_and_keeps_it_open() {
        let mut bench = Bench::new();
        bench.context.enable_accesskit();
        let column = bench.columns[0];
        let entry = bench.state.entry_row(bench.sheet);
        for row in [0, entry] {
            let rows = bench.state.row_count(bench.sheet);
            bench.seen.clear();
            bench.state.begin_edit(column, row);
            bench.state.editing_mut().expect("editing").buffer = "1e400".to_string();
            for _ in 0..4 {
                bench.image(Vec::new());
            }
            assert!(bench.state.cell_edit_refusal().is_some(), "refused text");
            let field = edited_field_bounds(&bench);
            let shapes = &bench.last_frame.as_ref().unwrap().shapes;
            let fill = theme::field_refused_fill();
            let tint = shapes.iter().find_map(|painted| match &painted.shape {
                egui::Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
                _ => None,
            });
            let tint = tint.expect("the tint of the cell");
            assert!(
                (tint.left() - field.left()).abs() < 0.5
                    && (tint.right() - field.right()).abs() < 0.5,
                "tint {tint:?}, cell {field:?}"
            );
            let framed = shapes.iter().any(|painted| match &painted.shape {
                egui::Shape::Rect(rect) => {
                    rect.stroke.color == theme::field_refused_color() && rect.stroke.width > 0.0
                }
                _ => false,
            });
            assert!(!framed, "no red frame in the grid");

            bench.press_key(egui::Key::Enter, egui::Modifiers::NONE);
            assert!(bench.state.editing().is_some(), "row {row}: still open");
            assert!(
                !bench.seen.iter().any(|action| matches!(
                    action,
                    Action::CommitCell { .. } | Action::CommitCellAndAdvance { .. }
                )),
                "row {row}: nothing committed"
            );
            assert_eq!(bench.state.row_count(bench.sheet), rows, "row {row}");
            bench.state.cancel_edit();
        }
    }

    /// #429: a valid number still commits with Enter.
    #[test]
    fn a_valid_number_in_a_cell_still_commits() {
        let mut bench = Bench::new();
        let column = bench.columns[0];
        bench.state.begin_edit(column, 0);
        bench.state.editing_mut().expect("editing").buffer = "1e300".to_string();
        for _ in 0..3 {
            bench.image(Vec::new());
        }
        bench.press_key(egui::Key::Enter, egui::Modifiers::NONE);
        assert!(bench.state.editing().is_none());
        assert!(bench
            .seen
            .iter()
            .any(|action| matches!(action, Action::CommitCellAndAdvance { .. })));
    }

    /// #471: in a detached window, with a dialog open in the main window, Enter
    /// on a typed value keeps the cell open with its text, sends nothing and
    /// notes the refusal for the root; once the dialog is closed, Enter writes
    /// it. Witness: removing the guard in `edit_cell_widget`.
    #[test]
    fn a_value_typed_in_a_detached_cell_stays_open_while_a_dialog_is_open() {
        use super::super::window_band::{publish_dialog, take_refusals};
        use stokesforge_app_state::state::open_dialog::OpenDialog;
        let mut bench = Bench::new();
        let window = egui::ViewportId::from_hash_of("detached-grid");
        bench.viewport = window;
        publish_dialog(&bench.context, Some(OpenDialog::GraphProperties));
        let column = bench.columns[0];
        bench.state.begin_edit(column, 0);
        bench.state.editing_mut().expect("editing").buffer = "42".to_string();
        for _ in 0..3 {
            bench.image(Vec::new());
        }
        bench.press_key(egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(
            bench.state.editing().map(|edit| edit.buffer.as_str()),
            Some("42"),
            "still open with its text"
        );
        assert!(!bench.seen.iter().any(|action| matches!(
            action,
            Action::CommitCell { .. } | Action::CommitCellAndAdvance { .. }
        )));
        assert_eq!(take_refusals(&bench.context), vec![window]);
        // The cursor did not move: the text is not selected, a keystroke appends.
        for _ in 0..3 {
            bench.image(Vec::new());
        }
        bench.image(vec![egui::Event::Text("7".into())]);
        assert_eq!(
            bench.state.editing().map(|edit| edit.buffer.as_str()),
            Some("427"),
            "typing after the refusal appends"
        );
        publish_dialog(&bench.context, None);
        bench.press_key(egui::Key::Enter, egui::Modifiers::NONE);
        assert!(bench.state.editing().is_none());
        assert!(bench
            .seen
            .iter()
            .any(|action| matches!(action, Action::CommitCellAndAdvance { .. })));
    }

    /// No line of the grid crosses `tint`: a translucent fill over a line would
    /// darken it.
    fn assert_no_grid_line_under(bench: &Bench, tint: egui::Rect) {
        let shapes = &bench.last_frame.as_ref().unwrap().shapes;
        for painted in shapes {
            let egui::Shape::LineSegment { points, stroke } = &painted.shape else {
                continue;
            };
            // Grid lines only, not the text cursor.
            let grid = bench
                .context
                .global_style()
                .visuals
                .widgets
                .noninteractive
                .bg_stroke;
            if stroke.color != grid.color {
                continue;
            }
            let band = egui::Rect::from_two_pos(points[0], points[1])
                .expand2(egui::vec2(0.0, stroke.width / 2.0));
            let band = if points[0].y == points[1].y {
                band
            } else {
                egui::Rect::from_two_pos(points[0], points[1])
                    .expand2(egui::vec2(stroke.width / 2.0, 0.0))
            };
            assert!(
                !band.intersects(tint),
                "the tint {tint:?} covers a grid line {points:?}"
            );
        }
    }

    /// #410: a formula whose column was deleted shows `#REF` as a tinted cell
    /// between the lines, without the red frame.
    #[test]
    fn a_formula_that_lost_a_column_tints_its_box_and_draws_no_frame() {
        let mut bench = Bench::new();
        bench.context.enable_accesskit();
        let column = bench.columns[2];
        bench.state.begin_header_edit(column, HeaderField::Formula);
        bench.state.header_editing_mut().expect("editing").buffer = "B*2".to_string();
        bench.state.commit_header_edit();
        bench.state.select_column(bench.sheet, bench.columns[1]);
        bench
            .state
            .dispatch(Action::DeleteSelectedCells { sheet: bench.sheet });
        for _ in 0..4 {
            bench.image(Vec::new());
        }
        assert!(bench.state.formula_issue(column).is_some(), "#REF expected");
        let shapes = &bench.last_frame.as_ref().unwrap().shapes;
        let fill = theme::field_refused_fill();
        let tint = shapes
            .iter()
            .find_map(|painted| match &painted.shape {
                egui::Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
                _ => None,
            })
            .expect("the tint of the box");
        let framed = shapes.iter().any(|painted| match &painted.shape {
            egui::Shape::Rect(rect) => {
                rect.stroke.color == theme::field_refused_color() && rect.stroke.width > 0.0
            }
            _ => false,
        });
        assert!(!framed, "no red frame");
        assert_no_grid_line_under(&bench, tint);
    }

    /// #392: the text typed in a header-row field is in the normal colour,
    /// not dimmed; the row label on the left keeps the gutter colour.
    #[test]
    fn header_row_field_text_is_normal_and_the_row_label_keeps_the_gutter_colour() {
        let mut bench = Bench::new();
        let column = bench.columns[0];
        bench.state.begin_header_edit(column, HeaderField::LongName);
        bench.state.header_editing_mut().expect("editing").buffer = "Wavelength".to_string();
        bench.state.commit_header_edit();
        for _ in 0..4 {
            bench.image(Vec::new());
        }
        let color_of = |text: &str| {
            bench
                .last_frame
                .as_ref()
                .unwrap()
                .shapes
                .iter()
                .find_map(|painted| match &painted.shape {
                    egui::Shape::Text(shape) if shape.galley.job.text == text => {
                        Some(shape.galley.job.sections[0].format.color)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{text:?} not painted"))
        };
        let weak = bench.context.global_style().visuals.weak_text_color();
        assert_ne!(color_of("Wavelength"), weak, "the field text is not dimmed");
        assert_eq!(
            color_of(&tr!("column-long-name")),
            theme::gutter_text_color()
        );
    }

    /// The icon is gone as soon as the edit ends: no leftover layer.
    #[test]
    fn the_help_icon_disappears_when_the_edit_ends() {
        let (mut bench, icon) = help_icon(HeaderField::Formula, true);
        let icon = icon.expect("the icon");
        bench.state.cancel_header_edit();
        for _ in 0..3 {
            bench.image(Vec::new());
        }
        let layer = bench.context.layer_id_at(icon);
        assert!(
            layer.is_none_or(|layer| layer.order != egui::Order::Foreground),
            "{layer:?}"
        );
    }
    // ---- #534: cost of a frame on a wide worksheet (bench, run by hand) ----

    /// Median, in milliseconds, of `frames` frames after two warm-up frames.
    fn median_frame_ms(bench: &mut Bench, frames: usize) -> f64 {
        let position = egui::pos2(400.0, 300.0);
        for _ in 0..2 {
            bench.image(vec![egui::Event::PointerMoved(position)]);
        }
        let mut times: Vec<f64> = (0..frames)
            .map(|index| {
                let moved = position + egui::vec2(index as f32 % 2.0, 0.0);
                let start = std::time::Instant::now();
                bench.image(vec![egui::Event::PointerMoved(moved)]);
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        times.sort_by(f64::total_cmp);
        times[times.len() / 2]
    }

    /// Widgets registered by the last pass of the bench's viewport.
    fn widgets_in_last_pass(bench: &Bench) -> usize {
        bench.context.viewport(|viewport| {
            viewport
                .prev_pass
                .widgets
                .layers()
                .map(|(_, rects)| rects.len())
                .sum()
        })
    }

    /// Selection variants of the #534 bench.
    #[derive(Clone, Copy, Debug)]
    enum WideSelection {
        Nothing,
        OneCell,
        CellRectangle,
        Columns,
        CtrlA,
        Rows,
    }

    fn apply_wide_selection(bench: &mut Bench, selection: WideSelection) {
        let (sheet, first, last) = (
            bench.sheet,
            bench.columns[0],
            *bench.columns.last().unwrap(),
        );
        match selection {
            WideSelection::Nothing => {}
            WideSelection::OneCell => bench.state.select_cell(sheet, first, 3),
            WideSelection::CellRectangle => {
                bench.state.select_cell(sheet, first, 3);
                bench.state.extend_selection(sheet, last, 20);
            }
            WideSelection::Columns => {
                bench.state.select_column(sheet, first);
                bench.state.extend_column_selection(sheet, last);
            }
            WideSelection::CtrlA => bench.state.select_all(sheet),
            WideSelection::Rows => {
                bench.state.select_row(sheet, 0);
                bench.state.extend_row_selection(sheet, 150);
            }
        }
        bench.image(Vec::new());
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

    /// #534: frame cost of the workbook grid by width and selection. Run with
    /// `cargo test --release -p stokesforge-app wide_sheet_frame_cost -- --ignored --nocapture`.
    #[test]
    #[ignore = "bench: #534 wide sheet frame cost"]
    fn wide_sheet_frame_cost() {
        use WideSelection::*;
        println!("variant | header rows | frame ms at 10 / 100 / 1000 columns | widgets at 1000");
        for (name, selection) in [
            ("none", Nothing),
            ("one cell", OneCell),
            ("cell rectangle", CellRectangle),
            ("columns 1..n", Columns),
            ("Ctrl+A", CtrlA),
            ("whole rows", Rows),
        ] {
            for all_header_rows in [true, false] {
                let mut line = Vec::new();
                let mut widgets = 0;
                for columns in [10, 100, 1000] {
                    let mut bench = wide_bench(columns, all_header_rows);
                    apply_wide_selection(&mut bench, selection);
                    line.push(format!("{:.2}", median_frame_ms(&mut bench, 10)));
                    widgets = widgets_in_last_pass(&bench);
                }
                println!(
                    "{name} | {} | {} | {widgets}",
                    if all_header_rows { "all" } else { "off" },
                    line.join(" / ")
                );
            }
        }
    }

    /// #534: egui-only twin: `TableBuilder` of 1000 columns by 30 rows, empty cells
    /// against one label per cell, with the widgets of the pass.
    #[test]
    #[ignore = "bench: #534 wide sheet frame cost"]
    fn wide_table_builder_alone_cost() {
        for columns in [10usize, 100, 1000] {
            for labels in [false, true] {
                let context = egui::Context::default();
                context.set_fonts(stokesforge_render_egui::font_definitions());
                let frame = || {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1920.0, 1080.0),
                        )),
                        ..Default::default()
                    };
                    let mut output = context.run_ui(input, |ui| {
                        egui::ScrollArea::horizontal().show(ui, |ui| {
                            TableBuilder::new(ui)
                                .columns(TableColumn::initial(80.0).at_least(40.0), columns)
                                .auto_shrink([false, false])
                                .header(20.0, |mut header| {
                                    for _ in 0..columns {
                                        header.col(|ui| {
                                            if labels {
                                                ui.label("A");
                                            }
                                        });
                                    }
                                })
                                .body(|body| {
                                    body.rows(20.0, 30, |mut row| {
                                        for _ in 0..columns {
                                            row.col(|ui| {
                                                if labels {
                                                    ui.label("1.5");
                                                }
                                            });
                                        }
                                    });
                                });
                        });
                    });
                    output.textures_delta.clear();
                };
                for _ in 0..3 {
                    frame();
                }
                let mut times: Vec<f64> = (0..10)
                    .map(|_| {
                        let start = std::time::Instant::now();
                        frame();
                        start.elapsed().as_secs_f64() * 1000.0
                    })
                    .collect();
                times.sort_by(f64::total_cmp);
                let widgets: usize = context.viewport(|viewport| {
                    viewport
                        .prev_pass
                        .widgets
                        .layers()
                        .map(|(_, rects)| rects.len())
                        .sum()
                });
                println!(
                    "table {columns} cols x 30 rows, {}: {:.2} ms, {widgets} widgets",
                    if labels {
                        "label per cell"
                    } else {
                        "empty cells"
                    },
                    times[5]
                );
            }
        }
    }

    /// #534: the state queries the grid makes per cell, 30 rows by 1000 columns.
    #[test]
    #[ignore = "bench: #534 wide sheet frame cost"]
    fn wide_sheet_state_queries_cost() {
        use WideSelection::*;
        let time = |label: &str, work: &mut dyn FnMut()| {
            work();
            let start = std::time::Instant::now();
            for _ in 0..5 {
                work();
            }
            println!(
                "  {label}: {:.3} ms",
                start.elapsed().as_secs_f64() * 1000.0 / 5.0
            );
        };
        for (name, selection) in [
            ("none", Nothing),
            ("one cell", OneCell),
            ("cell rectangle", CellRectangle),
            ("columns 1..n", Columns),
            ("Ctrl+A", CtrlA),
            ("whole rows", Rows),
        ] {
            let mut bench = wide_bench(1000, true);
            apply_wide_selection(&mut bench, selection);
            let (state, sheet, columns) = (&bench.state, bench.sheet, bench.columns.clone());
            println!("selection {name}, 30 rows x 1000 columns:");
            time("is_selected", &mut || {
                let mut hits = 0;
                for row in 0..30 {
                    for column in &columns {
                        hits += usize::from(state.is_selected(sheet, *column, row));
                    }
                }
                std::hint::black_box(hits);
            });
            if matches!(selection, Nothing) {
                time("cell_display", &mut || {
                    for row in 0..30 {
                        for column in &columns {
                            std::hint::black_box(state.cell_display(*column, row));
                        }
                    }
                });
                time("cell_is_numeric", &mut || {
                    for row in 0..30 {
                        for column in &columns {
                            std::hint::black_box(state.cell_is_numeric(*column, row));
                        }
                    }
                });
                time(
                    "column_staleness (1000 columns, once per header)",
                    &mut || {
                        for column in &columns {
                            std::hint::black_box(state.column_staleness(*column));
                        }
                    },
                );
                time("visible_columns", &mut || {
                    std::hint::black_box(state.visible_columns(sheet));
                });
                time("layout_key build", &mut || {
                    let ids: Vec<NodeId> = state
                        .visible_columns(sheet)
                        .iter()
                        .map(|(id, _, _)| *id)
                        .collect();
                    let widths: Vec<Option<u32>> = ids
                        .iter()
                        .map(|id| state.column_width(*id).map(f32::to_bits))
                        .collect();
                    std::hint::black_box((state.snapshot().epoch, ids.clone(), widths));
                });
            }
        }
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

    /// A frame at 1000 columns registers about as many widgets as at 20. Witness:
    /// put every column back in the table.
    #[test]
    fn a_wide_sheet_registers_the_widgets_of_its_visible_columns() {
        let few = widgets_in_last_pass(&wide_bench(20, false));
        let many = widgets_in_last_pass(&wide_bench(1000, false));
        assert!(many > 0 && few > 0);
        assert!(
            many <= 2 * few,
            "{many} widgets at 1000 columns, {few} at 20"
        );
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
                letter_rect(&bench, **index)
                    .is_some_and(|rect| rect.right() <= viewport_right(&bench))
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

    /// ↓ below the last visible row scrolls the table vertically. Witness: same.
    #[test]
    fn the_down_arrow_scrolls_to_the_next_row() {
        let mut bench = Bench::with_shape(3, 200, |c, r| f64::from(c * 1000 + r));
        let painted_rows = |bench: &Bench| -> Vec<u32> {
            let texts = bench.texts();
            (1..=200u32)
                .filter(|r| texts.contains(&format!("{}", 1000 + r)))
                .collect()
        };
        let last_row = *painted_rows(&bench).last().unwrap();
        let lowest_y = bench.center_of(&format!("{}", 1000 + last_row)).unwrap().y;
        let fully_visible = last_row - 1;
        bench.click_on(&format!("{}", 1000 + fully_visible));
        for _ in 0..4 {
            bench.press_key(egui::Key::ArrowDown, egui::Modifiers::NONE);
        }
        for _ in 0..3 {
            bench.image(Vec::new());
        }
        let target = fully_visible + 4;
        assert_eq!(
            bench.cursor(),
            Some(GridCursor::Data(bench.columns[0], target as usize - 1))
        );
        let at = bench
            .center_of(&format!("{}", 1000 + target))
            .expect("the active row is painted");
        assert!(
            at.y <= lowest_y + 0.5,
            "no lower than the lowest row that was painted: {at:?} for {lowest_y}"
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

    // ---- #534: an entry keeps working when its cell is scrolled out of view ----

    /// Scrolls the grid vertically by `delta` points (positive: towards the last
    /// row) with the wheel, then lets the smooth scrolling finish.
    fn scroll_down_by(bench: &mut Bench, delta: f32) {
        bench.image(vec![egui::Event::PointerMoved(egui::pos2(400.0, 300.0))]);
        bench.image(vec![egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -delta),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        }]);
        for _ in 0..60 {
            bench.image(Vec::new());
        }
    }

    /// Opens the editor of the first cell of the first column (double click) and
    /// scrolls it out of the painted window: far to the right, or far down.
    fn edit_first_cell_then_scroll_away(bench: &mut Bench, down: bool, text: &str) {
        bench.click_on(text);
        bench.click_on(text);
        let edit = bench.state.editing().expect("the cell opens its editor");
        assert_eq!((edit.column, edit.row), (bench.columns[0], 0));
        if down {
            scroll_down_by(bench, 1.0e5);
        } else {
            scroll_right_by(bench, 1.0e7);
        }
        assert!(
            bench.center_of(text).is_none(),
            "the edited cell is out of the painted window"
        );
        assert!(bench.state.editing().is_some(), "the entry is still open");
    }

    fn type_text(bench: &mut Bench, text: &str) {
        bench.image(vec![egui::Event::Text(text.to_string())]);
        bench.image(Vec::new());
    }

    /// Typed characters and Backspace reach the buffer of a cell scrolled out of
    /// view, horizontally and vertically, and typing alone does not scroll the grid.
    /// Witness: drop the call to `paint_unpainted_edit` (the buffer stays "101"; a
    /// scroll_to_rect of the clipped editor would show as a moved window).
    #[test]
    fn typing_in_a_cell_scrolled_out_of_view_reaches_its_buffer_without_scrolling() {
        for down in [false, true] {
            let mut bench = if down {
                Bench::with_shape(3, 200, |c, r| f64::from(c * 1000 + r))
            } else {
                wide_bench(1000, false)
            };
            let text = if down { "1001" } else { "101" };
            edit_first_cell_then_scroll_away(&mut bench, down, text);
            let before = bench.texts();
            type_text(&mut bench, "abc");
            type_text(&mut bench, "d");
            bench.press_key(egui::Key::Backspace, egui::Modifiers::NONE);
            let edit = bench.state.editing().expect("still open");
            assert_eq!(edit.buffer, "abc", "down: {down}");
            assert_eq!(
                bench.texts(),
                before,
                "typing does not move the grid (down: {down})"
            );
        }
    }

    /// Enter in a cell scrolled out of view writes what was typed, goes down one
    /// row and the grid scrolls back to the new cursor cell, on both axes.
    /// Witness: drop the call to `paint_unpainted_edit` (nothing is written), or
    /// the call to `follow_cursor`.
    #[test]
    fn enter_in_a_cell_scrolled_out_of_view_writes_it_and_scrolls_to_the_cursor() {
        for down in [false, true] {
            let mut bench = if down {
                Bench::with_shape(3, 200, |c, r| f64::from(c * 1000 + r))
            } else {
                wide_bench(1000, false)
            };
            let text = if down { "1001" } else { "101" };
            edit_first_cell_then_scroll_away(&mut bench, down, text);
            type_text(&mut bench, "abc");
            enter(&mut bench);
            assert_commit_pushed(&bench, 0, "abc");
            assert!(bench.state.editing().is_none(), "Enter closes the entry");
            let commit = bench
                .seen
                .iter()
                .find(|action| matches!(action, Action::CommitCellAndAdvance { .. }))
                .cloned()
                .unwrap();
            bench.state.dispatch(commit);
            for _ in 0..6 {
                bench.image(Vec::new());
            }
            assert_eq!(
                bench.cursor(),
                Some(GridCursor::Data(bench.columns[0], 1)),
                "down: {down}"
            );
            let next = if down { "1002" } else { "102" };
            let at = bench
                .center_of(next)
                .unwrap_or_else(|| panic!("the new cursor cell is painted (down: {down})"));
            assert!(
                at.x > 0.0 && at.y > 0.0 && at.x < bench.size.x && at.y < bench.size.y,
                "{at:?}"
            );
        }
    }

    /// Tab in a cell scrolled out of view writes it, moves to the next column and
    /// the grid scrolls to it. Witness: same.
    #[test]
    fn tab_in_a_cell_scrolled_out_of_view_moves_to_the_next_column_and_scrolls() {
        let mut bench = wide_bench(1000, false);
        edit_first_cell_then_scroll_away(&mut bench, false, "101");
        type_text(&mut bench, "abc");
        bench.tab();
        assert!(bench.state.editing().is_none(), "Tab closes the entry");
        assert!(
            bench.seen.iter().any(|action| matches!(action,
                Action::CommitCell { column, row: 0, text }
                if *column == bench.columns[0] && text == "abc")),
            "seen: {:?}",
            bench.seen
        );
        for _ in 0..6 {
            bench.image(Vec::new());
        }
        assert_eq!(bench.cursor(), Some(GridCursor::Data(bench.columns[1], 0)));
        assert!(
            bench.center_of(&cell_text_of(1)).is_some(),
            "the next column is painted again"
        );
    }

    /// Escape in a cell scrolled out of view cancels the entry, writes nothing and
    /// leaves the grid where it is. Witness: drop the call to
    /// `paint_unpainted_edit` (the entry stays open).
    #[test]
    fn escape_in_a_cell_scrolled_out_of_view_cancels_without_scrolling() {
        let mut bench = wide_bench(1000, false);
        edit_first_cell_then_scroll_away(&mut bench, false, "101");
        type_text(&mut bench, "abc");
        let before = bench.texts();
        bench.press_key(egui::Key::Escape, egui::Modifiers::NONE);
        for _ in 0..4 {
            bench.image(Vec::new());
        }
        assert!(bench.state.editing().is_none(), "Escape closes the entry");
        assert!(
            !bench.seen.iter().any(|action| matches!(
                action,
                Action::CommitCell { .. } | Action::CommitCellAndAdvance { .. }
            )),
            "nothing is written: {:?}",
            bench.seen
        );
        assert_eq!(bench.texts(), before, "the grid did not move");
    }

    /// The entry comes back where it was when its cell scrolls back into view:
    /// same text, same focus (the identifier does not depend on the position in
    /// the table). Witness: identifier taken from `ui.id()`.
    #[test]
    fn a_cell_scrolled_out_and_back_keeps_its_text_and_its_focus() {
        let mut bench = wide_bench(1000, false);
        edit_first_cell_then_scroll_away(&mut bench, false, "101");
        type_text(&mut bench, "abc");
        scroll_right_by(&mut bench, -1.0e7);
        assert!(bench.state.editing().is_some());
        type_text(&mut bench, "d");
        assert_eq!(bench.state.editing().unwrap().buffer, "abcd");
    }

    /// A header field (Long Name) scrolled out of view behaves like a cell: typing
    /// reaches it, Tab writes it, moves to the next column and the grid follows.
    /// Witness: drop the call to `paint_unpainted_edit`.
    #[test]
    fn a_header_field_scrolled_out_of_view_is_typed_in_and_tab_scrolls() {
        let mut bench = wide_bench(1000, false);
        let (sheet, first) = (bench.sheet, bench.columns[0]);
        bench
            .state
            .select_header_field(sheet, first, HeaderField::LongName);
        bench.state.begin_header_edit(first, HeaderField::LongName);
        for _ in 0..3 {
            bench.image(Vec::new());
        }
        scroll_right_by(&mut bench, 1.0e7);
        assert!(!painted_letters(&bench).contains(&0));
        let before = bench.texts();
        type_text(&mut bench, "Zed");
        assert_eq!(bench.state.header_editing().unwrap().buffer, "Zed");
        assert_eq!(bench.texts(), before, "typing does not move the grid");
        bench.tab();
        assert!(
            bench.state.header_editing().is_none(),
            "Tab closes the field"
        );
        for _ in 0..6 {
            bench.image(Vec::new());
        }
        assert_eq!(
            bench.cursor(),
            Some(GridCursor::Header(bench.columns[1], HeaderField::LongName))
        );
        assert!(
            painted_letters(&bench).contains(&1),
            "the grid scrolled back to the next column"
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
            Some(GridCursor::Data(column, _) | GridCursor::Header(column, _)) => {
                rank_of(bench, column)
            }
            other => panic!("no cursor: {other:?}"),
        }
    }

    fn cursor_row(bench: &Bench) -> usize {
        match bench.cursor() {
            Some(GridCursor::Data(_, row)) => row,
            other => panic!("no cell cursor: {other:?}"),
        }
    }

    /// The debug text of the viewport commands the last frame asked for.
    fn commands(bench: &Bench) -> Vec<String> {
        bench
            .last_frame
            .as_ref()
            .and_then(|frame| frame.viewport_output.get(&bench.viewport))
            .map(|output| output.commands.iter().map(|c| format!("{c:?}")).collect())
            .unwrap_or_default()
    }

    fn repaint_requested(bench: &Bench) -> bool {
        bench
            .last_frame
            .as_ref()
            .and_then(|frame| frame.viewport_output.get(&bench.viewport))
            .is_some_and(|output| output.repaint_delay.is_zero())
    }

    /// Cell press, then the pointer past the right edge, hands off: the grid keeps
    /// scrolling and the selection keeps growing. Witness: the call to
    /// `grid_autoscroll` removed.
    #[test]
    fn a_cell_drag_past_the_right_edge_scrolls_the_grid_with_the_hand_still() {
        let mut bench = timed_wide_bench();
        let last_visible = *painted_letters(&bench).last().unwrap();
        let from = bench.center_of(&cell_text_of(0)).unwrap();
        let to = egui::pos2(viewport_right(&bench) + 40.0, from.y);
        press_and_drag(&mut bench, from, to);
        hold(&mut bench, 10);
        assert!(first_painted(&bench) > 0, "the grid scrolled");
        assert!(
            cursor_rank(&bench) > last_visible,
            "the selection went past the last column that was visible"
        );
    }

    /// A bigger push scrolls faster. Witness: a constant speed makes both equal.
    #[test]
    fn a_bigger_push_scrolls_further() {
        let scrolled = |push: f32| {
            let mut bench = timed_wide_bench();
            let from = bench.center_of(&cell_text_of(0)).unwrap();
            let to = egui::pos2(viewport_right(&bench) + push, from.y);
            press_and_drag(&mut bench, from, to);
            hold(&mut bench, 10);
            first_painted(&bench)
        };
        let (slow, fast) = (scrolled(20.0), scrolled(120.0));
        assert!(slow > 0 && fast > slow, "slow {slow}, fast {fast}");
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
            hold(&mut bench, (20.0 / step) as usize);
            let mut trace = Vec::new();
            for _ in 0..30 {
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
        }
    }

    /// Held past the edge the grid asks for repaints while it can move, and stops
    /// asking at the end of the sheet. Witness: `request_repaint` removed (the
    /// first), `has_room` ignored (the second).
    #[test]
    fn the_autoscroll_repaints_only_while_an_offset_can_move() {
        let mut bench = timed_wide_bench();
        let from = bench.center_of(&cell_text_of(0)).unwrap();
        let to = egui::pos2(viewport_right(&bench) + 40.0, from.y);
        press_and_drag(&mut bench, from, to);
        hold(&mut bench, 3);
        assert!(repaint_requested(&bench), "scrolling: repaint asked");
        // Left of the first column nothing can move.
        let mut bench = timed_wide_bench();
        let from = bench.center_of(&cell_text_of(2)).unwrap();
        let to = egui::pos2(-40.0, from.y);
        press_and_drag(&mut bench, from, to);
        hold(&mut bench, 3);
        assert_eq!(first_painted(&bench), 0);
        assert!(!repaint_requested(&bench), "nothing to scroll: no repaint");
    }

    /// Past the bottom: the rectangle grows with the scroll, a far cell is part of
    /// it. Witness: the vertical axis dropped.
    #[test]
    fn a_cell_drag_past_the_bottom_grows_the_rectangle() {
        let mut bench = timed_wide_bench();
        let from = bench.center_of(&cell_text_of(0)).unwrap();
        let to = egui::pos2(from.x, bench.size.y + 40.0);
        press_and_drag(&mut bench, from, to);
        hold(&mut bench, 10);
        assert!(bench.center_of(&cell_text_of(0)).is_none(), "scrolled down");
        let row = cursor_row(&bench);
        assert!(row > 40, "row {row}");
        assert!(bench
            .state
            .is_selected(bench.sheet, bench.columns[0], row - 3));
        assert!(bench.state.is_selected(bench.sheet, bench.columns[0], 0));
    }

    /// Left and up scroll too. Witness: only the far edges handled.
    #[test]
    fn all_four_edges_scroll() {
        let mut bench = timed_wide_bench();
        scroll_right_by(&mut bench, 3000.0);
        let first = first_painted(&bench);
        assert!(first > 10);
        let y = bench.center_of(&cell_text_of(first + 3)).unwrap();
        let to = egui::pos2(-40.0, y.y);
        press_and_drag(&mut bench, y, to);
        hold(&mut bench, 5);
        assert!(first_painted(&bench) < first, "scrolled left");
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

    /// From a row number: vertical only, whole rows; past the last row nothing is
    /// added and no action is pushed. Witness: every zone treated as cells.
    #[test]
    fn a_row_number_drag_scrolls_vertically_only_and_stops_at_the_last_row() {
        let mut bench = timed_wide_bench();
        let from = bench.center_of("1").unwrap();
        let to = egui::pos2(viewport_right(&bench) + 40.0, from.y);
        press_and_drag(&mut bench, from, to);
        hold(&mut bench, 10);
        assert_eq!(first_painted(&bench), 0, "no horizontal scroll");
        release_at(&mut bench, from);

        let mut bench = timed_wide_bench();
        let from = bench.center_of("1").unwrap();
        let to = egui::pos2(from.x, bench.size.y + 40.0);
        press_and_drag(&mut bench, from, to);
        hold(&mut bench, 10);
        assert!(bench.center_of(&cell_text_of(0)).is_none(), "scrolled down");
        assert!(bench.state.selection(bench.sheet).unwrap().is_full_rows());
        assert!(bench.state.is_row_selected(bench.sheet, 40));
        let seen = bench.seen.len();
        bench.image(vec![egui::Event::PointerMoved(egui::pos2(
            from.x,
            bench.size.y + 400.0,
        ))]);
        hold(&mut bench, 15);
        assert!(
            bench.state.is_row_selected(bench.sheet, 199),
            "to the last row"
        );
        assert!(!bench.state.is_row_selected(bench.sheet, 200));
        assert_eq!(bench.seen.len(), seen, "no action");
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

    /// A click and the other drags never scroll: a text drag in an editor, a drag
    /// of columns onto a graph, and any pointer move after the release. Witness:
    /// the marker never cleared / `grid_drag_in_progress` ignored.
    #[test]
    fn the_other_gestures_and_the_release_do_not_scroll() {
        // Editor text drag.
        let mut bench = timed_wide_bench();
        let from = bench.center_of(&cell_text_of(0)).unwrap();
        bench.state.begin_edit(bench.columns[0], 0);
        hold(&mut bench, 2);
        let to = egui::pos2(viewport_right(&bench) + 40.0, from.y);
        press_and_drag(&mut bench, from, to);
        hold(&mut bench, 10);
        assert_eq!(
            first_painted(&bench),
            0,
            "an editor text drag never scrolls"
        );

        // A drag of columns onto a graph.
        let mut bench = timed_wide_bench();
        let from = bench.center_of(&cell_text_of(0)).unwrap();
        let to = egui::pos2(from.x + 30.0, from.y);
        press_and_drag(&mut bench, from, to);
        egui::DragAndDrop::set_payload(
            &bench.context,
            ColumnDragPayload {
                sheet: bench.sheet,
                columns: vec![bench.columns[0]],
            },
        );
        bench.image(vec![egui::Event::PointerMoved(egui::pos2(
            viewport_right(&bench) + 40.0,
            from.y,
        ))]);
        hold(&mut bench, 10);
        assert_eq!(
            first_painted(&bench),
            0,
            "a drag onto a graph never scrolls"
        );

        // After the release.
        let mut bench = timed_wide_bench();
        let from = bench.center_of(&cell_text_of(0)).unwrap();
        let out = egui::pos2(viewport_right(&bench) + 40.0, from.y);
        let to = out;
        press_and_drag(&mut bench, from, to);
        hold(&mut bench, 3);
        release_at(&mut bench, out);
        let rank = first_painted(&bench);
        hold(&mut bench, 10);
        bench.image(vec![egui::Event::PointerMoved(out + egui::vec2(5.0, 0.0))]);
        hold(&mut bench, 5);
        assert_eq!(first_painted(&bench), rank, "no scroll after the release");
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

    /// A detached window scrolls the same way. Witness: the marker keyed on ROOT.
    #[test]
    fn a_detached_viewport_autoscrolls_too() {
        let mut bench = timed_wide_bench();
        bench.viewport = egui::ViewportId::from_hash_of("detached");
        hold(&mut bench, 4);
        let from = bench.center_of(&cell_text_of(0)).unwrap();
        let to = egui::pos2(viewport_right(&bench) + 40.0, from.y);
        press_and_drag(&mut bench, from, to);
        hold(&mut bench, 10);
        assert!(first_painted(&bench) > 0);
    }

    /// The pointer goes far past the right edge, even past the window: the grid
    /// keeps scrolling. Witness: the pointer clamped to the window.
    #[test]
    fn a_pointer_outside_the_window_still_scrolls() {
        let mut bench = timed_wide_bench();
        let from = bench.center_of(&cell_text_of(0)).unwrap();
        let to = egui::pos2(bench.size.x + 300.0, from.y);
        press_and_drag(&mut bench, from, to);
        hold(&mut bench, 10);
        assert!(first_painted(&bench) > 0);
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

    /// The grid never grabs the cursor nor changes its icon, past the edge or
    /// not. Witness: a stray grab or cursor-position command, or an icon
    /// set by the autoscroll.
    #[test]
    fn the_grid_never_holds_or_changes_the_cursor() {
        // Built apart: the cursor-lock guard bans the command names in sources.
        const GRAB: &str = concat!("Cursor", "Grab");
        const POSITION: &str = concat!("Cursor", "Position");
        let mut bench = timed_wide_bench();
        let from = bench.center_of(&cell_text_of(0)).unwrap();
        let mut seen = Vec::new();
        bench.image(vec![egui::Event::PointerMoved(from)]);
        bench.image(vec![press_event(from)]);
        for step in 1..=12 {
            bench.image(vec![
                egui::Event::PointerMoved(from + egui::vec2(160.0 * step as f32, 0.0)),
                egui::Event::MouseMoved(egui::vec2(160.0, 0.0)),
            ]);
            seen.extend(commands(&bench));
        }
        for _ in 0..5 {
            bench.image(Vec::new());
            seen.extend(commands(&bench));
        }
        assert!(first_painted(&bench) > 0, "scrolled all the same");
        assert!(
            seen.iter()
                .all(|c| !c.contains(GRAB) && !c.contains(POSITION) && !c.contains("Icon")),
            "{seen:?}"
        );
        let icon = bench
            .last_frame
            .as_ref()
            .unwrap()
            .platform_output
            .cursor_icon;
        assert_eq!(icon, egui::CursorIcon::Default, "the system cursor stays");
        release_at(&mut bench, from);
        assert!(commands(&bench).iter().all(|c| !c.contains("Cursor")));
    }

    // --- The pick mode (#630) -----------------------------------------------

    /// A bench in the pick mode: the analysis (a correction) of the first column
    /// is open and hidden, the second and third columns are acceptable references.
    fn picking_bench() -> Bench {
        let mut bench = Bench::new();
        bench.state.dispatch(Action::OpenAnalysis {
            preset: stokesforge_app_state::analysis::Preset::Correct,
            sheet: bench.sheet,
            columns: vec![bench.columns[0]],
        });
        bench.state.dispatch(Action::StartAuxPick);
        assert!(bench.state.picking());
        bench.image(Vec::new());
        bench.image(Vec::new());
        bench
    }

    fn letter_of(bench: &Bench, letter: &str) -> String {
        bench
            .texts()
            .into_iter()
            .find(|text| text.starts_with(&format!("{letter}(")))
            .unwrap_or_else(|| panic!("no letter {letter} in {:?}", bench.texts()))
    }

    fn double_click_at(bench: &mut Bench, position: egui::Pos2) {
        bench.image(vec![egui::Event::PointerMoved(position)]);
        for _ in 0..2 {
            for pressed in [true, false] {
                bench.image(vec![egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
        }
        bench.image(Vec::new());
    }

    /// A click in a column letter or in a cell selects the column for the pick,
    /// and only that: no grid selection, no entry (#630).
    #[test]
    fn while_picking_a_click_selects_the_column_and_nothing_else() {
        let mut bench = picking_bench();
        let second = bench.columns[1];
        let letter = letter_of(&bench, "B");
        bench.click_on(&letter);
        assert!(
            bench.seen.contains(&Action::SelectPickColumn(second)),
            "letter: {:?}",
            bench.seen
        );
        bench.seen.clear();
        // A cell of another column (a second click on the same one right away
        // would be a double click, which picks).
        let third = bench.columns[2];
        bench.click_on("302");
        assert!(
            bench.seen.contains(&Action::SelectPickColumn(third)),
            "cell: {:?}",
            bench.seen
        );
        assert!(
            bench.state.selection(bench.sheet).is_none(),
            "the grid selected nothing"
        );
        assert!(bench.state.editing().is_none());
        assert!(
            bench
                .seen
                .iter()
                .all(|a| matches!(a, Action::SelectPickColumn(_))),
            "{:?}",
            bench.seen
        );
    }

    /// Picking the references of a linear combination (#644): a plain click
    /// selects, a Ctrl+click toggles the column into the selection and goes on,
    /// adding nothing to the form before the confirm; the analysed column is
    /// refused for both. Witness: the Ctrl+click read as a plain click pushes
    /// `SelectPickColumn` and leaves one column painted.
    #[test]
    fn while_picking_references_a_ctrl_click_toggles_the_column_into_the_selection() {
        let mut bench = Bench::new();
        bench.state.dispatch(Action::OpenAnalysis {
            preset: stokesforge_app_state::analysis::Preset::Combination,
            sheet: bench.sheet,
            columns: vec![bench.columns[0]],
        });
        bench.state.dispatch(Action::StartReferencePick(0));
        assert!(bench.state.picking_references());
        bench.image(Vec::new());
        bench.image(Vec::new());
        let (analysed, b_col, c_col) = (bench.columns[0], bench.columns[1], bench.columns[2]);
        let pick_fill = theme::pick_mode_color().linear_multiply(0.35);
        let pick_letter = theme::pick_mode_color().gamma_multiply(0.42);
        let count_of = |bench: &Bench, color: egui::Color32| {
            bench
                .last_frame
                .as_ref()
                .unwrap()
                .shapes
                .iter()
                .filter(|painted| {
                    matches!(&painted.shape, egui::Shape::Rect(rect) if rect.fill == color)
                })
                .count()
        };
        let letter = letter_of(&bench, "B");
        bench.click_with(&letter, egui::Modifiers::COMMAND);
        assert!(
            bench.seen.contains(&Action::TogglePickColumn(b_col)),
            "{:?}",
            bench.seen
        );
        apply_seen(&mut bench);
        let one_column = count_of(&bench, pick_fill);
        assert!(one_column > 0);
        let letter = letter_of(&bench, "C");
        bench.click_with(&letter, egui::Modifiers::COMMAND);
        assert!(
            bench.seen.contains(&Action::TogglePickColumn(c_col)),
            "{:?}",
            bench.seen
        );
        apply_seen(&mut bench);
        assert_eq!(picked_columns(&bench), vec![b_col, c_col]);
        assert_eq!(count_of(&bench, pick_fill), 2 * one_column, "both painted");
        assert_eq!(count_of(&bench, pick_letter), 2);
        assert!(bench.state.picking(), "the mode goes on");
        let form = bench.state.analysis_form().unwrap();
        assert_eq!(form.references.len(), 1);
        assert!(form.references[0].is_none(), "nothing added before confirm");
        bench.seen.clear();
        // The analysed column is refused, with or without Ctrl.
        let analysed_letter = letter_of(&bench, "A");
        bench.click_with(&analysed_letter, egui::Modifiers::COMMAND);
        bench.click_on(&analysed_letter);
        assert!(
            bench.seen.iter().all(|a| !matches!(
                a,
                Action::TogglePickColumn(c) | Action::SelectPickColumn(c) if *c == analysed
            )),
            "{:?}",
            bench.seen
        );
    }

    /// A bench picking the references of a linear combination of the first
    /// column: the second and third columns are acceptable, in that order.
    fn picking_references_bench() -> Bench {
        let mut bench = Bench::new();
        bench.state.dispatch(Action::OpenAnalysis {
            preset: stokesforge_app_state::analysis::Preset::Combination,
            sheet: bench.sheet,
            columns: vec![bench.columns[0]],
        });
        bench.state.dispatch(Action::StartReferencePick(0));
        assert!(bench.state.picking_references());
        bench.image(Vec::new());
        bench.image(Vec::new());
        bench
    }

    /// Hands the actions the bench saw to the state, as the application does.
    fn apply_seen(bench: &mut Bench) {
        for action in std::mem::take(&mut bench.seen) {
            bench.state.dispatch(action);
        }
        bench.image(Vec::new());
    }

    fn picked_columns(bench: &Bench) -> Vec<NodeId> {
        bench.state.pick_mode().unwrap().columns().to_vec()
    }

    /// Case 1 (#644 trial 644-2). Shift+click on a letter, after a plain click on
    /// another column, selects the range between them, painted in the pick
    /// colour like the single column; the analysed column outside is not.
    /// Witness: a Shift+click read as a plain click pushes `SelectPickColumn`
    /// and keeps one column; the anchor is the state's (`ExtendPickRange`
    /// carries the clicked column only).
    #[test]
    fn while_picking_references_a_shift_click_on_a_letter_selects_the_range() {
        let mut bench = picking_references_bench();
        let (second, third) = (bench.columns[1], bench.columns[2]);
        let letter = letter_of(&bench, "B");
        bench.click_on(&letter);
        apply_seen(&mut bench);
        let pick_fill = theme::pick_mode_color().linear_multiply(0.35);
        let pick_letter = theme::pick_mode_color().gamma_multiply(0.42);
        let count_of = |bench: &Bench, color: egui::Color32| {
            bench
                .last_frame
                .as_ref()
                .unwrap()
                .shapes
                .iter()
                .filter(|painted| {
                    matches!(&painted.shape, egui::Shape::Rect(rect) if rect.fill == color)
                })
                .count()
        };
        let one_column = count_of(&bench, pick_fill);
        assert!(one_column > 0);
        let letter = letter_of(&bench, "C");
        bench.click_with(&letter, egui::Modifiers::SHIFT);
        assert!(
            bench.seen.contains(&Action::ExtendPickRange(third)),
            "{:?}",
            bench.seen
        );
        apply_seen(&mut bench);
        assert_eq!(picked_columns(&bench), vec![second, third]);
        assert_eq!(count_of(&bench, pick_fill), 2 * one_column);
        assert_eq!(count_of(&bench, pick_letter), 2, "two letters, not three");
    }

    /// Case 2. A drag across the letters selects the range dragged over, from
    /// the column where the press began. Witness: a drag left to the overlay's
    /// plain click handling pushes no `SelectPickRange`.
    #[test]
    fn while_picking_references_a_drag_across_the_letters_selects_the_range() {
        let mut bench = picking_references_bench();
        let (second, third) = (bench.columns[1], bench.columns[2]);
        let from = bench.center_of(&letter_of(&bench, "B")).unwrap();
        let to = bench.center_of(&letter_of(&bench, "C")).unwrap();
        bench.image(vec![egui::Event::PointerMoved(from)]);
        bench.image(vec![egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }]);
        for step in 1..=6 {
            let t = step as f32 / 6.0;
            bench.image(vec![egui::Event::PointerMoved(from + (to - from) * t)]);
        }
        bench.image(vec![egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert!(
            bench.seen.contains(&Action::SelectPickRange {
                from: second,
                to: third
            }),
            "{:?}",
            bench.seen
        );
        apply_seen(&mut bench);
        assert_eq!(picked_columns(&bench), vec![second, third]);
    }

    /// Case 3. A double click with a range selected keeps its single-column
    /// meaning: that column at once, never the range. Witness: a double click
    /// confirming the selection fills two rows.
    #[test]
    fn while_picking_references_a_double_click_with_a_range_picks_one_column() {
        let mut bench = picking_references_bench();
        let (second, third) = (bench.columns[1], bench.columns[2]);
        bench.state.dispatch(Action::SelectPickColumn(second));
        bench.state.dispatch(Action::SelectPickRange {
            from: second,
            to: third,
        });
        bench.image(Vec::new());
        assert_eq!(picked_columns(&bench).len(), 2);
        let at = bench.center_of(&letter_of(&bench, "B")).unwrap();
        double_click_at(&mut bench, at);
        assert!(
            bench.seen.contains(&Action::PickColumnNow(second)),
            "{:?}",
            bench.seen
        );
        apply_seen(&mut bench);
        assert!(!bench.state.picking());
        let form = bench.state.analysis_form().unwrap();
        assert_eq!(form.references.len(), 1, "one row, not the range");
        assert_eq!(form.references[0].as_ref().map(|r| r.y), Some(second));
    }

    /// A double click on the letter picks at once, and so does one on a cell of
    /// the column (trial 630-7: the whole column, not only its letter). Witness:
    /// the double click limited to the letter row fails the cell assertion.
    #[test]
    fn while_picking_a_double_click_anywhere_in_the_column_picks_at_once() {
        let mut bench = picking_bench();
        let second = bench.columns[1];
        let letter = letter_of(&bench, "B");
        let at = bench.center_of(&letter).unwrap();
        double_click_at(&mut bench, at);
        assert!(
            bench.seen.contains(&Action::PickColumnNow(second)),
            "{:?}",
            bench.seen
        );
        bench.seen.clear();
        let cell = bench.center_of("202").unwrap();
        double_click_at(&mut bench, cell);
        assert!(
            bench.seen.contains(&Action::PickColumnNow(second)),
            "{:?}",
            bench.seen
        );
    }

    /// A double click on a letter picks at once even when it follows two other
    /// clicks closely (trial of #630: opening the workbook by a double click in
    /// the Project Manager, then straight to the letter), or a first click that
    /// selected the same column: egui reads such a second click as the *third*
    /// of a series, not as a double click. The frames are 50 ms apart, as under a
    /// busy machine. Witness: `Response::double_clicked` alone fails the first
    /// two sequences; a slow second click (0.6 s later) selects only.
    #[test]
    fn while_picking_a_double_click_on_the_letter_picks_after_other_clicks() {
        let button = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let click = |bench: &mut Bench, pos: egui::Pos2| {
            bench.image(vec![button(pos, true)]);
            bench.image(vec![button(pos, false)]);
        };
        // (clicks made before the double click: far away twice, on the letter
        // once, none; frames without event between the two clicks of the pair)
        for (before_far, before_letter, gap, picks) in [
            (2, 0, 0, true),
            (0, 1, 0, true),
            (2, 1, 0, true),
            (0, 0, 0, true),
            (0, 0, 12, false),
        ] {
            let mut bench = picking_bench();
            bench.step = Some(0.05);
            let second = bench.columns[1];
            let at = bench.center_of(&letter_of(&bench, "B")).unwrap();
            let far = egui::pos2(5.0, 300.0);
            bench.image(vec![egui::Event::PointerMoved(far)]);
            for _ in 0..before_far {
                click(&mut bench, far);
            }
            bench.image(vec![egui::Event::PointerMoved(at)]);
            bench.image(Vec::new());
            for _ in 0..before_letter {
                click(&mut bench, at);
            }
            click(&mut bench, at);
            for _ in 0..gap {
                bench.image(Vec::new());
            }
            click(&mut bench, at);
            bench.image(Vec::new());
            assert_eq!(
                bench.seen.contains(&Action::PickColumnNow(second)),
                picks,
                "far {before_far}, letter {before_letter}, gap {gap}: {:?}",
                bench.seen
            );
        }
    }

    /// A refused column (here the analysed one) does nothing on click and says
    /// why on hover; witness: outside the pick mode a click on a letter pushes
    /// no pick action and selects the column as usual.
    #[test]
    fn while_picking_a_refused_column_does_nothing() {
        let mut bench = picking_bench();
        let letter = letter_of(&bench, "A");
        bench.click_on(&letter);
        assert!(bench.seen.is_empty(), "{:?}", bench.seen);
        // Witness.
        let mut normal = Bench::new();
        let letter = letter_of(&normal, "B");
        normal.click_on(&letter);
        assert!(normal
            .seen
            .iter()
            .all(|a| !matches!(a, Action::SelectPickColumn(_))));
        assert!(normal.state.selection(normal.sheet).is_some());
    }

    /// The column selected by the pick is painted the way a column selected by a
    /// click on its letter is (the same cells and letter row, by the same fills),
    /// in the pick mode's colour instead of the accent (#630, trial 630-5),
    /// whatever the pointer hovers. Witness: the cells painted in the accent
    /// (`selection_fill` ignoring the mode) break the colour assertions; an
    /// overlay of its own breaks the count.
    #[test]
    fn while_picking_the_selected_column_is_painted_like_a_selection_in_the_pick_colour() {
        let fills = |bench: &Bench| -> Vec<(egui::Rect, egui::Color32)> {
            bench
                .last_frame
                .as_ref()
                .unwrap()
                .shapes
                .iter()
                .filter_map(|painted| match &painted.shape {
                    egui::Shape::Rect(rect) if rect.fill != egui::Color32::TRANSPARENT => {
                        Some((rect.rect, rect.fill))
                    }
                    _ => None,
                })
                .collect()
        };
        let count_of = |bench: &Bench, color: egui::Color32| {
            fills(bench)
                .iter()
                .filter(|(_, fill)| *fill == color)
                .count()
        };
        let accent_fill = |bench: &Bench| {
            bench
                .context
                .global_style()
                .visuals
                .selection
                .bg_fill
                .linear_multiply(0.35)
        };
        let pick_fill = theme::pick_mode_color().linear_multiply(0.35);
        let pick_letter = theme::pick_mode_color().gamma_multiply(0.42);
        let mut bench = picking_bench();
        let second = bench.columns[1];
        assert_eq!(count_of(&bench, pick_fill), 0, "nothing is selected");
        bench.state.dispatch(Action::SelectPickColumn(second));
        bench.image(Vec::new());
        // The pointer over a refused and over an acceptable column adds nothing.
        for letter in ["A", "C"] {
            let at = bench.center_of(&letter_of(&bench, letter)).unwrap();
            bench.image(vec![egui::Event::PointerMoved(at)]);
            bench.image(Vec::new());
        }
        let picked_cells = count_of(&bench, pick_fill);
        assert!(picked_cells > 0, "the cells of the column are painted");
        assert_eq!(count_of(&bench, accent_fill(&bench)), 0, "no accent");
        assert_eq!(
            count_of(&bench, pick_letter),
            1,
            "its letter row looks selected"
        );
        // The same column selected by a click on its letter: the same shapes, in
        // the accent.
        let mut normal = Bench::new();
        normal.click_on(&letter_of(&normal, "B"));
        normal.image(Vec::new());
        assert_eq!(count_of(&normal, accent_fill(&normal)), picked_cells);
        assert_eq!(
            count_of(&normal, theme::header_letter_row_selected_fill()),
            1
        );
        assert_eq!(
            fills(&bench).len(),
            fills(&normal).len(),
            "no shape of its own"
        );
    }

    /// A selection made before the pick (the analysed column, selected to open
    /// the analysis) keeps the accent while picking: only the column the pick
    /// selects takes the pick colour (#644, trial 644-1). Witness: `selection_fill`
    /// or `column_gutter_fill` switching on `picking()` instead of `pick_selects`
    /// paints the earlier selection in the pick colour.
    #[test]
    fn while_picking_an_earlier_selection_keeps_the_accent() {
        let mut bench = Bench::new();
        bench.click_on(&letter_of(&bench, "A"));
        bench.image(Vec::new());
        let accent = bench
            .context
            .global_style()
            .visuals
            .selection
            .bg_fill
            .linear_multiply(0.35);
        let count_of = |bench: &Bench, color: egui::Color32| {
            bench
                .last_frame
                .as_ref()
                .unwrap()
                .shapes
                .iter()
                .filter(|painted| matches!(&painted.shape, egui::Shape::Rect(rect) if rect.fill == color))
                .count()
        };
        let selected_cells = count_of(&bench, accent);
        assert!(selected_cells > 0, "column A is selected");
        bench.state.dispatch(Action::OpenAnalysis {
            preset: stokesforge_app_state::analysis::Preset::Correct,
            sheet: bench.sheet,
            columns: vec![bench.columns[0]],
        });
        bench.state.dispatch(Action::StartAuxPick);
        assert!(bench.state.picking());
        bench.image(Vec::new());
        bench.image(Vec::new());
        let pick_fill = theme::pick_mode_color().linear_multiply(0.35);
        let pick_letter = theme::pick_mode_color().gamma_multiply(0.42);
        assert_eq!(count_of(&bench, pick_fill), 0, "nothing picked yet");
        assert_eq!(
            count_of(&bench, pick_letter),
            0,
            "no letter in the pick colour"
        );
        assert_eq!(
            count_of(&bench, accent),
            selected_cells,
            "A keeps the accent"
        );
        assert_eq!(
            count_of(&bench, theme::header_letter_row_selected_fill()),
            1
        );
    }

    /// The frame of the mode is painted in `pick_mode_stroke` while picking and
    /// not otherwise, and flashes when a gesture is refused.
    #[test]
    fn the_pick_frame_is_painted_only_while_picking_and_flashes_on_a_refusal() {
        let mut bench = picking_bench();
        // The strokes of the frame layer: the violet frame, then, while it
        // flashes, a second one over it.
        let frame_strokes = |bench: &Bench| {
            bench
                .last_frame
                .as_ref()
                .unwrap()
                .shapes
                .iter()
                .filter(|painted| {
                    matches!(&painted.shape, egui::Shape::Rect(rect)
                        if rect.stroke.width == theme::pick_mode_stroke().width)
                })
                .count()
        };
        let violet = |bench: &Bench| {
            bench
                .last_frame
                .as_ref()
                .unwrap()
                .shapes
                .iter()
                .any(|painted| {
                    matches!(&painted.shape, egui::Shape::Rect(rect)
                    if rect.stroke.color == theme::pick_mode_stroke().color)
                })
        };
        let paint = |bench: &mut Bench| {
            let (state, context) = (&bench.state, bench.context.clone());
            let output = frame_in_after(
                &context,
                bench.viewport,
                bench.size,
                Vec::new(),
                None,
                |ui| {
                    crate::app::pick_mode::paint_frame(ui.ctx(), state);
                },
            );
            bench.last_frame = Some(output);
        };
        paint(&mut bench);
        assert!(violet(&bench));
        assert_eq!(frame_strokes(&bench), 1, "the frame alone");
        // A refused gesture: the next paints flash dark red over the frame.
        bench.state.dispatch(Action::Undo);
        paint(&mut bench);
        paint(&mut bench);
        assert_eq!(frame_strokes(&bench), 2, "the flash is painted over it");
        // Witness: not picking, no frame.
        bench.state.dispatch(Action::CancelPick);
        paint(&mut bench);
        assert!(!violet(&bench));
        assert_eq!(frame_strokes(&bench), 0);
    }
}
