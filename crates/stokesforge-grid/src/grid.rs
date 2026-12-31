//! The grid of a worksheet: virtualized table ([`grid_contents`], inside [`grid_area`]), stacked
//! header (letter, long name, unit, comment, formula, metadata), row-number
//! gutter, cells, edit menu shared by all its zones ([`grid_edit_menu`]),
//! keyboard focus (Tab, Shift+Tab and the arrows belong to the grid, #38:
//! [`GRID_KEYS`]), detached scroll bars and the grip that drags columns to a
//! graph, by the edge of a block of selected columns ([`column_grip_bands`],
//! #160).
//!
//! Moved out of `app.rs` as is (#120). The workbook around it (sheet tabs,
//! Workbook menu) lives in the shell's `workbook.rs`, which calls [`grid_area`].
//! The shell reads from here [`keyboard_focus_outside_grid`] (`app.rs` for the
//! global shortcuts, `dialogs.rs`, `graph_window.rs`), the menus the Workbook menu
//! wraps, [`forget_gutter_width`] and [`horizontal_bar_reserved`].
//!
//! **Contract with the shell (#700).** The grid reads and writes no egui memory
//! the shell shares with it. [`grid_area`] takes a [`GridInputs`] (another
//! surface owns the keyboard, a dialog blocks the main window, the open graphs as
//! [`GraphTarget`]s, the system clipboard as a closure), filled by
//! `workbook::grid_inputs` right before the call, and returns whether an entry was
//! refused (the shell notes the refusal); the table output and the follow scroll
//! of the private `GridReply` stay inside. Kept as grid-owned keys behind grid
//! functions, written by the grid alone: the focus owner
//! ([`keyboard_focus_outside_grid`]), the per-workbook header-row choice
//! (`header_rows`, `set_header_rows`), the gutter width ([`forget_gutter_width`]),
//! the "horizontal bar reserved" flag ([`horizontal_bar_reserved`]) and the held
//! paste modifiers (`held_paste_modifiers`, private to the grid). All of them go
//! through `stokesforge-ui-memory` slots under key types private to this crate
//! (#713). Column and row drag to a graph goes through egui
//! drag and drop (`ColumnDragPayload`, `RowDragPayload`), which no key guard
//! sees. Guards: Cargo and `no_egui_memory_key_is_shared_with_a_panel_crate`.
//!
//! The tests are at the end of the file: they paint the workbook without a
//! window, inject keyboard and mouse, and read what is painted (texts,
//! positions) or the pushed actions, never the source text.

use egui_extras::{Column as TableColumn, TableBuilder};
use stokesforge_core::{ColumnRole, ColumnType, NodeId};
use stokesforge_plot::PlotType;

use stokesforge_app_state::column_move::{target_order, ColumnMove};
use stokesforge_app_state::grid_autoscroll::{push_past, scroll_step};
use stokesforge_app_state::selection::{GridCursor, Selection};
use stokesforge_app_state::state::{
    Action, AppState, ColumnDragPayload, ColumnTypeLock, DeferredEnd, GridMenu, GridZone,
    HeaderField, MoveDirection, RowDragPayload,
};
use stokesforge_app_state::tr;
use stokesforge_ui_memory::{DragPayload, Key, Slot};
use stokesforge_widgets::icons;

use super::send_to_graph::{
    send_rows_to_graph_disabled, send_rows_to_graph_menu, send_to_graph_menu,
};
use stokesforge_shared_pieces::analysis_menu::{
    analysis_entry, calculation_section, AnalysisTarget,
};
use stokesforge_widgets::empty_state::empty_state;
use stokesforge_widgets::inplace_edit;
use stokesforge_widgets::keys::{
    shortcut_text_backspace, shortcut_text_delete, SHORTCUT_COPY, SHORTCUT_COPY_FULL_COLUMNS,
    SHORTCUT_CUT, SHORTCUT_EDIT_CELL, SHORTCUT_PASTE, SHORTCUT_PASTE_ABSOLUTE,
    SHORTCUT_PASTE_TRANSPOSED, SHORTCUT_SELECT_ALL,
};
use stokesforge_widgets::menu_sections::{
    context_menu, menu_button, menu_choice, MenuEntry, MenuSections,
};

/// Height of a grid row, in points.
const ROW_HEIGHT: f32 = 20.0;
/// Default width of a data column in the docked grid. 54px (rather than the
/// historical 110px): explicit request, to fit more columns on screen — the user
/// can still resize with the mouse (`.resizable(true)`).
const DEFAULT_COLUMN_WIDTH: f32 = 54.0;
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
struct HeaderRows {
    metadata: bool,
    results: bool,
    x_prime: bool,
}

/// What the grid receives from the shell for one pass, filled by
/// `workbook::grid_inputs` just before the grid is painted (so no value lags a
/// frame behind): the grid reads no egui memory the shell writes (#700).
pub struct GridInputs<'a> {
    /// Another surface owns the keyboard: a modal window, the Project Manager,
    /// a content-window field that had the keyboard last frame (#406, #548), or
    /// another window is in front of this workbook in its viewport (#727).
    pub keyboard_elsewhere: bool,
    /// A dialog is open in the main window and this pass cannot write an entry
    /// (`window_band::refuse_entry`, #471).
    pub main_window_blocked: bool,
    /// The open graphs "Send to Graph" offers, in menu order.
    pub graph_targets: &'a [GraphTarget],
    /// The system clipboard, read on demand by the menu "Paste".
    pub clipboard_text: &'a dyn Fn() -> Option<String>,
}

/// An open graph that "Send to Graph" offers: its menu title and its active layer.
pub struct GraphTarget {
    pub graph: NodeId,
    pub title: String,
    pub panel: usize,
}

/// What the grid hands back to the shell after a pass.
struct GridReply {
    /// The scroll area output of the table (`None` for a sheet with no column).
    table: Option<egui::scroll_area::ScrollAreaOutput<()>>,
    /// The offsets `(horizontal, vertical)` the grid asks the mirrored bars to
    /// take next frame, to follow its keyboard cursor (#534).
    follow_scroll: (Option<f32>, Option<f32>),
    /// An entry was refused because a dialog is open in the main window: the
    /// shell notes it (`window_band::note_refusal`) once the grid returned.
    entry_refused: bool,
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

// The grid's entries in egui memory (#713), each under a key type private to this
// crate, kept per `Id` in a `Slot` of `stokesforge-ui-memory`. The `Id`
// expressions at the call sites are unchanged: floating and detached copies of a
// workbook keep their own entries (#457, #700).

/// The header rows of a workbook, under [`header_rows_id`].
struct HeaderRowsKey;
impl Key for HeaderRowsKey {
    type Value = HeaderRows;
}

/// Whether the horizontal bar's strip is reserved ([`horizontal_bar_reserved`]).
struct HorizontalBarPresentKey;
impl Key for HorizontalBarPresentKey {
    type Value = bool;
}

/// The offset of a scroll bar put on hold for the next frame (the two mirrored
/// bars, the follow of the keyboard cursor), under the bar's own `Id`.
struct PendingBarOffsetKey;
impl Key for PendingBarOffsetKey {
    type Value = f32;
}

/// The cell whose `F(x)=` editor asks for the help icon (#410).
struct FormulaHelpCellKey;
impl Key for FormulaHelpCellKey {
    type Value = Option<(NodeId, egui::Rect)>;
}

/// The anchor that claimed the keyboard focus last ([`keyboard_focus_outside_grid`]).
struct FocusOwnerKey;
impl Key for FocusOwnerKey {
    type Value = egui::Id;
}

/// The rendered width of the row-number gutter of a sheet (#330).
struct GutterWidthKey;
impl Key for GutterWidthKey {
    type Value = f32;
}

/// Whether the previous pass was a measuring pass (#337).
struct SizingPassKey;
impl Key for SizingPassKey {
    type Value = bool;
}

/// What the table layout was built from, to know when it must be redone.
type LayoutKey = (u64, Vec<NodeId>, Vec<Option<u32>>, (bool, bool));
struct LayoutKeyMemory;
impl Key for LayoutKeyMemory {
    type Value = LayoutKey;
}

/// The pass in which the open editor was drawn by the table (#534).
struct EditPaintedKey;
impl Key for EditPaintedKey {
    type Value = u64;
}

/// The painted column window of the previous frame: first column and ids.
struct ColumnWindowKey;
impl Key for ColumnWindowKey {
    type Value = (usize, Vec<NodeId>);
}

struct FollowMemoryKey;
impl Key for FollowMemoryKey {
    type Value = FollowMemory;
}

/// The scroll `(horizontal, vertical)` asked for to follow the cursor or an
/// autoscroll (#534, #535).
struct FollowScrollKey;
impl Key for FollowScrollKey {
    type Value = (Option<f32>, Option<f32>);
}

/// The editor seen in the previous pass, to see its text or caret move (#681).
struct FollowEditKey;
impl Key for FollowEditKey {
    type Value = Option<EditSeen>;
}

/// The zone a selection drag started in (#535).
struct DragZoneKey;
impl Key for DragZoneKey {
    type Value = DragZone;
}

/// The rows a sheet really paints: the workbook's setting, except that the
/// Results row exists only while a column of the sheet has a result (#564).
fn painted_header_rows(ctx: &egui::Context, state: &AppState, sheet: NodeId) -> HeaderRows {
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
fn header_rows(ctx: &egui::Context, state: &AppState, book: Option<NodeId>) -> HeaderRows {
    book.and_then(|book| Slot::<HeaderRowsKey>::get(ctx, header_rows_id(book)))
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

fn set_header_rows(ctx: &egui::Context, book: NodeId, rows: HeaderRows) {
    Slot::<HeaderRowsKey>::set(ctx, header_rows_id(book), rows);
}

/// The workbook of a worksheet.
fn book_of(tree: &stokesforge_core::Tree, sheet: NodeId) -> Option<NodeId> {
    tree.node(sheet).and_then(|node| node.parent())
}

/// Toggle of a row for the workbook `book` alone.
pub fn toggle_header_row_menu(ui: &mut egui::Ui, state: &AppState, book: NodeId) {
    let ctx = ui.ctx().clone();
    let mut rows = header_rows(&ctx, state, Some(book));
    let before = rows;
    ui.checkbox(&mut rows.metadata, tr!("menu-workbook-show-metadata-row"))
        .on_hover_text(tr!("menu-workbook-show-metadata-row", "hint"));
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
pub struct GridStrips {
    pub vertical_bar: egui::Rect,
    pub horizontal_bar: egui::Rect,
}

/// Whether the horizontal bar's strip is reserved: the grid overflowed in width
/// last frame (#51). The state comes from the previous frame, because the
/// strip's height does not change the content's width (no oscillation). `ui` is
/// the workbook's parent `Ui`, the one [`grid_area`] receives.
pub fn horizontal_bar_reserved(ui: &egui::Ui) -> bool {
    let id = ui.id().with("grid_horizontal_bar_present");
    Slot::<HorizontalBarPresentKey>::get(ui.ctx(), id).unwrap_or(false)
}

/// The grid and its mirrored bars (#700): the horizontal scroll area with its
/// hidden bar, the grid inside it, the scroll the grid asks for to follow its
/// keyboard cursor (#534), then the two visible bars in their `strips`. `ui` is
/// the workbook's `Ui` (the bars' children are cut from it), `grid_ui` the one
/// bounded to the grid's rectangle. Returns whether an entry was refused because a
/// dialog is open in the main window ([`GridReply::entry_refused`]): the shell
/// notes it once, in the same pass.
pub fn grid_area(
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
    let pending_offset = Slot::<PendingBarOffsetKey>::take(grid_ui.ctx(), vertical_bar_id);
    let pending_horizontal_offset =
        Slot::<PendingBarOffsetKey>::take(grid_ui.ctx(), horizontal_bar_id);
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
    if let Some(offset) = follow_horizontal {
        Slot::<PendingBarOffsetKey>::set(grid_ui.ctx(), horizontal_bar_id, offset);
    }
    if let Some(offset) = follow_vertical {
        Slot::<PendingBarOffsetKey>::set(grid_ui.ctx(), vertical_bar_id, offset);
    }
    let overflows = scroll.content_size.x > scroll.inner_rect.width() + 0.5;
    if overflows != horizontal_bar_present {
        Slot::<HorizontalBarPresentKey>::set(grid_ui.ctx(), horizontal_bar_present_id, overflows);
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
        Slot::<PendingBarOffsetKey>::set(ui.ctx(), pending_id, dragged_offset);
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
        Slot::<PendingBarOffsetKey>::set(ui.ctx(), pending_id, table_offset);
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
fn role_label(role: ColumnRole) -> String {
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
                MenuEntry::new(tr!("action-cut")).shortcut_text(ctx.format_shortcut(&SHORTCUT_CUT)),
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
                MenuEntry::new(tr!("action-copy"))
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
                MenuEntry::new(tr!("action-copy-with-header"))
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
                MenuEntry::new(tr!("action-paste"))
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
                MenuEntry::new(tr!("action-paste-in-place"))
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
                MenuEntry::new(tr!("action-paste-transposed"))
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
                .add(MenuEntry::new(tr!("action-remove-formula-keep-data")))
                .on_hover_text(tr!("action-remove-formula-keep-data", "hint"))
                .clicked()
        {
            state.forget_delete_repeat(sheet);
            actions.push(Action::RemoveFormulaKeepData { sheet });
            ui.close();
        }
        if ui
            .add(MenuEntry::new(tr!("action-clear")).shortcut_text(shortcut_text_backspace()))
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
                    MenuEntry::new(if columns {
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
        context_menu(&response, |ui| {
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
        analysis_entry(
            ui,
            state,
            actions,
            AnalysisTarget::Columns {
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
    calculation_section(ui, &mut sections, state, actions, target_columns);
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
                MenuEntry::new(tr!("column-show-metadata")),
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
            ui.add_enabled(false, MenuEntry::new(tr!("workbook-plot-menu")))
                .on_disabled_hover_text(tr!("row-plot-needs-x-prime"));
            send_rows_to_graph_disabled(ui, pass.inputs.graph_targets);
        }
        let rows: Vec<(NodeId, usize)> = payload.rows.iter().map(|row| (sheet, *row)).collect();
        analysis_entry(ui, state, actions, AnalysisTarget::Rows { rows: &rows });
    });
    if let Some(menu) = &menu {
        grid_clipboard_section(ui, &mut sections, state, actions, pass, menu);
        grid_erase_section(ui, &mut sections, state, actions, sheet, menu);
    }
}

/// "Plot" of a selection of rows: the same plot types as [`plot_menu`], pushing
/// [`Action::PlotRows`].
pub fn plot_rows_menu(ui: &mut egui::Ui, actions: &mut Vec<Action>, payload: &RowDragPayload) {
    menu_button(ui, tr!("workbook-plot-menu"), |ui| {
        for (label, plot_type) in [
            (tr!("plot-type-line"), PlotType::Line),
            (tr!("plot-type-scatter"), PlotType::Scatter),
            (tr!("plot-type-line-symbol"), PlotType::LineScatter),
            (tr!("plot-type-bar"), PlotType::Bar),
        ] {
            if ui.add(MenuEntry::new(label)).clicked() {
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
    if ui.add(MenuEntry::new(tr!("workbook-column-add"))).clicked() {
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
    menu_button(ui, tr!("column-move"), |ui| {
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
                .add_enabled(available, MenuEntry::new(label))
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
fn column_type_role_menus(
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
        menu_button(ui, tr!("column-type"), |ui| {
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
        menu_button(ui, tr!("column-role"), |ui| {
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
                MenuEntry::new(tr!("action-reset-column-widths")),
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
pub fn reset_sheet_widths_entry(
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
            MenuEntry::new(tr!("action-reset-sheet-column-widths")),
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
pub fn plot_menu(
    ui: &mut egui::Ui,
    actions: &mut Vec<Action>,
    sheet: NodeId,
    target_columns: &[NodeId],
) {
    ui.add_enabled_ui(!target_columns.is_empty(), |ui| {
        menu_button(ui, tr!("workbook-plot-menu"), |ui| {
            for (label, plot_type) in [
                (tr!("plot-type-line"), PlotType::Line),
                (tr!("plot-type-scatter"), PlotType::Scatter),
                (tr!("plot-type-line-symbol"), PlotType::LineScatter),
                (tr!("plot-type-bar"), PlotType::Bar),
            ] {
                if ui.add(MenuEntry::new(label)).clicked() {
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
pub fn columns_menu_contents(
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
                MenuEntry::new(tr!("action-remove-formula-keep-data")),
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
/// comma, #433, S-R17): the app state holds the sentence and its deadline for
/// this cell, which stays orange with a bubble for
/// [`stokesforge_widgets::field_state::REWRITTEN_SECONDS`].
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
    let Some((message, left)) = state.formula_rewrite_notice(
        column,
        id.value(),
        now,
        stokesforge_widgets::field_state::REWRITTEN_SECONDS,
    ) else {
        return;
    };
    // Wake at the deadline, else the tint stays painted until the next event.
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs_f64(left));
    ui.painter().rect_filled(
        refusal_tint_rect(ui, rect),
        0.0,
        stokesforge_widgets::theme::field_clamped_fill(),
    );
    stokesforge_widgets::field_state::show_bubble(
        response,
        &stokesforge_widgets::field_state::FieldIssue::Clamped { message },
        shown,
    );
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
            let deferred = edit.deferred_end.take().map(edit_end);
            // Not `refuses_entry()`: that one notes a refusal, only due at an end.
            let hold = pass.inputs.main_window_blocked;
            let mut paint = |ui: &mut egui::Ui, width: f32| {
                inplace_edit::show_pinned(
                    ui,
                    id,
                    egui::TextEdit::singleline(&mut edit.buffer)
                        .frame(egui::Frame::NONE)
                        .desired_width(width),
                    opening,
                    inplace_edit::FocusLoss::Ends,
                    None,
                    (deferred, hold),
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
                Slot::<FormulaHelpCellKey>::set(
                    ui.ctx(),
                    formula_help_cell_id(sheet),
                    Some((column, rect)),
                );
            }
            match shown.end {
                None => {}
                Some(inplace_edit::EditEnd::Cancel) => state.cancel_header_edit(),
                Some(end) => {
                    // A dialog is open in the main window: the write would be
                    // refused, so the field stays open with its text (#471).
                    if pass.refuses_entry() {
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
        context_menu(&response, |ui| {
            selection_context_menu(ui, state, actions, pass)
        });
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
            context_menu(&response, |ui| {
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
        context_menu(&response, |ui| {
            if ui.add(MenuEntry::new(hide)).clicked() {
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
        context_menu(&response, |ui| {
            selection_context_menu(ui, state, actions, pass)
        });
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
    Slot::<FocusOwnerKey>::set(ctx, grid_focus_owner_key(), anchor);
}

/// True if a widget **other than a grid** has keyboard focus — typically a text
/// field, which then keeps Enter, Delete, Tab… Replaces the
/// `focused().is_some()` test wherever the grid can legitimately hold the focus
/// (#38): without it, a focused grid would make its neighbors pass for fields
/// being typed in.
pub fn keyboard_focus_outside_grid(ctx: &egui::Context) -> bool {
    let Some(focused) = ctx.memory(|memory| memory.focused()) else {
        return false;
    };
    let owner = Slot::<FocusOwnerKey>::get(ctx, grid_focus_owner_key());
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
fn grid_contents(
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
        context_menu(&empty.response, |ui| add_column_entry(ui, sheet, actions));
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
    let gutter_width = Slot::<GutterWidthKey>::get(ui.ctx(), gutter_width_id(sheet))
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
    let after_sizing_pass = Slot::<SizingPassKey>::get(ui.ctx(), sizing_memory) == Some(true);
    Slot::<SizingPassKey>::set(ui.ctx(), sizing_memory, ui.is_sizing_pass());
    let layout_changed = after_sizing_pass
        || Slot::<LayoutKeyMemory>::get(ui.ctx(), layout_memory) != Some(layout_key.clone());
    if layout_changed {
        Slot::<LayoutKeyMemory>::set(ui.ctx(), layout_memory, layout_key);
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
        super::pick_overlay::grid_overlay(ui, state, actions, sheet, grid_rect, &extents);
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
    // #681: an editor whose text or caret moved is brought into view too.
    follow_edit(ui, state, sheet, geometry);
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
    Slot::<EditPaintedKey>::set(ctx, id, pass);
}

fn edit_painted(ctx: &egui::Context) -> bool {
    let (pass, id) = (ctx.cumulative_pass_nr(), edit_painted_id(ctx));
    Slot::<EditPaintedKey>::get(ctx, id) == Some(pass)
}

/// An open cell or header editor that the table did not build this pass (its row
/// or column is outside the painted window) is drawn all the same, by the same
/// code, in a Ui whose clip is empty (#534): egui keeps the focus of a widget
/// that is registered each frame, so typing, Backspace, Enter, Tab and Escape act
/// as in a visible editor and nothing is lost. An empty clip draws nothing and
/// makes the `TextEdit` skip its scroll-to-cursor: the grid follows the editor
/// itself, when its text or caret moves (`follow_edit`, #681), like the cursor
/// that Enter or Tab moves (`follow_cursor`).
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
    let previous = Slot::<ColumnWindowKey>::get(ui.ctx(), memory);
    let mut window = column_window(widths, spacing, gutter, view);
    if let (Some((start, ids)), Some(dragged)) = (previous, ui.ctx().dragged_id()) {
        let end = start + ids.len();
        // The bounds first: a column painted last time may be gone (#778).
        let same = end <= column_ids.len() && column_ids[start..end] == ids[..];
        if same && !ids.is_empty() {
            let previous_window = ColumnWindow::spanning(widths, spacing, start, end);
            let state_id = table_state_id(ui);
            let on_a_handle = (0..previous_window.table_columns())
                .any(|rank| resize_handle_id(state_id, rank) == dragged);
            if on_a_handle {
                window = previous_window;
            }
        }
    }
    Slot::<ColumnWindowKey>::set(
        ui.ctx(),
        memory,
        (window.start, column_ids[window.start..window.end].to_vec()),
    );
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
    let mut memory = Slot::<FollowMemoryKey>::get(ui.ctx(), id).unwrap_or_default();
    memory.armed = if pointer {
        0
    } else if key {
        FOLLOW_ARMED_FRAMES
    } else {
        memory.armed.saturating_sub(1)
    };
    Slot::<FollowMemoryKey>::set(ui.ctx(), id, memory);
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
    let mut memory = Slot::<FollowMemoryKey>::get(ui.ctx(), id).unwrap_or_default();
    if memory.cursor == cursor {
        return;
    }
    memory.cursor = cursor;
    let follow = memory.armed > 0;
    if follow {
        memory.armed = 0;
    }
    Slot::<FollowMemoryKey>::set(ui.ctx(), id, memory);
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
        Slot::<FollowScrollKey>::set(ui.ctx(), follow_scroll_id(sheet), (horizontal, vertical));
        ui.ctx().request_repaint();
    }
}

/// Adds an autoscroll to the scroll already asked for in this pass (the keyboard
/// follow of the same sheet): an axis given here replaces the one kept, an axis
/// left out keeps it (#535).
fn add_follow_scroll(
    ctx: &egui::Context,
    sheet: NodeId,
    horizontal: Option<f32>,
    vertical: Option<f32>,
) {
    Slot::<FollowScrollKey>::update(
        ctx,
        follow_scroll_id(sheet),
        Default::default,
        |(kept_x, kept_y)| {
            *kept_x = horizontal.or(*kept_x);
            *kept_y = vertical.or(*kept_y);
        },
    );
}

/// What the grid remembers of the open editor to see its text or caret move
/// (#681): which editor it is, its buffer and its caret.
#[derive(Clone, PartialEq)]
struct EditSeen {
    column: NodeId,
    /// The row of a cell editor, `None` for a header field.
    row: Option<usize>,
    field: Option<u8>,
    buffer: String,
    caret: Option<egui::text::CCursorRange>,
}

/// Like Excel and LibreOffice: typing (or moving the caret) in an editor that
/// is scrolled out of view brings it back with the smallest scroll, the same
/// as the cursor moved by Enter or Tab ([`follow_cursor`]); a visible editor
/// moves nothing. A header field follows on x only. The editor is a field of a
/// table the grid scrolls itself, not of a scroll area of its own, so the text
/// field helper does not follow here (`inplace_edit::show_pinned`): the scroll
/// is asked of the grid, through the same on-hold offsets
/// ([`take_follow_scroll`]). An editor just opened follows at once, however
/// it opened (a keystroke, F2 on a cell scrolled out of view, a double click
/// on a cell half hidden at an edge): the user sees where they will type
/// (form 681-2).
fn follow_edit(ui: &egui::Ui, state: &AppState, sheet: NodeId, geometry: FollowGeometry<'_>) {
    let ctx = ui.ctx();
    let current = if let Some(edit) = state.editing() {
        let id = stable_edit_id(ctx, ("cell_edit", edit.column.raw(), edit.row));
        Some(EditSeen {
            column: edit.column,
            row: Some(edit.row),
            field: None,
            buffer: edit.buffer.clone(),
            caret: edit_caret(ctx, id),
        })
    } else {
        state.header_editing().map(|edit| {
            let id = stable_edit_id(ctx, ("header_edit", edit.column.raw(), edit.field as u8));
            EditSeen {
                column: edit.column,
                row: None,
                field: Some(edit.field as u8),
                buffer: edit.buffer.clone(),
                caret: edit_caret(ctx, id),
            }
        })
    };
    let memory_id = egui::Id::new(("stokesforge_grid_follow_edit", sheet.raw()));
    let before = Slot::<FollowEditKey>::get(ctx, memory_id);
    Slot::<FollowEditKey>::set(ctx, memory_id, current.clone());
    let Some(now) = current else {
        return;
    };
    let moved = match before.flatten() {
        Some(before) => {
            (before.column, before.row, before.field) == (now.column, now.row, now.field)
                && (before.buffer != now.buffer || before.caret != now.caret)
        }
        None => true,
    };
    if !moved {
        return;
    }
    let Some(index) = geometry.column_ids.iter().position(|id| *id == now.column) else {
        return;
    };
    let (left, right) = column_x_range(geometry.widths, geometry.spacing, geometry.gutter, index);
    let horizontal = follow_offset(geometry.viewport.left, geometry.viewport.width, left, right);
    let vertical = now.row.and_then(|row| {
        follow_offset(
            geometry.body_offset,
            geometry.body_height,
            row as f32 * ROW_HEIGHT,
            (row + 1) as f32 * ROW_HEIGHT,
        )
    });
    if horizontal.is_some() || vertical.is_some() {
        // Keep each axis `follow_cursor` already asked for in this frame.
        Slot::<FollowScrollKey>::update(
            ctx,
            follow_scroll_id(sheet),
            Default::default,
            |(asked_x, asked_y)| {
                *asked_x = asked_x.or(horizontal);
                *asked_y = asked_y.or(vertical);
            },
        );
        ctx.request_repaint();
    }
}

/// The caret and selection of the editor `id`, if egui has drawn it.
fn edit_caret(ctx: &egui::Context, id: egui::Id) -> Option<egui::text::CCursorRange> {
    egui::TextEdit::load_state(ctx, id).and_then(|state| state.cursor.char_range())
}

/// The scroll `(horizontal, vertical)` the grid of `sheet` asked for to follow the
/// keyboard cursor, taken once (#534).
fn take_follow_scroll(ctx: &egui::Context, sheet: NodeId) -> (Option<f32>, Option<f32>) {
    Slot::<FollowScrollKey>::take(ctx, follow_scroll_id(sheet)).unwrap_or_default()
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
    Slot::<DragZoneKey>::set(ctx, marker, zone);
}

fn drag_zone(ctx: &egui::Context, sheet: NodeId) -> Option<DragZone> {
    let marker = drag_marker_id(ctx, sheet);
    Slot::<DragZoneKey>::get(ctx, marker)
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
        Slot::<DragZoneKey>::remove(ctx, marker);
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
        add_follow_scroll(ctx, sheet, horizontal_to, vertical_to);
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
pub fn forget_gutter_width(ctx: &egui::Context, sheet: NodeId) {
    Slot::<GutterWidthKey>::remove(ctx, gutter_width_id(sheet));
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
    let Some((column, cell)) = Slot::<FormulaHelpCellKey>::take(ui.ctx(), id).flatten() else {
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
            Slot::<GutterWidthKey>::set(ui.ctx(), gutter_width_id(sheet), width);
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
        context_menu(&response, |ui| add_column_entry(ui, sheet, actions));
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
    let dragging =
        DragPayload::<ColumnDragPayload>::get(&ctx).filter(|payload| payload.sheet == sheet);
    if let Some(payload) = &dragging {
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            DragPayload::<ColumnDragPayload>::cancel(&ctx);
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
            DragPayload::<ColumnDragPayload>::begin_from(&response, payload.clone());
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
        DragPayload::<RowDragPayload>::get(&ctx).filter(|payload| payload.sheet == sheet);
    if let Some(payload) = &dragging {
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            DragPayload::<RowDragPayload>::cancel(&ctx);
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
            DragPayload::<RowDragPayload>::begin_from(&response, payload.clone());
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
            // The keys of this batch belong to the edit just opened (kept in it
            // until its first paint, #708), not to the selection.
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
    // Enter or Tab pressed in the same batch as the character (a fast typist, a
    // slow frame): kept in the edit just opened, the field is painted only next
    // frame, which applies the key as if it came later (#440, #708).
    let (enter, tab, shift) = ui.input(|input| {
        (
            input.key_pressed(egui::Key::Enter),
            input.key_pressed(egui::Key::Tab),
            input.modifiers.shift,
        )
    });
    let deferred = if enter {
        Some(DeferredEnd::Enter { shift })
    } else if tab {
        Some(DeferredEnd::Tab { shift })
    } else {
        None
    };
    if let Some((column, row)) = state.selection(sheet).and_then(Selection::single_cell) {
        state.begin_edit(column, row);
        if let Some(edit) = state.editing_mut() {
            edit.buffer = typed;
            edit.typed = true;
            edit.deferred_end = deferred;
        }
        true
    } else if let Some((column, field)) = state.selected_header_field(sheet) {
        state.begin_header_edit(column, field);
        if let Some(edit) = state.header_editing_mut() {
            edit.buffer = typed;
            edit.typed = true;
            edit.deferred_end = deferred;
        }
        true
    } else {
        false
    }
}

/// The widget kit's end of entry for the one the edit kept (the state has no
/// egui or kit type, #263).
fn edit_end(end: DeferredEnd) -> inplace_edit::EditEnd {
    match end {
        DeferredEnd::Enter { shift } => inplace_edit::EditEnd::Enter { shift },
        DeferredEnd::Tab { shift } => inplace_edit::EditEnd::Tab { shift },
    }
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
fn held_paste_modifiers(ctx: &egui::Context) -> egui::Modifiers {
    #[derive(Clone, Copy, Default)]
    struct Held {
        pass: u64,
        now: egui::Modifiers,
        before: egui::Modifiers,
    }
    struct HeldPasteModifiersKey;
    impl Key for HeldPasteModifiersKey {
        type Value = Held;
    }
    let id = egui::Id::new(("grid_paste_modifiers", ctx.viewport_id()));
    let (pass, now) = (ctx.cumulative_pass_nr(), ctx.input(|i| i.modifiers));
    let stored = Slot::<HeldPasteModifiersKey>::get(ctx, id).unwrap_or_default();
    // Only the pass just before counts: a value read many passes ago (the grid
    // was not focused meanwhile) says nothing about the keys held now.
    let before = if stored.pass == pass {
        stored.before
    } else if stored.pass + 1 == pass {
        stored.now
    } else {
        egui::Modifiers::NONE
    };
    Slot::<HeldPasteModifiersKey>::set(ctx, id, Held { pass, now, before });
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
    context_menu(&response, |ui| {
        selection_context_menu(ui, state, actions, pass)
    });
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
    let deferred = edit.deferred_end.take().map(edit_end);
    // Not `refuses_entry()`: that one notes a refusal, only due at an end.
    let hold = pass.inputs.main_window_blocked;
    let shown = inplace_edit::show_pinned(
        ui,
        id,
        egui::TextEdit::singleline(&mut edit.buffer)
            .frame(egui::Frame::NONE)
            .desired_width(f32::INFINITY),
        opening,
        inplace_edit::FocusLoss::Ends,
        None,
        (deferred, hold),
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
    context_menu(&response, |ui| {
        selection_context_menu(ui, state, actions, pass)
    });
}

/// Is a drag of columns or rows to a graph in progress? As long as it lasts,
/// hovering other boxes no longer extends the selection: otherwise it would be
/// replaced "on the fly" by a cell selection (#160, #166).
fn grid_drag_in_progress(ctx: &egui::Context) -> bool {
    DragPayload::<ColumnDragPayload>::is_active(ctx)
        || DragPayload::<RowDragPayload>::is_active(ctx)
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
mod tests;
