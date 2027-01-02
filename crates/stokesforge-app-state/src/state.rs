//! The state of the test bench, **with no dependency on egui**.
//!
//! # Why this split
//!
//! A window cannot be tested in continuous integration. All the bench logic
//! therefore lives here, driven by an [`Action`] enum; the `eframe` layer
//! (module `stokesforge_app::app`) only translates keyboard and mouse into
//! actions and paints the state. This is what makes the complete loop — model →
//! command → undo → save → reload — checkable automatically
//! (`tests/shell.rs`).
//!
//! # Two rules of conduct
//!
//! 1. [`AppState::dispatch`] **never returns an error**: every error becomes
//!    a [`StatusMessage`] shown to the user. A test bench that dies on an
//!    invalid input proves nothing.
//! 2. The snapshot it holds is **frozen** (the model tree is persistent): it
//!    must be requested again from the actor after each mutation, which is
//!    what [`AppState::refresh`] does, called by `dispatch` after any action
//!    that may have changed the model.
//!
//! # The Python script
//!
//! Three decisions, made here and nowhere else:
//!
//! 1. **No Python process starts when the window opens.**
//!    [`AppState::new`] neither builds nor touches `stokesforge_script::host::
//!    ScriptEngine`; only the first [`Action::RunScript`] does, through
//!    `AppState::run_script`: its detached thread prepares the default uv
//!    environment ([`script_python`]) and starts the engine, which starts the
//!    Python process. The preparation and the start time are not paid at
//!    opening.
//! 2. **`RunScript` never blocks the caller.** `ScriptEngine::run`, on the
//!    other hand, blocks until the script ends — calling it from the render
//!    loop would freeze the window, including the "Stop" button. `run_script`
//!    therefore starts (lazy engine creation included) on a **detached
//!    thread** and returns at once; [`AppState::poll_script`], to be called
//!    on **every frame** by `stokesforge_app::app` (and by a test that waits
//!    for a run), polls the result with `try_recv` and applies it as soon as
//!    it is ready — snapshot refresh included. This is what makes `dispatch`
//!    safe to call from the render loop for **all** actions, script included,
//!    with no special case on the `stokesforge_app::app` side.
//! 3. **A script exception is not an application error.** It lands in the
//!    output ([`AppState::script_output`]) with its call trace; the status
//!    message set by `poll_script` stays neutral (level `Info`), and the state
//!    remains usable.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Arc;
use std::sync::{Mutex, PoisonError};
use std::thread;

use stokesforge_commands::{Command, HistoryLabel, MacroKind, PlotEditKind};
use stokesforge_core::compose::{
    current_plot_spec, free_role_layer, insert_cell_at_with, insert_cell_with, overlay_base,
    overlays_full, panel_plot_type, push_overlay, remove_cell, role_layer_of, row_series,
    series_from_columns, spec_has_x, x_prime_columns, CellSide, OVERLAY_ROLES,
};
use stokesforge_core::node::NodeKind;
use stokesforge_core::number_format::{format_exact, format_grid};
use stokesforge_core::script_settings::{self, ParseError, Scalar, Seg, SettingsDoc};
use stokesforge_core::tsv;
use stokesforge_core::{
    same_name_ignoring_case, Cell, Column, ColumnMeta, ColumnRole, ColumnType, CopyInsertion,
    MixedCell, Node, NodeCopy, NodeId, Tree, ValueBlock,
};
use stokesforge_importer::{import_items, plan_import, ImportItem, ImportPlan, PlannedColumn};

use self::import_folder::import_item_label;
use self::import_plans::{BookApply, BookTarget, Naming, SheetApply};
use stokesforge_plot::{
    AnnotationRef, AnnotationSpec, ColorBarSpec, ColorUsage, FreeFrame, FreePage, OverlaySpec,
    PanelSpec, Panels, PlotSpec, PlotType, SavedColors, SeriesRef, ShapeRef, ShapeSpec, TextAnchor,
    TextTarget,
};
use stokesforge_script::host::{ScriptEngine, ScriptError};
use stokesforge_script::ScriptOutcome;
use stokesforge_session::{RecalcEnd, SessionHandle, SessionResult, Snapshot};

use crate::cell_sides;
use crate::errors;
use crate::face_gaps;
use crate::history_text::history_text;
use crate::preferences::{ObjectManagerGroup, ObjectManagerSettings, Preferences};
use crate::selection::{ColumnRanks, GridCursor, Selection};
use crate::tr;
use crate::tree_drop::{final_order, plan_moves, MovePlace};
use crate::user_colors::UserColors;
use crate::user_themes::UserThemes;

mod analysis;
mod analysis_workbook;
mod autosave;
mod column_use;
mod extensions;
mod figure_file;
mod graph_themes;
mod hidden_points;
mod import_advanced;
mod import_apply;
mod import_auto;
mod import_check;
mod import_folder;
mod import_grid;
mod import_plans;
mod import_result;
mod import_template;
mod import_tocheck;
mod object_edit;
mod office_document;
pub mod office_module;
pub mod pick;
pub mod python_environments;
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub use object_edit::object_for_tests;
pub use object_edit::{
    object_wire, CallerEvent, LinkEnds, ObjectSendWork, ObjectUpdate, ObjectWire, UpdateFailure,
};
mod server;
mod themes;
pub use import_advanced::{
    apply_advanced, AdvancedChange, AdvancedRow, AdvancedSetting, ADVANCED_SETTINGS,
};
pub use import_auto::{
    prop_choices_on, why_text, AutoCheck, AutoInfo, AutoPill, FileChoice, FileMark, ImportAuto,
    PropChoice, PropRow,
};
pub use import_check::{
    analyse, Answer, CheckAction, CheckFinding, CheckKind, CheckView, ChipId, Confidence,
    DetectedFormat, Evidence, Fingerprint, FoundGroup, FoundRole, FoundRow, ImportChecks, KeyEntry,
    Piece, Question, Review, ReviewInfo, Source,
};
pub use import_grid::{
    apply_lines, assign_role, boundary_line, build_rows, fold_range, kv_of, lines_view,
    row_of_line, spans_of, zones_in, zones_of, GridCmd, Kv, LineRoleCmd, LinesView, Row, Spans,
    Zone, FOLD_KEEP, FOLD_MIN, ROLE_CMDS, ZONES,
};
pub use import_result::{ResultColumn, ResultPreview, ResultSheet};
pub use import_template::{
    automatic_conditions, condition_sentence, doubt_text, template_count_warnings, template_rules,
    AutoCondition, ConditionRow, ManageState, Offer, RememberedAnswer, SaveDraft, TemplateRow,
};
pub use import_tocheck::{ShownFileStatus, ToCheckPoint, ToCheckSource};
pub mod open_dialog;
mod origin_formulas;
mod origin_import;
pub mod script_python;
mod transpose;
pub use analysis::{CalculationDelete, StaleExport};
pub use autosave::{AutosaveJob, Garbage, RecoveryRow, ServerTick, AUTOSAVE_RETRY};
pub use column_use::FullColumnsCopy;
pub use figure_file::is_figure_path;
pub use import_apply::ImportRun;
pub use office_document::{is_document_path, DocumentGraphsView, DocumentRowView};
pub use origin_formulas::OriginFormulaRow;
pub use origin_import::{
    OriginBookView, OriginColumnView, OriginFileView, OriginGraphView, OriginSheetView, OriginShow,
    OriginTick,
};
pub use stokesforge_importer::{OriginColumnKey, OriginWhere};
pub use transpose::TransposeInfo;

/// What a graph sent to Word or PowerPoint (Copy Graph, the embedded object)
/// asks of the export: the invisible hit rectangle behind a graph without a
/// background colour, so that the picture is selected by a click anywhere
/// (#646). Only the EMF of the embedded object takes it; an SVG never does.
pub(crate) const OFFICE_EXPORT: stokesforge_render_svg::ExportOptions =
    stokesforge_render_svg::ExportOptions { hit_area: true };

/// How long a command waits for the formula recalculation it started to
/// finish before handing control back to the interface (#239): a recalculation
/// shorter than that stays invisible and synchronous.
const RECALC_WAIT: std::time::Duration = std::time::Duration::from_millis(200);

/// Why the type of a column cannot change (#431).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnTypeLock {
    /// The column is computed by a formula: the recalculation owns its type.
    Formula,
    /// The column is produced by an analysis calculation.
    Calculated,
}

/// What [`Action::ArrangeLayers`] does to the selected layers (#398, L4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerArrange {
    /// Line the frames up on an edge or center of the reference's.
    Align(stokesforge_core::compose::AlignEdge),
    /// Give the frames the width or height of the reference's.
    Match(stokesforge_core::compose::Dimension),
    /// Spread the cells with equal gaps between their outer rectangles.
    Distribute(stokesforge_render::pipeline::DistributeAxis),
}

/// What a new cell is placed beside: a layer (the menu, free placement) or a
/// grid position (a drop zone, #503).
#[derive(Debug, Clone, Copy)]
enum CellAnchor {
    Layer(usize),
    Position(usize, usize),
}

/// One change of one linked text, inside [`Action::SetLinkedTexts`] (#732).
#[derive(Debug, Clone, PartialEq)]
pub enum LinkedTextEdit {
    /// Reset Position.
    ResetPlace(TextTarget),
    /// A new data anchor.
    Anchor(TextTarget, TextAnchor),
    /// The new place of the legend of a layer.
    LegendOffset(usize, stokesforge_plot::LegendOffset),
    /// A new font and size.
    Font(TextTarget, stokesforge_plot::TextFont),
    /// A new color.
    Color(TextTarget, String),
    /// A new content.
    Content(TextTarget, String),
}

impl LinkedTextEdit {
    /// Writes the change into `spec`; `false` when the text cannot take it.
    fn apply(self, spec: &mut PlotSpec) -> bool {
        match self {
            Self::ResetPlace(target) => target.reset_place(spec),
            Self::Anchor(target, anchor) => target.set_anchor(spec, Some(anchor)),
            Self::LegendOffset(panel, offset) => set_legend_offset(spec, panel, offset),
            Self::Font(target, font) => target.set_font(spec, font),
            Self::Color(target, color) => target.set_color(spec, color),
            Self::Content(target, text) => target.set_text(spec, text),
        }
    }
}

/// A dragged legend: its offset replaces any legacy data anchor (#663).
fn set_legend_offset(
    spec: &mut PlotSpec,
    panel: usize,
    offset: stokesforge_plot::LegendOffset,
) -> bool {
    let Some(layer) = spec.panels.get_mut(panel) else {
        return false;
    };
    layer.legend.offset = Some(offset);
    layer.legend.legacy_anchor = None;
    true
}

/// What the user can ask for. The window layer only produces these values; it
/// never touches the actor directly.
// `ImportFiles` carries a whole import recipe, much bigger than the other
// variants: the `Action` is consumed at once, boxing would gain nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Undoes the last history entry.
    Undo,
    /// Redoes the last undone entry.
    Redo,
    /// Saves the project to the current file ([`AppState::path`]).
    Save,
    /// Saves as `path` and makes it the current file. On failure, the previous
    /// path is restored: the next Ctrl+S does not write to the file that just
    /// failed (#315).
    SaveAs {
        /// Chosen destination.
        path: String,
    },
    /// Reloads the project from the current file.
    Load,
    /// Asks for an empty project; waits for the answer "Discard Changes · Cancel ·
    /// Save" if work would be lost (S-F3, #229).
    NewProject {
        /// Input still local to a view, notably a detached window.
        pending_edits: bool,
    },
    /// Asks to open the project `path` (File › Open…); same wait as
    /// [`Action::NewProject`]. A read failure keeps the current project and
    /// path and is reported by a blocking dialog (S-M8).
    OpenProject {
        /// Chosen file.
        path: String,
        /// Input still local to a view.
        pending_edits: bool,
    },
    /// Asks to quit (Quit, window close); same wait. When nothing holds the
    /// application back any more, [`AppState::take_quit_ready`] tells the
    /// window.
    Quit {
        /// Input still local to a view.
        pending_edits: bool,
    },
    /// Answer to the "Discard Changes · Cancel · Save" dialog (S-F4).
    ConfirmUnsaved(UnsavedChoice),
    /// Closes the dialog of a serious failure (S-M8).
    DismissAlert,
    /// Answer to the overwrite confirmation of an exported file (S-F3).
    ConfirmOverwrite(bool),
    /// Answer to "Saving would overwrite the file that was read without what
    /// the read discarded" (#309, F3): `true` writes, `false` gives up (and
    /// forgets the gesture that was waiting for the save).
    ConfirmDiscardedSave(bool),
    /// Adds an empty graph, undoable like a plot, in the folder of the Project
    /// Manager selection (#425, [`AppState::creation_folder`]): the root when
    /// nothing or several rows are selected.
    AddGraph,
    /// Adds a workbook and its initial sheet in the folder of the Project
    /// Manager selection (#425, [`AppState::creation_folder`]), the root when
    /// nothing or several rows are selected.
    AddWorkbook,
    /// Adds an empty note in the folder of the Project Manager selection
    /// (#664, [`AppState::creation_folder`]), the root when nothing or several
    /// rows are selected; the name is the first free "NoteN".
    AddNote,
    /// Adds an empty folder in `parent`, under the first free name "FolderN"
    /// among its children (#326). The File menu and the toolbar target the
    /// root; the right-click on a folder of the Project Manager targets that
    /// folder — the only gesture that creates in a subfolder.
    AddFolder {
        /// Host folder.
        parent: NodeId,
    },
    /// Selects the sheet displayed in the grid of the workbook that contains
    /// it (the workbook is deduced from the parent of `id` in the tree) — a
    /// workbook shown in its own tab `stokesforge_app::app`, selecting a sheet
    /// in one never affects that of another workbook open at the same time.
    SelectSheet(NodeId),
    /// Puts the tab of `sheet` into name editing (double-click, F2, context
    /// menu) and selects it.
    BeginRenameSheet(NodeId),
    /// Commits the name typed for `sheet`. Empty name or already taken in the
    /// workbook: the old name stays, a message explains it, no history entry.
    CommitRenameSheet {
        /// Renamed sheet.
        sheet: NodeId,
        /// Typed name.
        name: String,
    },
    /// Abandons the editing of a sheet name (Esc).
    CancelRenameSheet,
    /// Duplicates `sheet` (columns included) right after it, and shows the
    /// copy.
    DuplicateSheet(NodeId),
    /// Deletes `sheet`, without confirmation: Ctrl+Z gives it back (S-F3, #229);
    /// the message names the graphs that plotted columns of it. Refused for
    /// the last sheet of a workbook.
    DeleteSheet(NodeId),
    /// Renames a Project Manager object after in-place editing.
    RenameObject {
        id: NodeId,
        name: String,
    },
    /// Commits all the names typed during a single rename gesture.
    RenameObjects(Vec<(NodeId, String)>),
    /// Copies the selection to the system transport.
    CopyObjects(Vec<NodeId>),
    /// Cuts the selection (#423): copies it like [`Action::CopyObjects`] and
    /// marks it, so that pasting that same copy into a folder of this project
    /// **moves** it (one `MoveObjects` history entry) instead of copying it.
    CutObjects(Vec<NodeId>),
    /// Duplicates the selection in its original folders.
    DuplicateObjects(Vec<NodeId>),
    /// Pastes the system transport into a folder.
    PasteObjects {
        parent: NodeId,
        text: String,
    },
    /// Reveals the embedded workbooks referenced by this graph.
    ShowGraphData {
        graph: NodeId,
    },
    /// Reveals the workbook of the columns of a single curve (curve menu,
    /// #152): no ambiguous choice among the curves of a graph.
    ShowSeriesData {
        graph: NodeId,
        series: stokesforge_plot::SeriesRef,
    },
    /// Show Data of several curves selected together (#705): the workbooks
    /// of all of them, each once, in one history entry.
    ShowSeriesSetData {
        graph: NodeId,
        series: Vec<stokesforge_plot::SeriesRef>,
    },
    /// Deletes the selection, without confirmation: a single Ctrl+Z gives it
    /// back (S-F3, #229); the message names the graphs that used its data.
    DeleteObjects(Vec<NodeId>),
    /// Moves rows into a folder in a single undoable gesture (the drag and
    /// drop of the Project Manager, #425). `Inside` appends and leaves the order
    /// mode of the folder alone; `Before` and `AtEnd` insert and put the folder in
    /// manual order. The refusals (a folder into itself, a name already taken) are
    /// those of Cut and Paste.
    MoveObjects {
        ids: Vec<NodeId>,
        parent: NodeId,
        place: MovePlace,
    },
    /// Puts a folder back in automatic order, sorted (#425). Does nothing when it
    /// already is.
    SortFolder(NodeId),
    /// Commits the input of a cell: the text as typed, to be converted
    /// according to the column type.
    CommitCell {
        /// Target column.
        column: NodeId,
        /// Target row.
        row: usize,
        /// Typed text, not converted.
        text: String,
    },
    /// Adds a column at the end of `sheet`.
    AddColumn {
        /// Target sheet — explicit, since several workbooks can be displayed
        /// at the same time, each in its own tab.
        sheet: NodeId,
    },
    /// Adds a sheet at the end of `book`, with a name generated by
    /// `stokesforge-core` (`Command::AddWorksheet { name: None, .. }`, same
    /// convention as [`Action::AddWorkbook`] for the workbook name).
    AddWorksheet {
        /// Target workbook.
        book: NodeId,
    },
    /// Adds a column at the end of `sheet` then selects `row` in it — Tab
    /// on the last column of a data row, symmetric to
    /// [`Action::CommitCellAndAdvance`] (Enter in a cell) but for the column
    /// axis: the target column does not exist yet when the action is pushed
    /// (unlike a row, which is only an index), so the selection can only be
    /// set once the column is really created, in the handling of this action.
    AddColumnAndSelect {
        /// Target sheet.
        sheet: NodeId,
        /// Row to select in the new column.
        row: usize,
    },
    /// Adds a column at the end of `sheet` then selects `field` in it —
    /// counterpart of [`Action::AddColumnAndSelect`] on the header side: Tab
    /// commits in the Formula field (the last of the four) of the last
    /// column, for the same reason the selection can only be set once the
    /// column is really created.
    AddColumnAndSelectHeaderField {
        /// Target sheet.
        sheet: NodeId,
        /// Header field to select in the new column.
        field: HeaderField,
    },
    /// Changes the type of a column — explicit user choice from the header,
    /// destructive conversion accepted (`Column::set_column_type`,
    /// `stokesforge-core`): a non-numeric text in a column that becomes
    /// `Numeric` disappears (`NaN`), as is already the case for a direct input.
    SetColumnType {
        /// Target column.
        column: NodeId,
        /// Requested type.
        column_type: ColumnType,
    },
    /// Changes the plot role of a column (`ColumnMeta::role`) — explicit
    /// choice from the "Role" submenu of the header context menu, next to the
    /// type. For now it only affects the display (`A(x)`…) and persistence:
    /// nothing on the series resolution side reads it yet.
    SetColumnRole {
        /// Target column.
        column: NodeId,
        /// Requested role.
        role: ColumnRole,
    },
    /// Moves columns within their sheet (#319, `Move ▸` submenu of the right-click
    /// on the letters and of the Columns menu): `columns` moves to `to`, in a
    /// single undoable gesture (one `Move` entry for one column, one
    /// `MoveColumns` macro for several). No "column in use" window: a
    /// formula follows its column (#321). No effect when the gesture would
    /// change nothing (the menu entry is then greyed out). The selection stays
    /// on the moved columns.
    MoveColumns {
        /// Sheet of the columns.
        sheet: NodeId,
        /// Columns to move (the selection).
        columns: Vec<NodeId>,
        /// Where they go.
        to: crate::column_move::ColumnMove,
    },
    /// Sets the width of a grid column, in logical points (#325), at the
    /// **end** of a manual resize. A view setting, like a window's geometry:
    /// no history and no `revision` (Ctrl+Z does not undo it), saved in the
    /// `.stf` per column. Emits no command; see [`AppState::set_column_width`].
    SetColumnWidth {
        /// Resized column.
        column: NodeId,
        /// New width.
        width: f32,
    },
    /// Resets columns to the default width (#330): their key leaves the table
    /// (the grid then applies its default). Same status as `SetColumnWidth`:
    /// no history and no `revision`, no command; see
    /// [`AppState::reset_column_widths`].
    ResetColumnWidths {
        /// Target columns (a selection is handled as a whole).
        columns: Vec<NodeId>,
    },
    /// Inserts `count` rows at `at` in `sheet`.
    InsertRows {
        /// Target sheet.
        sheet: NodeId,
        /// Insertion row.
        at: usize,
        /// Number of inserted rows.
        count: usize,
    },
    /// Deletes `count` rows at `at` in `sheet`.
    DeleteRows {
        /// Target sheet.
        sheet: NodeId,
        /// First deleted row.
        at: usize,
        /// Number of deleted rows.
        count: usize,
    },
    /// Replaces the text of a note as a block (editor loses focus, like
    /// [`Action::CommitCell`] for a grid cell).
    SetNoteText {
        /// Target note.
        note: NodeId,
        /// New text.
        text: String,
    },
    /// Adds a Script Settings object with the commented example text in the
    /// folder of the Project Manager selection (#548,
    /// [`AppState::creation_folder`]); its window opens.
    AddScriptSettings,
    /// Imports a `.toml` file as a Script Settings object (#548). A text that
    /// is not exact TOML creates nothing and says why, with the line.
    ImportScriptSettings {
        /// The `.toml` file.
        path: PathBuf,
    },
    /// Writes the stored text of a Script Settings object to `path`, byte for
    /// byte (#548).
    ExportScriptSettings {
        /// The Script Settings object.
        settings: NodeId,
        /// Destination file.
        path: PathBuf,
    },
    /// Replaces the whole text of a Script Settings object (Text tab, leaving
    /// the editor): one history entry, the text kept even when it is not
    /// valid TOML (#548).
    SetScriptSettingsText {
        /// Target object.
        settings: NodeId,
        /// New text.
        text: String,
    },
    /// Changes one value of the form (#548): the text is rewritten without
    /// touching any other byte, one history entry.
    ChangeScriptSettings {
        /// Target object.
        settings: NodeId,
        /// What changes.
        change: SettingsChange,
    },
    /// Runs the script currently in the input area
    /// ([`AppState::script_source`]).
    ///
    /// **Does not block**: see the section "The Python script" at the top of
    /// this module.
    RunScript,
    /// Runs a Python file with its own folder importable (#552): File ▸ Run
    /// Script File…, the console's Run File… and a confirmed drop. Does not
    /// block, like [`Action::RunScript`]; the console text is untouched. The
    /// file is read on the detached thread, never in `dispatch`.
    RunScriptFile {
        /// The `.py` or `.pyst` file to run.
        path: PathBuf,
    },
    /// Runs the last file of the session again ("Run Again", #552). Refused
    /// with a reason until a file has been run.
    RunScriptAgain,
    /// The answer of the confirmation a dropped script asks (#552): `true`
    /// runs it, `false` (Cancel, Escape, cross) does nothing.
    ConfirmScriptDrop(bool),
    /// Asks to stop the running script. No effect if there is none.
    /// Does not block.
    InterruptScript,
    /// Commits the input of a cell (like [`Action::CommitCell`]) then, if
    /// the commit succeeded, selects the row below in `sheet` — Enter in a
    /// cell. Adds no row: a commit in the entry row ([`AppState::entry_row`])
    /// is what creates it.
    CommitCellAndAdvance {
        /// Target column.
        column: NodeId,
        /// Target row.
        row: usize,
        /// Typed text, not converted.
        text: String,
        /// Sheet whose cursor moves down.
        sheet: NodeId,
    },
    /// Clears the content of the cells currently selected in `sheet`,
    /// without shifting what follows — Backspace or Ctrl+X.
    ClearSelectedCells {
        /// Target sheet.
        sheet: NodeId,
    },
    /// Removes the formula of the columns whose Formula field is selected in
    /// `sheet` **keeping** their values (right-click, #236). The ordinary
    /// removal (field emptied) also deletes the values.
    RemoveFormulaKeepData {
        /// Target sheet.
        sheet: NodeId,
    },
    /// Same removal, for whole columns (Workbook › Columns menu, #236):
    /// columns without a formula are ignored.
    RemoveColumnsFormulaKeepData {
        /// Target columns.
        columns: Vec<NodeId>,
    },
    /// Clears the content of the cells currently selected in `sheet`
    /// **and** moves the following cells of each touched column up,
    /// independently — Delete key.
    DeleteSelectedCells {
        /// Target sheet.
        sheet: NodeId,
    },
    /// Pastes `text` from the anchor of the current selection of `sheet`
    /// — Ctrl+V. `text` is the text received from egui (`egui::Event::Paste`),
    /// that is, the content of the **system** clipboard: [`AppState::
    /// paste`] compares `text` with what it pushed to the clipboard itself
    /// ([`AppState::copy_selection`]/[`AppState::copy_full_columns`]) to
    /// decide whether to replay its internal structure or to handle `text` as
    /// external text — see the behavior matrix at the top of this
    /// module.
    Paste {
        /// Target sheet.
        sheet: NodeId,
        /// Text received from the system clipboard.
        text: String,
    },
    /// Pastes at the absolute position from the internal clipboard — Ctrl+Shift+
    /// V. `egui-winit` translates it into the **same** `egui::Event::Paste` as
    /// Ctrl+V (`is_paste_command` never tests `shift`): `stokesforge_app::app`
    /// tells them apart by reading `modifiers.shift` at the time of the event,
    /// and throws away the text carried by the event — everything here comes
    /// from the last [`AppState::copy_selection`]/
    /// [`AppState::copy_full_columns`] of this session. No effect if nothing
    /// has been copied yet.
    PasteAbsolute {
        /// Target sheet.
        sheet: NodeId,
    },
    /// Pastes `text` rotated a quarter turn (Paste Transposed, Ctrl+Alt+V,
    /// #495): the copied block (the internal copy if `text` is what we pushed
    /// to the clipboard, otherwise the outside text as a table) is transposed,
    /// then pasted like [`Action::Paste`] from the anchor: a frozen copy, values
    /// only, one undo step. `egui` sends it as the same `Event::Paste` as
    /// Ctrl+V; the grid tells them apart by `modifiers.alt`.
    PasteTransposed {
        /// Target sheet.
        sheet: NodeId,
        /// Text received from the system clipboard.
        text: String,
    },
    /// Changes the type of all the `columns` in **a single undo step**
    /// (columns menu on a multiple selection, #159).
    SetColumnsType {
        /// Target columns.
        columns: Vec<NodeId>,
        /// New type.
        column_type: ColumnType,
    },
    /// Changes the role of all the `columns` in a single undo step.
    SetColumnsRole {
        /// Target columns.
        columns: Vec<NodeId>,
        /// New role.
        role: ColumnRole,
    },
    /// Selects all the visible columns of `sheet`, header included,
    /// even without a row — Ctrl+A in the grid, Edit › Select All and corner
    /// box (#159). Pure interface state: no model, no history.
    SelectAll {
        /// Target sheet.
        sheet: NodeId,
    },
    /// Replaces the displayed long name of a column
    /// ([`stokesforge_core::ColumnMeta::long_name`]).
    SetColumnLongName {
        /// Target column.
        column: NodeId,
        /// New long name.
        text: String,
    },
    /// Replaces the displayed unit of a column
    /// ([`stokesforge_core::ColumnMeta::unit`]).
    SetColumnUnit {
        /// Target column.
        column: NodeId,
        /// New unit.
        text: String,
    },
    /// Replaces the displayed comment of a column
    /// ([`stokesforge_core::ColumnMeta::comment`]).
    SetColumnComment {
        /// Target column.
        column: NodeId,
        /// New comment.
        text: String,
    },
    /// Replaces the x' value of a column
    /// ([`stokesforge_core::ColumnMeta::x_prime`], #164): empty text =
    /// cleared; a text that is not a finite number is refused (status
    /// bar), nothing is written.
    SetColumnXPrime {
        /// Target column.
        column: NodeId,
        /// Typed value.
        text: String,
    },
    /// Replaces the formula of a column
    /// ([`stokesforge_core::ColumnMeta::formula`]) — evaluation stays that
    /// of `stokesforge_core::formula` / `stokesforge-session::actor`, outside
    /// the scope of this action. The text is typed in **letters**; it is
    /// converted into column identifiers by
    /// [`stokesforge_core::Tree::formula_keeping`] (#321, #433): the field never
    /// refuses. A text that cannot be read (unknown letter, self-reference,
    /// `#REF`, syntax error) is stored as typed, the status bar says why and the
    /// cell is framed ([`AppState::formula_issue`]); a range written with a
    /// decimal comma is rewritten and warned (S-R17).
    SetColumnFormula {
        /// Target column.
        column: NodeId,
        /// New formula in letters, or `None` for an uncomputed column.
        formula: Option<String>,
    },
    /// Imports the files to the destination chosen in the dialog.
    /// The whole batch (all sheets, all columns) fits in a single history
    /// entry.
    ImportFiles {
        /// Destination of the produced sheets.
        destination: ImportDestination,
        /// Analysis settings to apply to each file.
        recipe: stokesforge_import::ImportRecipe,
        /// Files to import, each in its own sheet.
        paths: Vec<std::path::PathBuf>,
    },
    /// Files dropped on the application (drag and drop): imported without
    /// going through the import window when they read correctly, see
    /// [`file_drop_plan`]. Same "Import" history macro as
    /// [`Action::ImportFiles`].
    DropFiles {
        /// Dropped files, in the order given by the system.
        paths: Vec<std::path::PathBuf>,
        /// Workbook under the cursor at the time of the drop, if there was one.
        target_book: Option<NodeId>,
    },
    /// Like [`Action::ImportFiles`], but the analysis of the files runs on
    /// a background thread, with progress: the interface does not freeze. The
    /// sheets are created at the end ([`AppState::poll_import`]).
    StartImport {
        /// Destination of the produced sheets.
        destination: ImportDestination,
        /// Analysis settings to apply to each file.
        recipe: stokesforge_import::ImportRecipe,
        /// Files to import.
        paths: Vec<std::path::PathBuf>,
    },
    /// Like [`Action::StartImport`], with the recipe of each file (the import
    /// screen keeps one per kind of file and per template).
    StartImportEach {
        destination: ImportDestination,
        /// Folder of the new workbooks (#537).
        folder: ImportFolder,
        each: Vec<(PathBuf, stokesforge_import::ImportRecipe)>,
        /// Refused files that were left out: the status bar says how many.
        skipped: usize,
    },
    /// Reopens the last import in the import window, to correct it: every
    /// file of the batch comes back with its own recipe. If it is still the
    /// last history entry, it is undone first.
    ReopenLastImport,
    /// Origin chooser (#490): ticks or unticks one sheet of the file at rank
    /// `file`, book `book`. A sheet with no column cannot be ticked.
    ToggleOriginSheet {
        /// Rank of the file in the chooser.
        file: usize,
        /// Rank of the book in the file.
        book: usize,
        /// Rank of the sheet in the book.
        sheet: usize,
    },
    /// Origin chooser (#537): ticks or unticks one column. A sheet and a
    /// workbook box show three states (all, none, some).
    ToggleOriginColumn {
        /// Rank of the file in the chooser.
        file: usize,
        /// Rank of the book in the file.
        book: usize,
        /// Rank of the sheet in the book.
        sheet: usize,
        /// Rank of the column in the sheet.
        column: usize,
    },
    /// Origin chooser: sets the columns from `from` to `to` (either order,
    /// both included) of one sheet: the Shift+click.
    SetOriginColumnRange {
        /// Rank of the file in the chooser.
        file: usize,
        /// Rank of the book in the file.
        book: usize,
        /// Rank of the sheet in the book.
        sheet: usize,
        /// First end of the range.
        from: usize,
        /// Second end of the range.
        to: usize,
        /// The new state of the range.
        ticked: bool,
    },
    /// Origin chooser: ticks or unticks the columns that have the long name
    /// (else the short name) of the given one, in every sheet of the file.
    SetOriginColumnInAllSheets {
        /// Rank of the file in the chooser.
        file: usize,
        /// Rank of the book of the column.
        book: usize,
        /// Rank of its sheet.
        sheet: usize,
        /// Rank of the column.
        column: usize,
        /// The new state of those columns.
        ticked: bool,
    },
    /// Origin chooser: where the workbooks go (per Origin workbook, or one).
    SetOriginWhere(OriginWhere),
    /// Origin chooser: how the Origin sheets share worksheets.
    SetOriginLayout(stokesforge_import::FilesLayout),
    /// The folder of the new workbooks, in the window that is painted (the
    /// Import window, else the Origin chooser).
    SetImportFolder(ImportFolder),
    /// Origin chooser: ticks or unticks every sheet (with columns) of a book.
    SetOriginBookTicked {
        /// Rank of the file in the chooser.
        file: usize,
        /// Rank of the book in the file.
        book: usize,
        /// The new state of its sheets.
        ticked: bool,
    },
    /// Origin chooser (#557): ticks a graph that is not wholly ticked (its
    /// plotted columns are added), unticks one that is (the columns another
    /// ticked graph uses and those ticked by hand stay).
    ToggleOriginGraph {
        /// Rank of the file in the chooser.
        file: usize,
        /// Rank of the graph in the file.
        graph: usize,
    },
    /// Origin chooser (#557): what the list shows; it hides, never unticks.
    SetOriginShow(OriginShow),
    /// Origin chooser (#556, #557): "Include the columns formulas read". On,
    /// the columns read by the formulas of the checked columns (transitively)
    /// are imported too; off, only what was checked by hand or by a graph.
    SetOriginIncludeReads(bool),
    /// Origin chooser: ticks every sheet that has columns, and every graph.
    CheckAllOriginSheets,
    /// Origin chooser: unticks every sheet.
    CheckNoOriginSheets,
    /// Origin chooser: creates the ticked workbooks and sheets, in one
    /// history entry. Nothing happens while nothing is ticked.
    ImportOrigin,
    /// Origin chooser: closes it without importing anything.
    CancelOriginImport,
    /// Window `Formulas with Different Values` (#556): ticks or unticks the
    /// formula of row `index`.
    SetOriginFormulaTick {
        index: usize,
        ticked: bool,
    },
    /// The same window: ticks or unticks every row.
    CheckAllOriginFormulas(bool),
    /// The same window, Import: runs the import with the ticked formulas.
    ImportOriginFormulas,
    /// The same window, Cancel: nothing is imported, the chooser stays open.
    CancelOriginFormulas,
    /// Opens the "Note" window of `column` (#565): its read-only metadata and
    /// the free note — click on the "Metadata" row of the header, or "Show
    /// Metadata" in the right-click of a column.
    ViewColumnMetadata {
        /// Column whose metadata is viewed.
        column: NodeId,
    },
    /// Closes the metadata window.
    CloseColumnMetadata,
    /// Opens the "Results of <column>" window (#564), or shows `column` in it
    /// when it is already open: click on the Results row of the header.
    ViewColumnResults {
        /// Column whose results are viewed.
        column: NodeId,
    },
    /// Closes the column-results window.
    CloseColumnResults,
    /// Writes the free note of `column` (#565), one undoable entry; nothing if
    /// the text is unchanged.
    SetColumnNote {
        /// Column whose note is written.
        column: NodeId,
        /// The whole new text of the note.
        note: String,
    },
    /// Opens the window of the last 50 status bar messages (S-M6).
    OpenStatusHistory,
    /// Closes the message history window.
    CloseStatusHistory,
    /// Opens the list of the project's low R² by type (badge, #290).
    OpenLowR2List,
    /// Closes this list.
    CloseLowR2List,
    /// Stops the background import after the current file (#232, S-P2): nothing
    /// is created.
    StopImport,
    /// Stops the running formula recalculation (#239, S-P2): the command that
    /// triggered it is undone, as by Ctrl+Z.
    StopRecalc,
    /// Stops waiting for the document to take the graph sent (#628, S-P2): the
    /// update is withdrawn, the close that waited is cancelled, the work stays.
    StopObjectSend,
    /// Ouvre Help › Keyboard Shortcuts (#231, S-K5).
    OpenKeyboardShortcuts,
    /// Opens the **Formula Functions** window from the "?" of the F(x)= cell
    /// (#402): the functions of a formula, one family at a time. Opens on the
    /// first family.
    OpenFormulaFunctions,
    /// Shows another family (index into `formula_help::groups()`).
    SelectFormulaFunctionsFamily(usize),
    CloseFormulaFunctions,
    /// Closes the keyboard shortcuts window.
    CloseKeyboardShortcuts,
    /// Opens Help > About StokesForge (#382).
    OpenAbout,
    /// Closes the About window.
    CloseAbout,
    /// About window, Copy: offers the version line to the clipboard (#382).
    CopyVersionLine,
    /// Ouvre File › Preferences (#148).
    OpenPreferences,
    /// Closes the preferences window.
    ClosePreferences,
    /// Opens the analysis window (#181) on the selected Y columns of
    /// `sheet`, each with the nearest X to its left. Nothing opens
    /// without a Y column.
    OpenAnalysis {
        /// The operation family and the pre-chosen method.
        preset: crate::analysis::Preset,
        /// Sheet containing the columns.
        sheet: NodeId,
        /// Columns selected at the time of the gesture.
        columns: Vec<NodeId>,
    },
    /// Opens the analysis on the exact pairs of the graph and its view framing.
    OpenGraphAnalysis {
        preset: crate::analysis::Preset,
        graph: NodeId,
        series: Vec<stokesforge_plot::SeriesRef>,
        spec: Box<PlotSpec>,
    },
    /// Opens the analysis on **rows** `(sheet, row)` (#253, 0 = the
    /// first): the linked transposed sheet is created or completed, in a
    /// single undoable group with the computation, then the window opens on its
    /// columns.
    OpenRowAnalysis {
        /// The operation family and the pre-chosen method.
        preset: crate::analysis::Preset,
        /// The target rows.
        rows: Vec<(NodeId, usize)>,
    },
    /// Updates a transposed sheet from its source (#253); asks for
    /// confirmation if edited values would be overwritten.
    RecalculateTranspose {
        /// The transposed sheet.
        sheet: NodeId,
    },
    /// Answer to this confirmation (`true`: overwrite and update).
    ConfirmTransposeRelink(bool),
    /// Answer to "Follow row numbers instead" after a transposition refused by
    /// its X values (#784).
    ConfirmFollowRows(bool),
    /// Chooses what the columns of a transposed sheet follow (#784).
    SetTransposeFollow {
        /// Transposed sheet.
        sheet: NodeId,
        /// The new mode.
        follow: stokesforge_core::FollowMode,
    },
    /// Checks or unchecks "Recalculate automatically" on a transposed sheet
    /// (#463). Checking can be refused: the status bar says why.
    SetTransposeAuto {
        /// The transposed sheet.
        sheet: NodeId,
        /// The new state of the box.
        auto: bool,
    },
    /// Reopens one of the last analyses run (#249) on the current
    /// selection: the window opens with its settings; with `run` (Ctrl+click)
    /// it is run at once if nothing is missing.
    OpenRecentAnalysis {
        /// Rank in [`AppState::analysis_recent`], 0 for the most recent.
        index: usize,
        run: bool,
        target: crate::analysis::RecentTarget,
    },
    /// "Restore Original Data" (#248): gives back to the columns that a correction
    /// replaced their earlier values, overwrites the input made since;
    /// `Ctrl+Z` undoes. Carries the trace of the correction (Results row).
    RestoreOriginalData(NodeId),
    /// Reopens an existing calculation in the analysis window.
    EditCalculation(NodeId),
    /// End of a handle drag on the graph (#199): the calculation receives the
    /// new position, in **one** history entry (`UpdateCalculation`).
    MoveCalculationHandle {
        calculation: NodeId,
        slot: crate::analysis::HandleSlot,
        x: f64,
        y: f64,
    },
    /// "Pick in Workbook" (#630): the analysis window steps aside and the
    /// person clicks the auxiliary column in any workbook.
    StartAuxPick,
    /// "Pick in Workbook" on a row of a linear combination (#644): the same
    /// mode, filling that row.
    StartReferencePick(usize),
    /// A plain click on a column while picking: it is the selection alone, if
    /// acceptable, and the anchor.
    SelectPickColumn(NodeId),
    /// A Ctrl+click while picking the references of a linear combination
    /// (#644): the column joins or leaves the selection, in any workbook.
    TogglePickColumn(NodeId),
    /// A Shift+click while picking the references of a linear combination
    /// (#644): the range from the anchor, resolved in the state, to this column.
    ExtendPickRange(NodeId),
    /// A drag across the column letters while picking the references of a
    /// linear combination (#644): the columns from `from` (where the press
    /// began) to `to` are the selection, confirmed by "Use These Columns".
    SelectPickRange {
        from: NodeId,
        to: NodeId,
    },
    /// "Use This Column": the selection fills the field, the pick ends.
    ConfirmPick,
    /// A double click on a column letter while picking: that column, at once.
    PickColumnNow(NodeId),
    /// Esc while picking: the pick ends, the analysis window comes back as it was.
    CancelPick,
    /// Closes the analysis window without saving anything.
    CloseAnalysis,
    /// Commits the analysis window: a new or modified calculation, a single
    /// history entry.
    ApplyAnalysis,
    /// Answer to the replacement of a source plotted by several curves.
    ConfirmAnalysisReplacement(bool),
    /// Recalculates calculations, outside history; empty list: all the stale
    /// calculations.
    RecalculateCalculations(Vec<NodeId>),
    /// Removes a calculation and lets its columns become ordinary.
    DetachCalculation(NodeId),
    /// Asks to delete a calculation: opens the confirmation.
    RequestDeleteCalculation(NodeId),
    /// Answer to the confirmation of [`Action::RequestDeleteCalculation`].
    ConfirmDeleteCalculation(CalculationDelete),
    /// Answer to the confirmation of a graph export that shows series that
    /// are not up to date (#198, mockup M9 a).
    ConfirmStaleExport(StaleExport),
    /// Closes the "Column in use" window without doing anything (#306).
    CloseColumnUse,
    /// Answer to the Ctrl+Shift+C question on columns with a formula (#306).
    ConfirmFullColumnsCopy(FullColumnsCopy),
    /// Undoes the deletion that the "Column in use" window just reported (#306).
    UndoColumnUse,
    /// Creates a graph from the selected columns of a workbook sheet —
    /// context menu of the column header. The new graph is added in the same
    /// parent folder as the workbook ([`Command::
    /// AddGraph`]), with one series per column of role
    /// [`stokesforge_core::ColumnRole::Y`] among `columns`, paired with the
    /// nearest X column to its left in the sheet (see [`AppState::
    /// plot_columns`] for the full rule). Sends no command if
    /// `columns` contains no Y: no empty graph.
    PlotColumns {
        /// Sheet containing the columns.
        sheet: NodeId,
        /// Columns selected at the time of the gesture.
        columns: Vec<NodeId>,
        /// Plot type requested for each created series.
        plot_type: PlotType,
    },
    /// Adds series to an existing graph, built from workbook
    /// columns — same X/Y pairing rule as
    /// [`Action::PlotColumns`], but by rereading the current
    /// [`stokesforge_plot::PlotSpec`] of the graph rather than creating a new one
    /// ([`Command::SetPlotSpec`]). Serves the drag of a column selection
    /// to a graph (#160): a single undo step.
    AddSeriesToGraph {
        /// Target graph.
        graph: NodeId,
        /// Target layer, by its index in the graph. The drop passes the
        /// active layer of the graph (#161). The Y2 columns go to the
        /// second layer overlaid on this one (#167), created if needed.
        panel: usize,
        /// Columns to add as series.
        columns: Vec<NodeId>,
        /// Plot type requested for each new series; `None` takes
        /// that of the target layer (see [`panel_plot_type`]).
        plot_type: Option<PlotType>,
    },
    /// Plots whole **rows** of a sheet to a graph (#166):
    /// one series per row, whose points are the values of the row in
    /// the columns that carry an x', placed according to that x' (the special
    /// x' row plays the role of a second X). `axis` says where: see [`RowAxis`]. A
    /// single undo step, new layer included.
    AddRowsToGraph {
        /// Target graph.
        graph: NodeId,
        /// Target layer (the active layer, #161).
        panel: usize,
        /// Sheet the rows come from.
        sheet: NodeId,
        /// Plotted rows (0 = the first).
        rows: Vec<usize>,
        /// X axis of the series.
        axis: RowAxis,
    },
    /// Creates a graph that plots whole **rows** of a sheet (Plot
    /// menu of a row selection, #166): one series per row, against the
    /// x' of the columns. Refused without an x' column. A single undo step.
    PlotRows {
        /// Sheet the rows come from.
        sheet: NodeId,
        /// Plotted rows (0 = the first).
        rows: Vec<usize>,
        /// Plot type of each series.
        plot_type: PlotType,
    },
    /// Answer to the question of [`RowAxis::Ask`]: `Some` chooses the axis,
    /// `None` abandons the drop.
    ConfirmRowDrop(Option<RowAxis>),
    /// Adds to a graph a layer overlaid on that of `panel` (#167), in the
    /// manner of Origin's "New Layer (Axes)": `x_top` shows its X axis
    /// at the top, `y_right` its Y axis on the right, each with its own scale; an
    /// axis not shown follows that of the covered layer. A single undo
    /// step.
    AddLayer {
        /// Target graph.
        graph: NodeId,
        /// Layer (ordinary or overlaid) whose base layer is covered.
        panel: usize,
        /// X axis of the new layer at the top, with its own scale.
        x_top: bool,
        /// Y axis of the new layer on the right, with its own scale.
        y_right: bool,
    },
    /// Adds an empty cell (a new layer in the grid of the graph) beside the cell
    /// of layer `panel` (#357): to its right or below it. The cells of the
    /// same row (or column) after it move one step. With `columns` (a drop
    /// on the edge of the figure), the series they plan go in the new cell,
    /// their Y2-Y4 on its role layers. A single undo step.
    AddCell {
        /// Target graph.
        graph: NodeId,
        /// Layer (ordinary or overlaid) whose cell is the reference.
        panel: usize,
        /// Where the new cell goes.
        side: CellSide,
        /// Dragged columns; empty for the menu.
        columns: Vec<NodeId>,
    },
    /// [`Action::AddCell`] by **grid position** (#503): the new column (row)
    /// opens beside the cell `(row, column)` of a regular grid, whether a graph
    /// or a hole is there. What a drop on an edge band or a line sends: the
    /// zone is a position, not a graph. One undo step.
    AddCellAt {
        /// Target graph.
        graph: NodeId,
        /// Row of the reference position.
        row: usize,
        /// Column of the reference position.
        column: usize,
        /// Which side of it the new cell goes.
        side: CellSide,
        /// Dragged columns; empty for none.
        columns: Vec<NodeId>,
    },
    /// Sets the frame (plot area) width of grid column `index` or the frame
    /// height of grid row `index` of the graph, in points (#394). The one path
    /// of the size fields of Graph Properties and of a drag handle on the outer
    /// edge of a cell: the other columns and rows keep their frame, the axis
    /// bands and the title band are added around, so the figure grows or
    /// shrinks by the difference. A graph without stored frames is first given
    /// the ones it is drawn with. A single undo step
    /// ([`PlotEditKind::ResizeCell`]); nothing sent if the size is already
    /// that one or the index is outside the grid.
    SetFrameSize {
        /// Target graph.
        graph: NodeId,
        /// Frame width of a column or frame height of a row.
        axis: stokesforge_core::compose::FrameAxis,
        /// Grid column or row.
        index: usize,
        /// The new size, in points; brought into the bounds.
        size: f64,
    },
    /// Sets the frame width of every column and the frame height of every row
    /// of a regular grid in one go, as one undo step (#426): what a drag of an
    /// internal boundary or corner in the Page Layout Mode commits. The vectors
    /// are the whole grid; their lengths must match it, else nothing is sent.
    /// Each size is brought into the bounds of [`Action::SetFrameSize`].
    SetGridFrames {
        /// Target graph.
        graph: NodeId,
        /// Frame width of every column, in points.
        widths: Vec<f64>,
        /// Frame height of every row, in points.
        heights: Vec<f64>,
        /// The whole figure was scaled (history kind `ResizeFigure`), else a
        /// boundary or a corner was pulled (`ResizeCell`).
        figure: bool,
        /// The empty space around the grid after an outer edge was pulled
        /// (#505); `None` leaves it as it is.
        slack: Option<stokesforge_plot::GridSlack>,
    },
    /// Fits the page of a graph to its layers (#505): on a Regular Grid the
    /// empty space around the grid is cleared, in Free the page becomes the
    /// bounding box of the graphs (margins included). One undo step
    /// ([`PlotEditKind::FitPage`]); nothing sent, no undo step, when there is
    /// nothing to fit. The size lock follows the new figure.
    FitPageToLayout {
        /// Target graph.
        graph: NodeId,
    },
    /// Fits the layout of a graph to its page (#505, K1), the inverse of
    /// [`Action::FitPageToLayout`]: the graphs scale to fill the page, which
    /// keeps its size. Regular Grid: one factor per axis, bands frozen, the
    /// empty space around the grid goes to zero; Free: the graph boxes are
    /// scaled from their bounding box to the page. The padlock of Figure size
    /// plays no part: always one factor per axis. One undo step
    /// ([`PlotEditKind::FitLayout`]); nothing sent, no undo step, when there is
    /// nothing to do.
    FitLayoutToPage {
        /// Target graph.
        graph: NodeId,
    },
    /// Moves a graph (the cell of layer `panel`, overlays included) on a
    /// regular grid (#491): what a drag inside a graph, or an arrow key, commits
    /// in the Page Layout Mode. To a cell (swap if occupied, a hole accepted) or
    /// into a new column or row beside another cell
    /// ([`stokesforge_core::compose::move_cell`]); a column or row left empty
    /// disappears with its size. Layer numbers do not change. One undo step
    /// ([`PlotEditKind::MoveLayer`]); nothing sent on free placement, for a
    /// missing layer or cell, or when nothing changes. A graph without stored
    /// frames is first given the ones it is drawn with.
    MoveGridCell {
        /// Target graph.
        graph: NodeId,
        /// A layer of the moved cell.
        panel: usize,
        /// Where it goes.
        target: stokesforge_core::compose::MoveTarget,
    },
    /// Sets several frames of a free graph and its page in one go: what a
    /// gesture of the Page Layout Mode commits (#426). Each `(base layer,
    /// frame)` is stored as given (brought into bounds, stacking key kept);
    /// `page`, when `Some`, becomes the page of the graph (it grows when a
    /// gesture pushes a graph past it, #512). One undo step with the label of
    /// the gesture, **even when the page grows**:
    /// [`PlotEditKind::ResizeLayer`] when a frame size changes, else
    /// [`PlotEditKind::MoveLayer`] (the typed Figure size has its own action,
    /// [`Action::SetFreeFigure`]). Nothing sent on the grid, for a missing
    /// layer or when nothing changes.
    SetFreeLayout {
        /// Target graph.
        graph: NodeId,
        /// New frame of each moved or resized layer, by base layer.
        frames: Vec<(usize, FreeFrame)>,
        /// The new page, if the gesture holds one.
        page: Option<FreePage>,
    },
    /// The typed Figure size of a free graph (#512): the frames scaled with the
    /// new page, one undo step labelled [`PlotEditKind::ResizeFigure`] when the
    /// page size changes. [`Action::SetFreeLayout`] never takes that label (a
    /// gesture keeps its own, even when it grows the page). Nothing sent on
    /// the grid, for a missing layer or when nothing changes.
    SetFreeFigure {
        /// Target graph.
        graph: NodeId,
        /// New frame of each scaled layer, by base layer.
        frames: Vec<(usize, FreeFrame)>,
        /// The new page.
        page: FreePage,
    },
    /// Puts the cell of layer `panel` in front of the others in free placement
    /// (#398); an overlay layer acts on its base. Layer numbers are kept. One
    /// undo step ([`PlotEditKind::BringLayerToFront`]); nothing sent on the
    /// grid or when the cell is already in front.
    BringLayerToFront {
        /// Target graph.
        graph: NodeId,
        /// Layer under the click.
        panel: usize,
    },
    /// Puts the cell of layer `panel` behind the others (#398); see
    /// [`Action::BringLayerToFront`] ([`PlotEditKind::SendLayerToBack`]).
    SendLayerToBack {
        /// Target graph.
        graph: NodeId,
        /// Layer under the click.
        panel: usize,
    },
    /// Sets the background of the cell of layer `panel` in free placement
    /// (#398): empty = Auto, else a color. One undo step
    /// ([`PlotEditKind::LayerBackground`]); nothing sent on the grid, for an
    /// unreadable color or when it is already that one.
    SetLayerBackground {
        /// Target graph.
        graph: NodeId,
        /// Layer of the cell.
        panel: usize,
        /// `#RRGGBB[AA]` or empty for Auto.
        color: String,
    },
    /// Arranges the layers of a free graph (#398, L4, L5): `active` is the
    /// reference, `extra` the other selected layers (Shift + click); with
    /// fewer than two distinct cells selected, every cell of the graph
    /// follows the active one. One undo step ([`PlotEditKind::AlignLayers`],
    /// [`PlotEditKind::MatchLayerSize`] or [`PlotEditKind::DistributeLayers`]);
    /// nothing sent on the grid, when nothing moves, or for a distribution of
    /// fewer than three cells.
    ArrangeLayers {
        /// Target graph.
        graph: NodeId,
        /// Reference layer.
        active: usize,
        /// The other selected layers.
        extra: Vec<usize>,
        /// What to do.
        arrange: LayerArrange,
    },
    /// Switches a graph between the regular grid (`free = false`) and free
    /// placement (#398), as Graph Properties does. One undo step
    /// ([`PlotEditKind::LayerPlacement`]); nothing sent when the graph is
    /// already in that placement or the conversion is refused.
    SetLayerPlacement {
        /// Target graph.
        graph: NodeId,
        /// `true` for free placement.
        free: bool,
    },
    /// Sets the total width or height of the image of a graph, the plot areas
    /// following in proportion (#426): what the figure size fields of the Page
    /// Layout Mode strip commit on a regular grid
    /// ([`crate::frame_sizes::set_total_in_draft`]). With `ratio` (height /
    /// width), the other axis follows. One undo step
    /// ([`PlotEditKind::ResizeFigure`]); nothing sent on a free graph (it has
    /// [`Action::SetFreeLayout`]), for a value the axes cannot fit or when
    /// nothing changes.
    SetFigureTotal {
        /// Target graph.
        graph: NodeId,
        /// The axis typed.
        axis: stokesforge_render::pipeline::SizeAxis,
        /// The new size, in points; brought into what the axes allow.
        target: f64,
        /// Height / width to keep, with the lock closed.
        ratio: Option<f64>,
    },
    /// Sets "Figure size = Fixed" (`true`) or "Grows with the axes" of a graph
    /// (#426): the same setter as Graph Properties. One undo step; nothing sent
    /// when it is already so.
    SetFigureFixed {
        /// Target graph.
        graph: NodeId,
        /// Fixed (`true`) or grows with the axes.
        fixed: bool,
    },
    /// Closes or opens the lock between the width and the height of a graph's
    /// image (#407, #426). Session state of the graph, shared by Graph
    /// Properties and the Page Layout Mode strip: no command, no history, no
    /// `.stf`.
    SetSizeLock {
        /// Target graph.
        graph: NodeId,
        /// `None` opens the lock.
        lock: Option<crate::frame_sizes::SizeLock>,
    },
    /// Sets the unit in which the sizes of a graph are shown and typed (#394).
    /// Application preference: no command, no history, no `.stf`.
    SetLengthUnit(crate::length_unit::LengthUnit),
    /// Opens or closes the panel; a user preference, outside history.
    SetObjectManagerOpen(bool),
    /// Lists or hides the scales (axes) in the Object Manager (#111).
    SetObjectManagerShowScales(bool),
    /// Lists or hides the "Objects" group (free objects) in the Object Manager.
    SetObjectManagerShowObjects(bool),
    /// The "Show Titles and Legend" toggle of the Object Manager (#738).
    SetObjectManagerShowTitles(bool),
    /// Initial fold state of a family, outside project and history (#139).
    SetObjectManagerGroupOpen {
        group: ObjectManagerGroup,
        open: bool,
    },
    /// Restores the initial values without erasing the current fold states.
    ResetObjectManagerSettings,
    /// Visibility of a content or of a set of contents (#81–82).
    SetPlotVisibility {
        graph: NodeId,
        target: crate::object_manager::VisibilityTarget,
        visible: bool,
    },
    /// Closes or reopens the frame of a layer (#344): a single history
    /// entry, which Undo reverts as a block.
    SetClosedFrame {
        graph: NodeId,
        panel: usize,
        closed: bool,
    },
    /// Removes a content from the graph through the same path from menu and tree.
    RemovePlotObject {
        graph: NodeId,
        target: crate::object_manager::VisibilityTarget,
    },
    /// Removes several contents of one kind at once (#705): free texts,
    /// shapes, series groups or series, one history entry whatever their
    /// number. Each list is emptied from its highest index down, groups by
    /// id, so that a removal never shifts a target still to remove.
    RemovePlotObjects {
        graph: NodeId,
        targets: Vec<crate::object_manager::VisibilityTarget>,
    },
    /// Shows or hides several contents at once (#705): one history entry,
    /// every target gets the same state.
    SetPlotVisibilitySet {
        graph: NodeId,
        targets: Vec<crate::object_manager::VisibilityTarget>,
        visible: bool,
    },
    /// Sets several free texts and shapes in one model change (#705): the
    /// drag of a selection of objects, **one** history entry whatever their
    /// number, like [`Action::SetAnnotation`] for one.
    SetFreeObjects {
        graph: NodeId,
        annotations: Vec<(AnnotationRef, Box<AnnotationSpec>)>,
        shapes: Vec<(ShapeRef, Box<ShapeSpec>)>,
    },
    /// "Move with Data" (#775) on free texts and shapes: back on the data, or
    /// fixed to the plot frame, each drawn where it is now. `transforms` are
    /// the layers as drawn on screen, zoom included. One history entry; an
    /// object with no value on the other side stays and the status says so.
    SetMoveWithData {
        graph: NodeId,
        targets: Vec<crate::object_manager::VisibilityTarget>,
        move_with_data: bool,
        transforms: Vec<(usize, stokesforge_render::PanelTransform)>,
    },
    /// Places a series in a container (drag and drop): alone (`group`
    /// `None`) or in a group, at this rank of this container — see
    /// `PanelSpec::place_series`. A single history entry per gesture,
    /// whether it reorders, moves into a group or moves out of one.
    PlaceSeries {
        graph: NodeId,
        source: stokesforge_plot::SeriesRef,
        /// The other series of the block dragged with `source` (#705), of
        /// the same layer: all are gathered in list order at the same place,
        /// `position` counted without any of them. Empty: `source` alone.
        also: Vec<usize>,
        group: Option<u32>,
        position: usize,
    },
    /// Places a series group at rank `position` among the slots of
    /// its layer (drag and drop).
    PlaceSeriesGroup {
        graph: NodeId,
        group: stokesforge_plot::SeriesGroupRef,
        /// The other groups of the block dragged with `group` (#705), of the
        /// same layer: all are gathered in list order at the same slot,
        /// `position` counted without any of them. Empty: `group` alone.
        also: Vec<u32>,
        position: usize,
    },
    /// Moves several series groups of a layer up or down one slot together
    /// (#705), one history entry; nothing moves if one of them cannot.
    MoveGroupsBlock {
        graph: NodeId,
        panel: usize,
        groups: Vec<u32>,
        up: bool,
    },
    /// Puts a free text or a shape back at rank `index` of its category, in
    /// its layer (drag and drop): the order of the objects is the
    /// stacking order.
    ReorderObject {
        graph: NodeId,
        target: crate::object_manager::VisibilityTarget,
        /// The other objects of the block dragged with `target` (#705), of
        /// the same category and layer: all are gathered in list order at
        /// `index`, counted without any of them. Empty: `target` alone, at
        /// its final rank `index`.
        also: Vec<usize>,
        index: usize,
    },
    /// Moves several series of a layer up or down one step together (#705),
    /// one history entry; nothing moves if one of them cannot.
    MoveSeriesBlock {
        graph: NodeId,
        panel: usize,
        sources: Vec<usize>,
        up: bool,
    },
    /// Removes several series of a layer at once (#705): one history entry.
    RemoveSeriesSet {
        graph: NodeId,
        panel: usize,
        sources: Vec<usize>,
    },
    /// Shows or hides several series of a layer at once (#705): one history
    /// entry, every series gets the same state.
    SetSeriesSetVisibility {
        graph: NodeId,
        panel: usize,
        sources: Vec<usize>,
        visible: bool,
    },
    /// Lists or unlists the lines of several curves in the legend (#757), the
    /// curves staying on the graph: one history entry, every curve gets the
    /// same state.
    SetSeriesLegendShown {
        graph: NodeId,
        series: Vec<stokesforge_plot::SeriesRef>,
        shown: bool,
    },
    /// Moves a series up or down one step (#197): it stays in its
    /// group, or jumps over a whole group.
    MoveSeries {
        graph: NodeId,
        series: stokesforge_plot::SeriesRef,
        up: bool,
    },
    /// Moves a series group up or down as a block (#197).
    MoveSeriesGroup {
        graph: NodeId,
        group: stokesforge_plot::SeriesGroupRef,
        up: bool,
    },
    /// Names a series group; an empty name gives back the automatic
    /// name (#197).
    RenameSeriesGroup {
        graph: NodeId,
        group: stokesforge_plot::SeriesGroupRef,
        name: String,
    },
    /// Gathers several single series of a layer into one new series group
    /// (#720): one history entry. `sources` are ranks in the layer, in any
    /// order (sorted here); a series already in a group is taken out of it.
    GroupSeries {
        graph: NodeId,
        panel: usize,
        sources: Vec<usize>,
    },
    /// Dissolves a series group: its series stay, plain, with their
    /// style (#197). Deleting the group and its series goes through
    /// [`Action::RemovePlotObject`].
    UngroupSeries {
        graph: NodeId,
        group: stokesforge_plot::SeriesGroupRef,
    },
    /// Properties on the exact series or layer.
    OpenObjectProperties {
        graph: NodeId,
        target: crate::object_manager::VisibilityTarget,
    },
    /// Replaces the [`PlotSpec`] of a graph as a block — properties
    /// window of a graph ([`Command::SetPlotSpec`]). Pushed when a
    /// draft is committed ([`AppState::commit_plot_edit`]), never on
    /// each keystroke or each pixel of a drag: see the top-level doc of
    /// [`PlotEdit`].
    SetPlotSpec {
        /// Target graph.
        graph: NodeId,
        /// New description of the graph.
        spec: PlotSpec,
    },
    /// Applies the checked `families` of `theme` to every graph of `graphs`
    /// as **one** undo step: one [`Command::SetPlotSpec`] per graph that
    /// changes, inside one `ApplyTheme` macro (#538). A node that is not a
    /// graph is skipped, a graph the theme would not change adds nothing, and
    /// no history entry is made when no graph changes.
    ApplyTheme {
        /// The theme to apply (a snapshot: editing a theme later changes no
        /// graph).
        theme: stokesforge_plot::GraphTheme,
        /// Families to copy.
        families: stokesforge_plot::ThemeFamilies,
        /// Target graphs.
        graphs: Vec<NodeId>,
        /// A graph with fewer layers than the theme gets empty layers up to
        /// the theme's count; off, only its existing layers are styled.
        add_missing_layers: bool,
    },
    /// Applies the theme `theme` to `graphs` (#635): its parts, as **one**
    /// `ApplyTheme` history step that copies the theme into the file once and
    /// writes each graph with its link. Nothing is written when nothing
    /// changes.
    ApplyThemeToGraphs {
        /// The theme.
        theme: crate::themes::ThemeKey,
        /// Target graphs (what is not a graph is skipped).
        graphs: Vec<NodeId>,
    },
    /// Applies the theme `theme` into the draft of Graph Properties on
    /// `graph` (#635): the file copy joins the window's macro, so Cancel takes
    /// it back.
    ApplyThemeIntoDraft {
        /// The theme.
        theme: crate::themes::ThemeKey,
        /// The graph being edited.
        graph: NodeId,
    },
    /// Save `graph` as the theme `name` with the ticked `parts` (#635). A new
    /// name makes a User theme; an existing one replaces only the ticked parts.
    SaveGraphAsTheme {
        /// The graph.
        graph: NodeId,
        /// Name of the theme.
        name: String,
        /// The parts to save.
        parts: stokesforge_plot::ThemeParts,
    },
    /// Renames a theme of the file or of the user (a software theme keeps its
    /// name) (#635).
    RenameThemeKey {
        /// The theme.
        theme: crate::themes::ThemeKey,
        /// The new name.
        name: String,
    },
    /// Deletes a theme of the file or of the user, or restores an edited
    /// software theme (#635).
    DeleteThemeKey {
        /// The theme.
        theme: crate::themes::ThemeKey,
    },
    /// Chooses the theme new graphs start with, `None` for no theme (#635).
    SetDefaultThemeKey(Option<crate::themes::ThemeKey>),
    /// Copy Theme (#541): the style of `graph` goes to the app's own theme
    /// clipboard (Ctrl+C still copies the graph itself).
    CopyTheme {
        /// The graph whose style is copied.
        graph: NodeId,
    },
    /// Paste Theme (#541): the Style and Size families of the copied theme go
    /// to the graphs among `graphs`, one undo step, no window. Nothing happens
    /// when no theme was copied.
    PasteTheme {
        /// The target graphs (anything else is skipped).
        graphs: Vec<NodeId>,
    },
    /// Opens the Apply Theme window on the graphs among `graphs` (#541).
    OpenApplyTheme {
        /// The target graphs (anything else is skipped; none: nothing opens).
        graphs: Vec<NodeId>,
    },
    /// Closes the Apply Theme window without applying (Cancel, Esc).
    CloseApplyTheme,
    /// Apply in the Apply Theme window (#541): one undo step, the use of the
    /// theme counted, the window closed.
    ConfirmApplyTheme,
    /// Opens the Save <Graph> as Theme window on `graph` (#635), preset on the
    /// theme `theme` (its name, its parts) when one is given.
    OpenSaveTheme {
        /// The graph whose style will be saved.
        graph: NodeId,
        /// The selected theme the window starts from.
        theme: Option<crate::themes::ThemeKey>,
    },
    /// Closes the Save window without saving.
    CloseSaveTheme,
    /// Opens the Rename window on a file or user theme (#635).
    OpenRenameTheme {
        /// The theme to rename (a software theme is refused).
        theme: crate::themes::ThemeKey,
    },
    /// Closes the Rename window without renaming.
    CloseRenameTheme,
    /// Delete in the Apply Theme window (#635): a file theme at once (one undo
    /// step), a user theme after its confirmation (the library has no
    /// history), the edit of a software theme is its Restore original.
    DeleteTheme {
        /// The theme to delete.
        theme: crate::themes::ThemeKey,
    },
    /// The user answers « Delete » to the confirmation of a user theme.
    ConfirmDeleteTheme,
    /// The user answers « Cancel » to the confirmation of a user theme.
    CancelDeleteTheme,
    /// Chooses a theme in the Apply Theme window: nothing is applied yet.
    SelectTheme {
        /// The theme.
        theme: crate::themes::ThemeKey,
    },
    /// Ticks or unticks a graph in the Apply Theme window.
    TickThemeGraph {
        /// The graph.
        graph: NodeId,
        /// Ticked or not.
        on: bool,
    },
    /// Ticks exactly these graphs in the Apply Theme window.
    TickThemeGraphs {
        /// The graphs.
        graphs: Vec<NodeId>,
    },
    /// Opens (or brings to the wanted tab) the properties window of the
    /// graph `graph` — right-click on a graph component, or the
    /// "Graph" menu. `axis` chooses the axis shown by the "Axes" tab
    /// (`None`: keep the one already chosen).
    OpenPlotSettings {
        /// Target graph.
        graph: NodeId,
        /// Tab to show.
        tab: PlotSettingsTab,
        /// Axis to show in the "Axes" tab.
        axis: Option<PlotAxis>,
        /// Sub-tab of the axis page (`None`: Scale).
        section: Option<AxisSection>,
    },
    /// Saves a color for `usage`, in the project (undoable command
    /// [`Command::SetSavedColors`]) or for the user (configuration file,
    /// [`crate::user_colors`], outside history).
    SaveColor {
        /// Usage: curves, text or backgrounds.
        usage: ColorUsage,
        /// Color `#RRGGBB` or `#RRGGBBAA`.
        color: String,
        /// Where to save it.
        target: SaveTarget,
    },
    /// Removes a saved color — counterpart of [`Action::SaveColor`].
    RemoveSavedColor {
        /// Usage: curves, text or backgrounds.
        usage: ColorUsage,
        /// Color to remove.
        color: String,
        /// Where to remove it from.
        target: SaveTarget,
    },
    /// Saves a color gradient (#178) under `name`, in the project (undoable command
    /// [`Command::SetSavedColors`]) or for the user; a color gradient of the
    /// same name is replaced.
    SaveGradient {
        /// Name chosen by the user.
        name: String,
        /// `#RRGGBB` stops, at least two.
        stops: Vec<String>,
        /// Where to save it.
        target: SaveTarget,
    },
    /// Deletes the saved color gradient `name` — counterpart of
    /// [`Action::SaveGradient`].
    RemoveSavedGradient {
        /// Name of the color gradient.
        name: String,
        /// Where to delete it from.
        target: SaveTarget,
    },
    /// Opens a native file picker on a separate thread (issue #192);
    /// the window intercepts it, `AppState::dispatch` does nothing.
    PickFile(crate::file_picker::PickRequest),
    /// Exports a graph as SVG, PDF or PNG (issue #34), the format read from
    /// the extension of `path` (`.svg` if it is missing).
    ///
    /// `spec` is the spec **already framed** by the view — the current zoom,
    /// `GraphView::framed_spec`: the export shows what you see. The model
    /// is not touched, so no command (a zoom cannot be undone, nor can an
    /// export).
    ExportGraph {
        /// File to write.
        path: PathBuf,
        /// Framed spec to export.
        spec: Box<PlotSpec>,
        /// Graph whose data travel in the file (#576, `Include data`); only
        /// SVG and PNG can carry them.
        data: Option<NodeId>,
    },
    /// Opens the **Export Graph** window (#576): format and `Include data`,
    /// before the file picker. `spec` is the framed spec of the view.
    AskExportGraph {
        /// Graph to export.
        graph: NodeId,
        /// Framed spec to export.
        spec: Box<PlotSpec>,
    },
    /// Closes the **Export Graph** window.
    CloseExportGraph,
    /// Copies the graph to an external application (issue #149): SVG, PNG
    /// then PDF of the **same** figure, offered together to the system
    /// clipboard — the receiving application chooses.
    ///
    /// Like [`Action::ExportGraph`], `spec` is the spec **already framed** by the
    /// view (`GraphView::framed_spec`) and the model is not touched: no
    /// command, no history. The action prepares the bytes
    /// ([`AppState::take_figure_clipboard`]); the window offers them
    /// to the system, because only it knows its display.
    CopyGraphFigure {
        /// The graph whose figure is copied: when the reopenable-graph box is ticked in
        /// Preferences › Export, its data travel too, in a LibreOffice object
        /// (on Windows an OLE object alone), never inside the images (#661).
        graph: NodeId,
        /// Framed spec to copy.
        spec: Box<PlotSpec>,
    },
    /// Ctrl+C or Ctrl+Shift+C on a graph with a selection (#791): nothing is
    /// copied, and the status says to deselect first. No command, no history.
    RefuseGraphCopy,
    /// "Copy All" of a table of computed values (#564): its tab-separated
    /// text and its HTML table, offered together to the system clipboard by the
    /// window ([`AppState::take_table_clipboard`]). No command, no history.
    CopyResultTable {
        /// Headers and exact values, tab-separated.
        text: String,
        /// The same cells as an HTML table.
        html: String,
    },
    /// [`Action::CopyGraphFigure`] whose SVG and PNG also carry `graph` and the
    /// workbooks it reads or depends on (#576), framed like the image. The
    /// LibreOffice drawing is prepared too
    /// ([`AppState::take_figure_drawing`]). No command, no history.
    CopyGraphWithData {
        /// Graph whose data travel with the image.
        graph: NodeId,
        /// Framed spec to copy.
        spec: Box<PlotSpec>,
    },
    /// Sets the scale of PNG exports ([`PNG_EXPORT_SCALES`]); remembered from one
    /// session to the next (#148).
    SetPngExportScale(f32),
    /// Sets the default folder of a kind of file dialog (#148); empty: the last
    /// folder used. Forgets the session's last folder of that kind. Application
    /// preference: no command, no history, no `.stf`.
    SetDefaultFolder {
        kind: crate::default_folders::FolderKind,
        folder: String,
    },
    /// Opens a folder in the system's file manager (#148). Handled by the window
    /// layer, which creates the folder if it is missing; the state does nothing.
    OpenFolder(PathBuf),
    /// Installs, updates, removes or looks at the LibreOffice module (#577).
    /// Handled by the window layer, which owns the system the job runs on; the
    /// state does nothing.
    OfficeModule(office_module::OfficeJob),
    /// Extensions ▸ Python Environments… (#641): opens Preferences on its
    /// Python tab.
    OpenPythonEnvironments,
    /// A job of the Python tab (#641): look again, Remove Unused, Reset.
    PythonEnvironments(python_environments::PythonJob),
    /// Opens an extension file (#617): asks the first-time question for a file
    /// never opened (`AppState::extension_trust_question`), brings the window
    /// of a file already open to the front, otherwise starts its process. With
    /// `sheet`, the columns selected there become its Data.
    ExtensionOpen {
        /// The `.py` file.
        path: PathBuf,
        /// The worksheet whose selection fills the Data, if any.
        sheet: Option<NodeId>,
    },
    /// The answer to the first-time question: `true` opens the file and
    /// remembers it (Preferences), `false` does nothing.
    ExtensionTrust(bool),
    /// Closes an extension: its process ends, nothing more is written.
    ExtensionClose(crate::extensions::ExtensionId),
    /// Puts the panel of an extension in a band of `graph`.
    ExtensionAttach {
        /// The extension.
        id: crate::extensions::ExtensionId,
        /// The graph.
        graph: NodeId,
    },
    /// Makes the panel a free window again.
    ExtensionDetach(crate::extensions::ExtensionId),
    /// Use Selection: the columns selected in `sheet` become the Data.
    ExtensionUseSelection {
        /// The extension.
        id: crate::extensions::ExtensionId,
        /// The worksheet.
        sheet: NodeId,
    },
    /// Data of an attached panel: the curve whose Y column is `column`.
    ExtensionChooseCurve {
        /// The extension.
        id: crate::extensions::ExtensionId,
        /// The curve, as `CurveView::curve` gives it.
        curve: crate::extensions::CurveRef,
    },
    /// A widget is being dragged: a preview, nothing is written.
    ExtensionDrag {
        /// The extension.
        id: crate::extensions::ExtensionId,
        /// The widget's id.
        widget: String,
        /// The value under the pointer.
        value: crate::extensions::ExtensionValue,
    },
    /// The drag is released: one write, one Ctrl+Z.
    ExtensionRelease(crate::extensions::ExtensionId),
    /// A value typed or picked: set and written at once, one Ctrl+Z.
    ExtensionSetValue {
        /// The extension.
        id: crate::extensions::ExtensionId,
        /// The widget's id.
        widget: String,
        /// The value.
        value: crate::extensions::ExtensionValue,
    },
    /// A button of the extension: one write, one Ctrl+Z; it may rescale.
    ExtensionButton {
        /// The extension.
        id: crate::extensions::ExtensionId,
        /// The button's id.
        widget: String,
    },
    /// Esc during a drag: the values go back, nothing is written.
    ExtensionCancelDrag(crate::extensions::ExtensionId),
    /// Update after "Data changed": one write with the current values.
    ExtensionUpdate(crate::extensions::ExtensionId),
    /// Ends the process now; a pending commit writes nothing.
    ExtensionStop(crate::extensions::ExtensionId),
    /// Starts the process again after a crash or a Stop; data and values stay.
    ExtensionRestart(crate::extensions::ExtensionId),
    /// The answer to the question about a result column edited by hand.
    ExtensionAnswer(crate::extensions::OverwriteAnswer),
    /// Ticks or unticks the general box of the help icons (#697): unticked,
    /// both formula help icons are hidden, their own box kept.
    SetShowHelpIcons(bool),
    /// Shows or hides the formula syntax help icon (#148).
    SetShowFormulaHelp(bool),
    /// The "?" icon of the `F(x)=` cell while it is edited (#404).
    SetShowColumnFormulaHelp(bool),
    /// Remembers the layout of the three fixed panels: collapsed, detached, size
    /// and position of their window (#148). Application preference: no command,
    /// no history, no `.stf`.
    RememberPanelLayout(crate::panel_layout::PanelLayout),
    /// Remembers the size and maximized state of the main window (#582).
    /// Application preference: no command, no history, no `.stf`.
    RememberMainWindow(crate::preferences::MainWindowGeometry),
    /// New graphs write their numbers with a decimal comma (R9, #148); the
    /// graphs that exist keep their own setting.
    SetNewGraphDecimalComma(bool),
    /// Margins of the automatic axis framing, a user preference (#529); the
    /// application repaints the open graphs.
    SetAutoMargins(stokesforge_render::AutoMargins),
    /// The « Text from » and custom template given to the legend of new
    /// graphs (#499, #502); the graphs that exist keep their own.
    SetNewGraphLegendText(stokesforge_plot::LegendText),
    /// Remembers the size and position of a kind of dialog when it is
    /// closed (S-F8, #228). Application preference: no command, no
    /// history, no `.stf`.
    RememberDialogGeometry {
        /// The kind of dialog (key drawn from its identifier).
        kind: String,
        geometry: crate::preferences::DialogGeometry,
    },
    /// Sets how the text of SVG exports is written, text or outlines (#162).
    /// Application preference: no command, no history, no `.stf`.
    SetSvgTextMode(stokesforge_render_svg::SvgTextMode),
    /// Sets the size cap of a `.stf` at opening, in MB (A2, #316).
    /// Application preference: no command, no history, no `.stf`.
    SetMaxFileMb(u32),
    /// Global cell budget at opening, in millions (B1, #316).
    SetMaxCellsM(u32),
    /// Turns the automatic save on or off (#317). Application
    /// preference: no command, no history, no `.stf`.
    SetAutosave(bool),
    /// Sets the period of the automatic save, in minutes (#317);
    /// clamped to 1–60.
    SetAutosaveMinutes(u32),
    /// Recovery (#317): opens the copy `path` in the current window,
    /// behind "Save?" if there is work; the list stays open.
    RecoveryOpen(PathBuf),
    /// Recovery: leaves the copy on disk, it will be offered again at the
    /// next startup.
    RecoveryIgnore(PathBuf),
    /// Recovery: asks to delete the copy (confirmation).
    RecoveryDelete(PathBuf),
    /// Answer to the confirmation of the deletion of a copy.
    ConfirmRecoveryDelete(bool),
    /// Closes the recovery window: each remaining copy is ignored.
    CloseRecovery,
    /// A plain click, ↑ or ↓ on a row of the list of the graphs of an Office
    /// document (#578): that row alone is selected. A damaged row cannot be
    /// chosen.
    SelectDocumentGraph(usize),
    /// Ctrl+click or Space on a row of that list: toggles its selection
    /// (#623).
    ToggleDocumentGraph(usize),
    /// Shift+click on a row of that list: selects the readable rows between
    /// the anchor and it (#623).
    SelectDocumentGraphRange(usize),
    /// Select All (`true`) or Select None (`false`) of that list (#623).
    SelectAllDocumentGraphs(bool),
    /// Adds the selected rows of that list to the current project, in one undo
    /// step and with no question about unsaved work (#623).
    OpenDocumentGraphs,
    /// Adds one row of that list alone (double-click), whatever the selection,
    /// to the current project, like [`Action::OpenDocumentGraphs`] (#578).
    OpenDocumentGraph(usize),
    /// Closes the list of the graphs of an Office document (#578).
    CloseDocumentGraphs,
    /// Sets the order and state of the formats offered by Copy Graph (#148,
    /// #149). Application preference: no command, no history, no
    /// `.stf`.
    SetCopyFormats(Vec<crate::preferences::CopyFormatEntry>),
    /// Sets the header rows (Metadata, x') that **new** workbooks show.
    /// Application preference: no command, no history, no
    /// `.stf`; open workbooks keep their own setting.
    SetWorkbookHeaderDefaults {
        metadata: bool,
        x_prime: bool,
    },
    /// Sets whether **new** workbooks show the Results row (#564).
    /// Application preference, like [`Action::SetWorkbookHeaderDefaults`].
    SetWorkbookResultsRowDefault(bool),
    /// Allows or turns off the "Very low R²" box (#288). Application
    /// preference, like [`Action::SetWorkbookHeaderDefaults`]; the setting
    /// of each calculation (`Calculation::low_r2_dialog`) turns it off too.
    SetAnalysisLowR2Dialog(bool),
    /// Sets a free text (issue #35): replaces that of `target`, or
    /// adds it if `target` is the rank after the last
    /// ([`AnnotationRef::set`]). **One** model change, hence one
    /// history entry — whatever the number of frames the in-place
    /// editing or the drag lasted, whose preview lives in the view.
    SetAnnotation {
        /// Target graph.
        graph: NodeId,
        /// Address of the text.
        target: AnnotationRef,
        /// Its new version.
        annotation: Box<AnnotationSpec>,
    },
    /// Removes a free text (Delete, context menu).
    RemoveAnnotation {
        /// Target graph.
        graph: NodeId,
        /// Address of the text.
        target: AnnotationRef,
    },
    /// Sets a graphic object (issue #76): replaces that of `target`, or
    /// adds it if `target` is the rank after the last
    /// ([`ShapeRef::set`]). Like [`Action::SetAnnotation`], **one** history
    /// entry whatever the number of frames of the gesture.
    SetShape {
        /// Target graph.
        graph: NodeId,
        /// Address of the object.
        target: ShapeRef,
        /// Its new version.
        shape: Box<ShapeSpec>,
    },
    /// Opens the history macro of the properties window of an object
    /// (S-F1): settings are applied live, a single Ctrl+Z undoes them.
    BeginShapeEdit,
    /// Closes the macro of [`Action::BeginShapeEdit`]: `keep` (OK) keeps it
    /// as a history entry, otherwise (Cancel) it is aborted and the
    /// object gets back its state at opening.
    EndShapeEdit {
        /// OK (`true`) or Cancel (`false`).
        keep: bool,
    },
    /// Removes a graphic object (Delete, menu).
    RemoveShape {
        /// Target graph.
        graph: NodeId,
        /// Address of the object.
        target: ShapeRef,
    },
    /// Changes the stacking rank of a graphic object.
    ReorderShape {
        /// Target graph.
        graph: NodeId,
        /// Address of the object.
        target: ShapeRef,
        /// Where to put it.
        order: ShapeOrder,
    },
    /// Changes the stacking rank of several graphic objects of one layer at
    /// once (#705): they go to the front or to the back together, their
    /// relative order kept, one history entry.
    ReorderShapes {
        /// Target graph.
        graph: NodeId,
        /// Addresses of the objects, all in the same layer.
        targets: Vec<ShapeRef>,
        /// Where to put them.
        order: ShapeOrder,
    },
    /// Edits several linked texts at once (#732): the drag of a set, its
    /// Reset Position or its format, **one** history entry whatever their
    /// number.
    SetLinkedTexts {
        /// Target graph.
        graph: NodeId,
        /// What changes, text by text.
        edits: Vec<LinkedTextEdit>,
    },
    /// Sets the position of a title or of the legend (issue #53): the drag
    /// that ends, or, with `anchor: None`, "Reset Position". A
    /// model change ([`Command::SetPlotSpec`]), like
    /// [`Action::SetAnnotation`].
    SetTextAnchor {
        /// Target graph.
        graph: NodeId,
        /// The moved text.
        target: TextTarget,
        /// Its new anchor; `None` puts it back at its default place (for the
        /// legend, at its corner: it has no data anchor since #663).
        anchor: Option<TextAnchor>,
    },
    /// Sets the place of a dragged legend (#663): its offset from the
    /// nearest corner of the plot frame, the drag that ends. One model change
    /// like [`Action::SetTextAnchor`].
    SetLegendOffset {
        /// Target graph.
        graph: NodeId,
        /// Index of the layer in `PlotSpec::panels`.
        panel: usize,
        /// Its new place.
        offset: stokesforge_plot::LegendOffset,
    },
    /// Sets the strip size of a colour bar inside the frame (#499): the
    /// resize handle that was pulled and released. One undo entry
    /// ([`PlotEditKind::ColorBar`]). A `None` field is left as it is.
    SetColorBarSize {
        /// Target graph.
        graph: NodeId,
        /// Index of the layer in the graph's panels.
        panel: usize,
        /// Strip length in points (bounded by the model).
        length: Option<f64>,
        /// Strip thickness in points (bounded by the model).
        thickness: Option<f64>,
        /// New anchor of a dragged bar.
        anchor: Option<TextAnchor>,
    },
    /// Sets the font and size of a title or of the legend (issues #77,
    /// #78): an attribute of the whole area, not a tag in its text.
    /// A model change ([`Command::SetPlotSpec`]).
    SetTextFont {
        /// Target graph.
        graph: NodeId,
        /// The adjusted text.
        target: TextTarget,
        /// Its new font and its new size.
        font: stokesforge_plot::TextFont,
    },
    /// Sets the color of a title, an axis title or the legend (issue
    /// #90): an attribute of the whole area, like the font. Empty =
    /// automatic. A model change ([`Command::SetPlotSpec`]).
    SetTextColor {
        /// Target graph.
        graph: NodeId,
        /// The adjusted text.
        target: TextTarget,
        /// Its new color (`#RRGGBB[AA]`), empty for automatic.
        color: String,
    },
    /// « Update Base » (#634): the graph's base becomes the software's current
    /// rules, one undoable step.
    UpdateBase {
        /// The graph.
        graph: NodeId,
    },
    /// Puts **all** the titles and the legend of the graph back at their
    /// default place (*Graph* menu).
    ResetTextAnchors {
        /// Target graph.
        graph: NodeId,
    },
    /// Replaces the typed text of a title (double-click, in-place editor).
    SetTextContent {
        /// Target graph.
        graph: NodeId,
        /// The edited title.
        target: TextTarget,
        /// Its new text (Typst markup).
        text: String,
    },
    /// Renames a series as it reads in the legend (double-click on
    /// an entry). An empty name gives the series back its name derived from the column.
    SetLegendEntryName {
        /// Target graph.
        graph: NodeId,
        /// The series.
        series: SeriesRef,
        /// The other series of the same merged legend line (#775), renamed too.
        also: Vec<stokesforge_plot::SeriesRef>,
        /// Its new name in the legend.
        name: String,
    },
}

/// The magnifications offered for a PNG export: the figure is
/// 480 × 360 points (`DEFAULT_FIGURE_SIZE`), so ×4 gives 1920 × 1440 px,
/// about 300 dpi for a figure 16 cm wide.
pub const PNG_EXPORT_SCALES: [f32; 3] = [1.0, 2.0, 4.0];

/// The default PNG magnification: the resolution of a publication
/// figure.
pub const DEFAULT_PNG_EXPORT_SCALE: f32 = 4.0;

/// The file name offered to export `graph`: its name in the project,
/// as `.svg`, without path separator.
pub fn export_file_name(tree: &Tree, graph: NodeId) -> String {
    let name = tree
        .node(graph)
        .map_or("graph", |node| node.name())
        .replace(['/', '\\'], "_");
    format!("{name}.svg")
}

/// Where to save a color of the color picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SaveTarget {
    /// In the project: the color travels with the `.stf` file, and
    /// saving it is undone by Ctrl+Z. The default choice.
    #[default]
    Project,
    /// For the user: the color stays on this machine, offered
    /// in all projects.
    User,
}

impl Action {
    /// Whether this action opens the Properties macro. The root pass dispatches
    /// such an action last, so an entry that commits through an action of the
    /// same frame lands before the macro (#533). Not [`Action::BeginShapeEdit`]:
    /// the change it groups follows it in the same frame and must stay behind it.
    pub fn opens_plot_macro(&self) -> bool {
        matches!(
            self,
            Action::OpenPlotSettings { .. } | Action::OpenObjectProperties { .. }
        )
    }
}

impl SaveTarget {
    /// Label of the choice.
    pub fn label(self) -> String {
        match self {
            SaveTarget::Project => crate::tr!("color-target-project"),
            SaveTarget::User => crate::tr!("color-target-user"),
        }
    }
}

/// A function that wakes the server thread, callable from any thread (#475).
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Severity of a status bar message (S-M4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StatusLevel {
    /// Plain: done as asked (S-R18). Fades by itself after [`INFO_LIFETIME`]
    /// (S-M5).
    Info,
    /// Orange: done, but not as asked, or needs your eyes (S-R18). Fades by
    /// itself after [`WARNING_LIFETIME`]; stays in the history.
    Warning,
    /// Red: not done (unreadable path, script in error). Stays on the line
    /// until a later gesture says something that replaces it.
    Error,
}

/// How long an information is displayed before it fades (S-M5).
pub const INFO_LIFETIME: std::time::Duration = std::time::Duration::from_secs(8);

/// How long an orange (warning) stays on the line before it fades (#453, S-M5).
/// A red never fades. A faded message stays in the history.
pub const WARNING_LIFETIME: std::time::Duration = std::time::Duration::from_secs(30);

/// Number of messages kept for the status bar history (S-M6).
pub const STATUS_HISTORY_LEN: usize = 50;

/// One form of the copied figure (#149): its bytes and the export format that
/// produced them. Neutral toward the system: the MIME type and the offer to the
/// clipboard are the window's business (`app/figure_copy.rs`).
#[derive(Debug, Clone, PartialEq)]
pub struct FigureBytes {
    /// The export format that produced `bytes`.
    pub format: stokesforge_render_svg::ExportFormat,
    /// The content.
    pub bytes: Vec<u8>,
}

/// A table of values to offer to the system clipboard (#564): plain text and
/// HTML, neutral toward the system like [`FigureBytes`].
#[derive(Debug, Clone, PartialEq)]
pub struct TableClipboard {
    pub text: String,
    pub html: String,
}

/// How much of the graph's data a copy of the figure carries (#661).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CopyData {
    /// Ctrl+C without the OLE object ticked: the plain images.
    Plain,
    /// Ctrl+C with "Editable STF graph" ticked: plain images,
    /// and the data in the LibreOffice drawing, last (on Windows the OLE object
    /// alone).
    Listed(NodeId),
    /// Copy Graph with Data: the data also inside the SVG and the PNG, the
    /// drawing last (on Windows the OLE object alone).
    Full(NodeId),
}

/// The OLE object of a copy with data (#579): the compound file of
/// `stokesforge_persistence::ole_object`, and the name of the stream of its
/// storage that must receive the picture. Neutral toward the system, like
/// [`FigureBytes`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FigureObject {
    /// The compound file.
    pub bytes: Vec<u8>,
    /// Name of the stream that holds the picture of the graph.
    pub preview_stream: &'static str,
}

/// A message to show to the user, with its severity and its time.
///
/// The level separates three things that Qt told apart by greying out an
/// action: "impossible for now" (undo with nothing to undo) is a
/// warning, **not** an error, whereas an unreadable path is one.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusMessage {
    /// Displayed text.
    pub text: String,
    /// Severity.
    pub level: StatusLevel,
    /// Monotonic instant of emission (for fading).
    pub at: std::time::Instant,
    /// Wall-clock time of emission (for the history).
    pub wall: std::time::SystemTime,
    /// The gesture that said it (#453): messages of one gesture share it. `None`
    /// for a message said by a background pass (poll, autosave).
    pub gesture: Option<u64>,
    /// Rank of the message among all those ever recorded (see
    /// [`AppState::messages_since`]). A merged entry holds the rank of its last
    /// occurrence.
    pub seq: u64,
    /// How many identical messages in a row this history entry stands for
    /// (#453): same text and same level, directly following. `1` for a message
    /// said once and for the one on the status line. The other fields are those
    /// of the last occurrence.
    pub count: u32,
}

impl StatusMessage {
    /// True if the message reports a failure.
    pub fn is_error(&self) -> bool {
        self.level == StatusLevel::Error
    }
}

/// What a script run produced, as the application state
/// presents it.
///
/// A copy **deliberately independent** of `stokesforge_script::ScriptOutcome`:
/// `state.rs` must stay readable and its public surface stable, whatever the
/// engine crate does to its own type.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScriptOutput {
    /// What the script wrote on standard output (`print`).
    pub stdout: String,
    /// What the script wrote on the error output.
    pub stderr: String,
    /// Error message **with its full Python call trace**, if the
    /// script raised an exception. The status bar marks it as an error
    /// (S-M10) and points here, to the console, for the detail.
    pub error: Option<String>,
    /// True if the run stopped on a requested interruption
    /// ([`Action::InterruptScript`]).
    pub interrupted: bool,
}

impl From<ScriptOutcome> for ScriptOutput {
    fn from(outcome: ScriptOutcome) -> Self {
        Self {
            stdout: outcome.stdout,
            stderr: outcome.stderr,
            error: outcome.error,
            interrupted: outcome.interrupted,
        }
    }
}

/// What [`AppState::cell_text`] displays for an **absent** value
/// (`Cell::Text(None)`) — see its documentation (A9, option 2). A non-breaking
/// space rather than an empty string: it fills the cell like an
/// ordinary blank (nothing on screen "catches the eye"), but stays, in memory,
/// a string different from `""` — hence distinct from a **present** empty
/// string. Chosen rather than a visible character (`—`, `∅`, `?`) because
/// none of those is an illegitimate answer to "what might a user want to
/// type in a text cell?" — a non-breaking space, on the other hand, can be
/// typed on no usual keyboard.
pub const MISSING_TEXT_DISPLAY: &str = "\u{00A0}";

/// Cap on the identifiers named in the load warning: beyond it,
/// the list is abridged by "…" (the count stays exact).
const DISCARDED_IDS_SHOWN: usize = 5;

/// "2 calculations and 1 correction record": what a read discarded,
/// counted; `None` when nothing was.
fn discarded_what(calculations: usize, corrections: usize) -> Option<String> {
    let calculations_part = (calculations > 0)
        .then(|| crate::tr!("status-load-discarded-calculations", count = calculations));
    let corrections_part = (corrections > 0)
        .then(|| crate::tr!("status-load-discarded-corrections", count = corrections));
    match (calculations_part, corrections_part) {
        (Some(first), Some(second)) => Some(crate::tr!(
            "status-load-discarded-and",
            first = first,
            second = second
        )),
        (Some(only), None) | (None, Some(only)) => Some(only),
        (None, None) => None,
    }
}

/// The load warning for what the read discarded (#278,
/// #309): calculations **and** correction records in a single message that
/// counts them, `None` when nothing was discarded. The identifiers are those of the
/// file; calculations first, then records.
fn discarded_calculations_text(report: &stokesforge_session::LoadReport) -> Option<String> {
    let calculations = &report.discarded_calculations;
    let corrections = &report.discarded_corrections;
    let total = calculations.len() + corrections.len();
    if total == 0 {
        return None;
    }
    let what = discarded_what(calculations.len(), corrections.len())?;
    let mut ids = calculations
        .iter()
        .chain(corrections)
        .take(DISCARDED_IDS_SHOWN)
        .map(|d| format!("#{}", d.id))
        .collect::<Vec<_>>()
        .join(", ");
    if total > DISCARDED_IDS_SHOWN {
        ids.push_str(", …");
    }
    // In French the past participle agrees with records alone: two keys.
    Some(if calculations.is_empty() {
        crate::tr!(
            "status-load-discarded-corrections-only",
            what = what,
            total = total,
            ids = ids
        )
    } else {
        crate::tr!(
            "status-load-discarded",
            what = what,
            total = total,
            ids = ids
        )
    })
}

/// Builds the value block of a column pasted from a TSV: the
/// column of index `col_index` of each line of `rows` (a shorter line
/// provides an empty cell; pastes of data rows go
/// through [`value_block_keeping_absent_cells`], which keeps the existing value),
/// read according to `kind` by the single input rule, [`ValueBlock::from_texts`]
/// (#258) — dates of `DateTime` columns,
/// `inf` / `nan` kept as text, empty cell = missing value. A text that
/// does not fit in a `Numeric`/`DateTime` column returns a `Mixed` block
/// with `true`: the caller then writes with `Command::SetCellsPromoting` and
/// not `Command::SetCells`, exactly like a tolerant keyboard input.
fn value_block_from_tsv_column(
    kind: ColumnType,
    rows: &[Vec<String>],
    col_index: usize,
) -> (ValueBlock, bool) {
    let texts: Vec<&str> = rows
        .iter()
        .map(|row| row.get(col_index).map(String::as_str).unwrap_or(""))
        .collect();
    ValueBlock::from_texts(kind, &texts)
}

/// Block of a data-row paste (#311) for column `col_index`:
/// an **absent** cell (row shorter than the target column) keeps the
/// value the column already held, a present and empty cell stays a missing
/// value. The block stops at the last present cell: a
/// column is never lengthened by absent cells. `None` when no
/// cell is present. The kept cells are read by [`Column::cell`] (a
/// `MixedCell`, never converted back to text); the block itself comes from
/// [`value_block_from_tsv_column`], so `promoting` is that of the input.
fn value_block_keeping_absent_cells(
    column: &Column,
    start: usize,
    rows: &[Vec<String>],
    col_index: usize,
) -> Option<(ValueBlock, bool)> {
    let last = rows.iter().rposition(|row| row.get(col_index).is_some())?;
    let rows = &rows[..=last];
    let (block, promoting) = value_block_from_tsv_column(column.column_type(), rows, col_index);
    let kept = |i: usize| rows[i].get(col_index).is_none();
    if !(0..rows.len()).any(kept) {
        return Some((block, promoting));
    }
    let block = match block {
        ValueBlock::Float(mut values) => {
            for i in (0..values.len()).filter(|&i| kept(i)) {
                values[i] = match column.cell(start + i) {
                    MixedCell::Number(x) => x,
                    _ => f64::NAN,
                };
            }
            ValueBlock::Float(values)
        }
        ValueBlock::Mixed(mut cells) => {
            for i in (0..cells.len()).filter(|&i| kept(i)) {
                cells[i] = column.cell(start + i);
            }
            ValueBlock::Mixed(cells)
        }
    };
    Some((block, promoting))
}

/// True if `column` (assumed `Mixed`) would hold only numbers and
/// empty cells — at least one number — once `write` is written (`None`: as
/// it is). A text cell, even `""`, prevents it. Serves the
/// repromotion to `Numeric` ([`AppState::auto_promote_mixed_column_if_all_numeric`])
/// and to know, **before** writing a paste, whether there will be one.
fn column_all_numeric_after(column: &Column, write: Option<(usize, &ValueBlock)>) -> bool {
    let rows = column
        .len()
        .max(write.map_or(0, |(start, block)| start + block.len()));
    let mut any_present = false;
    for row in 0..rows {
        let cell = match write {
            Some((start, block)) if (start..start + block.len()).contains(&row) => match block {
                ValueBlock::Float(values) => MixedCell::from_f64(values[row - start]),
                ValueBlock::Mixed(cells) => cells[row - start].clone(),
            },
            _ => column.cell(row),
        };
        match cell {
            MixedCell::Empty => {}
            MixedCell::Number(_) => any_present = true,
            MixedCell::Text(_) => return false,
        }
    }
    any_present
}

/// Body of [`AppState::cell_text`], factored over a `&Tree` rather than over
/// `&self`: this is what lets a window that holds only a clone of
/// [`Snapshot`] (the detached panels) paint
/// a grid identical to that of the dock, without duplicating the display rule
/// (`MISSING_TEXT_DISPLAY`, scientific toggle A9/C4 — see
/// [`AppState::cell_text`] for the detail of these choices).
pub fn cell_text_in(tree: &Tree, column: NodeId, row: usize) -> String {
    cell_in(tree, column, row, format_exact, MISSING_TEXT_DISPLAY)
}

/// What copy writes for a cell (#259): like [`cell_text_in`], but
/// a **missing** value gives the empty string, never
/// [`MISSING_TEXT_DISPLAY`], which only makes sense on screen. The missing cell
/// is handled here, before the conversion to text: removing the non-breaking space
/// afterwards would also erase those a user really typed in a text.
pub(crate) fn cell_copy_text_in(tree: &Tree, column: NodeId, row: usize) -> String {
    cell_in(tree, column, row, format_exact, "")
}

/// What the grid **paints** (#222): like [`cell_text_in`], but a number
/// has only 6 significant digits. Editing, copy and input comparison
/// always read [`cell_text_in`], the whole value.
pub(crate) fn cell_display_in(tree: &Tree, column: NodeId, row: usize) -> String {
    cell_in(tree, column, row, format_grid, MISSING_TEXT_DISPLAY)
}

fn cell_in(
    tree: &Tree,
    column: NodeId,
    row: usize,
    number: fn(f64) -> String,
    missing_text: &str,
) -> String {
    tree.node(column)
        .and_then(Node::as_column)
        .map_or_else(String::new, |column| {
            column_cell(column, row, number, missing_text)
        })
}

/// What the grid paints for row `row` of a column that is not in the project
/// yet (the preview of the Import window, #807).
pub(crate) fn column_display_text(column: &Column, row: usize) -> String {
    column_cell(column, row, format_grid, MISSING_TEXT_DISPLAY)
}

fn column_cell(
    column: &Column,
    row: usize,
    number: fn(f64) -> String,
    missing_text: &str,
) -> String {
    // A **mixed** column is read by `Column::cell`, not by `Column::get`:
    // only this path tells an empty cell (`Empty`) from a text cell
    // without a value — which `get` confuses, both as `Cell::Text(None)`.
    // `Empty` is the missing value of `Mixed`, whether it takes the place
    // of a `NaN` or of a `None`: there is no homogeneous `Text` type left
    // to decide between "numeric missing" (`""`) and "text
    // missing" (`MISSING_TEXT_DISPLAY`). A9 decides for the non-breaking space —
    // the same treatment as `Cell::Text(None)` below — because the
    // distinction that matters on screen is between "missing value" and
    // "present empty string" ([`MixedCell::Text(String::new())`]), not
    // between the possible origins of a missing cell.
    if column.column_type() == ColumnType::Mixed {
        return match column.cell(row) {
            MixedCell::Empty => missing_text.to_string(),
            MixedCell::Number(value) if value.is_nan() => missing_text.to_string(),
            MixedCell::Number(value) => number(value),
            MixedCell::Text(text) => text,
        };
    }
    match column.get(row) {
        Cell::Float(value) if value.is_nan() => String::new(),
        // Date/Time (#218): ISO 8601, the same form on screen, in editing and
        // in copy; outside year 0–9999, the raw number rather than a wrong date.
        Cell::Float(value) if column.column_type() == ColumnType::DateTime => {
            stokesforge_core::datetime::format_datetime(value).unwrap_or_else(|| number(value))
        }
        Cell::Float(value) => number(value),
        Cell::Text(None) => missing_text.to_string(),
        Cell::Text(Some(text)) => text,
    }
}

/// True if the cell `(column, row)` holds a **numeric** value — serves
/// to align the grid body like a spreadsheet (numbers right, text
/// left, see `app::grid::cell_widget`). For a `Mixed` column, the
/// type is read per cell (`Column::cell`), not per column: two neighboring
/// rows can align differently. `false` for an empty cell
/// (missing numeric or missing text): an empty cell has no sense being
/// pushed right rather than left, and leaving it left avoids an entirely
/// empty column looking random from one row to the next.
pub(crate) fn cell_is_numeric_in(tree: &Tree, column: NodeId, row: usize) -> bool {
    let Some(column) = tree.node(column).and_then(Node::as_column) else {
        return false;
    };
    if column.column_type() == ColumnType::Mixed {
        return matches!(column.cell(row), MixedCell::Number(value) if !value.is_nan());
    }
    matches!(column.get(row), Cell::Float(value) if !value.is_nan())
}

/// Body of [`AppState::visible_columns`], factored over a `&Tree` — see
/// [`cell_text_in`].
pub fn visible_columns_in(tree: &Tree, sheet: NodeId) -> Vec<(NodeId, String, ColumnType)> {
    let Some(node) = tree.node(sheet) else {
        return Vec::new();
    };
    node.children()
        .iter()
        .filter_map(|id| {
            let child = tree.node(*id)?;
            let column = child.as_column()?;
            Some((*id, child.name().to_string(), column.column_type()))
        })
        .collect()
}

/// The name of a "row" series (#166): "Row n", with the displayed number
/// (1 = the first row). The sentence is interface text; `compose` receives it.
fn row_series_name(row: usize) -> String {
    crate::tr!("graph-row-series", number = (row + 1))
}

/// Displayed name of a series in the lists (Object Manager, series list of
/// the properties window): the legend's name ([`series_legend_label`]), except
/// that a typed name shows the text the legend renders (#766). When the text is
/// empty for the column, a grey fallback names the column (#499), or the row of
/// a "row" series. The second value is `true` for that fallback, so the list
/// paints it muted. The decision « empty » of a « Text from » row stays in
/// [`stokesforge_core::series_label`] (single source, issue #25); the legend
/// itself stays empty.
pub fn series_list_entry(
    tree: &Tree,
    series: &stokesforge_plot::SeriesSpec,
    text: &stokesforge_plot::LegendText,
) -> (String, bool) {
    let label = stokesforge_core::series_label(series, tree, text);
    let shown = match &label {
        // A deleted Y column has empty fields: every variable would read "".
        stokesforge_core::SeriesLabel::Typed { name, fields }
            if series.row.is_some()
                || stokesforge_core::resolve::column_fields(tree, series.y).is_some() =>
        {
            typed_list_text(name, fields)
        }
        _ => crate::figure_texts::series_label_text(&label),
    };
    let named = matches!(
        label,
        stokesforge_core::SeriesLabel::Text(_)
            | stokesforge_core::SeriesLabel::Typed { .. }
            | stokesforge_core::SeriesLabel::Template { .. }
    );
    // An empty text, or a template that does not compile or shows nothing.
    if named && shown.trim().is_empty() {
        if let Some(row) = series.row {
            return (row_series_name(row), true);
        }
        let sheet = tree
            .parent(series.y)
            .ok()
            .flatten()
            .and_then(|id| tree.node(id))
            .map(|node| node.name().to_string())
            .unwrap_or_default();
        let letters = tree.column_letters(series.y).unwrap_or_default();
        let column = format!("{sheet} {letters}").trim().to_string();
        return (crate::tr!("graph-series-empty-text", column = column), true);
    }
    (shown, false)
}

/// A typed name as the legend renders it (#766): the plain text of its markup
/// once the variables are bound, or the source as typed if it does not compile
/// (the legend then draws the source).
fn typed_list_text(name: &str, fields: &stokesforge_core::resolve::ColumnFields) -> String {
    let bound = crate::figure_texts::bound_text(name, fields);
    stokesforge_render::formula::plain_text(&bound).unwrap_or_else(|| name.to_owned())
}

/// [`series_list_entry`] without the flag: the text of a list row.
pub fn series_list_label(
    tree: &Tree,
    series: &stokesforge_plot::SeriesSpec,
    text: &stokesforge_plot::LegendText,
) -> String {
    series_list_entry(tree, series, text).0
}

/// The name the legend shows for a series (empty stays empty), same rule as
/// the graph legend, [`stokesforge_core::series_label`] (single source, issue
/// #25). It is what the legend-entry name editor starts from.
///
/// `text` is the « Text from » setting of the legend that shows the series,
/// `PlotSpec::legend_text_of` of its layer (#499, #775).
pub fn series_legend_label(
    tree: &Tree,
    series: &stokesforge_plot::SeriesSpec,
    text: &stokesforge_plot::LegendText,
) -> String {
    crate::figure_texts::series_label_text(&stokesforge_core::series_label(series, tree, text))
}

/// Label of a column in the « Value of column… » picker (#499): the letter
/// and the Long Name (« A — Wavelength »), the letter alone without a long name.
pub fn column_letter_name(tree: &Tree, column: NodeId) -> String {
    let letters = tree.column_letters(column).unwrap_or_default();
    let long = tree
        .node(column)
        .and_then(Node::as_column)
        .map(|c| c.meta().long_name.clone())
        .unwrap_or_default();
    if long.is_empty() {
        letters
    } else {
        format!("{letters} \u{2014} {long}")
    }
}

/// Payload of the drag of **whole rows** of a sheet to an open
/// graph (#166): offered only when the sheet carries an x' row
/// ([`AppState::row_drag_payload`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowDragPayload {
    /// Sheet the rows come from.
    pub sheet: NodeId,
    /// Dragged rows, ascending (0 = the first).
    pub rows: Vec<usize>,
}

/// The [`Action`] produced by dropping `payload` on layer `panel` of
/// graph `graph`: [`RowAxis::Ask`], the axis being decided by the state (question
/// asked only if the graph already has an X).
pub fn drop_rows_action(payload: &RowDragPayload, graph: NodeId, panel: usize) -> Action {
    Action::AddRowsToGraph {
        graph,
        panel,
        sheet: payload.sheet,
        rows: payload.rows.clone(),
        axis: RowAxis::Ask,
    }
}

/// X axis of the series of rows dropped on a graph (#166).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowAxis {
    /// Let the state decide: the graph already has an X → dialog (new default
    /// axis, present axis, cancel); otherwise the main X axis, without a
    /// question.
    Ask,
    /// A new overlaid layer, with its own X axis (at the top).
    New,
    /// The X axis of the target layer.
    Present,
}

/// The gesture that would replace or close an unsaved project (S-F3,
/// #229): it waits for the answer "Discard Changes · Cancel · Save" (S-F4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnsavedGesture {
    /// File › New Project.
    NewProject,
    /// File › Open…: the chosen project.
    Open(String),
    /// Quit, or closing the window.
    Quit,
    /// Recovery (#317): the backup copy to open.
    OpenRecovery(PathBuf),
}

/// The answer to the "Discard Changes · Cancel · Save" dialog (S-F4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsavedChoice {
    /// Give up the changes and carry on with the gesture.
    Discard,
    /// Do nothing.
    Cancel,
    /// Save (asking where if the project has no file), then
    /// carry on with the gesture if the save succeeded.
    Save,
}

/// The source file of a load that discarded data (#309, F3).
#[derive(Debug, Clone, PartialEq, Eq)]
struct DiscardedSource {
    path: PathBuf,
    calculations: usize,
    corrections: usize,
}

impl DiscardedSource {
    /// `None` for a clean report.
    fn of(path: PathBuf, report: &stokesforge_session::LoadReport) -> Option<Self> {
        (!report.is_clean()).then_some(Self {
            path,
            calculations: report.discarded_calculations.len(),
            corrections: report.discarded_corrections.len(),
        })
    }
}

/// A save suspended on the answer to the overwrite confirmation
/// of a file whose read discarded data (#309, F3).
#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingDiscardedSave {
    /// The path to restore if the answer is Cancel (Save As to the source).
    restore_path: Option<String>,
}

/// A serious failure outside the window (S-M8, #229): reported by a blocking dialog,
/// with a possible action, never by the status bar alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    /// What failed; decides the title and the proposed action.
    pub kind: AlertKind,
    /// The error message, already put into a sentence.
    pub message: String,
}

/// The serious failures (S-M8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertKind {
    /// Saving the project failed: Save As… is offered.
    SaveFailed,
    /// The chosen project could not be read: Open… is offered.
    OpenFailed,
    /// The R² of a calculation is very low (#288): a plain warning, which
    /// Close alone dismisses. The message names the calculations at fault.
    LowRSquared,
    /// The session actor is dead (#310): the model is lost. Close closes
    /// the application; the message says where the backup copy was written.
    SessionLost,
    /// A row analysis (or the recalculation of a transposed sheet) uses the
    /// column numbers 1, 2, 3... as x' because the source has none (#493): a
    /// plain warning, twin of `LowRSquared`. Close keeps the analysis; while the
    /// analysis window is open it also offers to cancel it.
    NoXPrime,
}

/// Row drop waiting for the answer to the axis dialog (#166).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingRowDrop {
    graph: NodeId,
    panel: usize,
    sheet: NodeId,
    rows: Vec<usize>,
}

/// Payload of the drag and drop of a selection of workbook columns
/// to an open graph — work package "drag a selection to a graph"
/// (see [`Action::AddSeriesToGraph`]). Typed rather than a string: this is what
/// `stokesforge_ui_memory::DragPayload` requires (`Send + Sync + 'static`), and what [`drop_payload_action`]
/// rereads at the drop to build the action. `Clone`: `stokesforge_app::app` clones it
/// once per grid edge tested (left then right) before knowing
/// which one actually started the drag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnDragPayload {
    /// Sheet the columns come from.
    pub sheet: NodeId,
    /// Dragged columns, in the order of [`AppState::column_drag_payload`].
    pub columns: Vec<NodeId>,
}

/// The [`Action`] produced by dropping `payload` on layer `panel` of
/// graph `graph` — always [`Action::AddSeriesToGraph`], with no imposed
/// plot type: the series take that of the layer (#160, see
/// [`panel_plot_type`]). A pure function, separate from the painting code of
/// `stokesforge_app::app::graph_window::graph_drop_target` so it is testable without a
/// window.
pub fn drop_payload_action(payload: &ColumnDragPayload, graph: NodeId, panel: usize) -> Action {
    Action::AddSeriesToGraph {
        graph,
        panel,
        columns: payload.columns.clone(),
        plot_type: None,
    }
}

/// Body of [`AppState::row_count`], factored over a `&Tree` — see
/// [`cell_text_in`].
pub fn row_count_in(tree: &Tree, sheet: NodeId) -> usize {
    tree.row_count(sheet).unwrap_or(0)
}

/// Body of [`AppState::worksheets_of`], factored over a `&Tree` — see
/// [`cell_text_in`].
pub fn worksheets_of_in(tree: &Tree, book: NodeId) -> Vec<(NodeId, String)> {
    let Some(node) = tree.node(book) else {
        return Vec::new();
    };
    node.children()
        .iter()
        .filter_map(|id| tree.node(*id).map(|sheet| (*id, sheet.name().to_string())))
        .collect()
}

/// Body of [`AppState::note_text`], factored over a `&Tree` — see
/// [`cell_text_in`].
pub fn note_text_in(tree: &Tree, note: NodeId) -> Option<String> {
    match tree.node(note)?.kind() {
        NodeKind::Note { text, .. } => Some(text.clone()),
        _ => None,
    }
}

/// Stored TOML text of a Script Settings object (#548), or `None` if `settings`
/// is not one.
pub fn script_settings_text_in(tree: &Tree, settings: NodeId) -> Option<String> {
    match tree.node(settings)?.kind() {
        NodeKind::ScriptSettings { text, .. } => Some(text.clone()),
        _ => None,
    }
}

/// The commented example a new Script Settings object starts with (#548): a
/// text value, a bounded number, a choice list, a list and a table of
/// values, so that the form shows every kind of field at once.
pub const SCRIPT_SETTINGS_EXAMPLE: &str = include_str!("script_settings_example.toml");

/// Name of a node, or `"{missing} {id} (deleted)"` if it no longer exists in
/// `tree` — counterpart of `stokesforge_app::app::tab::node_title`, factored over a `&Tree`
/// for the same reason as [`cell_text_in`].
pub fn node_title_in(tree: &Tree, id: NodeId, missing: impl FnOnce() -> String) -> String {
    tree.node(id)
        .map(|node| node.name().to_string())
        .unwrap_or_else(|| crate::tr!("window-deleted", kind = missing(), id = id.to_string()))
}

/// Input in progress in a cell.
///
/// Only one cell is editable at a time: this is what lets the virtualized
/// grid keep a single buffer, not one per visible cell. The
/// buffer is sent to the model only at commit (focus loss or
/// Enter), never on each keystroke — otherwise history would count one entry
/// per character.
#[derive(Debug, Clone, PartialEq)]
pub struct CellEdit {
    /// Column being edited.
    pub column: NodeId,
    /// Row being edited.
    pub row: usize,
    /// Text typed so far.
    pub buffer: String,
    /// The editing opened on a keystroke (the buffer is what was just
    /// typed): the field then keeps its cursor instead of selecting everything on
    /// opening (S-T4, #224).
    pub typed: bool,
    /// An end of entry pressed in the same input batch as the keystroke that
    /// opened this edit (#440, #708): the grid takes it when it paints the field
    /// and hands it to the in-place field. Dies with the edit.
    pub deferred_end: Option<DeferredEnd>,
}

/// An end of entry (Enter, Tab) given in the batch that opened an edit: the
/// neutral twin of the widget kit's `EditEnd`, which the grid translates. No
/// Escape (the grid consumes it earlier) and no click elsewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeferredEnd {
    /// Enter, or Shift+Enter.
    Enter { shift: bool },
    /// Tab, or Shift+Tab.
    Tab { shift: bool },
}

/// Field of [`stokesforge_core::ColumnMeta`] editable in the stacked header of a
/// column — see [`HeaderEdit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderField {
    /// Special x' row ([`stokesforge_core::ColumnMeta::x_prime`], #164):
    /// one numeric value per column, above the long name.
    XPrime,
    /// Long name ([`stokesforge_core::ColumnMeta::long_name`]).
    LongName,
    /// Unit ([`stokesforge_core::ColumnMeta::unit`]).
    Unit,
    /// Comment ([`stokesforge_core::ColumnMeta::comment`]).
    Comment,
    /// Formula ([`stokesforge_core::ColumnMeta::formula`]).
    Formula,
}

/// Value typed in the x' row: `Ok(None)` for an empty text, `Err`
/// when it is not a finite number (text, NaN, infinity). The error has no
/// content: the caller only has a message to set (`error-*`), hence the `allow`
/// that the `pub` visibility (#263) makes necessary.
#[allow(clippy::result_unit_err)]
pub fn parse_x_prime(text: &str) -> Result<Option<f64>, ()> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    match MixedCell::from_text(Some(trimmed.to_string())) {
        MixedCell::Number(value) if value.is_finite() => Ok(Some(value)),
        _ => Err(()),
    }
}

/// Why a header field refuses a text ([`HeaderField::write_text`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HeaderTextRefused {
    /// x': it is not a finite number.
    NotANumber,
}

impl HeaderField {
    /// Number of stacked fields. The rank of a field in the grid is
    /// `index() - COUNT` (`-COUNT..=-1`), data rows starting at 0.
    pub const COUNT: usize = 5;

    /// Position among the fields, in the order they are stacked on
    /// screen (top to bottom, 0 = `XPrime`) — serves to compare two
    /// fields to know whether one is "above" the other, in
    /// particular for the range of selected header fields (see
    /// [`crate::selection::Selection::is_header_field_selected`]).
    pub fn index(self) -> usize {
        match self {
            HeaderField::XPrime => 0,
            HeaderField::LongName => 1,
            HeaderField::Unit => 2,
            HeaderField::Comment => 3,
            HeaderField::Formula => 4,
        }
    }

    /// Inverse of [`HeaderField::index`] — an `index` beyond the last one gives
    /// `Formula`, never a panic: the callers ([`crate::selection::
    /// Selection::cleared_header_fields`]/[`AppState::copy_selection`]) only
    /// pass ranks already bounded to `-COUNT..=-1`, but a silent
    /// saturation is safer than an incomplete `match` if that changed.
    pub(crate) fn from_index(index: usize) -> Self {
        match index {
            0 => HeaderField::XPrime,
            1 => HeaderField::LongName,
            2 => HeaderField::Unit,
            3 => HeaderField::Comment,
            _ => HeaderField::Formula,
        }
    }

    /// Text of the field of `column` (whose metadata is `meta`), as it is
    /// displayed and copied. The formula is displayed in **current letters**
    /// (`Tree::formula_letters`, #321): they follow the columns, `#REF`
    /// for a read column that is no longer in the sheet.
    pub(crate) fn text_of(self, tree: &Tree, column: NodeId, meta: &ColumnMeta) -> String {
        match self {
            HeaderField::XPrime => meta.x_prime.map(format_exact).unwrap_or_default(),
            HeaderField::LongName => meta.long_name.clone(),
            HeaderField::Unit => meta.unit.clone(),
            HeaderField::Comment => meta.comment.clone(),
            HeaderField::Formula => tree.formula_letters(column).unwrap_or_default(),
        }
    }

    /// Writes `text` into the field of `column` (whose metadata is `meta`). Refusal
    /// (nothing is written) when the text is not a value of the field: x'
    /// refuses anything that is not a finite number, the formula keeps what it
    /// cannot read (`Tree::formula_keeping`, #433) — an empty text erases it.
    /// The letters-to-identifiers conversion is never a separate write.
    pub(crate) fn write_text(
        self,
        tree: &Tree,
        column: NodeId,
        meta: &mut ColumnMeta,
        text: String,
    ) -> Result<(), HeaderTextRefused> {
        match self {
            HeaderField::XPrime => match parse_x_prime(&text) {
                Ok(value) => {
                    meta.x_prime = value;
                    Ok(())
                }
                Err(()) => Err(HeaderTextRefused::NotANumber),
            },
            HeaderField::LongName => {
                meta.long_name = text;
                Ok(())
            }
            HeaderField::Unit => {
                meta.unit = text;
                Ok(())
            }
            HeaderField::Comment => {
                meta.comment = text;
                Ok(())
            }
            HeaderField::Formula => {
                // A non-blank text never gets here: it goes through
                // `AppState::write_formula_text`, the one write of the field
                // (typing and pasting, #433). Blank erases the formula.
                let _ = (tree, column, text);
                meta.formula = None;
                Ok(())
            }
        }
    }

    /// Field of rank `rank` (`-COUNT..=-1`) of the grid.
    pub fn from_rank(rank: isize) -> Self {
        Self::from_index((rank + Self::COUNT as isize) as usize)
    }

    /// Rank of the field in the grid (`-COUNT..=-1`).
    pub fn rank(self) -> isize {
        self.index() as isize - Self::COUNT as isize
    }
}

/// The refusal of a formula being typed, with what it was computed from
/// ([`AppState::header_edit_issue`]).
struct FormulaRefusalMemo {
    column: NodeId,
    buffer: String,
    revision: stokesforge_session::Revision,
    epoch: u64,
    refusal: Option<String>,
}

/// What the grid asks of a worksheet for every cell of every frame, computed once
/// per snapshot (#534): the visible columns with their ranks and the row count.
struct SheetIndex {
    ranks: ColumnRanks,
    rows: usize,
}

/// The [`SheetIndex`] of the worksheets drawn since the last snapshot (see
/// [`AppState::sheet_index`]): valid for one revision and epoch of the project.
struct SheetIndexMemo {
    revision: stokesforge_session::Revision,
    epoch: u64,
    sheets: std::collections::HashMap<NodeId, std::sync::Arc<SheetIndex>>,
}

/// What is known of the formulas of one revision (see
/// [`AppState::formula_issue`]).
struct FormulaIssueMemo {
    revision: stokesforge_session::Revision,
    epoch: u64,
    issues: std::collections::HashMap<NodeId, Option<stokesforge_core::FormulaError>>,
}

/// Grid area touched by the current selection — the header, the
/// data, or whole columns. The three are mutually
/// exclusive: a rectangle never crosses the header/data boundary
/// and a range of columns is a gesture of its own (see the top-level doc of
/// [`crate::selection`]).
///
/// Serves to contextualize the grid context menus
/// ([`AppState::grid_menu`]): it is the same list of gestures everywhere, but
/// named according to what is really selected — "Clear the field" on
/// a header field, "Clear the cells" on data, "Clear the
/// columns" on a range of columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridZone {
    /// Rectangle of header fields (Long Name, Unit, Comment,
    /// Formula).
    Header,
    /// Rectangle of data cells.
    Data,
    /// Range of whole columns (letters row).
    Columns,
    /// Range of whole rows (row number gutter).
    Rows,
}

/// What a grid context menu must offer for the current
/// selection — built by [`AppState::grid_menu`], rendered by
/// `app::grid::grid_edit_menu`.
///
/// This type carries **only the decision** (which gestures make sense here,
/// how to name them, which are greyed out) and never a widget: this is
/// what lets it be checked by the UI-free integration tests of
/// `tests/shell.rs`, like all the rest of the copy/paste matrix.
///
/// The listed gestures are exactly the keyboard shortcuts of the grid
/// (see the top-level doc of this module, copy/paste section, and the
/// keyboard block of `app::grid::grid_contents`): no menu offers here
/// an action that would have no keyboard equivalent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridMenu {
    /// Area touched by the selection.
    pub zone: GridZone,
    /// True if the selection covers more than one cell (several columns,
    /// several ranks, or both) — decides the plural of the labels.
    /// Exception for [`GridZone::Rows`]: its labels ("the row"/"the
    /// rows") speak of rows, not cells, so `plural` there counts
    /// only the number of rows covered — a single selected row on
    /// a sheet with several columns already touches several cells but
    /// stays "the row" in the singular.
    pub plural: bool,
    /// True if the selection touches more than one column. Distinct from
    /// [`GridMenu::plural`], which counts *cells*: three cells
    /// stacked in a single column are plural without being
    /// multi-column, and "Copy with Header" (which reasons in
    /// whole columns, never in cells) must stay singular.
    pub multi_column: bool,
    /// True if "Delete and Shift Up" (Delete, second press) makes sense
    /// here. False in the header: a field is not repeated per row, there is
    /// nothing to move up, and Delete just clears there — see
    /// [`AppState::delete_selected_cells`]. Offering it anyway would make
    /// two menu entries for one and the same effect.
    pub offers_delete_shift: bool,
    /// True if "Paste in Place" (Ctrl+Shift+V) has something to work with:
    /// it replays the **internal** clipboard, so it has no effect as long as
    /// nothing has been copied from the grid in this session (an external text
    /// has no original rank to replay).
    pub paste_absolute_enabled: bool,
    /// False if the selection is a non-contiguous set of columns (#159):
    /// the target of a paste would be ambiguous there, Paste and Paste in Place are
    /// greyed out.
    pub paste_enabled: bool,
    /// False if the multiple selection has no unambiguous copy (#159): blocks
    /// of cells that share neither their rows nor their columns.
    /// Copy and Cut are then greyed out.
    pub copy_enabled: bool,
    /// True if the Formula field of at least one selected column carries a
    /// formula: "Remove Formula, Keep Data" (#236) then makes sense.
    pub offers_keep_formula_data: bool,
}

impl GridMenu {
    /// Name of what is selected, agreed in number ("the cell",
    /// "the fields", "the rows"…).
    ///
    /// # Deliberately **not** used by the context menu
    ///
    /// The context menu entries say "Copy", not "Copy the
    /// cell": the right-click has just landed on what is
    /// selected, repeating it in each entry teaches nothing and lengthens
    /// the menu. This method (and [`GridMenu::copy_full_columns_label`])
    /// is kept for future UI surfaces where you do **not** see
    /// what you are aiming at — a menu bar, a tooltip, a status
    /// line, a confirmation — where naming the target becomes useful again. It
    /// stays locked by the tests of `tests/shell.rs` so that it
    /// follows the selection matrix in the meantime.
    pub fn target_label(&self) -> &'static str {
        match (self.zone, self.plural) {
            (GridZone::Header, false) => "the field",
            (GridZone::Header, true) => "the fields",
            (GridZone::Data, false) => "the cell",
            (GridZone::Data, true) => "the cells",
            (GridZone::Columns, false) => "the column",
            (GridZone::Columns, true) => "the columns",
            (GridZone::Rows, false) => "the row",
            (GridZone::Rows, true) => "the rows",
        }
    }

    /// Expanded label of "Copy with Header" (Ctrl+Shift+C), which
    /// always promotes the touched column(s) in full, whatever
    /// the shape of the selection — see [`AppState::copy_full_columns`].
    /// Like [`GridMenu::target_label`], kept for a future UI: the context
    /// menu simply says "Copy with Header".
    pub fn copy_full_columns_label(&self) -> &'static str {
        if self.multi_column {
            "Copy entire columns"
        } else {
            "Copy entire column"
        }
    }
}

/// What was copied in the grid since the last [`AppState::
/// copy_selection`]/[`AppState::copy_full_columns`], as
/// [`AppState::paste`]/[`AppState::paste_absolute`] need it — see the
/// behavior matrix at the top of this module (copy/paste section).
///
/// Replaces the old control marker (`HEADER_LINE_MARKER`, removed) that
/// polluted the system clipboard with a control character pasted as is
/// into an external spreadsheet: the **system** clipboard now receives
/// only a clean TSV text ([`grid_clipboard_to_text`]); this
/// structure lives only in [`AppState::grid_clipboard`] and is
/// replayed at paste only if the received text is identical to the one we
/// ourselves pushed to the clipboard ([`AppState::clipboard_text`]) — without
/// which an external copy in between (another program, or even a
/// Ctrl+C outside StokesForge) would silently replay a structure that no
/// longer matches what the clipboard actually holds.
#[derive(Debug, Clone, PartialEq)]
enum GridClipboard {
    /// A single copied cell (data cell or header field): its
    /// text only, nothing else — allows for example to copy the formula
    /// of a column into the Formula field of another.
    Text(String),
    /// Rectangle of several cells copied by Ctrl+C: pasted by
    /// shifting onto the anchor (see [`AppState::paste`]).
    Relative(RelativeCopy),
    /// Whole column(s) copied by Ctrl+Shift+C (header and body): pasted
    /// at its original ranks (see [`AppState::paste`]).
    FullColumns(Vec<FullColumnCopy>),
}

/// Relative rectangle copied by Ctrl+C ([`GridClipboard::Relative`]): either
/// header fields or data rows, never both — a
/// selection no longer crosses the header/data boundary (see the top-level doc of
/// [`crate::selection`]). `start` carries the original rank of the
/// first copied rank, so that [`AppState::paste_absolute`] can
/// replay each rank at its original rank rather than shifted onto the
/// anchor.
#[derive(Debug, Clone, PartialEq)]
enum RelativeCopy {
    HeaderFields {
        /// Original field of the first rank of `rows`.
        start: HeaderField,
        /// One rank per copied field, in the order they are stacked on
        /// screen; one value per touched column.
        rows: Vec<Vec<String>>,
    },
    DataRows {
        /// Original row of the first rank of `rows`.
        start: usize,
        /// One rank per copied row; one value per touched column.
        rows: Vec<Vec<String>>,
    },
}

/// A column copied in full by Ctrl+Shift+C — see
/// [`GridClipboard::FullColumns`].
#[derive(Debug, Clone, PartialEq, Default)]
struct FullColumnCopy {
    /// What a paste writes into the target's metadata (#565): the plot role,
    /// the display format, the metadata of the original file and the
    /// original header lines. Not the imported flag, not the extension
    /// notes, not the free note. The system clipboard text does not carry them.
    role: ColumnRole,
    display_format: String,
    file_metadata: Vec<stokesforge_core::MetaLine>,
    original_header: Vec<stokesforge_core::MetaLine>,
    x_prime: String,
    long_name: String,
    unit: String,
    comment: String,
    formula: Option<String>,
    /// Body of the column, row 0 first — the own length of
    /// this column, independent of the other columns touched by the same
    /// copy (a sheet allows columns of different lengths,
    /// see `demo_project` in `tests/shell.rs`).
    data: Vec<String>,
}

/// Clean text (TSV, no control character) for the **system**
/// clipboard — what an external spreadsheet pastes when it receives `clipboard`, in the
/// Excel/LibreOffice format of [`stokesforge_core::tsv`] (cell in
/// quotes if it carries a tab, a line break or a quote).
/// A [`GridClipboard::Text`] has no tabular form: a single cell.
fn grid_clipboard_to_text(clipboard: &GridClipboard) -> String {
    match clipboard {
        GridClipboard::Text(text) => tsv::encode_cell(text),
        GridClipboard::Relative(RelativeCopy::HeaderFields { rows, .. })
        | GridClipboard::Relative(RelativeCopy::DataRows { rows, .. }) => tsv::encode(rows),
        GridClipboard::FullColumns(columns) => {
            let mut rows: Vec<Vec<String>> = vec![
                columns.iter().map(|c| c.x_prime.clone()).collect(),
                columns.iter().map(|c| c.long_name.clone()).collect(),
                columns.iter().map(|c| c.unit.clone()).collect(),
                columns.iter().map(|c| c.comment.clone()).collect(),
                columns
                    .iter()
                    .map(|c| c.formula.clone().unwrap_or_default())
                    .collect(),
            ];
            let len = columns.iter().map(|c| c.data.len()).max().unwrap_or(0);
            for row in 0..len {
                rows.push(
                    columns
                        .iter()
                        .map(|c| c.data.get(row).cloned().unwrap_or_default())
                        .collect(),
                );
            }
            tsv::encode(&rows)
        }
    }
}

/// Rebuilds a [`GridClipboard`] from an external text (not our own:
/// see [`GridClipboard`]) — a third-party spreadsheet or text editor has
/// no notion of a header field, so never a
/// [`GridClipboard::FullColumns`] nor a [`RelativeCopy::HeaderFields`] by
/// this path. Without a tab or a newline, `text` becomes a
/// [`GridClipboard::Text`] (rule 1 of the matrix: written into the
/// anchored cell, whatever it is); otherwise a [`RelativeCopy::DataRows`] starting
/// at row 0 (rule 1 too: a tabbed or multi-line rectangle is
/// handled as a relative rectangle of body).
fn external_clipboard_from_text(text: &str) -> GridClipboard {
    let mut rows = tsv::decode(text);
    // A single cell (even quoted, even multiline): a text.
    if rows.len() <= 1 && rows.first().is_none_or(|row| row.len() <= 1) {
        let cell = rows.pop().and_then(|mut row| row.pop());
        return GridClipboard::Text(cell.unwrap_or_default());
    }
    GridClipboard::Relative(RelativeCopy::DataRows { start: 0, rows })
}

/// The block of `clipboard` rotated a quarter turn, for Paste Transposed
/// (#495): what was a row becomes a column. Values only, frozen: a column
/// copied in full gives its body as a row (header and formula dropped, its
/// `data` already holds the values even for a Formulas copy), and a copied x'
/// row (the only header field a column of values can take) becomes a data row;
/// the other header rows are dropped. A single value stays a value. A missing
/// cell of a ragged block becomes an empty one. `None` when nothing is left
/// (no x' row among the copied fields, no cell at all).
fn transposed_clipboard(clipboard: &GridClipboard) -> Option<GridClipboard> {
    let data_rows = |rows: Vec<Vec<String>>| {
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        (width > 0).then(|| {
            GridClipboard::Relative(RelativeCopy::DataRows {
                start: 0,
                rows: rows
                    .into_iter()
                    .map(|mut row| {
                        row.resize(width, String::new());
                        row
                    })
                    .collect(),
            })
        })
    };
    match clipboard {
        GridClipboard::Text(text) => Some(GridClipboard::Text(text.clone())),
        GridClipboard::Relative(RelativeCopy::DataRows { rows, .. }) => {
            let width = rows.iter().map(Vec::len).max().unwrap_or(0);
            data_rows(
                (0..width)
                    .map(|column| {
                        rows.iter()
                            .map(|row| row.get(column).cloned().unwrap_or_default())
                            .collect()
                    })
                    .collect(),
            )
        }
        GridClipboard::Relative(RelativeCopy::HeaderFields { start, rows }) => {
            if *start != HeaderField::XPrime {
                return None;
            }
            data_rows(
                rows.first()?
                    .iter()
                    .map(|value| vec![value.clone()])
                    .collect(),
            )
        }
        GridClipboard::FullColumns(columns) => {
            data_rows(columns.iter().map(|column| column.data.clone()).collect())
        }
    }
}

/// A comma range the Formula field rewrote (#433): the formula it stored and
/// the sentence still to hand to the grid. The orange lives only while the
/// column holds that formula. Typing and pasting both make one, through
/// [`AppState::write_formula_text`].
struct FormulaRewrite {
    column: NodeId,
    formula: stokesforge_core::ColumnFormula,
    pending: Option<String>,
    /// The notice on screen: the holder that took the sentence, the sentence
    /// and its deadline, in that holder's clock.
    shown: Option<(u64, String, f64)>,
}

/// What [`AppState::write_formula_text`] did with a text.
enum FormulaWrite {
    Clean,
    /// Rewritten (comma range): the sentence.
    Warned(String),
    /// Kept although it does not compute: the sentence of why.
    Kept(String),
}

/// What a full-column paste did with the Formula field of one target (#432).
#[derive(Clone, Copy, PartialEq, Eq)]
enum FormulaPaste {
    /// No formula was pasted here, or the write did not take place.
    NotWritten,
    /// The pasted formula is stored, kept as typed if it does not compute
    /// (#433): the column is recomputed or empty, never given frozen values.
    Accepted,
}

/// Column targeted by `cursor`, whatever its kind — [`GridCursor`]
/// does not expose this accessor outside [`crate::selection`]; its callers
/// in this module (the paste, see [`AppState::apply_paste`]) rebuild it
/// by this filtering rather than by an extra public method on a
/// type whose API otherwise stays minimal.
fn grid_cursor_column(cursor: GridCursor) -> NodeId {
    match cursor {
        GridCursor::Data(column, _) | GridCursor::Header(column, _) => column,
    }
}

/// Direction of a keyboard move of a cell in the grid (arrow
/// keys) — see [`AppState::move_selection`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDirection {
    Up,
    Down,
    Left,
    Right,
}

/// Input in progress in a header field (long name, unit, comment,
/// formula). The exact counterpart of [`CellEdit`] for the stacked header of a
/// column — a single editable field at a time, including across different
/// columns, sent to the model only at commit.
#[derive(Debug, Clone, PartialEq)]
pub struct HeaderEdit {
    /// Column being edited.
    pub column: NodeId,
    /// Field being edited.
    pub field: HeaderField,
    /// Text typed so far.
    pub buffer: String,
    /// See [`CellEdit::typed`].
    pub typed: bool,
    /// See [`CellEdit::deferred_end`].
    pub deferred_end: Option<DeferredEnd>,
}

/// Input in progress in a note. The exact counterpart of [`CellEdit`] for
/// `stokesforge_app::app::Tab::Note`: a single buffer at a time (see the doc of
/// [`AppState::note_editing`]), sent to the model only at commit.
#[derive(Debug, Clone, PartialEq)]
pub struct NoteEdit {
    /// Note being edited.
    pub note: NodeId,
    /// Text typed so far.
    pub buffer: String,
}

/// Input in progress in the Text tab of a Script Settings window (#548): the
/// twin of [`NoteEdit`]. The buffer reaches the model only when the editor
/// loses focus (or a save commits it), never on a keystroke: one entry, one
/// history step.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsEdit {
    /// Script Settings being edited.
    pub settings: NodeId,
    /// Text typed so far.
    pub buffer: String,
}

/// One value of the form of a Script Settings window that changes (#548). The
/// path comes from the parsed document, so it designates a key that exists.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsChange {
    /// A scalar key gets `value`.
    Scalar {
        /// The key.
        path: Vec<Seg>,
        /// New value, of the kind of the stored one.
        value: Scalar,
    },
    /// One element of a list gets `value`.
    Element {
        /// The list key.
        path: Vec<Seg>,
        /// 0-based index of the element.
        index: usize,
        /// New value.
        value: Scalar,
    },
    /// A list gets a copy of its last element.
    Append {
        /// The list key.
        path: Vec<Seg>,
    },
    /// A list loses one element.
    Remove {
        /// The list key.
        path: Vec<Seg>,
        /// 0-based index of the element.
        index: usize,
    },
}

/// The readable state of the text of a Script Settings object, for its form
/// (#548): parsed once per text, not on every frame.
#[derive(Clone)]
pub struct SettingsView {
    /// What the form shows: the current document when the text is exact TOML,
    /// otherwise the last readable one (frozen), `None` when there never was one.
    pub doc: Option<Arc<SettingsDoc>>,
    /// Why the current text is refused, with its line; the form is frozen then.
    pub error: Option<ParseError>,
}

/// Cache entry of [`AppState::settings_view`].
struct SettingsParsed {
    text: String,
    parsed: Result<Arc<SettingsDoc>, ParseError>,
    last_readable: Option<Arc<SettingsDoc>>,
}

/// Kind of active tab, as seen by [`AppState`] — a minimal mirror of the
/// private `Tab` enum of `stokesforge_app::app`, just enough for the
/// question "must the "Graph" menu be shown?"
/// ([`active_graph`]) to be asked without a window, in
/// `tests/shell.rs`. `stokesforge_app::app` translates its `Tab` into this one at the only
/// point of contact (`StokesForgeApp::ui`), nothing else reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ActiveTabKind {
    /// No active tab (empty dock, or nothing focused this frame).
    #[default]
    None,
    /// A workbook.
    Book(NodeId),
    /// A graph.
    Graph(NodeId),
    /// A note.
    Note(NodeId),
    /// A Script Settings object (#548).
    ScriptSettings(NodeId),
}

/// The selected graph, from the kind of the active tab — `None` except
/// for [`ActiveTabKind::Graph`]. Decides the presence of the "Graph" menu
/// in the menu bar. A pure function, separate from the painting code of
/// `stokesforge_app::app` so it is testable without a window.
pub fn active_graph(active: ActiveTabKind) -> Option<NodeId> {
    match active {
        ActiveTabKind::Graph(id) => Some(id),
        _ => None,
    }
}

/// Thematic tabs of the graph properties window, in their display
/// order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlotSettingsTab {
    /// The few settings changed most (#686): the graph, each axis, the legend.
    Essentials,
    /// The whole graph: title, background.
    Graph,
    /// The figure: its size and the placement of its layers.
    Size,
    /// The plot area: panel title, grids.
    PlotArea,
    /// An axis: title, scale, bounds, display.
    Axes,
    /// The plotted series: not a tab of the graph window but their
    /// own window (#179), opened by double-clicking a curve.
    Series,
    /// The reference lines of the axes of a layer (#665).
    ReferenceLines,
    /// The legend.
    Legend,
    /// The color bar of a layer (#499).
    ColorBar,
    /// The global colors: background, text, axes, predefined themes.
    Theme,
}

impl PlotSettingsTab {
    /// The tabs of the graph window, in display order (the series
    /// have their own window, #179).
    pub const ALL: [PlotSettingsTab; 9] = [
        PlotSettingsTab::Essentials,
        PlotSettingsTab::Graph,
        PlotSettingsTab::Size,
        PlotSettingsTab::PlotArea,
        PlotSettingsTab::Axes,
        PlotSettingsTab::ReferenceLines,
        PlotSettingsTab::Legend,
        PlotSettingsTab::ColorBar,
        PlotSettingsTab::Theme,
    ];

    /// Label of the tab.
    pub fn label(self) -> String {
        match self {
            PlotSettingsTab::Essentials => tr!("plot-tab-essentials"),
            PlotSettingsTab::Graph => tr!("plot-tab-general"),
            PlotSettingsTab::Size => tr!("plot-tab-size"),
            PlotSettingsTab::ReferenceLines => tr!("plot-tab-reference-lines"),
            PlotSettingsTab::ColorBar => tr!("plot-tab-color-bar"),
            PlotSettingsTab::PlotArea => tr!("plot-tab-plot-area"),
            PlotSettingsTab::Axes => tr!("plot-tab-axes"),
            PlotSettingsTab::Series => tr!("plot-tab-series"),
            PlotSettingsTab::Legend => tr!("plot-tab-legend"),
            PlotSettingsTab::Theme => tr!("plot-tab-theme"),
        }
    }
}

/// A side of the cell of a layer, as Graph Properties › Axes names it (#396):
/// the axis is named **where it is drawn**. For an overlaid layer, the X axis
/// is `Top` and the Y axis `Right`; which field of the layer a side edits, and
/// whether another layer holds it, is [`crate::cell_sides`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlotAxis {
    /// Bottom of the cell: the X axis of an ordinary layer.
    Bottom,
    /// Left of the cell: the main Y axis of an ordinary layer.
    Left,
    /// Right of the cell: the secondary Y axis of an ordinary layer, or the Y
    /// axis of an overlaid layer.
    Right,
    /// Top of the cell: the mirror axis of an ordinary layer (#176), or the X
    /// axis of an overlaid layer.
    Top,
}

impl PlotAxis {
    /// The side of the cell, as the layer model names it.
    pub fn side(self) -> stokesforge_plot::AxisSide {
        use stokesforge_plot::AxisSide;
        match self {
            PlotAxis::Bottom => AxisSide::Bottom,
            PlotAxis::Left => AxisSide::Left,
            PlotAxis::Right => AxisSide::Right,
            PlotAxis::Top => AxisSide::Top,
        }
    }

    /// The tab of a side of the cell.
    pub fn from_side(side: stokesforge_plot::AxisSide) -> Self {
        use stokesforge_plot::AxisSide;
        match side {
            AxisSide::Bottom => PlotAxis::Bottom,
            AxisSide::Left => PlotAxis::Left,
            AxisSide::Right => PlotAxis::Right,
            AxisSide::Top => PlotAxis::Top,
        }
    }

    /// Label of the axis.
    pub fn label(self) -> String {
        match self {
            PlotAxis::Bottom => tr!("plot-axis-bottom"),
            PlotAxis::Left => tr!("plot-axis-left"),
            PlotAxis::Right => tr!("plot-axis-right"),
            PlotAxis::Top => tr!("plot-axis-top"),
        }
    }

    /// Selector key of the composed texts (`plot-target-axis*`): the axis is
    /// named by its place, and each language words the whole phrase.
    pub fn key(self) -> &'static str {
        match self {
            PlotAxis::Bottom => "bottom",
            PlotAxis::Left => "left",
            PlotAxis::Right => "right",
            PlotAxis::Top => "top",
        }
    }
}

/// A sub-tab of an axis page (#686). It stays when the axis changes and is
/// Scale each time the window is opened.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum AxisSection {
    /// The axis itself: shown or not, its color and its title (and the unit
    /// of a derived top axis).
    Axis,
    /// Type and range.
    #[default]
    Scale,
    /// Tick marks and gridlines.
    Ticks,
    /// The numbers of the ticks.
    Labels,
}

impl AxisSection {
    /// Label of the sub-tab.
    pub fn label(self) -> String {
        match self {
            AxisSection::Axis => tr!("plot-axis-tab-axis"),
            AxisSection::Scale => tr!("plot-axis-tab-scale"),
            AxisSection::Ticks => tr!("plot-axis-tab-ticks"),
            AxisSection::Labels => tr!("plot-axis-tab-labels"),
        }
    }
}

/// Where to put a graphic object in the stacking order
/// ([`Action::ReorderShape`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeOrder {
    /// Above all the other objects of the panel.
    ToFront,
    /// Below all the other objects of the panel.
    ToBack,
}

/// A graph component targeted by a right-click — translated by
/// `stokesforge_app::app` from what the renderer designates under the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlotTarget {
    /// The figure background, outside any component.
    Background,
    /// The graph title.
    Title,
    /// The title of a layer.
    LayerTitle,
    /// The plot area.
    PlotArea,
    /// An axis (line and tick marks).
    Axis(PlotAxis),
    /// The title of an axis.
    AxisTitle(PlotAxis),
    /// A free text (issue #35).
    Annotation(AnnotationRef),
    /// The legend (frame or entry, issue #53).
    Legend,
    /// The colour bar (#499).
    ColorBar,
    /// A graphic object: rectangle, ellipse, line or arrow (issue #76).
    Object(ShapeRef),
}

impl PlotTarget {
    /// Name of the component, at the top of the context menu.
    pub fn label(self) -> String {
        match self {
            PlotTarget::Background => tr!("plot-target-graph"),
            PlotTarget::Title | PlotTarget::LayerTitle => tr!("plot-target-title"),
            PlotTarget::PlotArea => tr!("plot-target-plot-area"),
            PlotTarget::Axis(axis) => tr!("plot-target-axis", side = axis.key()),
            PlotTarget::AxisTitle(axis) => tr!("plot-target-axis-title", side = axis.key()),
            PlotTarget::Annotation(_) => tr!("plot-target-text"),
            PlotTarget::Legend => tr!("plot-target-legend"),
            PlotTarget::ColorBar => tr!("plot-target-color-bar"),
            PlotTarget::Object(_) => tr!("plot-target-object"),
        }
    }

    /// The tab (and the axis) of the properties window that sets this
    /// component.
    pub fn settings_page(self) -> (PlotSettingsTab, Option<PlotAxis>) {
        match self {
            PlotTarget::Background => (PlotSettingsTab::Essentials, None),
            PlotTarget::Title => (PlotSettingsTab::Graph, None),
            PlotTarget::LayerTitle
            | PlotTarget::PlotArea
            | PlotTarget::Annotation(_)
            | PlotTarget::Object(_) => (PlotSettingsTab::PlotArea, None),
            PlotTarget::Legend => (PlotSettingsTab::Legend, None),
            PlotTarget::ColorBar => (PlotSettingsTab::ColorBar, None),
            PlotTarget::Axis(axis) | PlotTarget::AxisTitle(axis) => {
                (PlotSettingsTab::Axes, Some(axis))
            }
        }
    }

    /// The action that opens the properties of this component on `graph`.
    pub fn open_settings(self, graph: NodeId) -> Action {
        let (tab, axis) = self.settings_page();
        let section = matches!(self, PlotTarget::AxisTitle(_)).then_some(AxisSection::Axis);
        Action::OpenPlotSettings {
            graph,
            tab,
            axis,
            section,
        }
    }
}

/// State of the graph properties window: which graph, which tab,
/// which axis in the "Axes" tab. Pure UI state; the edited values
/// live in the draft [`PlotEdit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlotSettings {
    /// Graph whose properties the window sets.
    pub graph: NodeId,
    /// Displayed tab.
    pub tab: PlotSettingsTab,
    /// Axis displayed in the "Axes" tab.
    pub axis: PlotAxis,
    /// Sub-tab of the axis page.
    pub section: AxisSection,
}

/// Edit draft of the graph properties window: a whole
/// [`PlotSpec`] held outside history until commit, on the
/// same principle as [`NoteEdit`]/[`HeaderEdit`] — except that here the edited object
/// is a whole graph rather than a single field. The reason: the panel
/// mixes a dozen small widgets (title, axes, style of each
/// series, legend) that must all see and modify the **same** draft
/// for "undoing a round trip in the panel" to make sense — one
/// buffer per field would be as many back-and-forth mechanisms with the
/// model to maintain separately.
///
/// [`AppState::commit_plot_edit`] sends [`Command::SetPlotSpec`] only if
/// `spec` actually differs from the current spec of the model: releasing a
/// slider that did not move, or losing the focus of an unmodified text field,
/// must not stack a useless history entry.
#[derive(Debug, Clone, PartialEq)]
pub struct PlotEdit {
    /// Graph being edited.
    pub graph: NodeId,
    /// Description being typed, not yet committed.
    pub spec: PlotSpec,
    /// Series currently chosen in the list, for detailed editing —
    /// pure UI state, never sent to the model.
    pub selected_series: usize,
    /// The series group whose page the Series window shows (#510): `Some`
    /// on a group header of the list, `None` on a curve. UI state, never sent
    /// to the model.
    pub selected_group: Option<u32>,
    /// The curves selected together in the list (#705), their ranks in the
    /// draft, with the anchor of the next Shift range. `selected_series` is the
    /// lead (the last one clicked), which the pages edit alone. Meaningful on a
    /// curve page only; the list keeps it consistent with the lead. UI state,
    /// never sent to the model.
    pub series_click: crate::click_select::ClickState<usize>,
    /// The group headers selected together in the list (#705), by group
    /// number, with the anchor of the next Shift range; `selected_group` is
    /// the lead. Meaningful on a group page only (one kind at a time). UI
    /// state, never sent to the model.
    pub group_click: crate::click_select::ClickState<u32>,
    /// Layer shown by the properties; independent of its series rank.
    pub selected_panel: usize,
    /// True once `selected_panel` has been set from the graph's active layer
    /// (the shell does it at the first frame of the window, #398).
    pub panel_initialized: bool,
    /// The spec of the model the draft started from (or just
    /// committed). As long as `spec` equals it, the draft has nothing in
    /// progress: if the model changes under it (Undo, Redo, script,
    /// drag and drop of a column), [`AppState::begin_plot_edit`] realigns
    /// it instead of showing stale values — which a following commit
    /// would write back over the undo.
    pub base: PlotSpec,
    /// The model when the draft was created: what OK compares with after a Y
    /// side move, to write no history entry for a net change of nothing.
    pub opened: PlotSpec,
    /// The Y side moves made since the window opened (#769), so that going back
    /// before OK leaves nothing behind. UI state, never sent to the model.
    pub side_moves: Vec<SideMove>,
    /// True once a Y side move was made in the window, undone or not.
    pub side_moved: bool,
}

/// A curve or group page: `(layer, lead series rank, group page)`.
pub type SeriesPage = (usize, usize, Option<u32>);

/// One Y side move of the draft (#769).
#[derive(Debug, Clone, PartialEq)]
pub struct SideMove {
    /// The draft spec just before the move.
    pub before: PlotSpec,
    /// The draft spec just after it, as the model writes it back.
    pub after: PlotSpec,
    /// Where the moved curve or group was.
    pub from: SeriesPage,
    /// Where it went.
    pub to: SeriesPage,
    /// The right axis layer the move created.
    pub created: Option<usize>,
}

/// Destination of an import batch. Each file produces a sheet; new
/// workbooks are created only after a file is successfully analyzed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportDestination {
    ActiveBook(NodeId),
    NewBookPerFile,
    NewBookForAll,
}

/// Where an import puts its new workbooks (#537): next to
/// [`ImportDestination`], which says how many workbooks and what they hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportFolder {
    /// An existing folder of the project, the root included. A folder that is
    /// gone when Import runs (script, undo) means the root, and a message says
    /// so.
    Existing(NodeId),
    /// A folder made when Import runs, inside `parent`, in the same single
    /// history entry as the workbooks. `parent` falls back to the root as above.
    New {
        /// The folder that will hold the new one.
        parent: NodeId,
        /// Its name, typed in the window.
        name: String,
    },
}

/// One row of the list of folders the window offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportFolderChoice {
    /// The folder.
    pub id: NodeId,
    /// Depth below the root (0 for the root).
    pub depth: usize,
    /// Its path from the root, "A / B" ("Project" for the root).
    pub label: String,
}

/// What a file drop asks to do — see [`file_drop_plan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropPlan {
    /// `.stf` projects: each opens in a new StokesForge window.
    pub projects: Vec<PathBuf>,
    /// `.toml` files: each becomes a Script Settings object (#548).
    pub settings: Vec<PathBuf>,
    /// `.py` and `.pyst` files: a script to run, after a confirmation (#552).
    pub scripts: Vec<PathBuf>,
    /// Data files to import.
    pub data: Vec<PathBuf>,
    /// Destination of the data files.
    pub destination: ImportDestination,
}

/// Pure decision of a drop: the drop location sets the destination (a
/// workbook under the cursor receives one sheet per file, anywhere
/// else a shared new workbook), the `.stf` extension makes a
/// file a project to open rather than data to import, and `.py` / `.pyst`
/// make it a script to run (never data, #552).
pub fn file_drop_plan(paths: &[PathBuf], target_book: Option<NodeId>) -> DropPlan {
    let has_extension = |path: &PathBuf, wanted: &str| {
        path.extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case(wanted))
    };
    let is_project = |path: &PathBuf| has_extension(path, "stf");
    let is_settings = |path: &PathBuf| has_extension(path, "toml");
    let is_script = |path: &PathBuf| has_extension(path, "py") || has_extension(path, "pyst");
    DropPlan {
        projects: paths.iter().filter(|p| is_project(p)).cloned().collect(),
        settings: paths.iter().filter(|p| is_settings(p)).cloned().collect(),
        scripts: paths.iter().filter(|p| is_script(p)).cloned().collect(),
        data: paths
            .iter()
            .filter(|p| !is_project(p) && !is_settings(p) && !is_script(p))
            .cloned()
            .collect(),
        destination: target_book.map_or(
            ImportDestination::NewBookForAll,
            ImportDestination::ActiveBook,
        ),
    }
}

/// A file "reads well" when the recipe splits it into at least
/// one column and one row of which a value is a number. Otherwise the drop
/// opens the import window rather than creating an empty or
/// unreadable sheet.
fn reads_well(bytes: &[u8], recipe: &stokesforge_import::ImportRecipe) -> bool {
    stokesforge_import::parse(bytes, recipe).is_ok_and(|table| {
        table
            .columns
            .iter()
            .any(|column| column.values.iter().any(|value| !value.is_nan()))
    })
}

/// Last successful import: what is needed to reopen it in the import window
/// to correct it ("Reopen Last Import…"). Every file keeps its own recipe.
#[derive(Debug, Clone)]
struct LastImport {
    destination: ImportDestination,
    folder: ImportFolder,
    /// The files imported, each with the recipe it was read with.
    each: Vec<(PathBuf, stokesforge_import::ImportRecipe)>,
}

/// Where a background import comes from: a recipe for all the files
/// (`Action::StartImport`), a recipe for each file (the import window), or a
/// file drop (the recipe of each file is chosen by the template store and the
/// detector, `stokesforge_import::recipe_for_file`).
enum ImportSource {
    Menu(Box<stokesforge_import::ImportRecipe>),
    Each(Vec<(PathBuf, stokesforge_import::ImportRecipe)>),
    Drop {
        /// Workbook under the cursor at the time of the drop.
        target_book: Option<NodeId>,
    },
}

/// What the import thread returns: the items read, the files that need the
/// import window (drop only: a doubt left, a refusal, a table that does not
/// read) and the templates used.
struct ImportReply {
    items: Vec<ImportItem>,
    for_window: Vec<PathBuf>,
    models: Vec<String>,
    /// The Origin projects among the files (#490): read here, on the
    /// background thread, and given to the chooser instead of the recipes.
    origin: Vec<origin_import::OriginRead>,
}

/// Import in progress on a background thread: reading and analyzing the files
/// (the slow part) do not block the interface; the sheets are created
/// by [`AppState::poll_import`] when everything is ready.
struct ImportJob {
    destination: ImportDestination,
    folder: ImportFolder,
    /// `Some(target workbook)` for a drop, `None` for the menu import.
    dropped: Option<Option<NodeId>>,
    total: usize,
    done: Arc<std::sync::atomic::AtomicUsize>,
    /// Set by Stop: the analysis thread stops between two files.
    stop: Arc<std::sync::atomic::AtomicBool>,
    started: std::time::Instant,
    reply: mpsc::Receiver<ImportReply>,
    /// Reply received but not applied: the graph properties are
    /// open and their history macro would absorb the import.
    ready: Option<ImportReply>,
    /// Refused files that were left out of the import.
    skipped: usize,
}

/// Transient state of the import window (see `stokesforge_app::app` for its
/// rendering): never in history, never sent to the actor — same
/// family as [`HeaderEdit`]/[`CellEdit`]/[`NoteEdit`]. Carries everything the
/// window needs to remember between two frames, including the
/// [`stokesforge_import::store::RecipeStore`] loaded once at opening
/// (not reloaded each frame — `RecipeStore::load` touches the disk).
pub struct ImportState {
    /// Active workbook at opening, available even after a change of destination.
    pub active_book: Option<NodeId>,
    /// Chosen destination; the active workbook is offered if it exists.
    pub destination: ImportDestination,
    /// Folder of the new workbooks (#537); the creation folder at opening.
    pub folder: ImportFolder,
    /// Recipe being edited in the window.
    pub recipe: stokesforge_import::ImportRecipe,
    /// Chosen files ("Choose Files to Import"), in the order of the
    /// picker.
    pub paths: Vec<std::path::PathBuf>,
    /// Saved templates, loaded once when the window opens.
    pub store: stokesforge_import::RecipeStore,
    /// File shown in the preview (index in `paths`).
    pub preview_index: usize,
    /// Recently imported files, loaded at opening.
    pub recent: stokesforge_import::RecentFiles,
    /// Preview held during typing (S-T1, #224): the recipe as it
    /// was before the typing and the instant of the last change; as long as it
    /// is there, previews are computed on this recipe, not on `recipe`.
    held_preview: Option<(stokesforge_import::ImportRecipe, f64)>,
    /// The recipe at the last frame, to recognize a change.
    seen_recipe: stokesforge_import::ImportRecipe,
    /// Bytes of the chosen files, read once per path (the file
    /// is no longer reread each frame).
    bytes: std::cell::RefCell<ImportBytesCache>,
    /// The workbook the import would create, built once per reading (#807).
    result: std::cell::RefCell<Option<import_result::Cached>>,
    /// What the detector and the templates said about each file, and the
    /// recipe edited per kind of file.
    pub auto: ImportAuto,
    /// The map of the file shown and the parse of each file, rebuilt only when
    /// the file or the recipe changes.
    pub(crate) cache: std::cell::RefCell<import_auto::ImportCache>,
    /// What the screen is sure of, what it doubts, the templates in use.
    pub checks: ImportChecks,
    /// The first-use guide is open.
    pub guide_open: bool,
    /// Which opening of the import window this is (a new number at each
    /// `open_import`): the interface keys the state of its folds with it, so
    /// that "Advanced" starts closed at each opening.
    pub opening: u64,
}

/// Typing pause before a preview is recomputed (S-T1, #224), in seconds.
pub const PREVIEW_PAUSE_SECONDS: f64 = 0.3;

impl ImportState {
    /// The recipe on which previews are computed: the one from before the
    /// typing as long as the pause has not elapsed, otherwise the current recipe.
    pub fn preview_recipe(&self) -> &stokesforge_import::ImportRecipe {
        self.held_preview
            .as_ref()
            .map_or(&self.recipe, |(recipe, _)| recipe)
    }

    /// To call once per frame, **after** painting the fields. `typing`:
    /// a text field has the focus; `now`: the instant of the frame. During
    /// typing, a change of the recipe shows in the previews only after
    /// [`PREVIEW_PAUSE_SECONDS`] without another change; outside typing (list,
    /// box, button) it is immediate. Returns the time remaining before the
    /// update, to request as the next frame.
    pub fn debounce_preview(&mut self, typing: bool, now: f64) -> Option<f64> {
        if !typing {
            self.held_preview = None;
            self.seen_recipe = self.recipe.clone();
            return None;
        }
        if self.recipe != self.seen_recipe {
            let before = std::mem::replace(&mut self.seen_recipe, self.recipe.clone());
            let shown = self.held_preview.take().map_or(before, |(held, _)| held);
            self.held_preview = Some((shown, now));
        }
        let (_, changed_at) = self.held_preview.as_ref()?;
        let remaining = PREVIEW_PAUSE_SECONDS - (now - changed_at);
        if remaining <= 0.0 {
            self.held_preview = None;
            return None;
        }
        Some(remaining)
    }
}

/// Bytes read per path (or the read failure message).
type ImportBytesCache = std::collections::HashMap<PathBuf, Result<Arc<Vec<u8>>, ImportReadError>>;

/// Why the import window cannot show a file: data, without a
/// sentence — `errors::import::read_message` puts it into a sentence at display.
#[derive(Debug, Clone)]
pub enum ImportReadError {
    /// The wizard is not open.
    NoImport,
    /// The file `path` could not be read.
    Read {
        path: PathBuf,
        error: Arc<std::io::Error>,
    },
    /// The content of the file is not a readable table.
    Parse(stokesforge_import::ImportError),
}

/// Kind of window of the [`ProjectTreeNode`] shown by the Project
/// Manager panel — the subset of `NodeKind::is_window()` that has a window to
/// open on the UI side (`Unknown` has none: nothing to show for a node
/// kind that this reader does not understand, invariant 10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    /// Workbook — `stokesforge_app::app` opens it as `Tab::Book`.
    Book,
    /// Graph — `Tab::Graph`.
    Graph,
    /// Note — `Tab::Note`.
    Note,
    /// Script Settings — `Tab::ScriptSettings` (#548).
    ScriptSettings,
}

/// A node as the Project Manager panel shows it: an expandable
/// folder, or a clickable leaf window. Built by
/// [`AppState::project_tree`], which **stops** at `Workbook`/`Graph`/
/// `Note` — never descending into the sheets of a workbook nor
/// into the content of a graph, these kinds are leaves of that tree
/// even if they are not leaves of `Tree` (`Workbook` has `Worksheet`
/// children in the model, but none in this view).
#[derive(Debug, Clone, PartialEq)]
pub enum ProjectTreeNode {
    /// Storage folder.
    Folder {
        /// Identifier of the folder.
        id: NodeId,
        /// Displayed name.
        name: String,
        /// Ordered children, folders and windows mixed — the order of the tree.
        children: Vec<ProjectTreeNode>,
    },
    /// Clickable window, never expanded further.
    Window {
        /// Identifier of the window.
        id: NodeId,
        /// Displayed name.
        name: String,
        /// Kind of the window.
        kind: WindowKind,
    },
}

impl ProjectTreeNode {
    /// The identifier of the folder or window.
    pub fn id(&self) -> NodeId {
        match self {
            ProjectTreeNode::Folder { id, .. } | ProjectTreeNode::Window { id, .. } => *id,
        }
    }
}

/// What [`Action::CutObjects`] remembers (#423).
#[derive(Debug, Clone)]
struct CutMark {
    ids: Vec<NodeId>,
    /// `clipboard_origin()` at the cut: a reopened project is another origin.
    origin: String,
    /// The transport text of the cut: only a paste of this very text moves.
    text: String,
}

/// The state of the test bench: a handle to the actor, the last snapshot
/// received, what is selected, the current file path, the last message
/// and the entry in progress.
pub struct AppState {
    /// Client handle to the actor that owns the `Project`.
    handle: SessionHandle,
    /// Last snapshot received: frozen, to be refreshed after any mutation.
    snapshot: Snapshot,
    /// Deferred drops of the server thread (see `Garbage`).
    garbage: autosave::Garbage,
    defer_garbage: bool,
    /// Sheet shown in the grid of each **open** workbook —
    /// the `Workbook -> Worksheet` selected in its own tab
    /// `app::tab::Tab::Book`. A workbook with no entry here (or
    /// whose entry became invalid) falls back to its first sheet,
    /// see [`AppState::selected_sheet_in`] — so the map never needs
    /// to be pre-filled.
    selected_sheets: std::collections::HashMap<NodeId, NodeId>,
    /// Path of the working file (typed by hand, see `stokesforge_app::app`).
    path: String,
    /// Conservative mark of the last save, without pinning the buffers
    /// of an old tree. An undo also asks for confirmation.
    saved_revision: Option<(u64, u64)>,
    /// Autosave and recovery (#317, `state/autosave.rs`).
    autosave: autosave::AutosaveState,
    /// Gesture waiting for the answer "Discard Changes · Cancel · Save" (S-F4).
    unsaved_pending: Option<UnsavedGesture>,
    /// Gesture to continue once the project is saved (Save answer).
    after_save: Option<UnsavedGesture>,
    /// Nothing holds the application any more: the window can close.
    quit_ready: bool,
    /// Serious failure waiting to be read (S-M8).
    alert: Option<Alert>,
    /// Export that would overwrite a file the picker has not seen (S-F3).
    pending_overwrite: Option<(PathBuf, Box<PlotSpec>, Option<NodeId>)>,
    /// The **Export Graph** window (#576), when open.
    export_graph_window: Option<crate::export_window::ExportGraphWindow>,
    /// An image with data a drop asks to open (#576).
    figure_to_open: Option<PathBuf>,
    /// The graphs of an Office document being opened (#578).
    documents: office_document::Documents,
    /// The "edit this object" mode (#577), `None` in an ordinary session.
    object_edit: Option<object_edit::ObjectEdit>,
    /// The LibreOffice module section of Preferences (#577).
    office_module: office_module::OfficeModule,
    /// The Python tab of Preferences (#641).
    python_environments: python_environments::PythonEnvironments,
    /// The open extensions and their previews (#617).
    extensions: crate::extensions::ExtensionsState,
    /// The graph of the image just opened (#576).
    opened_figure_graphs: Vec<NodeId>,
    /// Nodes selected in the Project Manager, kept by the shell (#425): a new
    /// window is created in their folder ([`AppState::creation_folder`]).
    pm_selection: Vec<NodeId>,
    /// The **source** file of the last load and what its read
    /// discarded, as long as that has not been saved (#309, F3): overwriting it
    /// would delete that data from disk, hence the confirmation. Set by
    /// [`AppState::mark_loaded`] and `load` (nothing if the file is clean);
    /// cleared by a successful save to this path, `new_project` or
    /// another load.
    discarded_source: Option<DiscardedSource>,
    /// The save is waiting for the answer to the confirmation above;
    /// distinct from a failure (no alert, `after_save` kept).
    pending_discarded_save: Option<PendingDiscardedSave>,
    /// Sheet whose tab is in name editing.
    renaming_sheet: Option<NodeId>,
    /// The closed ratio locks between the width and the height of a graph's
    /// image, per graph, for the session (#426). Never saved.
    size_locks: std::collections::HashMap<NodeId, crate::frame_sizes::SizeLock>,
    /// Row drop waiting for the choice of the X axis (#166).
    pending_row_drop: Option<PendingRowDrop>,
    object_clipboard_origin: String,
    object_clipboard_output: Option<String>,
    /// The last Cut, until a paste, a Copy, a new Cut or a project change
    /// (#423).
    cut_mark: Option<CutMark>,
    /// The `(origin, text)` of a cut already pasted: a cut pastes once, a later
    /// paste of that same text does nothing until a Copy or a Cut replaces it
    /// (#423).
    consumed_cut: Option<(String, String)>,
    /// The representations of the figure to offer to the system, prepared by
    /// [`Action::CopyGraphFigure`] and picked up by the window (#149).
    figure_clipboard: Option<Vec<FigureBytes>>,
    /// The table of values of a "Copy All", waiting for the window (#564).
    table_clipboard: Option<TableClipboard>,
    /// The LibreOffice drawing of a copy with data (#576), picked up with it.
    figure_drawing: Option<Vec<u8>>,
    /// The OLE object of the copy with data just prepared (Windows, #579).
    figure_object: Option<FigureObject>,
    /// Copy Graph with Data offers the OLE object and its picture only (#579,
    /// form 579-3 R1). On by default on Windows, where Office pastes it;
    /// tests turn it on elsewhere.
    copy_object_only: bool,
    /// Cap of the data a copied figure carries, in bytes of base64 text.
    graph_data_limit: usize,
    copied_objects: Vec<(NodeId, NodeId, bool)>,
    object_manager_open: bool,
    object_manager_preferences: Preferences,
    /// Last folder of each kind a file dialog was answered in, this session only
    /// (#148).
    folder_memory: crate::default_folders::FolderMemory,
    /// Last message meant for the user.
    status: Option<StatusMessage>,
    /// The last 50 status bar messages (S-M6).
    status_log: std::collections::VecDeque<StatusMessage>,
    /// How many messages were ever recorded: monotonic, unlike `status_log`
    /// (capped at 50). The shell compares it before and after an action to
    /// know whether that action said something (#471).
    recorded_count: u64,
    /// Number of the current (or last) gesture: one per outermost `dispatch`,
    /// and one per message said outside any `dispatch` (#453). A message
    /// carries it; the status bar rule compares it.
    gesture_id: u64,
    /// How deep the `dispatch` calls nest: the outermost call is the gesture.
    gesture_depth: u32,
    /// A font gesture is being checked for missing faces (#584): the inner
    /// dispatches of the same gesture do not check again.
    face_check_active: bool,
    /// Above zero while a background pass runs (poll, autosave): its messages
    /// belong to no gesture (#453).
    background_depth: u32,
    /// The gesture that last reported a failure on the status line; read by
    /// `gesture_failed`.
    last_error_gesture: Option<u64>,
    /// The message history window is open.
    status_history_open: bool,
    /// The project's low R² values by type (#290), recomputed at each snapshot.
    low_r2_groups: Vec<crate::r_squared::LowRSquaredGroup>,
    /// The list of the "low R²" badge is open (#290): a separate
    /// state, which does not overwrite `alert`.
    low_r2_list_open: bool,
    keyboard_shortcuts_open: bool,
    /// The Formula Functions window is open, and the family it shows (#402).
    formula_functions_open: bool,
    formula_functions_family: usize,
    /// The About window is open (#382).
    about_open: bool,
    /// The preferences window is open (#148).
    preferences_open: bool,
    /// Error raised while a modal dialog is open (S-M7, #228):
    /// it shows in the dialog footer, never in the status bar.
    dialog_error: Option<String>,
    /// Cell entry in progress, if any.
    editing: Option<CellEdit>,
    /// Note entry in progress, if any (see [`NoteEdit`]).
    note_editing: Option<NoteEdit>,
    /// Script Settings text entry in progress, if any (see [`SettingsEdit`]).
    settings_editing: Option<SettingsEdit>,
    /// Parsed text of the Script Settings objects shown (see [`SettingsView`]).
    settings_cache: std::collections::HashMap<NodeId, SettingsParsed>,
    /// Script Settings objects created by a gesture, to open as windows.
    settings_to_open: Vec<NodeId>,
    /// Current draft of a graph's properties window, if there
    /// is one (see [`PlotEdit`]).
    plot_edit: Option<PlotEdit>,
    /// Graph properties window, if it is open (see
    /// [`PlotSettings`]).
    plot_settings: Option<PlotSettings>,
    /// A history macro is open for the properties window:
    /// its gestures apply live (preview) but form only one
    /// history entry, set on confirmation; cancelling rejects it.
    plot_macro_open: bool,
    /// A change made in the properties window grew a Fixed figure past its
    /// reserve (#405): the window's history macro ends with its own notice
    /// ("Edit Graph Properties"), which would hide the warning, so the warning
    /// is given again when the window closes.
    figure_grew_in_window: bool,
    /// The same for a missing face (#584): a font change made in the window
    /// that gave bold or italic text a family without that face, said again
    /// at close if the gap is still there.
    face_gap_in_window: Option<(NodeId, face_gaps::FaceGapNote)>,
    /// Colors saved for the user, outside the project (see
    /// [`crate::user_colors`]).
    user_colors: UserColors,
    /// The user's graph themes, kept on this machine (#539, see
    /// [`crate::user_themes`]).
    user_themes: UserThemes,
    /// The theme Copy Theme put aside (#541): the app's own clipboard, never the
    /// system one. Session memory, outside the history.
    theme_clipboard: Option<stokesforge_plot::GraphTheme>,
    /// The theme each graph equals, derived and cached (#635).
    theme_links: themes::ThemeLinkCache,
    /// The looks of graphs that differ from their theme, listed as variants (#635).
    variants: Vec<themes::Variant>,
    variant_stamp: Option<(u64, stokesforge_session::Revision)>,
    /// The Apply Theme window (#541), while it is open.
    theme_window: Option<crate::themes::ThemeWindow>,
    /// The Save Theme As window (#541), while it is open.
    save_theme_window: Option<crate::themes::SaveThemeWindow>,
    /// The Rename Theme window (#542), while it is open.
    rename_theme_window: Option<crate::themes::RenameThemeWindow>,
    /// The user theme whose deletion waits for its confirmation (#542).
    pending_theme_delete: Option<crate::themes::ThemeKey>,
    /// The theme selected in the picker of the Theme tab (#542).
    theme_selection: Option<crate::themes::ThemeKey>,
    /// Current grid selection of each displayed sheet — pure UI
    /// state, never in the history (see the head doc of
    /// [`crate::selection`]). Missing key = no selection in this
    /// sheet.
    selection: std::collections::HashMap<NodeId, Selection>,
    /// Entry in progress in a column header field, if any.
    header_editing: Option<HeaderEdit>,
    /// The refusal computed for the formula being typed, kept for the frames
    /// that follow: the grid asks for it every frame, and the loop check walks
    /// the formulas of the project (#403). Valid for one buffer on one
    /// revision of one project.
    formula_refusal_memo: std::cell::RefCell<Option<FormulaRefusalMemo>>,
    /// Why each kept formula does not compute, for one revision and epoch of the
    /// project (#433): the grid asks every frame, and the strict re-read of a
    /// formula walks the sheets. The error, not the sentence: a language change
    /// is followed.
    formula_issue_memo: std::cell::RefCell<Option<FormulaIssueMemo>>,
    /// Column ranks and row count of the worksheets drawn, per snapshot (#534): the
    /// grid asks the selection about every cell, and walking the worksheet for each
    /// made a frame of a 1000-column sheet cost seconds.
    sheet_index_memo: std::cell::RefCell<Option<SheetIndexMemo>>,
    /// A comma range just rewritten in the F(x)= field of a column (#433): the
    /// grid takes it once and paints the orange state for 10 s.
    formula_rewrites: Vec<FormulaRewrite>,
    /// Sentences of the comma rewrites made by the paste in progress, the
    /// first of which the status bar shows once the paste is done.
    /// The formula the field wrote when it rewrote a comma range, kept so the
    /// orange state lives only while the column still holds it (#433): red,
    /// undone, replaced or removed, it is gone.
    /// How many formula bindings the status bar has already told (#433): the
    /// session counts the kept formulas it bound when their column or sheet
    /// appeared, the snapshot carries the count.
    seen_bound: u64,
    /// Last structured grid clipboard, set by [`AppState::
    /// copy_selection`]/[`AppState::copy_full_columns`] — pure UI state, like
    /// [`AppState::selection`]: never in the history, never sent to
    /// the actor. `None` as long as nothing has been copied in this
    /// session (or after a paste that left it intact: copying never
    /// empties it, only a new `copy_selection`/`copy_full_columns`
    /// replaces it).
    grid_clipboard: Option<GridClipboard>,
    /// Exact text pushed to the **system** clipboard at the same time as
    /// [`AppState::grid_clipboard`] — lets [`AppState::paste`] decide
    /// whether the text received from egui is our own copy (replays the structure)
    /// or external text (see [`external_clipboard_from_text`]).
    clipboard_text: Option<String>,
    /// Selection on which Delete has just **emptied** the cells (not yet
    /// deleted) — see [`AppState::consume_delete_key`]. `Some`
    /// between the two steps of a double press on Delete: a second
    /// press on *exactly* the same selection of the same sheet
    /// deletes (shifts what follows) rather than emptying again what is already
    /// empty. Reset as soon as the selection changes (it no longer compares
    /// equal to the remembered anchor) or explicitly by [`AppState::
    /// forget_delete_repeat`] before any other grid mutation on the
    /// same selection, so that a Delete after a Cut/Backspace/
    /// paste starts again at the first step rather than deleting by
    /// surprise.
    delete_repeat: Option<(NodeId, Selection)>,
    /// State of the import window, as long as it is open — see
    /// [`ImportState`].
    import_state: Option<ImportState>,
    /// Dropped `.stf` projects, each to open in a new StokesForge
    /// window: the state starts no process (testable without a window), the
    /// window layer empties them through [`AppState::take_projects_to_open`].
    projects_to_open: Vec<PathBuf>,
    /// Column whose file metadata window is open
    /// (read-only, transient: never in the history).
    metadata_view: Option<NodeId>,
    /// Column shown in the column-results window (#564); one window only.
    results_view: Option<NodeId>,
    /// Form of the analysis window, if it is open (#181).
    analysis: Option<crate::analysis::AnalysisForm>,
    /// The pick mode started from the analysis window (#630), while it is on.
    pick: Option<pick::PickMode>,
    /// Gestures the pick mode has refused (a window flashes its frame).
    pick_refusals: u64,
    /// For each calculation with a very low R², the fingerprint of that R² at the last
    /// snapshot: the box (#288) opens only when it changes.
    low_r2_seen: std::collections::BTreeMap<NodeId, Vec<(usize, u64)>>,
    /// For each graph with a scale that has a domain, the points its axes
    /// hid at the last snapshot checked (#684): the status line speaks only
    /// when a gesture raises them.
    hidden_seen: hidden_points::Seen,
    /// The latest analyses run, the most recent first (#249).
    analysis_recent: Vec<crate::analysis_recent::RecentAnalysis>,
    /// Calculation whose deletion waits for confirmation (M8).
    pending_calculation_delete: Option<NodeId>,
    pending_analysis_replacement: bool,
    /// The `AnalyzeRows` group open for the current analysis window
    /// (#253): closed by Apply, aborted by Cancel.
    analysis_rows_macro: bool,
    /// Transposed sheet whose refresh waits for the confirmation
    /// to overwrite edited values (#253).
    pending_transpose_relink: Option<NodeId>,
    pending_follow_rows: Option<transpose::FollowRowsOffer>,
    /// See [`transpose::TransposeXMemo`].
    transpose_x_memo: std::cell::RefCell<Option<transpose::TransposeXMemo>>,
    /// The export (or copy) of a graph that shows out-of-date series,
    /// waiting for the user's answer (#198).
    pending_stale_export: Option<Action>,
    /// "Column used by a calculation" window open after a
    /// deletion (#306).
    column_use: Option<column_use::ColumnUseNotice>,
    /// Sheet whose Ctrl+Shift+C waits for the answer "values or formulas"
    /// (#306): set only when a copied column carries a formula.
    pending_full_copy: Option<NodeId>,
    /// Import in progress on a background thread.
    import_job: Option<ImportJob>,
    /// A finished import is being applied by the server thread, with the lock
    /// released (#475): a second import, a new project and the autosave wait.
    import_applying: bool,
    /// What the script's thread calls after sending its reply: wakes the server
    /// thread at once instead of leaving it to its 50 ms look (#475). A plain
    /// closure: the state knows nothing of the thread nor of egui.
    waker: Option<Wake>,
    /// Workbooks created by an import that the thread applied: the paint pass
    /// opens them as windows (#475).
    books_to_open: Vec<NodeId>,
    /// Workbooks `create_import_book` made since the last
    /// `take_created_books`, in order (#537): imports find their workbooks
    /// here, never by counting the children of a folder.
    created_books: Vec<NodeId>,
    /// Columns the last Origin import created, by Origin column (#556); read
    /// with `take_origin_created_columns`.
    origin_created_columns: std::collections::BTreeMap<OriginColumnKey, Option<NodeId>>,
    /// Start of a formula recalculation the interface did not wait for (#239);
    /// `None` when none is running. As long as it is set, the snapshot is
    /// not refreshed (the actor would answer only at the end) and the status bar
    /// shows the indicator and Stop.
    recalc_since: Option<std::time::Instant>,
    /// Highest revision returned by the actor to a command from this
    /// interface. During a long recalculation the snapshot is not re-read
    /// (`recalc_since`): without this mark, [`AppState::has_unsaved_work`] would not
    /// see the command already applied and closing the window would lose
    /// the change without asking.
    applied_revision: u64,
    /// The session actor is dead (panic, #310): the model is lost, nothing
    /// can be saved or opened any more; one can only close.
    session_lost: bool,
    /// Close without asking "Discard Changes · Cancel · Save": the demo
    /// forced by `STOKESFORGE_DEMO=1` is disposable, and
    /// `STOKESFORGE_SAVE_PROMPT=0` turns it on for any project (#682).
    /// Applies to Quit only; New and Open… always ask.
    quit_without_prompt: bool,
    /// Where to write the backup copy when the actor dies; `None`: none
    /// (tests). See [`crate::recovery`].
    recovery_dir: Option<PathBuf>,
    /// Last successful import, to resume it in the wizard.
    last_import: Option<LastImport>,
    /// Last successful Origin import (#490), when it is more recent than
    /// `last_import`: the chooser reopens on the same files and ticks.
    last_origin_import: Option<origin_import::OriginChooser>,
    /// The Origin chooser (#490), when open. It is painted only while the
    /// import wizard is closed ([`AppState::origin_import_open`]).
    origin_import: Option<origin_import::OriginChooser>,
    /// The window `Formulas with Different Values` (#556), when open over the
    /// chooser.
    origin_formulas: Option<origin_formulas::OriginFormulaForm>,
    /// Files imported successfully, to be added to the recent files by the
    /// window layer ([`AppState::take_imported_paths`]).
    recent_to_record: Vec<PathBuf>,
    /// Text of the script area.
    script_source: String,
    /// The last file run in this session (#552): "Run Again" and the picker's
    /// starting folder. Never in the project, never in the preferences.
    last_script_file: Option<PathBuf>,
    /// A dropped script waiting for its confirmation (#552).
    pending_script_drop: Option<PathBuf>,
    /// A file run asks the console to show itself (un-collapse); read once by
    /// the shell ([`AppState::take_script_reveal`]).
    script_reveal: bool,
    /// Output of the last script run, if there has been one.
    script_output: Option<ScriptOutput>,
    /// The script engine, once started (lazily, at the first run). A **shared
    /// slot**: the detached run thread fills it the moment the engine exists,
    /// so Stop reaches it during the very first run too (#552). One engine
    /// for the whole session, shared by `Arc` with the run thread.
    engine: EngineSlot,
    /// Stop clicked while the run had not yet entered the script (Python
    /// still starting): applied by [`AppState::poll_script`] as soon as the
    /// script runs, cleared at the start and at the end of every run, so it
    /// never leaks into the next one.
    script_stop_pending: bool,
    /// Reply channel of a run in progress on a detached thread.
    /// `Some` until [`AppState::poll_script`] has received a reply.
    pending_script: Option<mpsc::Receiver<PendingScriptResult>>,
    /// Raised by the detached thread of the **first** run once Python is
    /// prepared (#641): until then the status bar reads "Preparing Python…",
    /// then "Running script…". `None` when the engine already existed.
    script_prepared: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// The axis ranges of every graph when the running script started (#583).
    script_ranges_before: Option<GraphRanges>,
    /// The (graph, layer, axis) whose range a script wrote, until the app
    /// drains them with [`AppState::take_script_range_writes`] (#583).
    script_range_writes: Vec<(NodeId, usize, stokesforge_plot::AxisSide)>,
    /// The sub-tab of the last axis page drawn, on any axis: where the
    /// « More… » of an axis leads (#686). Lives as long as the application.
    axis_section: AxisSection,
}

/// Shared slot holding the script engine once the run thread has created it.
type EngineSlot = Arc<Mutex<Option<Arc<ScriptEngine>>>>;

/// What a script run executes (#552): the console's text, or a file.
enum ScriptJob {
    Text(String),
    File(PathBuf),
}

/// Why a run did not produce an outcome.
enum ScriptFailure {
    /// The Python environment of the scripts could not be prepared (#639): the
    /// log says why.
    Environment(PathBuf),
    /// The engine refused or lost the run.
    Engine(ScriptError),
}

/// What the detached run thread hands back to [`AppState::poll_script`]: the
/// engine (newly created or reused, so the caller can put it in
/// the cache) and the script result.
type PendingScriptResult = (
    Option<Arc<ScriptEngine>>,
    Result<ScriptOutcome, ScriptFailure>,
);

impl AppState {
    /// Builds the state from an actor handle. `Err` only if
    /// the actor does not answer — there is then nothing to display at all.
    ///
    /// Preselects no sheet: with one workbook per tab
    /// (`stokesforge_app::app::Tab::Book`), there is no longer "the" grid to prepare
    /// at opening — each workbook tab falls back to its first
    /// sheet by itself ([`AppState::selected_sheet_in`]) as soon as it
    /// opens.
    ///
    /// **Never** touches the Python interpreter: see the section "The
    /// Python script" at the top of this module.
    pub fn new(handle: SessionHandle, path: String) -> SessionResult<Self> {
        Self::new_with_preferences(handle, path, Preferences::load())
    }

    /// Storage injection, notably to test actions without writing
    /// the preferences of the user's machine.
    pub fn new_with_preferences(
        handle: SessionHandle,
        path: String,
        preferences: Preferences,
    ) -> SessionResult<Self> {
        let snapshot = handle.snapshot()?;
        let analysis_recent = preferences.analysis_recent().to_vec();
        let preferences_folder = preferences.config_folder().map(Path::to_path_buf);
        // Never deduced from `path`: a file that exists is not a loaded
        // project (#315). `main` sets the mark through [`AppState::mark_loaded`].
        let saved_revision = None;
        let autosave = autosave::AutosaveState::at((snapshot.revision, snapshot.geometry_revision));
        let mut state = Self {
            handle,
            snapshot,
            saved_revision,
            autosave,
            unsaved_pending: None,
            after_save: None,
            quit_ready: false,
            alert: None,
            pending_overwrite: None,
            export_graph_window: None,
            figure_to_open: None,
            documents: office_document::Documents::default(),
            object_edit: None,
            office_module: office_module::OfficeModule::default(),
            python_environments: python_environments::PythonEnvironments::default(),
            extensions: crate::extensions::ExtensionsState::new(),
            opened_figure_graphs: Vec::new(),
            pm_selection: Vec::new(),
            discarded_source: None,
            pending_discarded_save: None,
            renaming_sheet: None,
            size_locks: std::collections::HashMap::new(),
            pending_row_drop: None,
            object_clipboard_origin: format!(
                "{}:{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
            ),
            object_clipboard_output: None,
            cut_mark: None,
            consumed_cut: None,
            figure_clipboard: None,
            table_clipboard: None,
            figure_drawing: None,
            figure_object: None,
            copy_object_only: cfg!(windows),
            graph_data_limit: stokesforge_persistence::clipboard::MAX_OBJECT_CLIPBOARD_BYTES,
            copied_objects: Vec::new(),
            selected_sheets: std::collections::HashMap::new(),
            path,
            object_manager_open: preferences.object_manager_open(),
            object_manager_preferences: preferences,
            folder_memory: crate::default_folders::FolderMemory::default(),
            status: None,
            status_log: std::collections::VecDeque::new(),
            recorded_count: 0,
            gesture_id: 0,
            gesture_depth: 0,
            face_check_active: false,
            background_depth: 0,
            last_error_gesture: None,
            status_history_open: false,
            low_r2_groups: Vec::new(),
            low_r2_list_open: false,
            keyboard_shortcuts_open: false,
            formula_functions_open: false,
            formula_functions_family: 0,
            about_open: false,
            preferences_open: false,
            dialog_error: None,
            editing: None,
            note_editing: None,
            settings_editing: None,
            settings_cache: std::collections::HashMap::new(),
            settings_to_open: Vec::new(),
            plot_edit: None,
            plot_settings: None,
            plot_macro_open: false,
            figure_grew_in_window: false,
            face_gap_in_window: None,
            user_colors: UserColors::load(),
            // Next to the preferences actually in use: a test that injects a
            // preferences file never reads the real library of the machine.
            user_themes: UserThemes::load_from(
                preferences_folder.map(|folder| folder.join(crate::user_themes::FILE_NAME)),
            ),
            theme_clipboard: None,
            theme_links: themes::ThemeLinkCache::default(),
            variants: Vec::new(),
            variant_stamp: None,
            theme_window: None,
            save_theme_window: None,
            rename_theme_window: None,
            pending_theme_delete: None,
            theme_selection: None,
            selection: std::collections::HashMap::new(),
            header_editing: None,
            formula_refusal_memo: std::cell::RefCell::new(None),
            formula_issue_memo: std::cell::RefCell::new(None),
            sheet_index_memo: std::cell::RefCell::new(None),
            formula_rewrites: Vec::new(),
            seen_bound: 0,
            grid_clipboard: None,
            clipboard_text: None,
            delete_repeat: None,
            import_state: None,
            projects_to_open: Vec::new(),
            metadata_view: None,
            results_view: None,
            analysis: None,
            pick: None,
            pick_refusals: 0,
            low_r2_seen: std::collections::BTreeMap::new(),
            hidden_seen: hidden_points::Seen::default(),
            analysis_recent,
            pending_calculation_delete: None,
            pending_analysis_replacement: false,
            analysis_rows_macro: false,
            pending_transpose_relink: None,
            pending_follow_rows: None,
            transpose_x_memo: std::cell::RefCell::new(None),
            pending_stale_export: None,
            column_use: None,
            pending_full_copy: None,
            import_job: None,
            import_applying: false,
            waker: None,
            books_to_open: Vec::new(),
            created_books: Vec::new(),
            origin_created_columns: std::collections::BTreeMap::new(),
            recalc_since: None,
            garbage: autosave::Garbage::default(),
            defer_garbage: false,
            applied_revision: 0,
            session_lost: false,
            quit_without_prompt: false,
            recovery_dir: crate::recovery::default_dir(),
            last_import: None,
            last_origin_import: None,
            origin_import: None,
            origin_formulas: None,
            recent_to_record: Vec::new(),
            script_source: String::new(),
            last_script_file: None,
            pending_script_drop: None,
            script_reveal: false,
            script_output: None,
            engine: EngineSlot::default(),
            script_stop_pending: false,
            pending_script: None,
            script_prepared: None,
            script_ranges_before: None,
            script_range_writes: Vec::new(),
            axis_section: AxisSection::default(),
        };
        state.remap_default_theme_after_migration();
        state.seed_low_r2();
        state.refresh_low_r2_groups();
        Ok(state)
    }

    /// Says in the status bar, as a warning kept until the next message (like
    /// the comma sentence), which column a kept formula now reads, once per
    /// binding (#433, Q3): the session bound it inside the gesture that made
    /// the column or sheet appear, and the snapshot counts it. An undo says
    /// nothing (it unbinds without counting), nor does a new project or a
    /// loaded file (`reopened`), which only resynchronize the count. A binding
    /// that was undone before this snapshot (Stop) no longer reads and is
    /// skipped.
    fn tell_bound_formulas(&mut self, reopened: bool) {
        let report = std::sync::Arc::clone(&self.snapshot.bound);
        let new = report.count.saturating_sub(self.seen_bound);
        self.seen_bound = report.count;
        if reopened || new == 0 {
            return;
        }
        let tree = &self.snapshot.tree;
        let told = usize::try_from(new)
            .unwrap_or(usize::MAX)
            .min(report.recent.len());
        let lines: Vec<(String, String)> = report.recent[report.recent.len() - told..]
            .iter()
            .filter_map(|column| {
                let formula = tree.node(*column)?.as_column()?.meta().formula.as_ref()?;
                formula.compile().ok()?;
                Some((
                    tree.column_letters(*column)?,
                    tree.formula_letters(*column)?,
                ))
            })
            .collect();
        match lines.as_slice() {
            [] => {}
            [(column, formula)] => {
                self.warn(tr!(
                    "status-formula-now-reads",
                    count = 1,
                    column = column.as_str(),
                    formula = formula.as_str()
                ));
            }
            many => {
                self.warn(tr!(
                    "status-formula-now-reads",
                    count = many.len(),
                    column = "",
                    formula = ""
                ));
            }
        }
    }

    /// A new sender identity for a detached window (#21, #475): a handle to the
    /// same session that the actor does not take for the main window's. The
    /// window keeps it and puts it into the state for its own pass only
    /// ([`Self::replace_session_identity`]), so that a write it makes while the
    /// main window holds a macro open is refused instead of absorbed into that
    /// macro (and carried away by its undo).
    #[must_use]
    pub fn new_session_identity(&self) -> SessionHandle {
        self.handle.with_new_identity()
    }

    /// Swaps the sender identity the state writes with; returns the previous
    /// one. The shell pairs the two calls with a guard that gives it back, even
    /// on a panic.
    #[must_use]
    pub fn replace_session_identity(&mut self, handle: SessionHandle) -> SessionHandle {
        std::mem::replace(&mut self.handle, handle)
    }

    /// The sub-tab of the last axis page drawn (#686).
    pub fn axis_section(&self) -> AxisSection {
        self.axis_section
    }

    /// Records the sub-tab an axis page shows.
    pub fn set_axis_section(&mut self, section: AxisSection) {
        self.axis_section = section;
    }

    /// The (graph, layer, axis) whose range a script wrote since the last
    /// call (#583): the app removes their zoom so the range shows at once.
    pub fn take_script_range_writes(&mut self) -> Vec<(NodeId, usize, stokesforge_plot::AxisSide)> {
        std::mem::take(&mut self.script_range_writes)
    }

    /// Last snapshot received.
    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// The shell tells the state which nodes the Project Manager has selected.
    pub fn set_project_manager_selection(&mut self, selection: Vec<NodeId>) {
        self.pm_selection = selection;
    }

    /// The folder a new window is created in (#425), see
    /// [`crate::creation_folder::creation_folder`].
    pub fn creation_folder(&self) -> NodeId {
        crate::creation_folder::creation_folder(&self.snapshot.tree, &self.pm_selection)
    }

    /// Tree of the last snapshot.
    pub fn tree(&self) -> &Arc<Tree> {
        &self.snapshot.tree
    }

    /// Sheet shown in the grid of workbook `book`: the last one
    /// selected by [`Action::SelectSheet`] for this workbook if it
    /// still exists and still belongs to it, otherwise its first sheet.
    /// `None` only if `book` has no sheet left (or no longer exists).
    ///
    /// Always recomputed, never cached: this is what makes the map
    /// [`AppState::selected_sheets`](Self) self-healing — a workbook
    /// never explicitly selected, or whose selection was made
    /// invalid by a deletion, falls back by itself to its first
    /// sheet at the next call, without going through [`AppState::refresh`].
    pub fn selected_sheet_in(&self, book: NodeId) -> Option<NodeId> {
        let tree = &self.snapshot.tree;
        if let Some(&sheet) = self.selected_sheets.get(&book) {
            if tree
                .node(sheet)
                .is_some_and(|node| node.kind().is_worksheet() && node.parent() == Some(book))
            {
                return Some(sheet);
            }
        }
        tree.node(book)?.children().iter().copied().find(|id| {
            tree.node(*id)
                .is_some_and(|node| node.kind().is_worksheet())
        })
    }

    /// Path of the working file.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Replaces the path of the working file.
    pub fn set_path(&mut self, path: String) {
        self.path = path;
    }

    /// Declares the current project **loaded from** [`AppState::path`]: it
    /// then has nothing to save. Called by the binary after a real
    /// load, never for a demo project nor because a file of the
    /// same name exists (#315). The `report` of this read is told
    /// like that of the File menu (#309): otherwise the first Save
    /// would silently delete what the read discarded.
    pub fn mark_loaded(&mut self, report: &stokesforge_session::LoadReport) {
        self.saved_revision = Some((self.snapshot.revision, self.snapshot.geometry_revision));
        self.autosave_mark_clean();
        self.discarded_source = DiscardedSource::of(PathBuf::from(&self.path), report);
        if let Some(text) = discarded_calculations_text(report) {
            self.warn(text);
        }
    }

    /// #529: `count` graphs had their automatic axis ranges written while a
    /// file was opened (outside the history): the project is modified, and the
    /// orange line says so. Nothing when no axis was written.
    pub fn mark_ranges_written(&mut self, count: usize) {
        if count > 0 {
            self.saved_revision = None;
            self.warn(tr!("status-ranges-written", count = count));
        }
    }

    /// Records the geometry of content window `node` with the
    /// actor. This view setting does not go through the history: moving
    /// a window must not add a step to undo.
    ///
    /// Does not refresh the snapshot after each move: the actor
    /// already holds the geometry its next save will serialize, and
    /// a round trip per frame would make dragging needlessly costly.
    pub fn set_window_geometry(
        &mut self,
        node: NodeId,
        geometry: stokesforge_session::WindowGeometry,
    ) {
        if let Err(err) = self.handle.set_window_geometry(node, geometry) {
            self.fail(tr!(
                "error-window-geometry",
                cause = errors::session::error_message(&err)
            ));
        }
    }

    /// Records the width of column `column` with the actor (#325).
    /// Same status as [`AppState::set_window_geometry`]: a view setting
    /// that does not go through the history (nothing to undo) and that the
    /// save writes into the `.stf`, by `NodeId`.
    ///
    /// Does not refresh the snapshot — one more round trip for nothing: the
    /// local copy of the table is only kept up to date, so that
    /// [`AppState::column_width`] reads back what was just set before the
    /// next refresh (the `geometry_revision` counter, for its part, is
    /// the actor's, read at refresh: it is what then marks
    /// the project modified). A width that is not a strictly positive
    /// finite real is ignored by the actor.
    pub fn set_column_width(&mut self, column: NodeId, width: f32) {
        match self.handle.set_column_width(column, width) {
            Ok(_) => {
                if stokesforge_persistence::is_valid_column_width(width) {
                    Arc::make_mut(&mut self.snapshot.column_widths).insert(column, width);
                }
            }
            Err(err) => self.fail(tr!(
                "error-column-width",
                cause = errors::session::error_message(&err)
            )),
        }
    }

    /// Those of the columns `columns` that have a retained width (#330): what
    /// "reset to default width" can still change. Empty =
    /// the menu entry is greyed out.
    pub fn columns_with_width(&self, columns: &[NodeId]) -> Vec<NodeId> {
        columns
            .iter()
            .copied()
            .filter(|column| self.column_width(*column).is_some())
            .collect()
    }

    /// Why the type of `column` cannot be changed (#431): it is computed by
    /// a formula, or produced by an analysis calculation. `None` = retypable.
    /// A formula wins when a column is both.
    fn column_type_lock_of(&self, column: NodeId) -> Option<ColumnTypeLock> {
        let tree = self.tree();
        if tree
            .node(column)
            .and_then(|node| node.as_column())
            .is_some_and(|column| column.meta().formula.is_some())
        {
            return Some(ColumnTypeLock::Formula);
        }
        tree.calculation_of_column(column)
            .map(|_| ColumnTypeLock::Calculated)
    }

    /// Those of the columns `columns` whose type can change (#431): no
    /// formula, not a calculation output. The Type action touches only these.
    pub fn columns_with_changeable_type(&self, columns: &[NodeId]) -> Vec<NodeId> {
        columns
            .iter()
            .copied()
            .filter(|column| self.column_type_lock_of(*column).is_none())
            .collect()
    }

    /// Why the Type entries are greyed for `columns` (#431): `Some` only when
    /// **no** targeted column can change type (and there is one); the formula
    /// reason wins over the calculation one.
    pub fn column_type_lock(&self, columns: &[NodeId]) -> Option<ColumnTypeLock> {
        let locks: Vec<_> = columns
            .iter()
            .map(|column| self.column_type_lock_of(*column))
            .collect();
        if locks.is_empty() || locks.iter().any(Option::is_none) {
            return None;
        }
        if locks.contains(&Some(ColumnTypeLock::Formula)) {
            Some(ColumnTypeLock::Formula)
        } else {
            Some(ColumnTypeLock::Calculated)
        }
    }

    /// All the columns of `sheet` (#330), for "reset the whole sheet
    /// to default width".
    pub fn sheet_column_ids(&self, sheet: NodeId) -> Vec<NodeId> {
        self.visible_columns(sheet)
            .into_iter()
            .map(|(id, _, _)| id)
            .collect()
    }

    /// Resets the columns `columns` to the default width with the actor
    /// (#330): their key is removed, here too in the local copy of
    /// the snapshot (like [`AppState::set_column_width`]), so that
    /// [`AppState::column_width`] returns `None` before the next refresh.
    pub fn reset_column_widths(&mut self, columns: &[NodeId]) {
        match self.handle.reset_column_widths(columns) {
            Ok(_) => {
                let widths = Arc::make_mut(&mut self.snapshot.column_widths);
                for column in columns {
                    widths.remove(column);
                }
            }
            Err(err) => self.fail(tr!(
                "error-column-width",
                cause = errors::session::error_message(&err)
            )),
        }
    }

    /// The retained width of column `column`, in logical points; `None`
    /// for a column never resized (the grid then applies its
    /// default width). Read from the snapshot: see
    /// [`AppState::set_column_width`].
    pub fn column_width(&self, column: NodeId) -> Option<f32> {
        self.snapshot.column_widths.get(&column).copied()
    }

    /// Last message meant for the user.
    pub fn status(&self) -> Option<&StatusMessage> {
        self.status.as_ref()
    }

    /// The error to show in the footer of the open modal dialog (S-M7, #228);
    /// none when no content dialog is open.
    pub fn dialog_error(&self) -> Option<&str> {
        if self.modal_dialog_open() {
            self.dialog_error.as_deref()
        } else {
            None
        }
    }

    /// Is a content modal dialog open (import, graph properties,
    /// analysis)? Its errors then go in its footer (S-M7).
    fn modal_dialog_open(&self) -> bool {
        self.import_state.is_some()
            || self.origin_import_open()
            || self.plot_settings.is_some()
            || self.analysis.is_some()
            || self.theme_window.is_some()
            || self.save_theme_window.is_some()
            || self.export_graph_window.is_some()
            || self.rename_theme_window.is_some()
            || self.pending_theme_delete.is_some()
    }

    /// The remembered size and position of each kind of dialog (S-F8).
    pub fn dialog_geometries(
        &self,
    ) -> &std::collections::BTreeMap<String, crate::preferences::DialogGeometry> {
        self.object_manager_preferences.dialog_geometries()
    }

    /// Current text of the script area.
    pub fn script_source(&self) -> &str {
        &self.script_source
    }

    /// Replaces the text of the script area.
    pub fn set_script_source(&mut self, source: String) {
        self.script_source = source;
    }

    /// Output of the last script run, if there has been one.
    pub fn script_output(&self) -> Option<&ScriptOutput> {
        self.script_output.as_ref()
    }

    /// Why a script cannot start now (#552): the reason shown on a greyed-out
    /// Run, Run File… or Run Again; `None` when one can.
    #[must_use]
    pub fn script_blocked_reason(&self) -> Option<String> {
        if self.script_running() {
            Some(tr!("disabled-script-running"))
        } else {
            None
        }
    }

    /// Calls the waker, if one is set: wakes the server thread now.
    pub fn wake_server(&self) {
        if let Some(wake) = &self.waker {
            wake();
        }
    }

    /// Sets what wakes the server thread when a script ends (#475).
    pub fn set_waker(&mut self, waker: Wake) {
        self.waker = Some(waker);
    }

    /// True while a script is running (between [`Action::RunScript`] and the
    /// [`AppState::poll_script`] that collects its result).
    #[must_use]
    pub fn script_running(&self) -> bool {
        self.pending_script.is_some()
    }

    /// Label of the "Undo" action: `Some("Undo Edit Cells in Column A")`
    /// (put into a sentence by [`history_text`]), or `None` if the stack is empty
    /// (the menu entry is then greyed out).
    pub fn undo_label(&self) -> Option<String> {
        self.snapshot
            .history
            .undo_label
            .as_ref()
            .map(|label| tr!("history-undo-entry", label = history_text(label)))
    }

    /// Label of the "Redo" action, `None` if nothing to redo.
    pub fn redo_label(&self) -> Option<String> {
        self.snapshot
            .history
            .redo_label
            .as_ref()
            .map(|label| tr!("history-redo-entry", label = history_text(label)))
    }

    /// True if there is something to undo.
    pub fn can_undo(&self) -> bool {
        self.snapshot.history.can_undo
    }

    /// Current revision of the snapshot — used by `stokesforge_app::app` to detect,
    /// after an [`AppState::dispatch`], whether the action really produced a
    /// command (`Action::PlotColumns` on a selection without Y sends
    /// none, the revision does not move).
    pub fn revision(&self) -> stokesforge_session::Revision {
        self.snapshot.revision
    }

    /// True if there is something to redo.
    pub fn can_redo(&self) -> bool {
        self.snapshot.history.can_redo
    }

    /// The columns and the row count of `sheet`, computed once per snapshot (#534).
    fn sheet_index(&self, sheet: NodeId) -> std::sync::Arc<SheetIndex> {
        let (revision, epoch) = (self.snapshot.revision, self.snapshot.epoch);
        let mut memo = self.sheet_index_memo.borrow_mut();
        let current = match memo.take() {
            Some(current) if current.revision == revision && current.epoch == epoch => current,
            _ => SheetIndexMemo {
                revision,
                epoch,
                sheets: std::collections::HashMap::new(),
            },
        };
        let current = memo.insert(current);
        std::sync::Arc::clone(current.sheets.entry(sheet).or_insert_with(|| {
            std::sync::Arc::new(SheetIndex {
                ranks: ColumnRanks::new(&self.snapshot.tree, sheet),
                rows: row_count_in(&self.snapshot.tree, sheet),
            })
        }))
    }

    /// Columns of `sheet`, in model order: `(NodeId, name, type)`.
    /// Empty if `sheet` is not (or no longer) a sheet of this project.
    pub fn visible_columns(&self, sheet: NodeId) -> Vec<(NodeId, String, ColumnType)> {
        visible_columns_in(&self.snapshot.tree, sheet)
    }

    /// The current [`PlotSpec`] of `graph`, or `None` if it is not (or
    /// no longer) a graph of this project.
    pub fn plot_spec(&self, graph: NodeId) -> Option<PlotSpec> {
        current_plot_spec(&self.snapshot.tree, graph)
    }

    /// Drag payload of a selection of columns of `sheet` to an
    /// open graph ([`ColumnDragPayload`]), or `None` if `sheet` has
    /// no selection or if its selection covers no column
    /// ([`Selection::columns`]) — no drag is possible without a column, even
    /// from the grab zone. `stokesforge_app::app::grid::grid_contents` calls it
    /// every frame to know whether there is anything at all to offer to the
    /// drag; having nothing selected disables the whole grab zone
    /// there rather than letting it start an empty drag.
    pub fn column_drag_payload(&self, sheet: NodeId) -> Option<ColumnDragPayload> {
        let selection = self.selection(sheet)?;
        // Only a selection of **whole** columns can be dragged (#160):
        // no cells or rows.
        if !selection.is_columns() {
            return None;
        }
        let columns = selection.columns(&self.snapshot.tree, sheet);
        if columns.is_empty() {
            None
        } else {
            Some(ColumnDragPayload { sheet, columns })
        }
    }

    /// Drag payload of rows of `sheet` to a graph
    /// ([`RowDragPayload`]), or `None` outside the two preconditions of #166:
    /// a selection of **whole rows** (row-number gutter), and the special
    /// x' row present — at least one column of the sheet
    /// carries a value in it. Without x', no gesture: a row has no abscissa.
    pub fn row_drag_payload(&self, sheet: NodeId) -> Option<RowDragPayload> {
        let selection = self.selection(sheet)?;
        if !selection.is_full_rows() || x_prime_columns(&self.snapshot.tree, sheet).is_empty() {
            return None;
        }
        let row_count = self.row_count(sheet);
        let rows: Vec<usize> = selection
            .full_row_indices()
            .into_iter()
            .filter(|row| *row < row_count)
            .collect();
        (!rows.is_empty()).then_some(RowDragPayload { sheet, rows })
    }

    /// The rows an **analysis** of the selection would take (#493): whole rows
    /// (row-number gutter) of a sheet with at least one Y column, x' or not.
    /// Without x' the transposed sheet numbers the columns 1, 2, 3... The
    /// gestures that plot rows keep [`AppState::row_drag_payload`].
    pub fn analysis_rows_target(&self, sheet: NodeId) -> Option<RowDragPayload> {
        let selection = self.selection(sheet)?;
        let tree = &self.snapshot.tree;
        let has_y = tree.children(sheet).ok()?.iter().any(|id| {
            tree.node(*id)
                .and_then(|n| n.as_column())
                .is_some_and(|c| c.meta().role == stokesforge_core::ColumnRole::Y)
        });
        if !selection.is_full_rows() || !has_y {
            return None;
        }
        let row_count = self.row_count(sheet);
        let rows: Vec<usize> = selection
            .full_row_indices()
            .into_iter()
            .filter(|row| *row < row_count)
            .collect();
        (!rows.is_empty()).then_some(RowDragPayload { sheet, rows })
    }

    /// The row drop waiting for the choice of the X axis (#166), with the
    /// number of rows concerned, or `None`.
    pub fn pending_row_drop(&self) -> Option<(NodeId, usize)> {
        self.pending_row_drop
            .as_ref()
            .map(|pending| (pending.graph, pending.rows.len()))
    }

    /// Number of rows of `sheet` — the **maximum** of the lengths of its
    /// columns, not the length of the first: a sheet is not a
    /// rectangular table. 0 if `sheet` is not (or no longer) a sheet.
    pub fn row_count(&self, sheet: NodeId) -> usize {
        self.sheet_index(sheet).rows
    }

    /// Index of the **entry row** of `sheet`: the empty row the grid always
    /// shows below the last data row (also when the sheet has 0 rows). It is
    /// pure interface, not model data — not saved, not plotted, not read by a
    /// formula — so [`AppState::row_count`] does not count it. Typing in it
    /// creates the row (a `SetCells` through [`Action::CommitCell`]). The one
    /// definition: navigation and selection use it, never `row_count` plus one.
    pub fn entry_row(&self, sheet: NodeId) -> usize {
        self.row_count(sheet)
    }

    /// Text to display in a cell: [`MISSING_TEXT_DISPLAY`] for an
    /// absent value (`Cell::Text(None)`, including out of bounds — `get`
    /// returns `None` past the end of a text column), `""` for a
    /// numeric missing value (`NaN`) or for an empty string that is
    /// **present** (`Cell::Text(Some(String::new()))`), otherwise the
    /// formatted value.
    ///
    /// # A9 (option 2, `guide-de-correction-robustesse.md` §F1/§F8) — two
    /// different things must not look the same
    ///
    /// The model distinguishes `Some("")` (an empty string that was written) from
    /// `None` (nothing was ever written) — the only missing value
    /// of text (see the head doc of `column.rs`, invariant F1). Before this
    /// fix, `cell_text` returned `""` in both cases: nothing, on
    /// screen, told which of the two was in front of
    /// the eyes — anomaly A9 (the display half; the other half, the survival of
    /// `Some("")` when crossing a cell, is already fixed in
    /// `commit_cell`, option 1).
    ///
    /// The convention chosen here: an **absent** value displays as a
    /// single non-breaking space U+00A0 ([`MISSING_TEXT_DISPLAY`]) — visible
    /// nowhere (it fills the cell like a blank), but distinct from the
    /// empty string in memory, and from a character a user never types
    /// when trying to write ordinary text (unlike a
    /// dash or a question mark, since "nothing" as well as "—" are
    /// genuine possible answers to a question). An empty string that is
    /// **present** keeps `""`: that is literally what it is.
    ///
    /// # Numeric formatting
    ///
    /// A number is written as its **exact value** (`format_exact`, from
    /// `stokesforge-core`, #222): it is the text for editing, copying and
    /// comparing entries, identical to the conversion
    /// `Column::set_column_type` (§F8). What the grid *paints* is
    /// [`AppState::cell_display`], rounded to 6 digits.
    pub fn cell_text(&self, column: NodeId, row: usize) -> String {
        cell_text_in(&self.snapshot.tree, column, row)
    }

    /// The text the grid paints for a cell (6 significant digits,
    /// #222). For everything else — editing, copying, comparing —
    /// [`AppState::cell_text`].
    pub fn cell_display(&self, column: NodeId, row: usize) -> String {
        cell_display_in(&self.snapshot.tree, column, row)
    }

    /// True if `(column, row)` carries a numeric value — see
    /// [`cell_is_numeric_in`].
    pub fn cell_is_numeric(&self, column: NodeId, row: usize) -> bool {
        cell_is_numeric_in(&self.snapshot.tree, column, row)
    }

    /// Display metadata of a column (role, unit, long name,
    /// comment, formula) — [`stokesforge_core::ColumnMeta::default`] if
    /// `column` is not (or no longer) a column of this project.
    pub fn column_meta(&self, column: NodeId) -> ColumnMeta {
        self.snapshot
            .tree
            .node(column)
            .and_then(Node::as_column)
            .map(|c| c.meta().clone())
            .unwrap_or_default()
    }

    /// Current grid selection of `sheet`, if there is one.
    pub fn selection(&self, sheet: NodeId) -> Option<&Selection> {
        self.selection.get(&sheet)
    }

    /// Sets a single-cell selection (the anchor of a future
    /// rectangle) — simple click. Transient mutation (like
    /// [`AppState::begin_edit`]): no effect on the model, so safe to
    /// call directly during rendering rather than through [`Action`].
    pub fn select_cell(&mut self, sheet: NodeId, column: NodeId, row: usize) {
        self.selection.insert(sheet, Selection::cell(column, row));
    }

    /// Extends the current selection of `sheet` up to `(column, row)`,
    /// keeping the anchor already set — drag or Shift-click. Continues a
    /// rectangle already started in a header field, but stops at the
    /// boundary rather than crossing it (see [`Selection::
    /// extend_row_to`] and the head doc of [`crate::selection`]); sets a
    /// single-cell selection if `sheet` had none yet, or if
    /// the current selection is a range of columns (letter row),
    /// a range of rows (row-number gutter) or a range of
    /// whole header fields (field label in the gutter) — those
    /// drags remain distinct gestures, see [`AppState::
    /// extend_column_selection`]/[`AppState::extend_row_selection`]/
    /// [`AppState::extend_header_row_selection`].
    ///
    /// The entry row ([`AppState::entry_row`]) is never part of a range (#440).
    /// From an anchor on a real row, a target on or below the entry row stops at
    /// the last data row (the anchor stays). From an anchor on the entry row, a
    /// target on a data row moves the anchor to the last data row of its column:
    /// the range then covers the target row .. the last data row. From the entry
    /// row to the entry row (or on a sheet without rows) nothing changes.
    pub fn extend_selection(&mut self, sheet: NodeId, column: NodeId, row: usize) {
        let row_count = self.row_count(sheet);
        let anchor = self
            .selection
            .get(&sheet)
            .and_then(|selection| selection.anchor(&self.snapshot.tree, sheet));
        let rangeable = self.selection.get(&sheet).is_some_and(|selection| {
            !selection.is_columns() && !selection.is_full_rows() && !selection.is_header_rows()
        });
        if rangeable {
            if let Some(GridCursor::Data(anchor_column, anchor_row)) = anchor {
                if anchor_row >= row_count {
                    // Anchored on the entry row.
                    if row >= row_count {
                        return;
                    }
                    let mut selection = Selection::cell(anchor_column, row_count - 1);
                    selection.extend_row_to(GridCursor::Data(column, row));
                    self.selection.insert(sheet, selection);
                    return;
                }
            }
        }
        let anchored_on_data = matches!(anchor, Some(GridCursor::Data(_, r)) if r < row_count);
        let row = if anchored_on_data {
            row.min(row_count.saturating_sub(1))
        } else {
            row
        };
        match self.selection.get_mut(&sheet) {
            Some(selection) if rangeable => selection.extend_row_to(GridCursor::Data(column, row)),
            _ => self.select_cell(sheet, column, row),
        }
    }

    /// Selects `column` entirely — click on its header letter.
    pub fn select_column(&mut self, sheet: NodeId, column: NodeId) {
        self.selection.insert(sheet, Selection::column(column));
    }

    /// Ctrl+click on a letter: adds or removes `column` from the selection
    /// and moves the anchor there (#159). Sets a simple selection again if the
    /// current selection is not a set of columns — only one kind
    /// at a time.
    pub fn toggle_column_selection(&mut self, sheet: NodeId, column: NodeId) {
        match self.selection.get_mut(&sheet) {
            Some(selection) if selection.is_columns() => {
                selection.toggle_column(&self.snapshot.tree, sheet, column)
            }
            _ => self.select_column(sheet, column),
        }
        self.drop_selection_if_empty(sheet);
    }

    /// Shift+click on a letter: the selection becomes the range anchor →
    /// `column` (the columns set by Ctrl+click disappear). Ctrl+Shift+click
    /// and the drag, which are additive, go through
    /// [`AppState::extend_column_selection`].
    pub fn extend_column_selection_replacing(&mut self, sheet: NodeId, column: NodeId) {
        match self.selection.get_mut(&sheet) {
            Some(selection) if selection.is_columns() => selection.extend_columns_replacing(column),
            _ => self.select_column(sheet, column),
        }
    }

    /// Extends the current column range of `sheet` up to `column`,
    /// keeping the anchor already set — drag or Shift-click on the letter
    /// row. Sets a single-column selection if `sheet` had none
    /// yet, or if the current selection is not already a range of
    /// columns — a drag that crosses the boundary from the data,
    /// the header fields or the row-number gutter to the letter
    /// row always sets a simple selection again, same
    /// policy as on the keyboard (see [`AppState::move_selection`]).
    pub fn extend_column_selection(&mut self, sheet: NodeId, column: NodeId) {
        match self.selection.get_mut(&sheet) {
            Some(selection) if selection.is_columns() => selection.extend_columns_to(column),
            _ => self.select_column(sheet, column),
        }
    }

    /// Removes from `sheet` a selection that the last gesture emptied (Ctrl+click
    /// that removes the last column, row or cell).
    fn drop_selection_if_empty(&mut self, sheet: NodeId) {
        let empty = self
            .selection
            .get(&sheet)
            .is_some_and(|selection| selection.columns(&self.snapshot.tree, sheet).is_empty());
        if empty {
            self.selection.remove(&sheet);
        }
    }

    /// Ctrl+click on a row number: adds or removes `row` (#159).
    pub fn toggle_row_selection(&mut self, sheet: NodeId, row: usize) {
        match self.selection.get_mut(&sheet) {
            Some(selection) if selection.is_full_rows() => selection.toggle_row(row),
            _ => self.select_row(sheet, row),
        }
        self.drop_selection_if_empty(sheet);
    }

    /// Shift+click on a row number: the range anchor → `row` replaces
    /// everything; Ctrl+Shift+click and the drag go through
    /// [`AppState::extend_row_selection`].
    pub fn extend_row_selection_replacing(&mut self, sheet: NodeId, row: usize) {
        match self.selection.get_mut(&sheet) {
            Some(selection) if selection.is_full_rows() => {
                selection.extend_full_rows_replacing(row)
            }
            _ => self.select_row(sheet, row),
        }
    }

    /// Ctrl+click on a cell: adds or removes the cell (#159). Sets
    /// a simple selection again if the current selection is not a set of
    /// cells of the same zone.
    pub fn toggle_cell_selection(&mut self, sheet: NodeId, column: NodeId, row: usize) {
        let target = GridCursor::Data(column, row);
        let handled = match self.selection.get_mut(&sheet) {
            Some(selection) => selection.toggle_cell(&self.snapshot.tree, sheet, target),
            None => false,
        };
        if !handled {
            self.select_cell(sheet, column, row);
        }
        self.drop_selection_if_empty(sheet);
    }

    /// Ctrl+click on a header field: same rule as
    /// [`AppState::toggle_cell_selection`], header side.
    pub fn toggle_header_field_selection(
        &mut self,
        sheet: NodeId,
        column: NodeId,
        field: HeaderField,
    ) {
        let target = GridCursor::Header(column, field);
        let handled = match self.selection.get_mut(&sheet) {
            Some(selection) => selection.toggle_cell(&self.snapshot.tree, sheet, target),
            None => false,
        };
        if !handled {
            self.select_header_field(sheet, column, field);
        }
        self.drop_selection_if_empty(sheet);
    }

    /// Ctrl+drag from a cell: opens a new rectangle while
    /// keeping the previous ones (#159).
    pub fn add_cell_selection(&mut self, sheet: NodeId, column: NodeId, row: usize) {
        let handled = match self.selection.get_mut(&sheet) {
            Some(selection) => selection.add_cell(GridCursor::Data(column, row)),
            None => false,
        };
        if !handled {
            self.select_cell(sheet, column, row);
        }
    }

    /// Ctrl+drag from a header field: counterpart of
    /// [`AppState::add_cell_selection`].
    pub fn add_header_field_selection(
        &mut self,
        sheet: NodeId,
        column: NodeId,
        field: HeaderField,
    ) {
        let handled = match self.selection.get_mut(&sheet) {
            Some(selection) => selection.add_cell(GridCursor::Header(column, field)),
            None => false,
        };
        if !handled {
            self.select_header_field(sheet, column, field);
        }
    }

    /// Selects `row` entirely (all the visible columns of
    /// `sheet`) — click on its number in the gutter. Counterpart of
    /// [`AppState::select_column`].
    pub fn select_row(&mut self, sheet: NodeId, row: usize) {
        self.selection.insert(sheet, Selection::row(row));
    }

    /// Extends the current row range of `sheet` up to `row`,
    /// keeping the anchor already set — drag or Shift-click on the row-number
    /// gutter. Sets a single-row selection if `sheet`
    /// had none yet, or if the current selection is not already a
    /// range of rows — a drag that crosses the boundary from the
    /// data, the header fields or the letter row to the
    /// gutter always sets a simple selection again, counterpart of
    /// [`AppState::extend_column_selection`].
    pub fn extend_row_selection(&mut self, sheet: NodeId, row: usize) {
        match self.selection.get_mut(&sheet) {
            Some(selection) if selection.is_full_rows() => selection.extend_full_rows_to(row),
            _ => self.select_row(sheet, row),
        }
    }

    /// Selects a specific header field (long name/unit/comment/
    /// formula) — simple click, same behavior as [`AppState::
    /// select_cell`] for a data cell.
    pub fn select_header_field(&mut self, sheet: NodeId, column: NodeId, field: HeaderField) {
        self.selection
            .insert(sheet, Selection::header_field(column, field));
    }

    /// Extends the current range of `sheet` up to the field `(column, field)`,
    /// keeping the anchor already set — drag or Shift-click on one of the 4
    /// field rows. Continues a rectangle already started in the
    /// data, but stops at the boundary rather than crossing it
    /// (see [`Selection::extend_row_to`] and the head doc of [`crate::
    /// selection`]); sets a single-field selection if `sheet` had
    /// none yet, or if the current selection is a range of
    /// columns (letter row), a range of rows (row-number
    /// gutter) or a range of whole header fields (field label
    /// in the gutter) — those drags remain distinct
    /// gestures, see [`AppState::extend_column_selection`]/[`AppState::
    /// extend_row_selection`]/[`AppState::extend_header_row_selection`].
    pub fn extend_header_field_selection(
        &mut self,
        sheet: NodeId,
        column: NodeId,
        field: HeaderField,
    ) {
        match self.selection.get_mut(&sheet) {
            Some(selection)
                if !selection.is_columns()
                    && !selection.is_full_rows()
                    && !selection.is_header_rows() =>
            {
                selection.extend_row_to(GridCursor::Header(column, field))
            }
            _ => self.select_header_field(sheet, column, field),
        }
    }

    /// Selects `field` entirely (all the visible columns of
    /// `sheet`) — click on its label in the gutter ("Long Name",
    /// "Units", "Comments", "F(x)="). Counterpart of [`AppState::
    /// select_row`], header side.
    pub fn select_header_row(&mut self, sheet: NodeId, field: HeaderField) {
        self.selection.insert(sheet, Selection::header_row(field));
    }

    /// Extends the current whole-header-field range of `sheet` up to
    /// `field`, keeping the anchor already set — drag or Shift-click on a
    /// field label in the gutter. Sets a single whole-field
    /// selection if `sheet` had none yet, or if the current selection
    /// is not already a range of this kind — a drag that crosses
    /// the boundary from the data, the header fields of a single
    /// column or the letter row to the gutter always sets
    /// a simple selection again, counterpart of [`AppState::extend_row_selection`].
    pub fn extend_header_row_selection(&mut self, sheet: NodeId, field: HeaderField) {
        match self.selection.get_mut(&sheet) {
            Some(selection) if selection.is_header_rows() => selection.extend_header_rows_to(field),
            _ => self.select_header_row(sheet, field),
        }
    }

    /// Clears the selection of `sheet` (no effect on the model).
    pub fn deselect_all(&mut self, sheet: NodeId) {
        self.selection.remove(&sheet);
    }

    /// Visible columns of `sheet`, in order — just the identifiers,
    /// for keyboard navigation ([`AppState::move_selection`]/
    /// [`AppState::move_selection_tab`]) as for [`AppState::paste`].
    fn column_order(&self, sheet: NodeId) -> Vec<NodeId> {
        self.sheet_index(sheet).ranks.ids().to_vec()
    }

    /// Moves the selection of `sheet` by one cell in `direction` (arrow
    /// keys), keeping the anchor already set if `extend`
    /// (Shift+arrow extends the rectangle rather than moving the selected
    /// cell). Up/Down cross the boundary between the header (the
    /// 4 fields, see [`HeaderField`]) and the data: Up from the
    /// first data row reaches the Formula field (the lowest of the
    /// 4), Down from the Formula field reaches the first data
    /// row, Up from the Long Name field (the highest) does nothing —
    /// the letter row does not enter this navigation, it must be
    /// clicked to be selected (see [`Selection::grid_cursor`]).
    /// Crossing this boundary always sets a single-cell selection again,
    /// even under Shift: a range cannot mix data cells
    /// and header fields. Left/Right never change
    /// row. Clamped to the grid edges — never wraps to the next
    /// line (see [`AppState::move_selection_tab`] for that) nor adds a
    /// row. Down stops on the entry row ([`AppState::entry_row`]), one past the
    /// last data row; writing in it is what creates the row. No effect
    /// if `sheet` has a range of columns selected (letter row)
    /// or no selection — transient mutation, like [`AppState::
    /// select_cell`].
    pub fn move_selection(&mut self, sheet: NodeId, direction: MoveDirection, extend: bool) {
        /// Row crossed by the arrow-key navigation: either one of the 4
        /// header fields, or a data row — see the doc of
        /// [`AppState::move_selection`].
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Row {
            Header(HeaderField),
            Data(usize),
        }
        impl Row {
            fn up(self) -> (Self, bool) {
                use HeaderField::{Comment, Formula, LongName, Unit, XPrime};
                match self {
                    Row::Data(0) => (Row::Header(Formula), true),
                    Row::Data(row) => (Row::Data(row - 1), false),
                    Row::Header(XPrime) => (self, false),
                    Row::Header(LongName) => (Row::Header(XPrime), false),
                    Row::Header(Unit) => (Row::Header(LongName), false),
                    Row::Header(Comment) => (Row::Header(Unit), false),
                    Row::Header(Formula) => (Row::Header(Comment), false),
                }
            }
            fn down(self, last_row: usize) -> (Self, bool) {
                use HeaderField::{Comment, Formula, LongName, Unit, XPrime};
                match self {
                    Row::Header(Formula) => (Row::Data(0), true),
                    Row::Header(XPrime) => (Row::Header(LongName), false),
                    Row::Header(LongName) => (Row::Header(Unit), false),
                    Row::Header(Unit) => (Row::Header(Comment), false),
                    Row::Header(Comment) => (Row::Header(Formula), false),
                    Row::Data(row) => (Row::Data((row + 1).min(last_row)), false),
                }
            }
        }

        let Some(from) = self.selection.get(&sheet).and_then(Selection::grid_cursor) else {
            return;
        };
        let (from_column, from_row) = match from {
            GridCursor::Data(column, row) => (column, Row::Data(row)),
            GridCursor::Header(column, field) => (column, Row::Header(field)),
        };
        let order = self.column_order(sheet);
        let Some(index) = order.iter().position(|&id| id == from_column) else {
            return;
        };
        // The last reachable row is the entry row, one past the last data row.
        let last_row = self.entry_row(sheet);
        let (to_index, to_row, crossed) = match direction {
            MoveDirection::Up => {
                let (row, crossed) = from_row.up();
                (index, row, crossed)
            }
            MoveDirection::Down => {
                let (row, crossed) = from_row.down(last_row);
                (index, row, crossed)
            }
            MoveDirection::Left => (index.saturating_sub(1), from_row, false),
            MoveDirection::Right => (
                (index + 1).min(order.len().saturating_sub(1)),
                from_row,
                false,
            ),
        };
        let Some(&to_column) = order.get(to_index) else {
            return;
        };
        // Crossing the header/data boundary always sets a selection reduced to a
        // single cell again, even under Shift — mixing data
        // cells and header fields in one range would make no
        // sense (see the head doc of this method).
        let extend = extend && !crossed;
        match to_row {
            Row::Data(row) => {
                if extend {
                    self.extend_selection(sheet, to_column, row);
                } else {
                    self.select_cell(sheet, to_column, row);
                }
            }
            Row::Header(field) => {
                if extend {
                    self.extend_header_field_selection(sheet, to_column, field);
                } else {
                    self.select_header_field(sheet, to_column, field);
                }
            }
        }
    }

    /// Moves the selection of `sheet` by one cell to the next column
    /// (`backward: false`) or the previous one (`true`), wrapping to the line
    /// at the edges — Tab/Shift+Tab, as in any spreadsheet: Tab at the end of a
    /// row restarts at the beginning of the next row, Shift+Tab at the start of a row
    /// goes back to the end of the previous one. Also crosses the boundary between
    /// the header (the 4 fields) and the data, unlike the arrow
    /// keys (see [`AppState::move_selection`]) which cross it
    /// but never come into play with Tab: Tab from the
    /// Formula field (the lowest of the 4 fields) of the **last** column enters
    /// the data at `Data(0)` of the **first** column; Shift+Tab
    /// from `Data(0)` of the first column does the reverse path and
    /// reaches Formula of the last column — the symmetric entry point
    /// into the header. Within the header or the data alone, Tab
    /// moves normally (next/previous column, next/previous field
    /// or next/previous row at the column edges),
    /// clamped with no other boundary crossing. Never extends the
    /// selection (Tab does not extend, unlike the arrows under Shift); the
    /// same guards as [`AppState::move_selection`] otherwise (no effect if
    /// `sheet` has a range of columns selected or no selection).
    pub fn move_selection_tab(&mut self, sheet: NodeId, backward: bool) {
        let Some(from) = self.selection.get(&sheet).and_then(Selection::grid_cursor) else {
            return;
        };
        let order = self.column_order(sheet);
        let entry_row = self.entry_row(sheet);
        if order.is_empty() {
            return;
        }
        let from_column = match from {
            GridCursor::Data(column, _) | GridCursor::Header(column, _) => column,
        };
        let Some(index) = order.iter().position(|&id| id == from_column) else {
            return;
        };
        let last_index = order.len() - 1;

        /// Next/previous field once all the columns have been traversed
        /// for the current field, `None` at the limits (Formula going forward,
        /// Long Name going back) — Tab first traverses the columns of a
        /// fixed field, see the doc of [`AppState::move_selection_tab`].
        fn step_field(field: HeaderField, backward: bool) -> Option<HeaderField> {
            use HeaderField::{Comment, Formula, LongName, Unit, XPrime};
            match (field, backward) {
                (XPrime, false) => Some(LongName),
                (LongName, true) => Some(XPrime),
                (XPrime, true) => None,
                (LongName, false) => Some(Unit),
                (Unit, false) => Some(Comment),
                (Comment, false) => Some(Formula),
                (Formula, false) => None,
                (Unit, true) => Some(LongName),
                (Comment, true) => Some(Unit),
                (Formula, true) => Some(Comment),
            }
        }

        let to = if backward {
            match from {
                GridCursor::Header(_, field) if index > 0 => {
                    GridCursor::Header(order[index - 1], field)
                }
                GridCursor::Header(_, field) => match step_field(field, true) {
                    Some(prev) => GridCursor::Header(order[last_index], prev),
                    None => GridCursor::Header(from_column, HeaderField::XPrime),
                },
                GridCursor::Data(_, 0) if index == 0 => {
                    GridCursor::Header(order[last_index], HeaderField::Formula)
                }
                GridCursor::Data(_, row) => {
                    if index > 0 {
                        GridCursor::Data(order[index - 1], row)
                    } else {
                        GridCursor::Data(order[last_index], row.saturating_sub(1))
                    }
                }
            }
        } else {
            match from {
                GridCursor::Header(_, field) if index < last_index => {
                    GridCursor::Header(order[index + 1], field)
                }
                GridCursor::Header(_, field) => match step_field(field, false) {
                    Some(next) => GridCursor::Header(order[0], next),
                    None => GridCursor::Data(order[0], 0),
                },
                GridCursor::Data(_, row) => {
                    if index < last_index {
                        GridCursor::Data(order[index + 1], row)
                    } else {
                        GridCursor::Data(order[0], (row + 1).min(entry_row))
                    }
                }
            }
        };
        match to {
            GridCursor::Data(column, row) => self.select_cell(sheet, column, row),
            GridCursor::Header(column, field) => self.select_header_field(sheet, column, field),
        }
    }

    /// True if `(column, row)` is part of the selection of `sheet`.
    ///
    /// A selection of whole columns (letter click, Ctrl+A) never contains the
    /// entry row ([`AppState::entry_row`]).
    pub fn is_selected(&self, sheet: NodeId, column: NodeId, row: usize) -> bool {
        if self.pick_selects(column) {
            return row < self.sheet_index(sheet).rows;
        }
        let Some(selection) = self.selection.get(&sheet) else {
            return false;
        };
        let index = self.sheet_index(sheet);
        if selection.is_columns() && row >= index.rows {
            return false;
        }
        selection.contains_ranked(&index.ranks, column, row)
    }

    /// True if `column` is selected entirely (click on its header
    /// letter).
    pub fn is_column_selected(&self, sheet: NodeId, column: NodeId) -> bool {
        self.pick_selects(column)
            || self.selection.get(&sheet).is_some_and(|selection| {
                selection.is_column_selected_ranked(&self.sheet_index(sheet).ranks, column)
            })
    }

    /// True if `row` is selected entirely (click on its number
    /// in the gutter) — counterpart of [`AppState::is_column_selected`].
    pub fn is_row_selected(&self, sheet: NodeId, row: usize) -> bool {
        self.selection
            .get(&sheet)
            .is_some_and(|selection| selection.is_row_selected(row))
    }

    /// True if `field` is selected entirely (click on its
    /// label in the gutter) — counterpart of [`AppState::is_row_selected`],
    /// header side.
    pub fn is_header_row_selected(&self, sheet: NodeId, field: HeaderField) -> bool {
        self.selection
            .get(&sheet)
            .is_some_and(|selection| selection.is_header_row_selected(field))
    }

    /// True if `column` is touched by the current selection of `sheet`,
    /// whatever its kind (a single data cell of this
    /// column is enough) — see [`Selection::touches_column`]. Distinct from
    /// [`AppState::is_column_selected`], which holds only for a direct click
    /// on the letter row.
    pub fn column_touched_by_selection(&self, sheet: NodeId, column: NodeId) -> bool {
        self.pick_selects(column)
            || self.selection.get(&sheet).is_some_and(|selection| {
                selection.touches_column_ranked(&self.sheet_index(sheet).ranks, column)
            })
    }

    /// True if `row` is touched by the current selection of `sheet` —
    /// counterpart of [`AppState::column_touched_by_selection`], row side.
    pub fn row_touched_by_selection(&self, sheet: NodeId, row: usize) -> bool {
        self.selection
            .get(&sheet)
            .is_some_and(|selection| selection.touches_row(row))
    }

    /// True if `sheet` is currently selected entirely: all
    /// its visible columns, through the corner cell or Ctrl+A (see
    /// [`AppState::select_all`]).
    pub fn is_all_selected(&self, sheet: NodeId) -> bool {
        let order = self.column_order(sheet);
        !order.is_empty()
            && self
                .selection
                .get(&sheet)
                .is_some_and(|selection| selection.columns(&self.snapshot.tree, sheet) == order)
            && self
                .selection
                .get(&sheet)
                .is_some_and(Selection::is_columns)
    }

    /// Selects **all** the visible columns of `sheet`, header
    /// included and even without rows (#159) — corner cell, Ctrl+A, Edit ›
    /// Select All. No effect on a sheet without columns.
    pub fn select_all(&mut self, sheet: NodeId) {
        let order = self.column_order(sheet);
        if let Some(selection) = Selection::all_columns(&order) {
            self.selection.insert(sheet, selection);
        }
    }

    /// True if `(column, field)` is part of the range of header fields
    /// currently selected in `sheet`.
    pub fn is_header_field_selected(
        &self,
        sheet: NodeId,
        column: NodeId,
        field: HeaderField,
    ) -> bool {
        self.selection.get(&sheet).is_some_and(|selection| {
            selection.is_header_field_selected_ranked(&self.sheet_index(sheet).ranks, column, field)
        })
    }

    /// Header field selected in `sheet`, if there is one — for the
    /// keyboard shortcuts (Ctrl+C/Delete) scoped to the grid.
    pub fn selected_header_field(&self, sheet: NodeId) -> Option<(NodeId, HeaderField)> {
        self.selection.get(&sheet)?.selected_header_field()
    }

    /// What the grid context menu must offer for the
    /// current selection of `sheet` — see [`GridMenu`]. `None` if `sheet`
    /// has no selection or if it no longer designates a valid column
    /// (column deleted in the meantime): there is then no menu to
    /// open, rather than a menu whose every entry would have no effect.
    ///
    /// A right click always sets a selection before arriving here (see
    /// `app::grid::cell_widget`/`app::grid::header_field_widget`/
    /// `app::grid::column_header_widget`, which reduce the selection to the
    /// targeted cell if the right click falls outside it): the `None` occurs
    /// in practice only on a sheet emptied under the cursor.
    pub fn grid_menu(&self, sheet: NodeId) -> Option<GridMenu> {
        let selection = self.selection.get(&sheet)?;
        let columns = selection.columns(&self.snapshot.tree, sheet);
        if columns.is_empty() {
            return None;
        }
        let multi_column = columns.len() > 1;
        let (zone, plural) = if selection.is_full_rows() {
            // A range of whole rows touches by construction all
            // the columns of the sheet: `multi_column` therefore has nothing to
            // do with the plural here, unlike the other zones (see
            // the doc of `GridMenu::plural`) — only the number of *rows*
            // covered decides between "the row" and "the rows".
            let rows_span = selection
                .row_range()
                .map(|(lo, hi)| hi.saturating_sub(lo))
                .unwrap_or(0);
            (GridZone::Rows, rows_span > 0)
        } else {
            // `full_rank_range` tells the two zones of a rectangle apart by
            // the sign of its ranks (negative = header, see
            // `crate::selection::GridCursor::rank`); `None` remains only
            // for a range of whole columns, which has no single
            // rank.
            let (zone, rank_span) = match selection.full_rank_range() {
                Some((lo, hi)) if hi < 0 => (GridZone::Header, hi - lo),
                Some((lo, hi)) => (GridZone::Data, hi - lo),
                None => (GridZone::Columns, 0),
            };
            (zone, multi_column || rank_span > 0)
        };
        Some(GridMenu {
            zone,
            plural,
            multi_column,
            offers_delete_shift: zone != GridZone::Header
                && (selection.is_columns()
                    || selection.blocks(&self.snapshot.tree, sheet).len() <= 1),
            copy_enabled: selection.is_columns()
                || selection.copy_layout(&self.snapshot.tree, sheet).is_some(),
            paste_absolute_enabled: self.grid_clipboard.is_some(),
            paste_enabled: selection.is_contiguous(&self.snapshot.tree, sheet),
            offers_keep_formula_data: !self.formula_columns_selected(sheet).is_empty(),
        })
    }

    /// Copies the current selection of `sheet` — Ctrl+C (and the first
    /// half of Ctrl+X, see `stokesforge_app::app`). `None` if `sheet` has no
    /// selection or if it no longer designates a valid column (nothing to
    /// push to the clipboard).
    ///
    /// Sets both [`AppState::grid_clipboard`] (replayed by
    /// [`AppState::paste`]/[`AppState::paste_absolute`]) and
    /// [`AppState::clipboard_text`] (to recognize this copy at
    /// paste time), and returns the text to push to the **system** clipboard —
    /// see the behavior matrix at the top of this module:
    ///
    /// - a single cell selected (cell or header field) →
    ///   [`GridClipboard::Text`], its text alone;
    /// - several cells, all in the header or all in the data
    ///   (never both, see the head doc of [`crate::selection`]) →
    ///   [`GridClipboard::Relative`];
    /// - a range of whole columns (letter row) →
    ///   [`GridClipboard::Relative`] too, over the whole body of each
    ///   column (no header: a range of columns is not a
    ///   rectangle of fields).
    ///
    /// A missing value is written as an empty string (never
    /// [`MISSING_TEXT_DISPLAY`], which makes sense only for the screen, not for
    /// an exchange with an external spreadsheet).
    pub fn copy_selection(&mut self, sheet: NodeId) -> Option<String> {
        let selection = self.selection.get(&sheet)?;
        let tree = &self.snapshot.tree;
        let columns = selection.columns(tree, sheet);
        if columns.is_empty() {
            return None;
        }
        let clipboard = if let Some((column, field)) = selection.selected_header_field() {
            GridClipboard::Text(self.header_field_display_text(column, field))
        } else if let Some((column, row)) = selection.single_cell() {
            GridClipboard::Text(cell_copy_text_in(tree, column, row))
        } else if !selection.is_columns() {
            // One or several blocks: end to end in the order of the sheet
            // (#159) when they share their rows or their columns,
            // otherwise nothing is copied (see `Selection::copy_layout`).
            let (columns, ranges) = selection.copy_layout(tree, sheet)?;
            let ranks: Vec<isize> = ranges.iter().flat_map(|&(lo, hi)| lo..=hi).collect();
            let first = *ranks.first()?;
            if first < 0 {
                let start = HeaderField::from_rank(first);
                let rows = ranks
                    .iter()
                    .map(|&rank| {
                        let field = HeaderField::from_rank(rank);
                        columns
                            .iter()
                            .map(|&column| self.header_field_display_text(column, field))
                            .collect()
                    })
                    .collect();
                GridClipboard::Relative(RelativeCopy::HeaderFields { start, rows })
            } else {
                let rows = ranks
                    .iter()
                    .map(|&rank| {
                        columns
                            .iter()
                            .map(|&column| cell_copy_text_in(tree, column, rank as usize))
                            .collect()
                    })
                    .collect();
                GridClipboard::Relative(RelativeCopy::DataRows {
                    start: first as usize,
                    rows,
                })
            }
        } else {
            // Range of whole columns (letter row):
            // `full_rank_range` makes no sense, there is no single rank
            // to cover — we copy the whole body of each touched column,
            // starting from its own length (columns of different
            // lengths are allowed).
            let len = columns
                .iter()
                .filter_map(|&column| tree.node(column).and_then(Node::as_column))
                .map(Column::len)
                .max()
                .unwrap_or(0);
            if len == 0 {
                return None;
            }
            let rows = (0..len)
                .map(|row| {
                    columns
                        .iter()
                        .map(|&column| cell_copy_text_in(tree, column, row))
                        .collect()
                })
                .collect();
            GridClipboard::Relative(RelativeCopy::DataRows { start: 0, rows })
        };
        let text = grid_clipboard_to_text(&clipboard);
        self.grid_clipboard = Some(clipboard);
        self.clipboard_text = Some(text.clone());
        Some(text)
    }

    /// Copies entirely (header + body) the columns touched by the
    /// current selection of `sheet` — Ctrl+Shift+C, whatever the shape
    /// of the selection (a single cell, a rectangle, a range of
    /// columns): it is always the column(s) it touches that are
    /// promoted entirely. `None` if `sheet` has no selection or if it
    /// no longer designates a valid column. See the behavior matrix at the
    /// top of this module.
    ///
    /// When one of the columns carries a formula, nothing is copied yet: the
    /// question "values or formulas" is asked (#306,
    /// [`AppState::pending_full_copy`]) and the copy follows the answer
    /// ([`Action::ConfirmFullColumnsCopy`]). `None` in this case too.
    pub fn copy_full_columns(&mut self, sheet: NodeId) -> Option<String> {
        let selection = self.selection.get(&sheet)?;
        let tree = &self.snapshot.tree;
        let columns = selection.columns(tree, sheet);
        if columns.is_empty() {
            return None;
        }
        if columns
            .iter()
            .any(|&c| self.column_meta(c).formula.is_some())
        {
            self.pending_full_copy = Some(sheet);
            return None;
        }
        self.copy_full_columns_with(sheet, true)
    }

    /// The sheet whose Ctrl+Shift+C waits for the answer "values or formulas".
    pub fn pending_full_copy(&self) -> Option<NodeId> {
        self.pending_full_copy
    }

    /// Copies entirely the columns touched by the selection of `sheet`,
    /// with or without their formula (`keep_formula`); the header is always
    /// copied.
    fn copy_full_columns_with(&mut self, sheet: NodeId, keep_formula: bool) -> Option<String> {
        let selection = self.selection.get(&sheet)?;
        let tree = &self.snapshot.tree;
        let columns = selection.columns(tree, sheet);
        if columns.is_empty() {
            return None;
        }
        let full: Vec<FullColumnCopy> = columns
            .iter()
            .map(|&column| {
                let meta = self.column_meta(column);
                let len = tree
                    .node(column)
                    .and_then(Node::as_column)
                    .map(Column::len)
                    .unwrap_or(0);
                let data = (0..len)
                    .map(|row| cell_copy_text_in(tree, column, row))
                    .collect();
                FullColumnCopy {
                    role: meta.role,
                    display_format: meta.display_format.clone(),
                    file_metadata: meta.file_metadata.clone(),
                    original_header: meta.original_header.clone(),
                    x_prime: HeaderField::XPrime.text_of(tree, column, &meta),
                    long_name: meta.long_name,
                    unit: meta.unit,
                    comment: meta.comment,
                    // The clipboard carries **letters** (F8): read back
                    // in the destination sheet at paste time.
                    formula: tree.formula_letters(column).filter(|_| keep_formula),
                    data,
                }
            })
            .collect();
        let clipboard = GridClipboard::FullColumns(full);
        let text = grid_clipboard_to_text(&clipboard);
        self.grid_clipboard = Some(clipboard);
        self.clipboard_text = Some(text.clone());
        Some(text)
    }

    /// Displayed text of a header field (outside editing) — same detail as
    /// `app::grid::header_field_widget`, factored out here to be shared
    /// with [`AppState::copy_selection`]/[`AppState::copy_full_columns`].
    pub fn header_field_display_text(&self, column: NodeId, field: HeaderField) -> String {
        field.text_of(&self.snapshot.tree, column, &self.column_meta(column))
    }

    /// Why the text being typed in the **Formula** field will not compute (#433):
    /// the sentence of the bubble and of the tint. The field always writes what
    /// is typed (the text is kept and framed), so this no longer refuses
    /// anything; it tells while typing. `None` for an empty text, for the
    /// displayed text as is, for a text that reads, and for a **syntax error**
    /// (`A +` while typing stays plain: no tint for `Parse` and `TooDeep`, the
    /// sentence comes once the text is written). This is the only place that
    /// decides what the live frame says.
    pub fn header_edit_issue(&self) -> Option<String> {
        let edit = self.header_editing.as_ref()?;
        if edit.field != HeaderField::Formula {
            return None;
        }
        if edit.buffer.trim().is_empty()
            || edit.buffer == self.header_field_display_text(edit.column, HeaderField::Formula)
        {
            return None;
        }
        let key = (
            edit.column,
            edit.buffer.as_str(),
            self.snapshot.revision,
            self.snapshot.epoch,
        );
        if let Some(memo) = self.formula_refusal_memo.borrow().as_ref() {
            if (memo.column, memo.buffer.as_str(), memo.revision, memo.epoch) == key {
                return memo.refusal.clone();
            }
        }
        let (_, error) = self
            .snapshot
            .tree
            .formula_keeping(edit.column, &edit.buffer);
        let refusal = error
            .filter(|error| {
                !matches!(
                    error,
                    stokesforge_core::FormulaError::Parse(_)
                        | stokesforge_core::FormulaError::TooDeep
                )
            })
            .map(|error| errors::formula::error_message(&error));
        *self.formula_refusal_memo.borrow_mut() = Some(FormulaRefusalMemo {
            column: edit.column,
            buffer: edit.buffer.clone(),
            revision: self.snapshot.revision,
            epoch: self.snapshot.epoch,
            refusal: refusal.clone(),
        });
        refusal
    }

    /// Why the text being typed in a data cell is refused (#429): a number
    /// that reads as infinity (`1e400`) or as 0 although it has a non-zero digit
    /// (`1e-400`). `None` for everything else: an empty text, the displayed text
    /// as is (a stored text `1e400` reopened stays), a date in a Date/Time
    /// column, any other text (it widens the column). Only typing is checked:
    /// paste, import and scripts keep their own rule. The grid keeps the cell
    /// open and paints the refusal, like [`AppState::header_edit_issue`].
    pub fn cell_edit_refusal(&self) -> Option<String> {
        let edit = self.editing.as_ref()?;
        self.cell_entry_range_error(edit.column, edit.row, &edit.buffer)
            .map(|error| errors::number::error_message(&error))
    }

    /// The range error of `text` typed in `(column, row)`, if any; see
    /// [`AppState::cell_edit_refusal`].
    fn cell_entry_range_error(
        &self,
        column: NodeId,
        row: usize,
        text: &str,
    ) -> Option<stokesforge_core::number_format::NumberOutOfRange> {
        if text.trim().is_empty() || text == self.cell_text(column, row) {
            return None;
        }
        let kind = self
            .snapshot
            .tree
            .node(column)
            .and_then(Node::as_column)
            .map(Column::column_type)?;
        if kind == ColumnType::DateTime
            && stokesforge_core::datetime::parse_datetime(text.trim()).is_some()
        {
            return None;
        }
        stokesforge_core::number_format::check_range(text).err()
    }

    /// The sentence saying why the formula of `column` does not compute, when it
    /// reads a deleted column (`#REF`, #321), when it is part of a loop (#403,
    /// kept uncomputed, #433), when it does not read (kept text: a letter that
    /// names no column, a syntax error, #433), when a column function finds no X
    /// paired with the column it reads, or when every cell of the result is
    /// empty because the functions found no point (#402): the grid paints it as
    /// a frame on the Formula cell. Nothing here reads the rows, so a sheet of
    /// no row is framed too.
    pub fn formula_issue(&self, column: NodeId) -> Option<String> {
        let revision = self.snapshot.revision;
        let epoch = self.snapshot.epoch;
        if let Some(memo) = self.formula_issue_memo.borrow().as_ref() {
            if memo.revision == revision && memo.epoch == epoch {
                if let Some(known) = memo.issues.get(&column) {
                    return known.as_ref().map(errors::formula::error_message);
                }
            }
        }
        let error = self.formula_issue_error(column);
        let mut memo = self.formula_issue_memo.borrow_mut();
        let fresh = memo
            .as_ref()
            .is_some_and(|memo| memo.revision == revision && memo.epoch == epoch);
        if !fresh {
            *memo = Some(FormulaIssueMemo {
                revision,
                epoch,
                issues: std::collections::HashMap::new(),
            });
        }
        if let Some(memo) = memo.as_mut() {
            memo.issues.insert(column, error.clone());
        }
        error.as_ref().map(errors::formula::error_message)
    }

    /// The error behind [`AppState::formula_issue`], in order of precedence: a
    /// lost column hides the rest; a loop; a text that does not read; a missing
    /// X shows empty cells everywhere; no point is the whole result empty (#402).
    fn formula_issue_error(&self, column: NodeId) -> Option<stokesforge_core::FormulaError> {
        use stokesforge_core::FormulaError;
        let tree = &self.snapshot.tree;
        let formula = tree
            .node(column)
            .and_then(Node::as_column)
            .and_then(|node| node.meta().formula.as_ref())?;
        if tree.formula_has_deleted_reference(column) {
            return Some(FormulaError::DeletedColumn);
        }
        if tree.formula_in_loop(column) {
            // A column that reads itself says so; a loop through others is a
            // loop. Kept formulas and older files alike (#403, #433).
            return Some(match tree.column_letters(column) {
                Some(letters) if formula.columns().contains(&column) => {
                    FormulaError::SelfReference(letters)
                }
                _ => FormulaError::Cycle,
            });
        }
        if let Some(follow) = tree.formula_follow_error(column, None) {
            // The source of a followed transposed sheet cannot calculate from
            // it (#463): kept and uncomputed, like a loop.
            return Some(follow);
        }
        if let Err(compile_error) = formula.compile() {
            // The kept text read strictly says why precisely (`Z` names no
            // column); a formula that compiles is **not** re-read: an old
            // file's case-twin siblings would be framed by `AmbiguousName`.
            let shown = tree.formula_letters(column).unwrap_or_default();
            return Some(
                tree.formula_for_entry(column, &shown)
                    .err()
                    .unwrap_or(compile_error),
            );
        }
        if tree.formula_lacks_paired_x(column) {
            return Some(FormulaError::NoPairedX);
        }
        if tree.formula_found_no_point(column) {
            return Some(FormulaError::NoPoint);
        }
        None
    }

    /// True while `column` still holds the formula the field rewrote from a
    /// comma range and that formula computes (no frame): the only time the
    /// orange state and its bubble may show (#433). Red, undone, replaced or
    /// removed, it is false.
    pub fn formula_rewrite_holds(&self, column: NodeId) -> bool {
        let Some(rewrite) = self.formula_rewrites.iter().find(|r| r.column == column) else {
            return false;
        };
        self.snapshot
            .tree
            .node(column)
            .and_then(Node::as_column)
            .and_then(|node| node.meta().formula.as_ref())
            == Some(&rewrite.formula)
            && self.formula_issue(column).is_none()
    }

    /// Forgets every pending or remembered comma rewrite (Undo, Redo).
    fn clear_formula_rewrite(&mut self) {
        self.formula_rewrites.clear();
    }

    /// Forgets the pending sentence and the rewrite of `column`: a warning for
    /// a formula that is gone must never appear later.
    pub fn forget_formula_rewrite(&mut self, column: NodeId) {
        self.formula_rewrites.retain(|r| r.column != column);
    }

    /// The sentence of the comma range just rewritten in the Formula field of
    /// `column`, once (#433): the grid flags the cell orange for 10 s with it.
    /// Only while the column still holds the rewritten formula
    /// ([`AppState::formula_rewrite_holds`]); otherwise it is dropped.
    pub fn take_formula_warning(&mut self, column: NodeId) -> Option<String> {
        if !self.formula_rewrite_holds(column) {
            self.forget_formula_rewrite(column);
            return None;
        }
        self.formula_rewrites
            .iter_mut()
            .find(|r| r.column == column)
            .and_then(|r| r.pending.take())
    }

    /// The orange notice of a rewritten formula of `column` (#433), for the
    /// field `holder` painted at time `now`: the sentence and the seconds left
    /// of the `seconds` it lasts, or nothing. The first holder that asks takes
    /// the sentence ([`AppState::take_formula_warning`]) and keeps it until the
    /// deadline, counted in its own clock (each window has its own); any other
    /// holder gets nothing.
    pub fn formula_rewrite_notice(
        &mut self,
        column: NodeId,
        holder: u64,
        now: f64,
        seconds: f64,
    ) -> Option<(String, f64)> {
        let taken = self.take_formula_warning(column);
        let rewrite = self
            .formula_rewrites
            .iter_mut()
            .find(|r| r.column == column)?;
        if let Some(sentence) = taken {
            rewrite.shown = Some((holder, sentence, now + seconds));
        }
        let (owner, sentence, until) = rewrite.shown.as_ref()?;
        if *owner != holder {
            return None;
        }
        if now >= *until {
            rewrite.shown = None;
            return None;
        }
        Some((sentence.clone(), until - now))
    }

    /// **The** write of a text into a Formula field, for typing and for every
    /// paste (#433): one reading ([`crate::formula_entry::read`]), one store,
    /// one memory of the rewrite. The callers only decide when the status bar
    /// says what [`FormulaWrite`] reports.
    fn write_formula_text(&mut self, column: NodeId, text: &str) -> FormulaWrite {
        self.forget_formula_rewrite(column);
        let (formula, outcome) = crate::formula_entry::read(&self.snapshot.tree, column, text);
        self.set_column_meta_field(column, |meta| meta.formula = Some(formula));
        match outcome {
            crate::formula_entry::Outcome::Clean => FormulaWrite::Clean,
            crate::formula_entry::Outcome::Warned { sentence, .. } => {
                if let Some(stored) = self
                    .snapshot
                    .tree
                    .node(column)
                    .and_then(Node::as_column)
                    .and_then(|node| node.meta().formula.clone())
                {
                    self.formula_rewrites.push(FormulaRewrite {
                        column,
                        formula: stored,
                        pending: Some(sentence.clone()),
                        shown: None,
                    });
                }
                FormulaWrite::Warned(sentence)
            }
            crate::formula_entry::Outcome::Kept { error } => {
                FormulaWrite::Kept(errors::formula::error_message(&error))
            }
        }
    }

    /// Entry in progress in a column header field, if there is one.
    pub fn header_editing(&self) -> Option<&HeaderEdit> {
        self.header_editing.as_ref()
    }

    /// Entry in progress in a header field, mutable.
    pub fn header_editing_mut(&mut self) -> Option<&mut HeaderEdit> {
        self.header_editing.as_mut()
    }

    /// Opens the entry of a header field, buffer initialized to its current
    /// value. Replaces without committing any previous entry, and
    /// cancels along the way a cell entry in progress — only one
    /// editable thing at a time in the window (otherwise a cell and a header
    /// field could be in editing simultaneously, each
    /// claiming keyboard focus for itself).
    pub fn begin_header_edit(&mut self, column: NodeId, field: HeaderField) {
        self.editing = None;
        let buffer = self.header_field_display_text(column, field);
        self.header_editing = Some(HeaderEdit {
            column,
            field,
            buffer,
            typed: false,
            deferred_end: None,
        });
    }

    /// Abandons the header entry in progress without writing anything.
    pub fn cancel_header_edit(&mut self) {
        self.header_editing = None;
    }

    /// Commits the header entry in progress. No effect if there is no
    /// entry open.
    pub fn commit_header_edit(&mut self) {
        self.gesture(Self::commit_header_edit_in_gesture);
    }

    fn commit_header_edit_in_gesture(&mut self) {
        let Some(edit) = self.header_editing.take() else {
            return;
        };
        let action = match edit.field {
            HeaderField::LongName => Action::SetColumnLongName {
                column: edit.column,
                text: edit.buffer,
            },
            HeaderField::Unit => Action::SetColumnUnit {
                column: edit.column,
                text: edit.buffer,
            },
            HeaderField::Comment => Action::SetColumnComment {
                column: edit.column,
                text: edit.buffer,
            },
            HeaderField::Formula => {
                // Not touching the field writes nothing: committing as is the
                // displayed text (especially if it carries `#REF`, which cannot be
                // rewritten) leaves the stored formula as it is.
                if edit.buffer == self.header_field_display_text(edit.column, HeaderField::Formula)
                {
                    return;
                }
                Action::SetColumnFormula {
                    column: edit.column,
                    formula: (!edit.buffer.trim().is_empty()).then_some(edit.buffer),
                }
            }
            HeaderField::XPrime => Action::SetColumnXPrime {
                column: edit.column,
                text: edit.buffer,
            },
        };
        self.dispatch(action);
    }

    /// Cell entry in progress, if there is one.
    pub fn editing(&self) -> Option<&CellEdit> {
        self.editing.as_ref()
    }

    /// Entry in progress, mutable: the window layer plugs its
    /// `TextEdit` into it so that keystrokes land in the buffer without
    /// touching the model.
    pub fn editing_mut(&mut self) -> Option<&mut CellEdit> {
        self.editing.as_mut()
    }

    /// Opens the entry of a cell, buffer initialized to the displayed text.
    /// Replaces without committing any previous entry: it is up to
    /// the caller to commit first, if desired. Cancels along the way a
    /// header entry in progress — see the same remark on
    /// [`AppState::begin_header_edit`].
    pub fn begin_edit(&mut self, column: NodeId, row: usize) {
        self.header_editing = None;
        let buffer = self.cell_text(column, row);
        self.editing = Some(CellEdit {
            column,
            row,
            buffer,
            typed: false,
            deferred_end: None,
        });
    }

    /// Abandons the entry in progress without writing anything.
    pub fn cancel_edit(&mut self) {
        self.editing = None;
    }

    /// Commits the entry in progress (equivalent to [`Action::CommitCell`] on the
    /// buffer). No effect if there is no entry open.
    pub fn commit_edit(&mut self) {
        self.gesture(Self::commit_edit_in_gesture);
    }

    fn commit_edit_in_gesture(&mut self) {
        let Some(edit) = self.editing.take() else {
            return;
        };
        self.dispatch(Action::CommitCell {
            column: edit.column,
            row: edit.row,
            text: edit.buffer,
        });
    }

    /// Note entry in progress, if there is one. The exact counterpart of
    /// [`AppState::editing`] for a note — one buffer at a time, for
    /// the same reason of principle (even though nothing here forces the limit to a
    /// single buffer: a note is not virtualized like a grid of a
    /// million rows, but following the same convention keeps `stokesforge_app::app`
    /// simple, a single deferred-editing mechanism to understand).
    pub fn note_editing(&self) -> Option<&NoteEdit> {
        self.note_editing.as_ref()
    }

    /// Note entry in progress, mutable.
    pub fn note_editing_mut(&mut self) -> Option<&mut NoteEdit> {
        self.note_editing.as_mut()
    }

    /// Opens the entry of a note, buffer initialized to its current text (empty
    /// if `note` is not — or no longer — a note of this project).
    pub fn begin_note_edit(&mut self, note: NodeId) {
        let buffer = self.note_text(note).unwrap_or_default();
        self.note_editing = Some(NoteEdit { note, buffer });
    }

    /// Abandons the note entry in progress without writing anything.
    pub fn cancel_note_edit(&mut self) {
        self.note_editing = None;
    }

    /// Commits the note entry in progress (equivalent to [`Action::SetNoteText`]
    /// on the buffer). No effect if there is no entry open.
    pub fn commit_note_edit(&mut self) {
        self.gesture(Self::commit_note_edit_in_gesture);
    }

    fn commit_note_edit_in_gesture(&mut self) {
        let Some(edit) = self.note_editing.take() else {
            return;
        };
        self.dispatch(Action::SetNoteText {
            note: edit.note,
            text: edit.buffer,
        });
    }

    // -- Script Settings (#548) --

    /// Stored text of a Script Settings object, or `None` if `settings` is not
    /// (or no longer) one.
    pub fn script_settings_text(&self, settings: NodeId) -> Option<String> {
        script_settings_text_in(&self.snapshot.tree, settings)
    }

    /// Text entry in progress in a Script Settings window, if there is one.
    pub fn settings_editing(&self) -> Option<&SettingsEdit> {
        self.settings_editing.as_ref()
    }

    /// Text entry in progress, mutable.
    pub fn settings_editing_mut(&mut self) -> Option<&mut SettingsEdit> {
        self.settings_editing.as_mut()
    }

    /// Opens the text entry of a Script Settings object, buffer initialized to
    /// its stored text.
    pub fn begin_settings_edit(&mut self, settings: NodeId) {
        let buffer = self.script_settings_text(settings).unwrap_or_default();
        self.settings_editing = Some(SettingsEdit { settings, buffer });
    }

    /// Abandons the text entry in progress without writing anything.
    pub fn cancel_settings_edit(&mut self) {
        self.settings_editing = None;
    }

    /// Commits the text entry in progress (equivalent to
    /// [`Action::SetScriptSettingsText`] on the buffer). No effect if there is
    /// no entry open.
    pub fn commit_settings_edit(&mut self) {
        self.gesture(Self::commit_settings_edit_in_gesture);
    }

    fn commit_settings_edit_in_gesture(&mut self) {
        let Some(edit) = self.settings_editing.take() else {
            return;
        };
        self.dispatch(Action::SetScriptSettingsText {
            settings: edit.settings,
            text: edit.buffer,
        });
    }

    /// What the form of a Script Settings window shows, parsed again only when
    /// the stored text changed (not on every frame). `None` if `settings` is
    /// not a Script Settings object.
    pub fn settings_view(&mut self, settings: NodeId) -> Option<SettingsView> {
        let text = self.script_settings_text(settings)?;
        let fresh = self
            .settings_cache
            .get(&settings)
            .is_none_or(|cached| cached.text != text);
        if fresh {
            let parsed = script_settings::parse(&text).map(Arc::new);
            let last_readable = match &parsed {
                Ok(doc) => Some(doc.clone()),
                Err(_) => self
                    .settings_cache
                    .get(&settings)
                    .and_then(|cached| cached.last_readable.clone()),
            };
            self.settings_cache.insert(
                settings,
                SettingsParsed {
                    text,
                    parsed,
                    last_readable,
                },
            );
        }
        let cached = self.settings_cache.get(&settings)?;
        Some(match &cached.parsed {
            Ok(doc) => SettingsView {
                doc: Some(doc.clone()),
                error: None,
            },
            Err(error) => SettingsView {
                doc: cached.last_readable.clone(),
                error: Some(error.clone()),
            },
        })
    }

    /// The Script Settings objects a gesture created since the last call: the
    /// window layer opens a window on each.
    pub fn take_settings_to_open(&mut self) -> Vec<NodeId> {
        std::mem::take(&mut self.settings_to_open)
    }

    fn add_script_settings(&mut self) {
        let parent = self.creation_folder();
        self.create_script_settings(parent, None, SCRIPT_SETTINGS_EXAMPLE.to_string());
    }

    /// Adds the object and queues its window. The new child is found by
    /// comparing the children of `parent` before and after: the command
    /// answers nothing else.
    fn create_script_settings(&mut self, parent: NodeId, name: Option<String>, text: String) {
        let before: Vec<NodeId> = self.tree().children(parent).unwrap_or_default().to_vec();
        self.execute(Command::AddScriptSettings { parent, name, text });
        let created = self
            .tree()
            .children(parent)
            .unwrap_or_default()
            .iter()
            .copied()
            .find(|id| !before.contains(id));
        if let Some(id) = created {
            self.settings_to_open.push(id);
        }
    }

    /// Reads a `.toml` file into a new Script Settings object. A file that is
    /// not exact TOML creates nothing: the message says the line and the
    /// parser's reason, nothing is repaired.
    fn import_script_settings(&mut self, path: &Path) {
        let shown = path.display().to_string();
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(err) => {
                self.fail(tr!(
                    "error-settings-import-read",
                    path = shown,
                    cause = errors::io::error_message(&err)
                ));
                return;
            }
        };
        let Ok(text) = String::from_utf8(bytes) else {
            self.fail(tr!("error-settings-import-not-text", path = shown));
            return;
        };
        if let Err(error) = script_settings::parse(&text) {
            self.fail(tr!(
                "error-settings-import-invalid",
                path = shown,
                message = errors::settings::parse_error_message(&error)
            ));
            return;
        }
        let parent = self.creation_folder();
        // The file name, when it is a free valid name; otherwise "SettingsN".
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .filter(|stem| stokesforge_core::check_name(stem).is_ok())
            .filter(|stem| {
                !self
                    .tree()
                    .children(parent)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|id| self.tree().node(*id))
                    .any(|node| same_name_ignoring_case(node.name(), stem))
            })
            .map(str::to_string);
        self.create_script_settings(parent, name, text);
    }

    /// Writes the stored text, byte for byte (never a re-serialisation).
    fn export_script_settings(&mut self, settings: NodeId, path: &Path) {
        let Some(text) = self.script_settings_text(settings) else {
            return;
        };
        match std::fs::write(path, text.as_bytes()) {
            Ok(()) => self.notice(tr!(
                "status-settings-exported",
                path = path.display().to_string()
            )),
            Err(err) => self.fail(tr!(
                "error-export-write",
                path = path.display().to_string(),
                detail = errors::io::error_message(&err)
            )),
        }
    }

    /// Replaces the whole text, unless it is already exactly that (no history
    /// entry for nothing). A text that is not valid TOML is **kept**: the
    /// window says why and freezes its form.
    fn set_script_settings_text(&mut self, settings: NodeId, text: String) {
        // Line endings aside (#571): an object kept in CRLF equals its LF twin.
        if self
            .script_settings_text(settings)
            .is_some_and(|stored| script_settings::same_text(&stored, &text))
        {
            return;
        }
        if text.len() > script_settings::MAX_TEXT_BYTES {
            self.fail(tr!("error-settings-too-large"));
            return;
        }
        self.execute(Command::SetScriptSettingsText { id: settings, text });
    }

    /// One value of the form: the new full text comes from core (every other
    /// byte untouched), then one command, one history entry.
    fn change_script_settings(&mut self, settings: NodeId, change: &SettingsChange) {
        let Some(view) = self.settings_view(settings) else {
            return;
        };
        // A frozen form is not editable.
        let (Some(doc), None) = (view.doc, view.error) else {
            return;
        };
        let edited = match change {
            SettingsChange::Scalar { path, value } => doc.set_scalar(path, value),
            SettingsChange::Element { path, index, value } => doc.set_element(path, *index, value),
            SettingsChange::Append { path } => doc.append_element(path),
            SettingsChange::Remove { path, index } => doc.remove_element(path, *index),
        };
        match edited {
            Ok(text) => self.set_script_settings_text(settings, text),
            Err(error) => self.fail(errors::settings::error_message(&error)),
        }
    }

    /// Current draft of a graph's properties window, if there
    /// is one.
    pub fn plot_edit(&self) -> Option<&PlotEdit> {
        self.plot_edit.as_ref()
    }

    /// Current draft, mutable — this is where the panel's widgets
    /// write, without going through a command.
    pub fn plot_edit_mut(&mut self) -> Option<&mut PlotEdit> {
        self.plot_edit.as_mut()
    }

    /// The Series list opens on the curves the graph has selected (#705): the
    /// lead `lead` and the `others` of its layer, as when they are chosen in the
    /// list. Nothing if the draft is not that graph's, or not on that curve.
    pub fn seed_series_selection(&mut self, graph: NodeId, lead: usize, others: &[usize]) {
        let Some(edit) = self
            .plot_edit
            .as_mut()
            .filter(|edit| edit.graph == graph && edit.selected_group.is_none())
            .filter(|edit| edit.selected_series == lead)
        else {
            return;
        };
        seed_click(&mut edit.series_click, lead, others);
    }

    /// The Series list opens on the headers the graph has selected (#705): the
    /// lead group `lead` and the `others` of its layer. Nothing if the draft is
    /// not that graph's, or not on that group's page.
    pub fn seed_group_selection(&mut self, graph: NodeId, lead: u32, others: &[u32]) {
        let Some(edit) = self
            .plot_edit
            .as_mut()
            .filter(|edit| edit.graph == graph && edit.selected_group == Some(lead))
        else {
            return;
        };
        seed_click(&mut edit.group_click, lead, others);
    }

    /// Opens (or keeps) the editing draft of graph `graph`. To be
    /// called every frame by the properties window, *before* painting
    /// anything: resets the draft only if there is none yet,
    /// or if it was about another graph — repainting the same
    /// frame on the same graph must never erase an entry in
    /// progress. A draft with no entry in progress does follow the model
    /// (see [`PlotEdit::base`]). A `graph` without
    /// spec (node deleted, or not a graph) leaves the draft unchanged:
    /// it is up to the caller to check `self.tree().node(graph)` before
    /// showing the panel (see `node_title` in `stokesforge_app::app::tab`).
    pub fn begin_plot_edit(&mut self, graph: NodeId) {
        let Some(model) = self.plot_spec(graph) else {
            return;
        };
        if let Some(edit) = self.plot_edit.as_mut().filter(|edit| edit.graph == graph) {
            // Not while the snapshot is behind the commands applied (#655): the
            // model it holds is the old one and would overwrite what the draft
            // just handed over.
            let snapshot_is_current = self.applied_revision <= self.snapshot.revision;
            if snapshot_is_current && edit.spec == edit.base && edit.base != model {
                // What the commit added (ranges) is not an edit of the user:
                // the last side move still counts as untouched.
                if let Some(last) = edit.side_moves.last_mut() {
                    if last.after == edit.spec {
                        last.after = model.clone();
                    }
                }
                edit.spec = model.clone();
                edit.base = model;
            }
            return;
        }
        self.plot_edit = Some(PlotEdit {
            graph,
            spec: model.clone(),
            selected_series: 0,
            selected_group: None,
            series_click: Default::default(),
            group_click: Default::default(),
            selected_panel: 0,
            panel_initialized: false,
            opened: model.clone(),
            side_moves: Vec::new(),
            side_moved: false,
            base: model,
        });
    }

    /// Opens the draft on the graph's active layer `active`, once: the first
    /// call after the draft is created chooses the layer, later calls (the
    /// draft being reused) keep what the user chose.
    pub fn init_plot_edit_panel(&mut self, graph: NodeId, active: usize) {
        if let Some(edit) = self
            .plot_edit
            .as_mut()
            .filter(|edit| edit.graph == graph && !edit.panel_initialized)
        {
            edit.panel_initialized = true;
            // A layer already chosen (not the default first one) is kept.
            if edit.selected_panel == 0 {
                edit.selected_panel = active.min(edit.spec.panels.len().saturating_sub(1));
            }
        }
    }

    /// Closes the current editing draft without committing anything.
    pub fn close_plot_edit(&mut self) {
        self.plot_edit = None;
    }

    /// The graph properties window, if it is open.
    pub fn plot_settings(&self) -> Option<PlotSettings> {
        self.plot_settings
    }

    /// Changes the tab or the axis shown by the properties window.
    pub fn plot_settings_mut(&mut self) -> Option<&mut PlotSettings> {
        self.plot_settings.as_mut()
    }

    /// **Applies** and closes the properties window (the "Apply" button):
    /// first commits what still differs from the model (an entry whose
    /// field has not lost focus), closes the history macro — all the
    /// gestures of the window form only **one** entry, which a single Ctrl+Z
    /// undoes — then drops the draft.
    pub fn close_plot_settings(&mut self) {
        self.commit_plot_edit();
        if self.side_moves_came_back() {
            // The macro holds the way there and back: no history entry.
            self.abort_plot_macro();
        } else {
            self.end_plot_macro();
        }
        self.plot_settings = None;
        self.plot_edit = None;
    }

    /// **Cancels** and closes the properties window (the "Cancel" button,
    /// the close cross, Esc): aborts the history macro, which restores the
    /// graph as it was at opening, and throws the draft away. Without a
    /// macro (opening refused, see [`AppState::begin_plot_macro`]), the
    /// gestures already applied stay in the ordinary history.
    pub fn cancel_plot_settings(&mut self) {
        self.abort_plot_macro();
        self.plot_settings = None;
        self.plot_edit = None;
    }

    /// True if Y side moves were made in the window and writing the graph it
    /// opened on would change nothing (#769).
    fn side_moves_came_back(&self) -> bool {
        let Some(edit) = self.plot_edit.as_ref() else {
            return false;
        };
        if !edit.side_moved {
            return false;
        }
        let command = Command::SetPlotSpec {
            graph: edit.graph,
            spec: edit.opened.clone(),
        };
        matches!(
            self.with_fixed_frames(command),
            Command::SetPlotSpec { spec, .. } if self.plot_spec(edit.graph).as_ref() == Some(&spec)
        )
    }

    /// Aborts the properties macro if it is open: the targeted object
    /// returns to its opening state.
    fn abort_plot_macro(&mut self) {
        if self.plot_macro_open {
            self.plot_macro_open = false;
            self.hidden_window_aborted();
            self.figure_grew_in_window = false;
            self.face_gap_in_window = None;
            if let Err(err) = self.handle.abort_macro() {
                self.fail(tr!(
                    "error-plot-settings-cancel",
                    cause = errors::session::error_message(&err)
                ));
            }
            self.refresh();
        }
    }

    /// Opens the history macro of the properties window. A refusal
    /// (macro already open by another sender, for example a script) is
    /// reported to the user; the window stays usable, without grouped
    /// undo.
    fn begin_plot_macro(&mut self) {
        if self.plot_macro_open {
            return;
        }
        match self.handle.begin_macro(MacroKind::GraphProperties) {
            Ok(_) => {
                self.plot_macro_open = true;
                self.refresh();
                self.hidden_window_opened();
            }
            Err(err) => self.fail(tr!(
                "error-plot-settings-undo-group",
                cause = errors::session::error_message(&err)
            )),
        }
    }

    /// Closes the macro of the properties window (one history entry,
    /// none if nothing changed).
    fn end_plot_macro(&mut self) {
        if !self.plot_macro_open {
            return;
        }
        self.plot_macro_open = false;
        self.end_grouped_macro();
        self.hidden_window_closed();
        // The macro's notice replaced the warning of the change that grew the
        // figure: say it again (#405).
        if std::mem::take(&mut self.figure_grew_in_window) {
            self.warn(tr!("status-figure-grew"));
        }
        // Same for a missing face (#584), if it is still there.
        if let Some((graph, note)) = self.face_gap_in_window.take() {
            let still = self
                .plot_spec(graph)
                .is_some_and(|spec| face_gaps::face_gaps(&spec).contains(&note));
            if still {
                self.warn(note.message());
            }
        }
    }

    /// Commits the current draft ([`Action::SetPlotSpec`]) — but
    /// only if it differs from the spec currently in the model. Without
    /// this guard, releasing a slider that did not move or losing the focus
    /// of an unmodified text field would stack a history entry
    /// identical to the previous one; see the head doc of [`PlotEdit`].
    pub fn commit_plot_edit(&mut self) {
        self.gesture(Self::commit_plot_edit_in_gesture);
    }

    /// True if `draft` differs from the spec of `graph` in the model by the
    /// part `same` copies back from the model alone (#499).
    fn only_differs_by(
        &self,
        graph: NodeId,
        draft: &PlotSpec,
        same: impl Fn(&mut PanelSpec, &PanelSpec),
    ) -> bool {
        let Some(current) = self.plot_spec(graph) else {
            return false;
        };
        if current.panels.len() != draft.panels.len() {
            return false;
        }
        let mut aligned = draft.clone();
        for (panel, original) in aligned.panels.iter_mut().zip(current.panels.iter()) {
            same(panel, original);
        }
        aligned == current
    }

    fn commit_plot_edit_in_gesture(&mut self) {
        let Some(edit) = self.plot_edit.clone() else {
            return;
        };
        if self.plot_spec(edit.graph).as_ref() == Some(&edit.spec) {
            return;
        }
        let kind = if self.only_differs_by(edit.graph, &edit.spec, |panel, original| {
            panel.legend.text = original.legend.text.clone();
        }) {
            // A change of the « Text from » setting alone has its own
            // history label (#499).
            Some(PlotEditKind::LegendText)
        } else if self.only_differs_by(edit.graph, &edit.spec, |panel, original| {
            panel.color_bar = original.color_bar.clone();
        }) {
            // Same for the colour bar alone (#499).
            Some(PlotEditKind::ColorBar)
        } else {
            None
        };
        if let Some(kind) = kind {
            self.execute(Command::EditPlotSpec {
                graph: edit.graph,
                spec: edit.spec.clone(),
                kind,
            });
        } else {
            self.dispatch(Action::SetPlotSpec {
                graph: edit.graph,
                spec: edit.spec.clone(),
            });
        }
        // A refused command leaves the draft as it is, ahead of its base: the
        // next frame must not hand the old model back over what was typed (#655).
        let refused = self.last_error_gesture == Some(self.gesture_id);
        if let Some(current) = self.plot_edit.as_mut().filter(|_| !refused) {
            current.base = edit.spec;
        }
    }

    /// The sheets of `book`, in the order of the inner tabs
    /// `app::tab::Tab::Book`: `(NodeId, name)`. Empty if `book` no longer
    /// exists or is not a workbook.
    pub fn worksheets_of(&self, book: NodeId) -> Vec<(NodeId, String)> {
        worksheets_of_in(&self.snapshot.tree, book)
    }

    /// The workbooks of the project, as `(identifier, readable
    /// path)`. The exact counterpart of [`AppState::graphs`], for the
    /// initial layout of `stokesforge_app::app::StokesForgeApp::new`: opening the
    /// first workbook of the project, as the first graph already was.
    pub fn books(&self) -> Vec<(NodeId, String)> {
        let tree = &self.snapshot.tree;
        tree.walk_all()
            .into_iter()
            .filter(|id| {
                tree.node(*id).is_some_and(
                    |node| matches!(node.kind(), NodeKind::Workbook { meta, .. } if !meta.hidden),
                )
            })
            .map(|id| (id, self.readable_path(id)))
            .collect()
    }

    /// Text of a note, or `None` if `note` is not (or no longer) a note of
    /// this project.
    pub fn note_text(&self, note: NodeId) -> Option<String> {
        note_text_in(&self.snapshot.tree, note)
    }

    /// The project tree as the Project Manager panel shows it:
    /// expandable folders, clickable sheets (`Workbook`, `Graph`,
    /// `Note`) never expanded further — see the head doc
    /// of [`ProjectTreeNode`]. Root excluded (it has no name to display
    /// as a panel node): its direct children are the root of
    /// the rendered tree.
    pub fn project_tree(&self) -> Vec<ProjectTreeNode> {
        self.project_tree_children(self.snapshot.tree.root())
    }

    fn project_tree_children(&self, parent: NodeId) -> Vec<ProjectTreeNode> {
        let tree = &self.snapshot.tree;
        let Ok(children) = tree.displayed_children(parent) else {
            return Vec::new();
        };
        children
            .iter()
            .filter_map(|id| {
                let child = tree.node(*id)?;
                if matches!(child.kind(), NodeKind::Workbook { meta, .. } if meta.hidden) {
                    return None;
                }
                let name = child.name().to_string();
                match child.kind() {
                    NodeKind::Folder { .. } => Some(ProjectTreeNode::Folder {
                        id: *id,
                        name,
                        children: self.project_tree_children(*id),
                    }),
                    NodeKind::Workbook { .. } => Some(ProjectTreeNode::Window {
                        id: *id,
                        name,
                        kind: WindowKind::Book,
                    }),
                    NodeKind::Graph { .. } => Some(ProjectTreeNode::Window {
                        id: *id,
                        name,
                        kind: WindowKind::Graph,
                    }),
                    NodeKind::Note { .. } => Some(ProjectTreeNode::Window {
                        id: *id,
                        name,
                        kind: WindowKind::Note,
                    }),
                    // `Worksheet`/`Column`: never met here, children
                    // of a `Workbook`/`Worksheet` that this walk never
                    // reaches (we stop at `Workbook`). `Unknown`: no
                    // window to open on the UI side for an unrecognized kind
                    // (invariant 10) — the node still exists and will be
                    // rewritten as is at save time, but the Project
                    // Manager has nothing to show for it.
                    NodeKind::Worksheet { .. } | NodeKind::Column(_) | NodeKind::Unknown(_) => None,
                    NodeKind::ScriptSettings { .. } => Some(ProjectTreeNode::Window {
                        id: *id,
                        name,
                        kind: WindowKind::ScriptSettings,
                    }),
                }
            })
            .collect()
    }

    /// The sheets of the project, for tests and generic uses:
    /// `(NodeId, readable path)`, in prefix traversal order. The Project
    /// Manager panel does not use it (it stops at `Workbook`, see
    /// [`AppState::project_tree`]); this method remains the exact counterpart of
    /// [`AppState::graphs`] for whoever needs the flat list.
    ///
    /// The path is rebuilt here ("Book1 / Sheet1") rather than obtained from
    /// `Project::path_of`: that method lives on `Project`, which the UI does not
    /// hold — it has only an `Arc<Tree>`. This is a gap noted by
    /// this phase, not an aesthetic choice.
    pub fn sheets(&self) -> Vec<(NodeId, String)> {
        let tree = &self.snapshot.tree;
        tree.walk_all()
            .into_iter()
            .filter(|id| {
                tree.node(*id)
                    .is_some_and(|node| node.kind().is_worksheet())
            })
            .map(|id| (id, self.readable_path(id)))
            .collect()
    }

    /// The graphs of the project, as `(identifier, readable path)`.
    ///
    /// The exact counterpart of [`AppState::sheets`], for the rendering panel of
    /// phase R4. Like it, it rebuilds the path by hand for lack of
    /// `Project::path_of` on the `Arc<Tree>` side.
    pub fn graphs(&self) -> Vec<(NodeId, String)> {
        let tree = &self.snapshot.tree;
        tree.walk_all()
            .into_iter()
            .filter(|id| {
                tree.node(*id)
                    .is_some_and(|node| matches!(node.kind(), NodeKind::Graph { .. }))
            })
            .map(|id| (id, self.readable_path(id)))
            .collect()
    }

    /// Readable path of a node: the names of its ancestors (root excluded)
    /// then its own, separated by " / ".
    fn readable_path(&self, id: NodeId) -> String {
        let tree = &self.snapshot.tree;
        let root = tree.root();
        let mut parts: Vec<String> = tree
            .ancestors(id)
            .unwrap_or_default()
            .into_iter()
            .rev()
            .filter(|ancestor| *ancestor != root)
            .filter_map(|ancestor| tree.node(ancestor).map(|node| node.name().to_string()))
            .collect();
        if let Some(node) = tree.node(id) {
            parts.push(node.name().to_string());
        }
        parts.join(" / ")
    }

    /// Opening of the panel, remembered outside the project.
    pub fn object_manager_open(&self) -> bool {
        self.object_manager_open
    }

    /// Opens or closes the panel for a test, without writing the
    /// machine's `preferences.json` (which
    /// `Action::SetObjectManagerOpen` does): a test thus neither depends on nor
    /// modifies the user's preference.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_object_manager_open_for_test(&mut self, open: bool) {
        self.object_manager_open = open;
    }

    /// Opens, for a test, the history macro of the graph properties with the
    /// main window's sender and NO dialog: the state of #21 a detached window
    /// must not slip a write into. [`Self::cancel_plot_settings`] rolls it back.
    #[cfg(any(test, feature = "test-support"))]
    pub fn open_root_macro_for_test(&mut self) {
        self.begin_plot_macro();
    }

    /// Scales (axes) listed in the Object Manager (#111), outside the project.
    pub fn object_manager_show_scales(&self) -> bool {
        self.object_manager_settings().show_scales
    }

    pub fn object_manager_settings(&self) -> ObjectManagerSettings {
        self.object_manager_preferences.object_manager_settings()
    }

    fn save_object_manager_settings(&mut self, settings: ObjectManagerSettings) {
        if let Err(error) = self
            .object_manager_preferences
            .save_object_manager_settings(settings)
        {
            self.fail(tr!(
                "error-preferences-not-saved",
                cause = errors::io::error_message(&error)
            ));
        }
    }

    /// Applies an action. Never returns an error: every error becomes a
    /// [`StatusMessage`]. Refreshes the snapshot after any action that may have
    /// changed the model.
    ///
    /// **Never blocks**, `RunScript` included: see the section "The
    /// Python script" at the top of this module. This is what makes this method
    /// safe to call from the rendering loop for any action.
    pub fn dispatch(&mut self, action: Action) {
        let graphs = self.font_gesture_graphs(&action);
        self.gesture(|state| {
            if graphs.is_empty() || state.face_check_active {
                state.dispatch_action(action);
            } else {
                state.with_face_check(&graphs, |state| state.dispatch_action(action));
            }
        });
    }

    /// The graphs whose fonts `action` may change under existing text (#584):
    /// the font of a zone or of a free text, the whole spec of the graph (the
    /// Graph Properties window), a theme. Undo and Redo are not among them.
    fn font_gesture_graphs(&self, action: &Action) -> Vec<NodeId> {
        match action {
            Action::SetTextFont { graph, .. }
            | Action::SetLinkedTexts { graph, .. }
            | Action::SetAnnotation { graph, .. }
            | Action::SetPlotSpec { graph, .. } => vec![*graph],
            Action::ApplyTheme { graphs, .. }
            | Action::ApplyThemeToGraphs { graphs, .. }
            | Action::PasteTheme { graphs } => graphs.clone(),
            Action::ApplyThemeIntoDraft { graph, .. } => vec![*graph],
            Action::ConfirmApplyTheme => self
                .theme_window
                .as_ref()
                .map(|window| window.ticked.clone())
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// Runs `change`, then says in orange, once, the first face a text of one
    /// of `graphs` asks for and its font lacks, if the change caused it (a gap
    /// that was already there says nothing) (#584, S-R18: the line comes after
    /// the command's own).
    fn with_face_check(&mut self, graphs: &[NodeId], change: impl FnOnce(&mut Self)) {
        let before: Vec<_> = graphs
            .iter()
            .map(|graph| {
                let gaps = self
                    .plot_spec(*graph)
                    .map(|spec| face_gaps::face_gaps(&spec));
                (*graph, gaps.unwrap_or_default())
            })
            .collect();
        self.face_check_active = true;
        change(self);
        self.face_check_active = false;
        for (graph, before) in before {
            let Some(spec) = self.plot_spec(graph) else {
                continue;
            };
            if let Some(note) = face_gaps::first_new_gap(&before, &face_gaps::face_gaps(&spec)) {
                self.warn(note.message());
                if self.plot_macro_open {
                    self.face_gap_in_window = Some((graph, note));
                }
                return;
            }
        }
    }

    /// Runs `body` as one gesture (#453): the messages it says belong
    /// together. Nested calls (a `dispatch` inside a `dispatch`) join the
    /// outermost one.
    fn gesture<R>(&mut self, body: impl FnOnce(&mut Self) -> R) -> R {
        if self.gesture_depth == 0 {
            self.gesture_id += 1;
        }
        self.gesture_depth += 1;
        let result = body(self);
        self.gesture_depth -= 1;
        result
    }

    /// Runs `body` as a background pass (#453): a poll, the autosave. The
    /// messages it says belong to no gesture.
    fn background<R>(&mut self, body: impl FnOnce(&mut Self) -> R) -> R {
        self.background_depth += 1;
        let result = body(self);
        self.background_depth -= 1;
        result
    }

    fn dispatch_action(&mut self, action: Action) {
        // A dialog error does not outlive its dialog: the gesture that
        // opens another one starts from an empty footer.
        if !self.modal_dialog_open() {
            self.dialog_error = None;
        }
        // The pick mode (#630) lets navigation through and refuses the rest,
        // from whatever window it comes.
        if self.pick.is_some() && !pick::pick_allows(&action) {
            self.pick_refusals += 1;
            return;
        }
        match action {
            // Undo and Redo always end the orange of a comma rewrite (#433):
            // the same stored formula can come back, but the warning was about
            // the gesture that is now undone or replayed.
            Action::Undo => {
                self.clear_formula_rewrite();
                self.undo();
            }
            Action::Redo => {
                self.clear_formula_rewrite();
                self.redo();
            }
            Action::Save => {
                self.save();
            }
            Action::SaveAs { path } => self.save_as(path),
            Action::NewProject { .. }
            | Action::OpenProject { .. }
            | Action::Load
            | Action::RecoveryOpen(_)
                if self.object_linked() =>
            {
                self.fail(tr!("disabled-object-edit-replace"));
            }
            Action::OpenDocumentGraph(_) | Action::OpenDocumentGraphs if self.object_linked() => {
                self.fail(tr!("disabled-object-edit-add-graphs"));
            }
            Action::Load => {
                self.load();
            }
            Action::NewProject { pending_edits } => {
                self.request_unsaved(UnsavedGesture::NewProject, pending_edits);
            }
            Action::OpenProject {
                path,
                pending_edits,
            } => {
                if self.is_document_file(Path::new(&path)) {
                    self.open_document_file(Path::new(&path));
                } else if !is_figure_path(Path::new(&path)) || self.check_figure(Path::new(&path)) {
                    self.request_unsaved(UnsavedGesture::Open(path), pending_edits);
                }
            }
            Action::Quit { pending_edits } => {
                if self.session_lost {
                    // Nothing to save or to ask: the model no longer exists.
                    self.quit_ready = true;
                } else if self.object_close_applies() {
                    self.object_close(pending_edits);
                } else if self.quit_without_prompt {
                    self.perform_unsaved(UnsavedGesture::Quit);
                } else {
                    self.request_unsaved(UnsavedGesture::Quit, pending_edits);
                }
            }
            Action::ConfirmUnsaved(choice) => self.confirm_unsaved(choice),
            Action::DismissAlert => {
                if self
                    .alert
                    .as_ref()
                    .is_some_and(|a| a.kind == AlertKind::SessionLost)
                {
                    self.quit_ready = true;
                }
                self.alert = None;
            }
            Action::ConfirmOverwrite(accept) => {
                if let Some((path, spec, data)) = self.pending_overwrite.take() {
                    if accept {
                        self.write_graph_export(&path, &spec, data);
                    }
                }
            }
            Action::ConfirmDiscardedSave(accept) => self.confirm_discarded_save(accept),
            Action::AddGraph => {
                let parent = self.creation_folder();
                self.add_graph_with_defaults(
                    parent,
                    PlotSpec {
                        decimal_comma: self.new_graph_decimal_comma(),
                        ..PlotSpec::empty("")
                    },
                );
            }
            Action::SetFrameSize {
                graph,
                axis,
                index,
                size,
            } => self.set_frame_sizes(graph, [(axis, index, size)]),
            Action::SetGridFrames {
                graph,
                widths,
                heights,
                figure,
                slack,
            } => self.set_grid_frames(graph, &widths, &heights, figure, slack),
            Action::FitPageToLayout { graph } => self.fit_page_to_layout(graph),
            Action::FitLayoutToPage { graph } => self.fit_layout_to_page(graph),
            Action::MoveGridCell {
                graph,
                panel,
                target,
            } => self.move_grid_cell(graph, panel, target),
            Action::SetFreeLayout {
                graph,
                frames,
                page,
            } => self.set_free_layout(graph, &frames, page, false),
            Action::SetFreeFigure {
                graph,
                frames,
                page,
            } => self.set_free_layout(graph, &frames, Some(page), true),
            Action::SetFigureTotal {
                graph,
                axis,
                target,
                ratio,
            } => self.set_figure_total(graph, axis, target, ratio),
            Action::SetFigureFixed { graph, fixed } => self.set_figure_fixed(graph, fixed),
            Action::SetSizeLock { graph, lock } => self.set_size_lock(graph, lock),
            Action::SetLengthUnit(unit) => {
                if let Err(error) = self.object_manager_preferences.save_length_unit(unit) {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::AddWorkbook => self.add_workbook(),
            Action::AddNote => self.add_note(),
            Action::AddFolder { parent } => self.add_folder(parent),
            Action::SelectSheet(id) => self.select_sheet(id),
            Action::BeginRenameSheet(sheet) => self.begin_rename_sheet(sheet),
            Action::CommitRenameSheet { sheet, name } => self.commit_rename_sheet(sheet, &name),
            Action::CancelRenameSheet => self.renaming_sheet = None,
            Action::DuplicateSheet(sheet) => self.duplicate_sheet(sheet),
            Action::DeleteSheet(sheet) => self.delete_sheet(sheet),
            Action::RenameObject { id, name } => self.rename_object(id, &name),
            Action::RenameObjects(changes) => self.rename_objects(changes),
            Action::CopyObjects(ids) => {
                self.cut_mark = None;
                self.consumed_cut = None;
                self.copy_objects(&ids);
            }
            Action::CutObjects(ids) => self.cut_objects_action(&ids),
            Action::DuplicateObjects(ids) => self.duplicate_objects(&ids),
            Action::PasteObjects { parent, text } => self.paste_objects(parent, &text),
            Action::ShowGraphData { graph } => {
                self.reveal_books(graph_data_books(self.tree(), graph));
            }
            Action::ShowSeriesData { graph, series } => {
                self.reveal_books(series_data_books(self.tree(), graph, series));
            }
            Action::ShowSeriesSetData { graph, series } => {
                let books = series
                    .into_iter()
                    .flat_map(|series| series_data_books(self.tree(), graph, series))
                    .collect();
                self.reveal_books(books);
            }
            Action::DeleteObjects(ids) => self.delete_objects(&ids),
            Action::MoveObjects { ids, parent, place } => {
                if self.check_move_into(&ids, parent).is_some() {
                    self.move_objects(&ids, parent, place);
                }
            }
            Action::SortFolder(folder) => self.sort_folder(folder),
            Action::CommitCell { column, row, text } => {
                self.commit_cell(column, row, text);
            }
            Action::AddColumn { sheet } => self.add_column(sheet),
            Action::AddWorksheet { book } => self.add_worksheet(book),
            Action::AddColumnAndSelect { sheet, row } => self.add_column_and_select(sheet, row),
            Action::AddColumnAndSelectHeaderField { sheet, field } => {
                self.add_column_and_select_header_field(sheet, field)
            }
            Action::SetColumnType {
                column,
                column_type,
            } => self.execute(Command::SetColumnType {
                column,
                column_type,
            }),
            Action::SetColumnsType {
                columns,
                column_type,
            } => {
                // Formula and calculated columns keep their type: only the
                // others change, without an error (#431).
                let columns = self.columns_with_changeable_type(&columns);
                self.set_columns_grouped(MacroKind::SetColumnsType, &columns, |column| {
                    Command::SetColumnType {
                        column,
                        column_type,
                    }
                });
            }
            Action::SetColumnsRole { columns, role } => {
                self.set_columns_role_grouped(&columns, role)
            }
            Action::SetColumnRole { column, role } => {
                self.set_column_meta_field(column, |meta| meta.role = role);
            }
            Action::MoveColumns { sheet, columns, to } => self.move_columns(sheet, &columns, to),
            Action::SetColumnWidth { column, width } => self.set_column_width(column, width),
            Action::ResetColumnWidths { columns } => self.reset_column_widths(&columns),
            Action::InsertRows { sheet, at, count } => self.rows(sheet, at, count, true),
            Action::DeleteRows { sheet, at, count } => self.rows(sheet, at, count, false),
            Action::SetNoteText { note, text } => self.set_note_text(note, text),
            Action::AddScriptSettings => self.add_script_settings(),
            Action::ImportScriptSettings { path } => self.import_script_settings(&path),
            Action::ExportScriptSettings { settings, path } => {
                self.export_script_settings(settings, &path);
            }
            Action::SetScriptSettingsText { settings, text } => {
                self.set_script_settings_text(settings, text);
            }
            Action::ChangeScriptSettings { settings, change } => {
                self.change_script_settings(settings, &change);
            }
            Action::RunScript => self.run_script(),
            Action::RunScriptFile { path } => self.run_script_file(path),
            Action::RunScriptAgain => match self.last_script_file.clone() {
                Some(path) => self.run_script_file(path),
                None => self.notice(tr!("disabled-script-no-file")),
            },
            Action::ConfirmScriptDrop(accept) => {
                if let Some(path) = self.pending_script_drop.take() {
                    if accept {
                        self.run_script_file(path);
                    }
                }
            }
            Action::InterruptScript => self.interrupt_script(),
            Action::CommitCellAndAdvance {
                column,
                row,
                text,
                sheet,
            } => self.commit_cell_and_advance(column, row, text, sheet),
            Action::ClearSelectedCells { sheet } => self.clear_selected_cells(sheet),
            Action::DeleteSelectedCells { sheet } => self.delete_selected_cells(sheet),
            Action::Paste { sheet, text } => self.paste(sheet, text),
            Action::PasteAbsolute { sheet } => self.paste_absolute(sheet),
            Action::PasteTransposed { sheet, text } => self.paste_transposed(sheet, text),
            Action::SelectAll { sheet } => self.select_all(sheet),
            Action::SetColumnLongName { column, text } => {
                self.set_column_meta_field(column, |meta| meta.long_name = text);
            }
            Action::SetColumnUnit { column, text } => {
                self.set_column_meta_field(column, |meta| meta.unit = text);
            }
            Action::SetColumnComment { column, text } => {
                self.set_column_meta_field(column, |meta| meta.comment = text);
            }
            Action::SetColumnXPrime { column, text } => self.set_column_x_prime(column, text),
            Action::SetColumnFormula { column, formula } => {
                // The field keeps what it is given (#433): a text that does not
                // read is stored as typed, framed, and the status bar says why.
                // The conversion from letters to identifiers is done here, above
                // the command (`SetColumnMeta` never validates references).
                match formula {
                    None => {
                        self.forget_formula_rewrite(column);
                        self.set_column_meta_field(column, |meta| meta.formula = None);
                    }
                    Some(text) => match self.write_formula_text(column, &text) {
                        FormulaWrite::Clean => {}
                        FormulaWrite::Warned(sentence) => self.warn(sentence),
                        FormulaWrite::Kept(sentence) => self.fail(sentence),
                    },
                }
            }
            Action::RemoveFormulaKeepData { sheet } => {
                let columns = self.formula_columns_selected(sheet);
                self.remove_formulas_keep_data(&columns);
            }
            Action::RemoveColumnsFormulaKeepData { columns } => {
                self.remove_formulas_keep_data(&columns);
            }
            Action::ImportFiles {
                destination,
                recipe,
                paths,
            } => self.import_files(destination, recipe, paths),
            Action::DropFiles { paths, target_book } => self.drop_files(paths, target_book),
            Action::StartImport {
                destination,
                recipe,
                paths,
            } => {
                let folder = self.import_default_folder();
                self.start_import(
                    destination,
                    folder,
                    ImportSource::Menu(Box::new(recipe)),
                    paths,
                );
            }
            Action::StartImportEach {
                destination,
                folder,
                each,
                skipped,
            } => {
                let paths = each.iter().map(|(path, _)| path.clone()).collect();
                self.start_import(destination, folder, ImportSource::Each(each), paths);
                if skipped > 0 {
                    if let Some(job) = &mut self.import_job {
                        job.skipped = skipped;
                    }
                }
            }
            Action::ReopenLastImport => self.reopen_last_import(),
            Action::ToggleOriginColumn {
                file,
                book,
                sheet,
                column,
            } => self.toggle_origin_column(file, book, sheet, column),
            Action::SetOriginColumnRange {
                file,
                book,
                sheet,
                from,
                to,
                ticked,
            } => self.set_origin_column_range(file, book, sheet, from, to, ticked),
            Action::SetOriginColumnInAllSheets {
                file,
                book,
                sheet,
                column,
                ticked,
            } => self.set_origin_column_in_all_sheets(file, book, sheet, column, ticked),
            Action::SetOriginWhere(where_) => self.set_origin_where(where_),
            Action::SetOriginLayout(layout) => self.set_origin_layout(layout),
            Action::SetImportFolder(folder) => self.set_import_folder(folder),
            Action::ToggleOriginSheet { file, book, sheet } => {
                self.toggle_origin_sheet(file, book, sheet);
            }
            Action::SetOriginBookTicked { file, book, ticked } => {
                self.set_origin_book_ticked(file, book, ticked);
            }
            Action::ToggleOriginGraph { file, graph } => self.toggle_origin_graph(file, graph),
            Action::SetOriginShow(show) => self.set_origin_show(show),
            Action::SetOriginIncludeReads(on) => self.set_origin_include_reads(on),
            Action::CheckAllOriginSheets => self.check_all_origin_sheets(true),
            Action::CheckNoOriginSheets => self.check_all_origin_sheets(false),
            Action::ImportOrigin => self.import_origin(),
            Action::CancelOriginImport => self.origin_import = None,
            Action::SetOriginFormulaTick { index, ticked } => {
                self.set_origin_formula_tick(index, ticked);
            }
            Action::CheckAllOriginFormulas(ticked) => self.check_all_origin_formulas(ticked),
            Action::ImportOriginFormulas => self.confirm_origin_formulas(),
            Action::CancelOriginFormulas => self.cancel_origin_formulas(),
            Action::ViewColumnMetadata { column } => self.metadata_view = Some(column),
            Action::CloseColumnMetadata => self.metadata_view = None,
            Action::ViewColumnResults { column } => self.results_view = Some(column),
            Action::CloseColumnResults => self.results_view = None,
            Action::SetColumnNote { column, note } => self.set_column_note(column, note),
            Action::OpenStatusHistory => self.status_history_open = true,
            Action::CloseStatusHistory => self.status_history_open = false,
            Action::OpenLowR2List => self.low_r2_list_open = self.low_r2_total() > 0,
            Action::CloseLowR2List => self.low_r2_list_open = false,
            Action::StopImport => self.stop_import(),
            Action::StopRecalc => self.stop_recalc(),
            Action::StopObjectSend => self.stop_object_send(),
            Action::OpenKeyboardShortcuts => self.keyboard_shortcuts_open = true,
            Action::CloseKeyboardShortcuts => self.keyboard_shortcuts_open = false,
            Action::OpenFormulaFunctions => {
                self.formula_functions_open = true;
                self.formula_functions_family = 0;
            }
            Action::SelectFormulaFunctionsFamily(family) => {
                // An index out of the list (a stale click) is ignored.
                if family < crate::formula_help::groups().len() {
                    self.formula_functions_family = family;
                }
            }
            Action::CloseFormulaFunctions => self.formula_functions_open = false,
            Action::OpenAbout => self.about_open = true,
            Action::CloseAbout => self.about_open = false,
            Action::CopyVersionLine => {
                // Same transport as the copy of objects: the shell publishes it.
                self.object_clipboard_output = Some(crate::startup::version_line());
                self.notice(tr!("status-version-copied"));
            }
            Action::OpenPreferences => self.preferences_open = true,
            Action::ClosePreferences => self.preferences_open = false,
            Action::OpenAnalysis {
                preset,
                sheet,
                columns,
            } => self.open_analysis(&preset, sheet, &columns),
            Action::OpenGraphAnalysis {
                preset,
                graph,
                series,
                spec,
            } => self.open_graph_analysis(&preset, graph, &series, *spec),
            Action::OpenRowAnalysis { preset, rows } => self.open_row_analysis(&preset, &rows),
            Action::RecalculateTranspose { sheet } => self.recalculate_transpose(sheet),
            Action::ConfirmTransposeRelink(accept) => self.confirm_transpose_relink(accept),
            Action::ConfirmFollowRows(accept) => self.confirm_follow_rows(accept),
            Action::SetTransposeFollow { sheet, follow } => {
                self.execute(Command::SetTransposeFollow { sheet, follow });
            }
            Action::SetTransposeAuto { sheet, auto } => {
                self.execute(Command::SetTransposeAuto { sheet, auto });
            }
            Action::OpenRecentAnalysis { index, run, target } => {
                self.open_recent_analysis(index, run, target)
            }
            Action::RestoreOriginalData(trace) => {
                self.execute(Command::RestoreOriginalData { trace })
            }
            Action::EditCalculation(id) => self.edit_calculation(id),
            Action::MoveCalculationHandle {
                calculation,
                slot,
                x,
                y,
            } => self.move_calculation_handle(calculation, slot, x, y),
            Action::StartAuxPick => self.start_aux_pick(),
            Action::StartReferencePick(row) => self.start_reference_pick(row),
            Action::SelectPickColumn(node) => self.select_pick_column(node),
            Action::TogglePickColumn(node) => self.toggle_pick_column(node),
            Action::ExtendPickRange(node) => self.extend_pick_range(node),
            Action::SelectPickRange { from, to } => self.select_pick_range(from, to),
            Action::ConfirmPick => self.confirm_pick(),
            Action::PickColumnNow(node) => self.pick_column_now(node),
            Action::CancelPick => self.cancel_pick(),
            Action::CloseAnalysis => {
                self.abort_row_macro();
                self.end_pick();
                self.analysis = None;
                self.pending_analysis_replacement = false;
            }
            Action::ApplyAnalysis => self.apply_analysis(),
            Action::ConfirmAnalysisReplacement(accept) => self.confirm_analysis_replacement(accept),
            Action::RecalculateCalculations(ids) => self.recalculate_calculations(&ids),
            Action::DetachCalculation(id) => self.detach_calculation(id),
            Action::RequestDeleteCalculation(id) => self.request_delete_calculation(id),
            Action::ConfirmDeleteCalculation(choice) => self.confirm_delete_calculation(choice),
            Action::ConfirmStaleExport(choice) => self.confirm_stale_export(choice),
            Action::CloseColumnUse => self.close_column_use(),
            Action::ConfirmFullColumnsCopy(choice) => self.confirm_full_columns_copy(choice),
            Action::UndoColumnUse => self.undo_column_use(),
            Action::PlotColumns {
                sheet,
                columns,
                plot_type,
            } => self.plot_columns(sheet, columns, plot_type),
            Action::AddSeriesToGraph {
                graph,
                panel,
                columns,
                plot_type,
            } => {
                let before = self.plot_spec(graph);
                if self.add_series_to_graph(graph, panel, columns, plot_type) {
                    self.widen_after_add(graph, before);
                }
            }
            Action::AddLayer {
                graph,
                panel,
                x_top,
                y_right,
            } => self.add_layer(graph, panel, x_top, y_right),
            Action::AddCell {
                graph,
                panel,
                side,
                columns,
            } => self.add_cell(graph, CellAnchor::Layer(panel), side, columns),
            Action::AddCellAt {
                graph,
                row,
                column,
                side,
                columns,
            } => self.add_cell(graph, CellAnchor::Position(row, column), side, columns),
            Action::AddRowsToGraph {
                graph,
                panel,
                sheet,
                rows,
                axis,
            } => {
                let before = self.plot_spec(graph);
                if self.add_rows_to_graph(graph, panel, sheet, rows, axis) {
                    self.widen_after_add(graph, before);
                }
            }
            Action::ConfirmRowDrop(choice) => self.confirm_row_drop(choice),
            Action::PlotRows {
                sheet,
                rows,
                plot_type,
            } => self.plot_rows(sheet, rows, plot_type),
            Action::SetObjectManagerOpen(open) => {
                self.object_manager_open = open;
                if let Err(error) = self
                    .object_manager_preferences
                    .save_object_manager_open(open)
                {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::SetObjectManagerShowObjects(show) => {
                let mut settings = self.object_manager_settings();
                settings.show_objects = show;
                self.save_object_manager_settings(settings);
            }
            Action::SetObjectManagerShowTitles(show) => {
                let mut settings = self.object_manager_settings();
                settings.show_titles = show;
                self.save_object_manager_settings(settings);
            }
            Action::SetObjectManagerShowScales(show) => {
                let mut settings = self.object_manager_settings();
                settings.show_scales = show;
                self.save_object_manager_settings(settings);
            }
            Action::SetObjectManagerGroupOpen { group, open } => {
                let mut settings = self.object_manager_settings();
                settings.set_group_open(group, open);
                self.save_object_manager_settings(settings);
            }
            Action::ResetObjectManagerSettings => {
                self.save_object_manager_settings(ObjectManagerSettings::default());
            }
            Action::SetPlotVisibility {
                graph,
                target,
                visible,
            } => {
                if let Some(mut spec) = current_plot_spec(self.tree(), graph) {
                    let shown = crate::object_manager::Shown::from(self.object_manager_settings());
                    if target.set_shown(&mut spec, visible, shown) {
                        self.execute(Command::EditPlotSpec {
                            graph,
                            spec,
                            kind: PlotEditKind::Visibility,
                        });
                    }
                }
            }
            Action::SetClosedFrame {
                graph,
                panel,
                closed,
            } => self.edit_plot_object(graph, PlotEditKind::ClosedFrame, |spec| {
                stokesforge_core::compose::set_frame_closed(spec, panel, closed)
            }),
            Action::BringLayerToFront { graph, panel } => {
                self.edit_plot_object(graph, PlotEditKind::BringLayerToFront, |spec| {
                    stokesforge_core::compose::bring_to_front(spec, panel)
                })
            }
            Action::SendLayerToBack { graph, panel } => {
                self.edit_plot_object(graph, PlotEditKind::SendLayerToBack, |spec| {
                    stokesforge_core::compose::send_to_back(spec, panel)
                })
            }
            Action::SetLayerBackground {
                graph,
                panel,
                color,
            } => self.edit_plot_object(graph, PlotEditKind::LayerBackground, |spec| {
                (color.is_empty() || stokesforge_plot::parse_hex(&color).is_some())
                    && stokesforge_core::compose::set_layer_background(spec, panel, &color)
            }),
            Action::ArrangeLayers {
                graph,
                active,
                extra,
                arrange,
            } => {
                let Some(spec) = self.plot_spec(graph) else {
                    return;
                };
                let targets = stokesforge_core::compose::arrange_targets(&spec, active, &extra);
                let kind = match arrange {
                    LayerArrange::Align(_) => PlotEditKind::AlignLayers,
                    LayerArrange::Match(_) => PlotEditKind::MatchLayerSize,
                    LayerArrange::Distribute(_) => PlotEditKind::DistributeLayers,
                };
                let tree = std::sync::Arc::clone(&self.snapshot.tree);
                self.edit_plot_object(graph, kind, |spec| match arrange {
                    LayerArrange::Align(edge) => {
                        stokesforge_core::compose::align_layers(spec, &targets, edge)
                    }
                    LayerArrange::Match(dimension) => {
                        stokesforge_core::compose::match_layer_size(spec, &targets, dimension)
                    }
                    LayerArrange::Distribute(axis) => {
                        let Some(frames) =
                            crate::frame_sizes::distribute_frames(&tree, spec, &targets, axis)
                        else {
                            return false;
                        };
                        for (base, frame) in frames {
                            if let Some(panel) = spec.panels.get_mut(base) {
                                panel.free_frame = Some(frame.sanitized());
                            }
                        }
                        true
                    }
                });
            }
            Action::SetLayerPlacement { graph, free } => {
                let tree = std::sync::Arc::clone(&self.snapshot.tree);
                self.edit_plot_object(graph, PlotEditKind::LayerPlacement, |spec| {
                    crate::frame_sizes::set_placement_in_draft(&tree, spec, free)
                })
            }
            Action::PlaceSeries {
                graph,
                source,
                also,
                group,
                position,
            } => self.edit_plot_object(graph, PlotEditKind::ReorderSeries, |spec| {
                spec.panels.get_mut(source.panel).is_some_and(|panel| {
                    if also.is_empty() {
                        panel.place_series(source.index, group, position).is_some()
                    } else {
                        let mut all = also.clone();
                        all.push(source.index);
                        panel.place_series_block(&all, group, position).is_some()
                    }
                })
            }),
            Action::MoveSeriesBlock {
                graph,
                panel,
                sources,
                up,
            } => self.edit_plot_object(graph, PlotEditKind::ReorderSeries, |spec| {
                spec.panels.get_mut(panel).is_some_and(|panel| {
                    crate::object_drag::move_block(panel, &sources, up).is_some()
                })
            }),
            Action::RemoveSeriesSet {
                graph,
                panel,
                sources,
            } => self.edit_plot_object(graph, PlotEditKind::RemoveSeries, |spec| {
                let mut sources = sources;
                sources.sort_unstable();
                sources.dedup();
                spec.panels.get_mut(panel).is_some_and(|panel| {
                    // From the last to the first: a removal never shifts a
                    // series still to remove.
                    let mut removed = false;
                    for index in sources.iter().rev() {
                        removed |= panel.remove_series(*index);
                    }
                    removed
                })
            }),
            Action::SetSeriesSetVisibility {
                graph,
                panel,
                sources,
                visible,
            } => {
                let shown = crate::object_manager::Shown::from(self.object_manager_settings());
                self.edit_plot_object(graph, PlotEditKind::Visibility, |spec| {
                    let mut changed = false;
                    for index in &sources {
                        let target = crate::object_manager::VisibilityTarget::Series(
                            stokesforge_plot::SeriesRef::new(panel, *index),
                        );
                        changed |= target.set_shown(spec, visible, shown);
                    }
                    changed
                })
            }
            Action::SetSeriesLegendShown {
                graph,
                series,
                shown,
            } => self.edit_plot_object(graph, PlotEditKind::Visibility, |spec| {
                let mut changed = false;
                for target in series {
                    if let Some(curve) = spec.series_at_mut(target) {
                        changed |= curve.show_in_legend != shown;
                        curve.show_in_legend = shown;
                    }
                }
                changed
            }),
            Action::PlaceSeriesGroup {
                graph,
                group,
                also,
                position,
            } => self.edit_plot_object(graph, PlotEditKind::ReorderGroup, |spec| {
                spec.panels.get_mut(group.panel).is_some_and(|panel| {
                    if also.is_empty() {
                        panel.place_group(group.group, position).is_some()
                    } else {
                        let mut all = also.clone();
                        all.push(group.group);
                        panel.place_groups_block(&all, position).is_some()
                    }
                })
            }),
            Action::MoveGroupsBlock {
                graph,
                panel,
                groups,
                up,
            } => self.edit_plot_object(graph, PlotEditKind::ReorderGroup, |spec| {
                spec.panels
                    .get_mut(panel)
                    .is_some_and(|panel| panel.move_groups_block(&groups, up))
            }),
            Action::RemovePlotObjects { graph, targets } => {
                let kind = crate::object_manager::removal_kind(&targets);
                self.edit_plot_object(graph, kind, |spec| {
                    crate::object_manager::remove_targets(spec, &targets)
                })
            }
            Action::SetPlotVisibilitySet {
                graph,
                targets,
                visible,
            } => {
                let shown = crate::object_manager::Shown::from(self.object_manager_settings());
                self.edit_plot_object(graph, PlotEditKind::Visibility, |spec| {
                    let mut changed = false;
                    for target in &targets {
                        changed |= target.set_shown(spec, visible, shown);
                    }
                    changed
                })
            }
            Action::SetFreeObjects {
                graph,
                annotations,
                shapes,
            } => self.edit_annotations(graph, |spec| {
                let mut changed = false;
                for (target, annotation) in annotations {
                    changed |= target.set(spec, *annotation);
                }
                for (target, shape) in shapes {
                    changed |= target.set(spec, *shape);
                }
                changed
            }),
            Action::SetMoveWithData {
                graph,
                targets,
                move_with_data,
                transforms,
            } => {
                let mut all = true;
                self.edit_annotations(graph, |spec| {
                    all = crate::object_frame::set_move_with_data(
                        spec,
                        &targets,
                        move_with_data,
                        &transforms,
                    );
                    true
                });
                if !all {
                    self.fail(tr!("error-move-with-data"));
                }
            }
            Action::ReorderObject {
                graph,
                target,
                also,
                index,
            } => self.edit_plot_object(graph, PlotEditKind::ReorderObject, |spec| {
                crate::object_drag::reorder_objects(spec, target, &also, index)
            }),
            Action::MoveSeries { graph, series, up } => {
                self.edit_plot_object(graph, PlotEditKind::ReorderSeries, |spec| {
                    spec.panels
                        .get_mut(series.panel)
                        .is_some_and(|panel| panel.move_series(series.index, up).is_some())
                })
            }
            Action::MoveSeriesGroup { graph, group, up } => {
                self.edit_plot_object(graph, PlotEditKind::ReorderGroup, |spec| {
                    spec.panels
                        .get_mut(group.panel)
                        .is_some_and(|panel| panel.move_group(group.group, up))
                })
            }
            Action::RenameSeriesGroup { graph, group, name } => {
                self.edit_plot_object(graph, PlotEditKind::RenameGroup, |spec| {
                    spec.panels
                        .get_mut(group.panel)
                        .is_some_and(|panel| panel.rename_group(group.group, &name))
                })
            }
            Action::GroupSeries {
                graph,
                panel,
                mut sources,
            } => {
                sources.sort_unstable();
                sources.dedup();
                self.edit_plot_object(graph, PlotEditKind::GroupSeries, |spec| {
                    spec.panels
                        .get_mut(panel)
                        .is_some_and(|panel| panel.group_series(&sources).is_some())
                })
            }
            Action::UngroupSeries { graph, group } => {
                self.edit_plot_object(graph, PlotEditKind::DissolveGroup, |spec| {
                    spec.panels
                        .get_mut(group.panel)
                        .is_some_and(|panel| panel.dissolve_group(group.group))
                })
            }
            Action::RemovePlotObject { graph, target } => {
                use crate::object_manager::VisibilityTarget as T;
                match target {
                    T::SeriesGroup(group) => {
                        self.edit_plot_object(graph, PlotEditKind::RemoveGroup, |spec| {
                            spec.panels
                                .get_mut(group.panel)
                                .is_some_and(|panel| panel.remove_group(group.group))
                        })
                    }
                    T::Series(series) => {
                        self.edit_plot_object(graph, PlotEditKind::RemoveSeries, |spec| {
                            spec.panels
                                .get_mut(series.panel)
                                .is_some_and(|panel| panel.remove_series(series.index))
                        })
                    }
                    T::Annotation(target) => {
                        self.dispatch(Action::RemoveAnnotation { graph, target })
                    }
                    T::Shape(target) => self.dispatch(Action::RemoveShape { graph, target }),
                    T::Text(target) => {
                        self.edit_plot_object(graph, PlotEditKind::RemoveText, |spec| {
                            target.set_text(spec, String::new())
                        })
                    }
                    T::Panel(panel) => self.remove_layer(graph, panel),
                    T::Graph | T::Group(_) | T::Axis(_) | T::Axes(_) | T::Titles(_) => {}
                }
            }
            Action::OpenObjectProperties { graph, target } => {
                use crate::object_manager::VisibilityTarget as T;
                let Some(spec) = self.plot_spec(graph) else {
                    return;
                };
                if !target.exists(&spec) {
                    return;
                }
                let (tab, axis, panel, series) = match target {
                    T::Series(s) => (PlotSettingsTab::Series, None, s.panel, Some(s.index)),
                    // A group opens on its first series (#197).
                    T::SeriesGroup(g) => (
                        PlotSettingsTab::Series,
                        None,
                        g.panel,
                        spec.panels
                            .get(g.panel)
                            .and_then(|panel| panel.group_members(g.group).first().copied()),
                    ),
                    T::Panel(i) | T::Titles(i) => (PlotSettingsTab::PlotArea, None, i, None),
                    T::Group(i) => (PlotSettingsTab::Series, None, i, None),
                    T::Axes(i) => (PlotSettingsTab::Axes, None, i, None),
                    T::Text(TextTarget::Legend { panel }) => {
                        (PlotSettingsTab::Legend, None, panel, None)
                    }
                    T::Text(TextTarget::ColorBar { panel }) => {
                        (PlotSettingsTab::ColorBar, None, panel, None)
                    }
                    // The address is a field of the layer; the tab is named
                    // where the axis is drawn (#396).
                    T::Text(TextTarget::AxisTitle { panel, side }) => (
                        PlotSettingsTab::Axes,
                        Some(PlotAxis::from_side(cell_sides::place_of(
                            &spec, panel, side,
                        ))),
                        panel,
                        None,
                    ),
                    T::Text(TextTarget::TickLabels { panel, side }) => (
                        PlotSettingsTab::Axes,
                        Some(PlotAxis::from_side(cell_sides::place_of(
                            &spec, panel, side,
                        ))),
                        panel,
                        None,
                    ),
                    T::Axis(axis) => (
                        PlotSettingsTab::Axes,
                        Some(PlotAxis::from_side(cell_sides::place_of(
                            &spec, axis.panel, axis.side,
                        ))),
                        axis.panel,
                        None,
                    ),
                    T::Text(TextTarget::PanelTitle { panel }) => {
                        (PlotSettingsTab::PlotArea, None, panel, None)
                    }
                    T::Graph => (PlotSettingsTab::Essentials, None, 0, None),
                    _ => (PlotSettingsTab::Graph, None, 0, None),
                };
                let section = matches!(target, T::Text(TextTarget::AxisTitle { .. }))
                    .then_some(AxisSection::Axis);
                self.open_plot_settings(graph, tab, axis, section);
                if let Some(edit) = self.plot_edit.as_mut() {
                    edit.selected_panel = panel;
                    // The object chose the layer: the active one must not
                    // replace it when it is the first (`init_plot_edit_panel`).
                    edit.panel_initialized |= target != T::Graph;
                    if let Some(series) = series {
                        edit.selected_series = series;
                    }
                    // A group header opens the group page, anything else the
                    // page of a curve (#510).
                    edit.selected_group = match target {
                        T::SeriesGroup(g) => Some(g.group),
                        _ => None,
                    };
                }
            }
            Action::SetPlotSpec { graph, spec } => {
                self.execute(Command::SetPlotSpec { graph, spec })
            }
            Action::ApplyTheme {
                theme,
                families,
                graphs,
                add_missing_layers,
            } => self.apply_theme(&theme, families, &graphs, add_missing_layers),
            Action::ApplyThemeToGraphs { theme, graphs } => {
                self.apply_theme_to_graphs(theme, &graphs);
            }
            Action::ApplyThemeIntoDraft { theme, graph } => {
                self.select_and_apply_into_draft(theme, graph);
            }
            Action::SaveGraphAsTheme { graph, name, parts } => {
                self.save_graph_as_theme(graph, &name, parts);
            }
            Action::RenameThemeKey { theme, name } => self.rename_theme_by_key(theme, &name),
            Action::DeleteThemeKey { theme } => self.delete_theme_by_key(theme),
            Action::SetDefaultThemeKey(theme) => self.set_default_theme_by_key(theme),
            Action::CopyTheme { graph } => self.copy_theme(graph),
            Action::PasteTheme { graphs } => self.paste_theme(&graphs),
            Action::OpenApplyTheme { graphs } => self.open_apply_theme(&graphs),
            Action::CloseApplyTheme => self.close_apply_theme(),
            Action::ConfirmApplyTheme => self.confirm_apply_theme(),
            Action::OpenSaveTheme { graph, theme } => self.open_save_theme(graph, theme),
            Action::CloseSaveTheme => self.save_theme_window = None,
            Action::AskExportGraph { graph, spec } => {
                self.export_graph_window =
                    Some(crate::export_window::ExportGraphWindow::new(graph, spec));
            }
            Action::CloseExportGraph => self.export_graph_window = None,
            Action::OpenRenameTheme { theme } => self.open_rename_theme(theme),
            Action::CloseRenameTheme => self.rename_theme_window = None,
            Action::DeleteTheme { theme } => self.delete_theme(theme),
            Action::ConfirmDeleteTheme => self.confirm_delete_theme(),
            Action::CancelDeleteTheme => self.pending_theme_delete = None,
            Action::SelectTheme { theme } => {
                if let Some(window) = self.theme_window.as_mut() {
                    window.selected = theme;
                }
            }
            Action::TickThemeGraph { graph, on } => {
                if let Some(window) = self.theme_window.as_mut() {
                    window.ticked.retain(|g| *g != graph);
                    if on {
                        window.ticked.push(graph);
                    }
                }
            }
            Action::TickThemeGraphs { graphs } => {
                if let Some(window) = self.theme_window.as_mut() {
                    window.ticked = graphs;
                }
            }
            Action::OpenPlotSettings {
                graph,
                tab,
                axis,
                section,
            } => {
                self.open_plot_settings(graph, tab, axis, section);
            }
            Action::SaveColor {
                usage,
                color,
                target,
            } => {
                let next = self.saved_colors(target).with_added(usage, &color);
                self.replace_saved_colors(target, next);
            }
            Action::RemoveSavedColor {
                usage,
                color,
                target,
            } => {
                let next = self.saved_colors(target).with_removed(usage, &color);
                self.replace_saved_colors(target, next);
            }
            Action::SaveGradient {
                name,
                stops,
                target,
            } => {
                let next = self.saved_colors(target).with_gradient_added(&name, &stops);
                self.replace_saved_colors(target, next);
            }
            Action::RemoveSavedGradient { name, target } => {
                let next = self.saved_colors(target).with_gradient_removed(&name);
                self.replace_saved_colors(target, next);
            }
            Action::PickFile(_) => {}
            Action::CopyResultTable { text, html } => {
                self.table_clipboard = Some(TableClipboard { text, html });
                self.notice(tr!("status-results-copied"));
            }
            Action::ExportGraph { .. }
            | Action::CopyGraphFigure { .. }
            | Action::CopyGraphWithData { .. } => self.export_unless_stale(action),
            Action::RefuseGraphCopy => self.warn(tr!("status-graph-copy-refused-selection")),
            Action::SetAnnotation {
                graph,
                target,
                annotation,
            } => self.edit_annotations(graph, |spec| target.set(spec, *annotation)),
            Action::RemoveAnnotation { graph, target } => {
                self.edit_plot_object(graph, PlotEditKind::RemoveText, |spec| target.remove(spec))
            }
            Action::SetShape {
                graph,
                target,
                shape,
            } => self.edit_annotations(graph, |spec| target.set(spec, *shape)),
            Action::BeginShapeEdit => {
                // An open entry becomes its own step before the macro (#533).
                self.commit_open_entries();
                self.begin_plot_macro();
            }
            Action::EndShapeEdit { keep: true } => self.end_plot_macro(),
            Action::EndShapeEdit { keep: false } => self.abort_plot_macro(),
            Action::RemoveShape { graph, target } => {
                self.edit_plot_object(graph, PlotEditKind::RemoveObject, |spec| {
                    target.remove(spec)
                })
            }
            Action::ReorderShape {
                graph,
                target,
                order,
            } => self.edit_plot_object(graph, PlotEditKind::ReorderObject, |spec| match order {
                ShapeOrder::ToFront => target.bring_to_front(spec).is_some(),
                ShapeOrder::ToBack => target.send_to_back(spec).is_some(),
            }),
            Action::ReorderShapes {
                graph,
                targets,
                order,
            } => self.edit_plot_object(graph, PlotEditKind::ReorderObject, |spec| {
                let Some((first, rest)) = targets.split_first() else {
                    return false;
                };
                let also: Vec<usize> = rest
                    .iter()
                    .filter(|shape| shape.panel == first.panel)
                    .map(|shape| shape.index)
                    .collect();
                let index = match order {
                    ShapeOrder::ToFront => usize::MAX,
                    ShapeOrder::ToBack => 0,
                };
                crate::object_drag::reorder_objects(
                    spec,
                    crate::object_manager::VisibilityTarget::Shape(*first),
                    &also,
                    index,
                )
            }),
            Action::SetTextAnchor {
                graph,
                target,
                anchor,
            } => self.edit_annotations(graph, |spec| match anchor {
                None => target.reset_place(spec),
                Some(_) => target.set_anchor(spec, anchor),
            }),
            Action::SetLinkedTexts { graph, edits } => self.edit_annotations(graph, |spec| {
                let mut changed = false;
                for edit in edits {
                    changed |= edit.apply(spec);
                }
                changed
            }),
            Action::SetLegendOffset {
                graph,
                panel,
                offset,
            } => self.edit_annotations(graph, |spec| set_legend_offset(spec, panel, offset)),
            Action::SetColorBarSize {
                graph,
                panel,
                length,
                thickness,
                anchor,
            } => self.edit_plot_object(graph, PlotEditKind::ColorBar, |spec| {
                let Some(bar) = spec
                    .panels
                    .get_mut(panel)
                    .and_then(|panel| panel.color_bar.as_mut())
                else {
                    return false;
                };
                if let Some(length) = length {
                    bar.length = ColorBarSpec::clamp_size(Some(length), ColorBarSpec::MIN_LENGTH);
                }
                if let Some(thickness) = thickness {
                    bar.thickness =
                        ColorBarSpec::clamp_size(Some(thickness), ColorBarSpec::MIN_THICKNESS);
                }
                if anchor.is_some() {
                    bar.anchor = anchor;
                }
                true
            }),
            Action::SetTextFont {
                graph,
                target,
                font,
            } => self.edit_annotations(graph, |spec| target.set_font(spec, font)),
            Action::SetTextColor {
                graph,
                target,
                color,
            } => self.edit_annotations(graph, |spec| target.set_color(spec, color)),
            Action::UpdateBase { graph } => self.edit_plot_object(
                graph,
                PlotEditKind::UpdateBase,
                crate::frame_sizes::update_base,
            ),
            Action::ResetTextAnchors { graph } => {
                self.edit_annotations(graph, |spec| spec.reset_text_anchors() > 0)
            }
            Action::SetTextContent {
                graph,
                target,
                text,
            } => self.edit_annotations(graph, |spec| target.set_text(spec, text)),
            Action::SetLegendEntryName {
                graph,
                series,
                also,
                name,
            } => self.edit_plot_object(graph, PlotEditKind::RenameSeries, |spec| {
                let mut found = false;
                for target in std::iter::once(series).chain(also) {
                    if let Some(curve) = spec.series_at_mut(target) {
                        curve.name.clone_from(&name);
                        found = true;
                    }
                }
                found
            }),
            Action::SetMaxFileMb(megabytes) => {
                if let Err(error) = self.object_manager_preferences.save_max_file_mb(megabytes) {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::SetMaxCellsM(millions) => {
                if let Err(error) = self.object_manager_preferences.save_max_cells_m(millions) {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::SetAutosave(on) => self.set_autosave(on),
            Action::SetAutosaveMinutes(minutes) => self.set_autosave_minutes(minutes),
            Action::RecoveryOpen(path) => self.recovery_open(path),
            Action::RecoveryIgnore(path) => self.recovery_ignore(&path),
            Action::RecoveryDelete(path) => self.recovery_request_delete(path),
            Action::ConfirmRecoveryDelete(accept) => self.recovery_confirm_delete(accept),
            Action::CloseRecovery => self.recovery_close(),
            Action::SelectDocumentGraph(index) => self.select_document_graph(index),
            Action::ToggleDocumentGraph(index) => self.toggle_document_graph(index),
            Action::SelectDocumentGraphRange(index) => self.select_document_graph_range(index),
            Action::SelectAllDocumentGraphs(selected) => self.select_all_document_graphs(selected),
            Action::OpenDocumentGraphs => self.add_selected_document_graphs(),
            Action::OpenDocumentGraph(index) => self.add_document_graph(index),
            Action::CloseDocumentGraphs => self.close_document_graphs(),
            Action::SetSvgTextMode(mode) => {
                if let Err(error) = self.object_manager_preferences.save_svg_text_mode(mode) {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::SetCopyFormats(entries) => {
                if let Err(error) = self.object_manager_preferences.save_copy_formats(&entries) {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::SetAnalysisLowR2Dialog(on) => {
                if let Err(error) = self
                    .object_manager_preferences
                    .save_analysis_low_r2_dialog(on)
                {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::SetWorkbookHeaderDefaults { metadata, x_prime } => {
                if let Err(error) = self
                    .object_manager_preferences
                    .save_workbook_header_rows(metadata, x_prime)
                {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::SetWorkbookResultsRowDefault(shown) => {
                if let Err(error) = self
                    .object_manager_preferences
                    .save_workbook_results_row(shown)
                {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::SetPngExportScale(scale) => {
                if let Err(error) = self.object_manager_preferences.save_png_export_scale(scale) {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::RememberPanelLayout(layout) => {
                if let Err(error) = self.object_manager_preferences.save_panel_layout(layout) {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::RememberMainWindow(geometry) => {
                if let Err(error) = self.object_manager_preferences.save_main_window(geometry) {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::SetDefaultFolder { kind, folder } => self.set_default_folder(kind, &folder),
            Action::OpenFolder(_) | Action::OfficeModule(_) => {}
            Action::OpenPythonEnvironments | Action::PythonEnvironments(_) => {
                self.python_environments_action(action);
            }
            Action::ExtensionOpen { .. }
            | Action::ExtensionTrust(_)
            | Action::ExtensionClose(_)
            | Action::ExtensionAttach { .. }
            | Action::ExtensionDetach(_)
            | Action::ExtensionUseSelection { .. }
            | Action::ExtensionChooseCurve { .. }
            | Action::ExtensionDrag { .. }
            | Action::ExtensionRelease(_)
            | Action::ExtensionSetValue { .. }
            | Action::ExtensionButton { .. }
            | Action::ExtensionCancelDrag(_)
            | Action::ExtensionUpdate(_)
            | Action::ExtensionStop(_)
            | Action::ExtensionRestart(_)
            | Action::ExtensionAnswer(_) => self.extension_action(action),
            Action::SetShowHelpIcons(show) => {
                if let Err(error) = self.object_manager_preferences.save_show_help_icons(show) {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::SetShowFormulaHelp(show) => {
                if let Err(error) = self.object_manager_preferences.save_show_formula_help(show) {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::SetShowColumnFormulaHelp(show) => {
                if let Err(error) = self
                    .object_manager_preferences
                    .save_show_column_formula_help(show)
                {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::SetNewGraphLegendText(text) => {
                if let Err(error) = self
                    .object_manager_preferences
                    .save_new_graph_legend_text(text)
                {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::SetNewGraphDecimalComma(comma) => {
                if let Err(error) = self
                    .object_manager_preferences
                    .save_new_graph_decimal_comma(comma)
                {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::SetAutoMargins(margins) => {
                if let Err(error) = self.object_manager_preferences.save_auto_margins(margins) {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
            Action::RememberDialogGeometry { kind, geometry } => {
                if let Err(error) = self
                    .object_manager_preferences
                    .save_dialog_geometry(&kind, geometry)
                {
                    self.fail(tr!(
                        "error-preferences-not-saved",
                        cause = errors::io::error_message(&error)
                    ));
                }
            }
        }
    }

    /// The colors saved in the project, or for the user.
    pub fn saved_colors(&self, target: SaveTarget) -> SavedColors {
        match target {
            SaveTarget::Project => self.snapshot.tree.saved_colors().clone(),
            SaveTarget::User => self.user_colors.colors().clone(),
        }
    }

    /// Makes the user's colors be read and written in `path` rather than
    /// in the configuration folder — for tests, which must not
    /// touch the real preferences of the machine.
    pub fn use_user_colors_file(&mut self, path: std::path::PathBuf) {
        self.user_colors = UserColors::load_from(Some(path));
    }

    fn replace_saved_colors(&mut self, target: SaveTarget, next: SavedColors) {
        if next == self.saved_colors(target) {
            return;
        }
        match target {
            SaveTarget::Project => self.execute(Command::SetSavedColors { colors: next }),
            SaveTarget::User => {
                if let Err(err) = self.user_colors.replace(next) {
                    self.fail(tr!(
                        "error-colors-session-only",
                        cause = errors::io::error_message(&err)
                    ));
                }
            }
        }
    }

    /// See [`Action::OpenPlotSettings`]. Switching to another graph first
    /// commits the draft of the previous one; a graph that no longer exists (or
    /// is not a graph) leaves everything as it is.
    fn open_plot_settings(
        &mut self,
        graph: NodeId,
        tab: PlotSettingsTab,
        axis: Option<PlotAxis>,
        section: Option<AxisSection>,
    ) {
        if self.plot_spec(graph).is_none() {
            return;
        }
        if self
            .plot_edit
            .as_ref()
            .is_some_and(|edit| edit.graph != graph)
        {
            self.commit_plot_edit();
            self.end_plot_macro();
            self.plot_edit = None;
        }
        // An entry still open (cell, header, note) becomes its own undo step
        // BEFORE the macro opens: Cancel must never roll back what the user
        // typed (#533). A refused value stays open, as on Save.
        self.commit_open_entries();
        self.begin_plot_macro();
        self.begin_plot_edit(graph);
        let current_axis = self
            .plot_settings
            .filter(|settings| settings.graph == graph)
            .map(|settings| settings.axis);
        self.plot_settings = Some(PlotSettings {
            graph,
            tab,
            axis: axis.or(current_axis).unwrap_or(PlotAxis::Bottom),
            section: section.unwrap_or_default(),
        });
    }

    /// Refreshes the snapshot from the actor and revalidates the selection.
    ///
    /// Revalidation is not reserved to reloading: it is the only
    /// place that guarantees the displayed sheet still exists, whatever
    /// the way the tree changed (including by another client of
    /// the actor). A refresh failure overwrites the current message —
    /// an unreachable actor is more serious than what we were about to say.
    pub fn refresh(&mut self) {
        self.check_session();
        if self.session_lost {
            return;
        }
        // A recalculation is running (#239): the actor would answer only at its end and
        // the interface would stay frozen. The old snapshot stays painted;
        // `poll_recalc` refreshes as soon as it is done. Whoever started it:
        // the interface's own command, or another client of the session (an
        // extension's write, #616), which this state did not wait for.
        if self.handle.recalc_running().is_some() {
            return;
        }
        match self.handle.snapshot() {
            Ok(snapshot) => {
                if self.snapshot.epoch != snapshot.epoch {
                    self.renaming_sheet = None;
                    self.drop_follow_rows_offer();
                    self.pending_transpose_relink = None;
                    self.pending_row_drop = None;
                    self.pending_calculation_delete = None;
                    self.pending_analysis_replacement = false;
                    self.pending_stale_export = None;
                    self.column_use = None;
                    self.origin_import = None;
                    self.pending_full_copy = None;
                    self.pending_overwrite = None;
                    self.pending_discarded_save = None;
                    self.object_clipboard_output = None;
                    self.cut_mark = None;
                    self.copied_objects.clear();
                }
                let reopened = self.snapshot.epoch != snapshot.epoch;
                let previous = std::mem::replace(&mut self.snapshot, snapshot);
                self.defer_drop(previous);
                self.tell_bound_formulas(reopened);
                self.revalidate_selection();
                self.refresh_low_r2_groups();
                if reopened {
                    self.seed_low_r2();
                    self.seed_hidden_points();
                } else {
                    self.watch_low_r2();
                    self.watch_hidden_points();
                }
            }
            Err(err) => self.fail(errors::session::error_message(&err)),
        }
    }

    /// Polls the detached thread of a script run in progress, never
    /// blocking. To be called **every frame** (see `stokesforge_app::app`): without a
    /// notification pushed by the actor, it is the only place that refreshes
    /// the snapshot after a script — forgetting it would leave the grid frozen
    /// while the model has changed.
    ///
    /// No effect if no script is running (including without the `python`
    /// feature, where this method never does anything): safe to call
    /// every frame without a prior test.
    pub fn poll_script(&mut self) {
        self.background(Self::poll_script_pass);
    }

    fn poll_script_pass(&mut self) {
        {
            self.apply_pending_script_stop();
            if self
                .script_prepared
                .as_ref()
                .is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Acquire))
            {
                self.script_prepared = None;
                if self.pending_script.is_some() {
                    self.notice(tr!("status-script-running"));
                }
            }
            let received = match &self.pending_script {
                Some(receiver) => match receiver.try_recv() {
                    Ok(reply) => Some(reply),
                    Err(mpsc::TryRecvError::Empty) => None,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.pending_script = None;
                        self.fail(tr!("error-script-vanished"));
                        return;
                    }
                },
                None => None,
            };
            let Some((engine, result)) = received else {
                return;
            };
            self.pending_script = None;
            self.script_prepared = None;
            self.script_stop_pending = false;
            if let Some(engine) = engine {
                // `pyst.save_as(path)` may have changed the project path: the
                // window adopts it, as after a "Save as".
                if let Some(path) = engine.project_path() {
                    if Path::new(&self.path) != path {
                        self.path = path.to_string_lossy().into_owned();
                    }
                }
                // A `save`/`save_as` of the script saved the project: without
                // this the title would stay "modified".
                if let Some(saved) = engine.take_saved_revision() {
                    self.saved_revision = Some(saved);
                    self.autosave_mark_clean();
                }
            }
            match result {
                Ok(outcome) => self.finish_script_run(outcome),
                Err(ScriptFailure::Engine(error)) => {
                    self.fail(errors::script::error_message(&error));
                }
                Err(ScriptFailure::Environment(log)) => {
                    self.fail(tr!(
                        "error-script-no-python",
                        log = log.display().to_string()
                    ));
                }
            }
        }
    }

    /// Current state of the import window, if it is open.
    pub fn import_state(&self) -> Option<&ImportState> {
        self.import_state.as_ref()
    }

    /// Current state of the import window, mutable — the window layer plugs
    /// its widgets (ComboBox, radio buttons, text fields) into it to mutate
    /// `recipe` directly, without going through [`Action`]: transient
    /// mutation, like [`AppState::header_editing_mut`].
    pub fn import_state_mut(&mut self) -> Option<&mut ImportState> {
        self.import_state.as_mut()
    }

    /// Opens the import window for `book`. Loads the [`stokesforge_import::
    /// RecipeStore`] from disk once for the whole time the window is open
    /// (never reloaded every frame). Every file the window receives picks its
    /// own recipe: a saved template whose conditions it meets, else what the
    /// detector read. Replaces without confirmation an import window already
    /// open.
    pub fn open_import(&mut self, book: impl Into<Option<NodeId>>) {
        // A book that no longer exists (its last import was undone by « Reopen
        // Last Import », or it was deleted) is no destination.
        let active_book = book
            .into()
            .filter(|book| self.snapshot.tree.node(*book).is_some());
        let store = stokesforge_import::RecipeStore::load();
        let mut recipe = stokesforge_import::ImportRecipe::new(tr!("import-template-untitled"));
        recipe.unify_header();
        self.import_state = Some(ImportState {
            active_book,
            destination: active_book.map_or(
                ImportDestination::NewBookForAll,
                ImportDestination::ActiveBook,
            ),
            folder: ImportFolder::Existing(self.creation_folder()),
            paths: Vec::new(),
            store,
            preview_index: 0,
            recent: stokesforge_import::RecentFiles::load(),
            held_preview: None,
            seen_recipe: recipe.clone(),
            recipe,
            bytes: Default::default(),
            result: Default::default(),
            auto: ImportAuto::default(),
            cache: Default::default(),
            checks: ImportChecks::default(),
            guide_open: !self.object_manager_preferences.import_guide_hidden(),
            opening: {
                static OPENINGS: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(0);
                OPENINGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            },
        });
    }

    /// Handles a file drop ([`Action::DropFiles`]). The `.stf` files are put
    /// in a queue for opening ([`AppState::take_projects_to_open`]). The
    /// other files go through [`AppState::start_import`], which reads each
    /// with `stokesforge_import::recipe_for_file` (a saved template whose
    /// conditions it meets, else the detector) on the background thread.
    ///
    /// If **any** file needs a look (a doubt left after the answers already
    /// remembered, a refusal, a table that does not read), nothing is imported
    /// and the import window opens on **all** the dropped files, each with the
    /// recipe chosen for it. Otherwise everything is imported without a window.
    fn drop_files(&mut self, paths: Vec<PathBuf>, target_book: Option<NodeId>) {
        // An OS drop is not blocked by egui's modal layer, notably
        // from the detached explorer. The root owns the graph's macro:
        // the import would be absorbed into it if this gesture were not refused here.
        if self.plot_settings.is_some() {
            self.fail(tr!("error-drop-plot-settings-open"));
            return;
        }
        if !self.drop_figure(&paths) || !self.drop_document(&paths) {
            return;
        }
        let plan = file_drop_plan(&paths, target_book);
        self.ask_script_drop(plan.scripts);
        self.projects_to_open.extend(plan.projects);
        for path in &plan.settings {
            self.import_script_settings(path);
        }
        // The Origin chooser is open (#490): it takes Origin projects only.
        if self.origin_import_open() {
            let (origin, others): (Vec<PathBuf>, Vec<PathBuf>) = plan
                .data
                .into_iter()
                .partition(|path| stokesforge_importer::is_origin_file(path));
            if !others.is_empty() {
                self.warn(tr!("status-origin-drop-refused"));
            }
            self.route_origin_paths(origin);
            return;
        }
        // The window is open: the drop adds the files to it instead of
        // importing them on top.
        if self.import_state.is_some() {
            self.add_import_paths(plan.data);
            return;
        }
        if plan.data.is_empty() {
            return;
        }
        let folder = self.import_default_folder();
        self.start_import(
            plan.destination,
            folder,
            ImportSource::Drop { target_book },
            plan.data,
        );
    }

    /// A dropped script (#552): asks the user to run it, through the
    /// confirmation of [`AppState::pending_script_drop`]. Nothing is asked, and
    /// a message says why, when several scripts came together, while a script
    /// runs, or while the import window or the Origin chooser
    /// is open (Graph Properties is refused earlier, for every file).
    fn ask_script_drop(&mut self, scripts: Vec<PathBuf>) {
        let mut scripts = scripts.into_iter();
        let Some(script) = scripts.next() else {
            return;
        };
        if scripts.next().is_some() {
            self.fail(tr!("error-script-drop-several"));
        } else if self.script_running() {
            self.fail(tr!("error-script-running"));
        } else if self.origin_import_open() || self.import_state.is_some() {
            self.fail(tr!("error-script-drop-import-open"));
        } else {
            self.pending_script_drop = Some(script);
        }
    }

    /// Starts the reading and analysis of the files on a background thread: single
    /// entry point of the menu import ([`Action::StartImport`]), of the import
    /// window ([`Action::StartImportEach`]) and of the drop.
    fn start_import(
        &mut self,
        destination: ImportDestination,
        folder: ImportFolder,
        source: ImportSource,
        paths: Vec<PathBuf>,
    ) {
        if paths.is_empty() {
            return;
        }
        if self.import_job.is_some() || self.import_applying {
            self.fail(tr!("error-import-running"));
            return;
        }
        let total = paths.len();
        let done = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (reply_tx, reply) = mpsc::channel();
        let worker_done = Arc::clone(&done);
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let dropped = match &source {
            ImportSource::Menu(_) | ImportSource::Each(_) => None,
            ImportSource::Drop { target_book } => Some(*target_book),
        };
        let spawned = thread::Builder::new()
            .name("stokesforge-app-import".to_owned())
            .spawn(move || {
                let mut reply = ImportReply {
                    items: Vec::new(),
                    for_window: Vec::new(),
                    models: Vec::new(),
                    origin: Vec::new(),
                };
                let stopped = || worker_stop.load(std::sync::atomic::Ordering::Relaxed);
                // An Origin project has no recipe: the chooser takes it.
                let (origin_paths, paths): (Vec<PathBuf>, Vec<PathBuf>) = paths
                    .into_iter()
                    .partition(|path| stokesforge_importer::is_origin_file(path));
                for path in origin_paths {
                    let read = stokesforge_importer::read_origin_file(&path).map(Arc::new);
                    reply.origin.push((path, read));
                    worker_done.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                match &source {
                    ImportSource::Menu(recipe) => {
                        for path in &paths {
                            if stopped() {
                                break;
                            }
                            reply.items.extend(import_items(path, recipe));
                            worker_done.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                    ImportSource::Each(each) => {
                        for (path, recipe) in each {
                            if stopped() {
                                break;
                            }
                            reply.items.extend(import_items(path, recipe));
                            worker_done.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                    ImportSource::Drop { .. } => {
                        // First every file is looked at: one recipe per file,
                        // from the template store or the detector.
                        let store = stokesforge_import::RecipeStore::load();
                        let mut chosen = Vec::new();
                        let mut needs_window = false;
                        for path in &paths {
                            if stopped() {
                                return;
                            }
                            let bytes = std::fs::read(path).ok();
                            let found = bytes.as_deref().and_then(|bytes| {
                                stokesforge_import::recipe_for_file(&store, path, bytes, None).ok()
                            });
                            match (found, bytes.as_deref()) {
                                (Some(found), Some(bytes))
                                    if reads_well(bytes, &found.recipe)
                                        && !import_check::drop_needs_a_look(
                                            path, bytes, &found, &store,
                                        ) =>
                                {
                                    chosen.push((path.clone(), found.recipe));
                                }
                                _ => needs_window = true,
                            }
                        }
                        if needs_window {
                            reply.for_window = paths.clone();
                        } else {
                            for (path, mut recipe) in chosen {
                                if stopped() {
                                    break;
                                }
                                // The drop gesture adds one sheet per file:
                                // the replace or merge options of the
                                // last import must not change its
                                // destination nor overwrite an existing sheet.
                                recipe.import_mode = stokesforge_import::ImportMode::NewSheet;
                                recipe.files_layout = stokesforge_import::FilesLayout::SheetPerFile;
                                if !reply.models.contains(&recipe.name) {
                                    reply.models.push(recipe.name.clone());
                                }
                                reply.items.extend(import_items(&path, &recipe));
                                worker_done.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            }
                        }
                    }
                }
                let _ = reply_tx.send(reply);
            });
        match spawned {
            Ok(_) => {
                self.import_job = Some(ImportJob {
                    destination,
                    folder,
                    dropped,
                    total,
                    done,
                    stop,
                    started: std::time::Instant::now(),
                    reply,
                    ready: None,
                    skipped: 0,
                });
                self.progress(tr!("status-import-progress", done = 0, total = total));
            }
            Err(err) => self.fail(tr!(
                "error-import-start",
                cause = errors::io::error_message(&err)
            )),
        }
    }

    /// Progress of the import in progress: `(files analyzed, total)`.
    pub fn import_progress(&self) -> Option<(usize, usize)> {
        let job = self.import_job.as_ref()?;
        Some((
            job.done.load(std::sync::atomic::Ordering::Relaxed),
            job.total,
        ))
    }

    /// The background import seen as work to show (#232): how long
    /// it has been running, files analyzed, total.
    pub fn import_work(&self) -> Option<(std::time::Duration, usize, usize)> {
        let job = self.import_job.as_ref()?;
        Some((
            job.started.elapsed(),
            job.done.load(std::sync::atomic::Ordering::Relaxed),
            job.total,
        ))
    }

    /// Stop of the background import (#232, S-P2): the thread stops after the file
    /// in progress, nothing is created or undoable, and the partial result is
    /// ignored.
    pub fn stop_import(&mut self) {
        if let Some(job) = self.import_job.take() {
            job.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            self.notice(tr!("status-import-stopped"));
        }
    }

    /// To be called every frame: updates the progress and, when
    /// the analysis is done, creates the sheets. Returns true if the import has just
    /// been applied. Never blocks.
    pub fn poll_import(&mut self) -> bool {
        if !self.poll_import_progress() {
            return false;
        }
        // The graph properties hold the root's history macro:
        // we keep the work and apply it when they close.
        if self.plot_settings.is_some() {
            return false;
        }
        // Applying the result is a gesture of its own (#453).
        self.gesture(Self::apply_ready_import)
    }

    /// The first half of [`AppState::poll_import`], which creates nothing
    /// (#475, the server thread calls it): collects the answer of the analysis
    /// thread if it came, else says the progress. Returns true if the analysis
    /// is done (its result waits to be applied by the paint pass).
    pub(crate) fn poll_import_progress(&mut self) -> bool {
        let Some(job) = &mut self.import_job else {
            return false;
        };
        if job.ready.is_none() {
            match job.reply.try_recv() {
                Ok(reply) => job.ready = Some(reply),
                Err(mpsc::TryRecvError::Empty) => {
                    let (done, total) = (
                        job.done.load(std::sync::atomic::Ordering::Relaxed),
                        job.total,
                    );
                    self.progress(tr!("status-import-progress", done = done, total = total));
                    return false;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.import_job = None;
                    self.fail(tr!("error-import-stopped"));
                    return false;
                }
            }
        }
        true
    }

    /// The second half of [`AppState::poll_import`]: the analysis is done,
    /// creates the sheets.
    fn apply_ready_import(&mut self) -> bool {
        let Some(mut job) = self.import_job.take() else {
            return false;
        };
        let Some(mut reply) = job.ready.take() else {
            return false;
        };
        let origin = std::mem::take(&mut reply.origin);
        let applied = Self::import_is_applied(&job, &reply, &origin);
        if applied {
            let (destination, dropped, skipped) = (job.destination, job.dropped, job.skipped);
            self.import_batch(
                destination,
                job.folder,
                dropped.is_some(),
                skipped,
                reply.items,
                &reply.models,
            );
        }
        self.import_leftovers(job.dropped, reply.for_window, origin);
        applied
    }

    /// Does this reply create anything? A job made of Origin projects only has
    /// nothing for the recipes: it must not open an empty "Import" entry nor
    /// say "0 of 0".
    fn import_is_applied(
        job: &ImportJob,
        reply: &ImportReply,
        origin: &[origin_import::OriginRead],
    ) -> bool {
        let origin_only =
            reply.items.is_empty() && reply.for_window.is_empty() && !origin.is_empty();
        !origin_only && (job.dropped.is_none() || !reply.items.is_empty())
    }

    /// The commands of a finished import and the messages that go with them.
    /// Runs on the state of the paint pass (no server thread) or on the scratch
    /// state of [`import_apply`] (#475).
    fn import_batch(
        &mut self,
        destination: ImportDestination,
        folder: ImportFolder,
        dropped: bool,
        skipped: usize,
        items: Vec<ImportItem>,
        models: &[String],
    ) {
        let count = items.len();
        self.apply_import(destination, &folder, items);
        if skipped > 0 {
            self.warn(tr!("status-import-skipped", count = skipped));
        }
        if dropped && !self.gesture_failed() {
            self.notice(tr!(
                "status-import-dropped",
                count = count,
                models = models.join(", ")
            ));
        }
    }

    /// What a finished import leaves for the windows: files that the import
    /// window takes over, Origin projects for the chooser. No command.
    fn import_leftovers(
        &mut self,
        dropped: Option<Option<NodeId>>,
        for_window: Vec<PathBuf>,
        origin: Vec<origin_import::OriginRead>,
    ) {
        let mut waiting = 0;
        if let Some(target_book) = dropped {
            if !for_window.is_empty() {
                if self.import_state.is_none() {
                    self.open_import(target_book);
                }
                self.add_import_paths(for_window);
                // The chooser waits behind the window the drop just opened.
                if self.import_state.is_some() {
                    waiting = origin.iter().filter(|read| read.1.is_ok()).count();
                }
            }
        }
        self.add_origin_reads(origin);
        if waiting > 0 {
            self.notice(tr!("status-import-origin-after-window", count = waiting));
        }
    }

    /// Files imported successfully since the last call, for the
    /// recent files (emptied: each file is recorded only once).
    pub fn take_imported_paths(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.recent_to_record)
    }

    /// A last import exists and can be resumed in the wizard.
    pub fn can_reopen_last_import(&self) -> bool {
        (self.last_import.is_some() || self.last_origin_import.is_some())
            && self.import_job.is_none()
            && !self.import_applying
    }

    /// [`Action::ReopenLastImport`]: undoes the last import if it is still
    /// at the top of the history (otherwise the correction would be added instead of
    /// replacing it), then reopens the wizard on its files and its recipe.
    fn reopen_last_import(&mut self) {
        // The most recent import wins: an Origin one reopens the chooser.
        if self.last_origin_import.is_some() {
            self.reopen_origin_import();
            return;
        }
        let Some(last) = self.last_import.clone() else {
            self.fail(tr!("error-import-nothing-to-reopen"));
            return;
        };
        let undone = self.snapshot.history.undo_label
            == Some(HistoryLabel::Macro(MacroKind::Import))
            && !self.snapshot.history.in_macro;
        if undone {
            self.undo();
        }
        let book = match last.destination {
            ImportDestination::ActiveBook(book) => Some(book),
            _ => None,
        };
        let last_folder = self.reopened_folder(&last.folder);
        self.open_import(book);
        // Every file comes back and is read again (detector, templates), then
        // gets back the recipe it was imported with.
        self.add_import_paths(last.each.iter().map(|(path, _)| path.clone()).collect());
        if let Some(import) = &mut self.import_state {
            for (index, (path, recipe)) in last.each.iter().enumerate() {
                // Reopened in the import window: current reading of the
                // sub-header roles.
                let mut recipe = recipe.clone();
                recipe.adopt_joined_lines();
                if let Some(Ok(found)) = import.auto.sniffs.get(path) {
                    import
                        .auto
                        .kind_recipes
                        .insert(found.kind.clone(), recipe.clone());
                }
                if let Some(choice) = import.auto.choices.get_mut(path) {
                    choice.recipe = recipe.clone();
                }
                if index == 0 {
                    import.seen_recipe = recipe.clone();
                    import.recipe = recipe;
                }
            }
            if let ImportDestination::NewBookPerFile | ImportDestination::NewBookForAll =
                last.destination
            {
                import.destination = last.destination;
            }
            import.folder = last_folder;
        }
        self.notice(if undone {
            tr!("status-import-reopened-undone")
        } else {
            tr!("status-import-reopened-kept")
        });
    }

    /// Column shown in the column-results window, if it is open (#564).
    pub fn column_results_view(&self) -> Option<NodeId> {
        self.results_view
    }

    /// Column whose metadata window is open, if there is one.
    pub fn column_metadata_view(&self) -> Option<NodeId> {
        self.metadata_view
    }

    /// Summary of the "Metadata" cell of the header ("23 keys"), empty if
    /// the column carries none. Section titles do not count.
    pub fn file_metadata_summary(&self, column: NodeId) -> String {
        let count = self
            .column_meta(column)
            .file_metadata
            .iter()
            .filter(|line| !line.is_section())
            .count();
        if count == 0 {
            return String::new();
        }
        crate::tr!("workbook-metadata-summary", count = count)
    }

    /// `.stf` projects dropped since the last call, each to open in
    /// a new StokesForge window (emptied: a project opens only once).
    pub fn take_projects_to_open(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.projects_to_open)
    }

    /// Closes the import window without importing anything.
    pub fn cancel_import(&mut self) {
        self.import_state = None;
    }

    /// Replaces the chosen files ("Choose Files to Import", native picker
    /// opened by the window layer — `rfd` is a UI dependency,
    /// it has no place here). No effect if the window is not
    /// open.
    pub fn set_import_paths(&mut self, paths: Vec<std::path::PathBuf>) {
        let (paths, routed) = self.take_origin_paths_out_of_wizard(paths);
        if let Some(state) = &mut self.import_state {
            state.paths = paths;
            state.preview_index = 0;
            state.bytes.borrow_mut().clear();
            state.auto = ImportAuto::default();
            state.checks = ImportChecks::default();
        }
        self.close_wizard_if_emptied(routed);
        self.auto_sync_shown();
    }

    /// Adds `paths` to the files of the import window (drop while it is
    /// open, "Add Files…"), without duplicates. The detector reads each new
    /// file once, and a saved template whose conditions it meets is applied
    /// to it.
    pub fn add_import_paths(&mut self, paths: Vec<std::path::PathBuf>) {
        let (paths, routed) = self.take_origin_paths_out_of_wizard(paths);
        if let Some(state) = &mut self.import_state {
            for path in paths {
                if !state.paths.contains(&path) {
                    state.paths.push(path);
                }
            }
        }
        self.auto_sync_shown();
        self.close_wizard_if_emptied(routed);
    }

    /// Writes the current template to `path` (JSON) to share it.
    pub fn export_import_recipe(&mut self, path: &std::path::Path) {
        let Some(state) = &self.import_state else {
            return;
        };
        let json = state.recipe.to_json();
        match std::fs::write(path, json) {
            Ok(()) => self.notice(tr!(
                "status-template-exported",
                path = path.display().to_string()
            )),
            Err(err) => self.fail(tr!(
                "error-template-export",
                cause = errors::io::error_message(&err)
            )),
        }
    }

    /// Reads an exported template from `path`, adds it to the list (replacing
    /// the one of the same name) and saves it, then makes it the current recipe.
    pub fn import_import_recipe(&mut self, path: &std::path::Path) {
        let recipe = match std::fs::read_to_string(path) {
            Ok(text) => stokesforge_import::ImportRecipe::from_json(&text).map_err(|detail| {
                tr!(
                    "error-template-import-invalid",
                    path = path.display().to_string(),
                    detail = detail
                )
            }),
            Err(err) => Err(tr!(
                "error-template-import-read",
                path = path.display().to_string(),
                cause = errors::io::error_message(&err)
            )),
        };
        let mut recipe = match recipe {
            Ok(recipe) => recipe,
            Err(message) => {
                self.fail(message);
                return;
            }
        };
        recipe.unify_header();
        // A template file is not read by the store loader: adopt here.
        recipe.adopt_joined_lines();
        let Some(state) = &mut self.import_state else {
            return;
        };
        let name = recipe.name.clone();
        state.store.upsert(recipe.clone());
        // The criteria an older template carried are kept as conditions, not automatic.
        state.store.adopt_old_criteria(&name);
        let saved = state.store.save();
        state.recipe = recipe;
        match saved {
            Ok(()) => self.notice(tr!("status-template-imported", name = name)),
            Err(err) => self.fail(tr!(
                "error-template-import-not-saved",
                cause = errors::io::error_message(&err)
            )),
        }
    }

    /// Removes file `index` from the wizard's list.
    pub fn remove_import_path(&mut self, index: usize) {
        if let Some(state) = &mut self.import_state {
            if index < state.paths.len() {
                let path = state.paths.remove(index);
                state.bytes.borrow_mut().remove(&path);
                state.preview_index = state.preview_index.min(state.paths.len().saturating_sub(1));
                state.auto.sniffs.remove(&path);
                state.auto.choices.remove(&path);
                state.checks.forget_file(&path);
                if state.auto.current.as_ref() == Some(&path) {
                    state.auto.current = None;
                }
            }
        }
        self.auto_sync_shown();
    }

    /// Chooses the file shown in the preview.
    pub fn set_import_preview_index(&mut self, index: usize) {
        if let Some(state) = &mut self.import_state {
            if index < state.paths.len() {
                state.preview_index = index;
            }
        }
        self.auto_sync_shown();
    }

    /// Bytes of file `path`, read only once then kept: the preview
    /// is recomputed every frame, the disk must not be.
    fn import_bytes(&self, path: &std::path::Path) -> Result<Arc<Vec<u8>>, ImportReadError> {
        let state = self
            .import_state
            .as_ref()
            .ok_or(ImportReadError::NoImport)?;
        let mut cache = state.bytes.borrow_mut();
        cache
            .entry(path.to_path_buf())
            .or_insert_with(|| {
                std::fs::read(path)
                    .map(Arc::new)
                    .map_err(|error| ImportReadError::Read {
                        path: path.to_path_buf(),
                        error: Arc::new(error),
                    })
            })
            .clone()
    }

    /// File shown in the preview.
    fn import_preview_path(&self) -> Option<PathBuf> {
        let state = self.import_state.as_ref()?;
        state
            .paths
            .get(state.preview_index)
            .or_else(|| state.paths.first())
            .cloned()
    }

    /// Encoding detected for the file shown in the preview.
    pub fn import_encoding(&self) -> Option<&'static str> {
        let path = self.import_preview_path()?;
        // Cached: the detection reads the whole file.
        if let Some(found) = self
            .import_state
            .as_ref()
            .and_then(|state| state.cache.borrow().encoding.get(&path).copied())
        {
            return found;
        }
        let bytes = self.import_bytes(&path).ok()?;
        let found = stokesforge_import::detect_encoding(&bytes);
        if let Some(state) = self.import_state.as_ref() {
            state.cache.borrow_mut().encoding.insert(path, found);
        }
        found
    }

    /// Preview of the **first** chosen file, reparsed with the current
    /// settings. Recomputed at each call rather than cached (preview files are
    /// small, see the head doc of [`ImportState`]). `None` if the window is
    /// not open or no file has been chosen yet; `Some(Err(_))` if reading or
    /// parsing the file failed (an unreadable file is treated as a parse
    /// error so as not to multiply the failure types exposed to the window).
    pub fn import_preview(
        &self,
    ) -> Option<Result<stokesforge_import::ParsedTable, ImportReadError>> {
        let state = self.import_state.as_ref()?;
        let path = self.import_preview_path()?;
        let result = self.import_bytes(&path).and_then(|bytes| {
            stokesforge_import::parse(&bytes, state.preview_recipe())
                .map_err(ImportReadError::Parse)
        });
        Some(result)
    }

    /// Re-evaluates `header_layout` (number of main header and subheader
    /// lines) from the content of the **first** chosen file. Equivalent of
    /// OriginLab's automatic re-evaluation button
    /// ([`stokesforge_import::preview::detect_header_layout`]): an explicit
    /// action, not a recomputation at every frame, so as never to overwrite a
    /// value the user has just typed by hand. No effect if the window is not
    /// open or no file has been chosen yet.
    pub fn auto_detect_import_header(&mut self) {
        let Some(import) = &self.import_state else {
            return;
        };
        let Some(path) = self.import_preview_path() else {
            self.fail(tr!("error-import-choose-file-first"));
            return;
        };
        let (separator, decimal) = (import.recipe.separator.clone(), import.recipe.decimal);
        match self.import_bytes(&path).map(|bytes| bytes.as_ref().clone()) {
            Ok(bytes) => {
                let layout = stokesforge_import::detect_header_layout(&bytes, separator, decimal);
                if let Some(import) = &mut self.import_state {
                    import.recipe.header_layout = layout;
                }
            }
            Err(err) => self.fail(errors::import::read_message(&err)),
        }
    }

    // -- internal detail ---------------------------------------------------

    /// Purges the sheet selections and the input buffers that have become
    /// stale: a workbook, sheet or column that no longer exists in the new
    /// tree (reload, deletion, including by another actor client).
    ///
    /// Unlike the old single global selection, `selected_sheets` does not
    /// need to be **reassigned** here: [`AppState::selected_sheet_in`] falls
    /// back by itself to the first sheet of a workbook whose entry has gone
    /// (or never existed). This method therefore only discards what no longer
    /// points to anything valid, so as not to let the map grow with dead
    /// entries over the reloads.
    fn revalidate_selection(&mut self) {
        let tree = &self.snapshot.tree;
        self.selected_sheets.retain(|&book, &mut sheet| {
            tree.node(book)
                .is_some_and(|node| matches!(node.kind(), NodeKind::Workbook { .. }))
                && tree
                    .node(sheet)
                    .is_some_and(|node| node.kind().is_worksheet() && node.parent() == Some(book))
        });
        // The input buffer points to a column of the previous tree: if it has
        // no column node any more, it makes no sense here (typically a reload:
        // the identifiers have nothing to do with the earlier ones). If it
        // still points to a valid column, it is left alone: that is the case
        // of a `refresh` triggered by an action that does not touch the column
        // being typed in.
        if let Some(edit) = &self.editing {
            if tree.node(edit.column).and_then(Node::as_column).is_none() {
                self.editing = None;
            }
        }
        if let Some(edit) = &self.note_editing {
            if !matches!(
                tree.node(edit.note).map(Node::kind),
                Some(NodeKind::Note { .. })
            ) {
                self.note_editing = None;
            }
        }
        if let Some(edit) = &self.settings_editing {
            if !matches!(
                tree.node(edit.settings).map(Node::kind),
                Some(NodeKind::ScriptSettings { .. })
            ) {
                self.settings_editing = None;
            }
        }
        self.settings_cache.retain(|id, _| {
            matches!(
                tree.node(*id).map(Node::kind),
                Some(NodeKind::ScriptSettings { .. })
            )
        });
        // A selection whose columns no longer exist (sheet or columns
        // deleted) makes no sense any more; see `Selection::columns`, which
        // returns an empty list in that case. A selected header field, on the
        // other hand, *never* has a column via `columns()` (see its doc): its
        // column is checked directly.
        self.selection.retain(
            |&sheet, selection| match selection.selected_header_field() {
                Some((column, _)) => tree.node(column).and_then(Node::as_column).is_some(),
                None => !selection.columns(tree, sheet).is_empty(),
            },
        );
        if let Some(edit) = &self.header_editing {
            if tree.node(edit.column).and_then(Node::as_column).is_none() {
                self.header_editing = None;
            }
        }
        // A cursor below the entry row (undo of a write made in the entry row)
        // comes back to the entry row of its sheet.
        for (&sheet, selection) in &mut self.selection {
            if let Some((column, row)) = selection.single_cell() {
                let entry_row = row_count_in(tree, sheet);
                if row > entry_row {
                    *selection = Selection::cell(column, entry_row);
                }
            }
        }
    }

    /// Records an informational message. `pub(crate)` so that the window
    /// layer can report what only it knows: an unreadable system clipboard
    /// at the time of a "Paste" taken from a context menu (see
    /// `app::grid::system_clipboard_text`). This failure arises on the
    /// platform side, never in the model.
    pub fn notice(&mut self, text: String) {
        self.dialog_error = None;
        self.record(text, StatusLevel::Info);
    }

    /// Records a warning (S-M4): visible until the next message.
    pub fn warn(&mut self, text: String) {
        self.dialog_error = None;
        self.record(text, StatusLevel::Warning);
    }

    /// Records a failure message: in the footer of the open modal dialog
    /// (S-M7, #228), in the status bar otherwise.
    fn fail(&mut self, text: String) {
        if self.modal_dialog_open() {
            self.dialog_error = Some(text);
            return;
        }
        self.record(text, StatusLevel::Error);
    }

    /// The gesture a message said right now belongs to (#453): the one in
    /// progress inside `dispatch`, none inside a background pass, otherwise
    /// the message is its own gesture.
    fn message_gesture(&mut self) -> Option<u64> {
        if self.gesture_depth > 0 {
            Some(self.gesture_id)
        } else if self.background_depth > 0 {
            None
        } else {
            self.gesture_id += 1;
            Some(self.gesture_id)
        }
    }

    /// Does `message` take the status line from the one on it (#453, S-R18)?
    ///
    /// - Within one gesture, the most serious stays; on a tie, the last.
    /// - A plain message with no gesture never replaces an orange or a red.
    /// - Otherwise the newer gesture replaces the line at once.
    fn takes_the_line(&self, message: &StatusMessage) -> bool {
        let Some(line) = &self.status else {
            return true;
        };
        if message.gesture.is_some() && message.gesture == line.gesture {
            return message.level >= line.level;
        }
        !(message.gesture.is_none()
            && message.level == StatusLevel::Info
            && line.level != StatusLevel::Info)
    }

    /// Says a message: it enters the history (S-M6, last 50) and takes the
    /// status line if [`Self::takes_the_line`] allows it.
    fn record(&mut self, text: String, level: StatusLevel) {
        let gesture = self.message_gesture();
        if level == StatusLevel::Error {
            if let Some(gesture) = gesture {
                self.last_error_gesture = Some(gesture);
            }
        }
        let message = StatusMessage {
            text,
            level,
            at: std::time::Instant::now(),
            wall: std::time::SystemTime::now(),
            gesture,
            seq: self.recorded_count,
            count: 1,
        };
        // One gesture = its final plain line plus its orange and red (#453).
        if let (StatusLevel::Info, Some(gesture)) = (level, gesture) {
            self.status_log
                .retain(|old| !(old.level == StatusLevel::Info && old.gesture == Some(gesture)));
        }
        // The same sentence at the same level, directly after, is one entry
        // with a count (#453): it keeps the time and the rank of the last
        // occurrence, and costs no place in the 50 kept.
        if let Some(last) = self
            .status_log
            .back_mut()
            .filter(|last| last.text == message.text && last.level == message.level)
        {
            let count = last.count.saturating_add(1);
            *last = StatusMessage {
                count,
                ..message.clone()
            };
        } else {
            if self.status_log.len() == STATUS_HISTORY_LEN {
                self.status_log.pop_front();
            }
            self.status_log.push_back(message.clone());
        }
        self.recorded_count += 1;
        if self.takes_the_line(&message) {
            self.status = Some(message);
        }
    }

    /// Says the progress of a long task (an import): a plain message with no
    /// gesture that is **never** stored in the history (#453), so a long task
    /// neither wipes the list nor replaces an orange or a red.
    fn progress(&mut self, text: String) {
        let message = StatusMessage {
            text,
            level: StatusLevel::Info,
            at: std::time::Instant::now(),
            wall: std::time::SystemTime::now(),
            gesture: None,
            seq: self.recorded_count,
            count: 1,
        };
        if self.takes_the_line(&message) {
            self.status = Some(message);
        }
    }

    /// How many messages were ever recorded (never decreases).
    #[must_use]
    pub fn recorded_count(&self) -> u64 {
        self.recorded_count
    }

    /// The messages recorded since the counter read `count` (see
    /// [`AppState::recorded_count`]), oldest first. The history is capped, so
    /// a burst longer than the cap only returns what it still holds.
    pub fn messages_since(&self, count: u64) -> impl DoubleEndedIterator<Item = &StatusMessage> {
        self.status_log.iter().filter(move |m| m.seq >= count)
    }

    /// Records the refusal of a gesture made outside the main window because
    /// `dialog` is open there (#471) and returns its sentence. It goes to the
    /// status bar and the history as an orange, **never** through `warn`
    /// (which would wipe the error in the footer of the dialog) nor `fail`
    /// (which would put it in that footer). The same sentence refused again
    /// is said again: the band of the window must show again (#453), so the
    /// counter and the status line move at each refusal. Only the history
    /// merges the repetition into one entry with a count.
    pub fn refuse_outside_main(&mut self, dialog: open_dialog::OpenDialog) -> String {
        let text = open_dialog::refusal_text(dialog);
        self.record(text.clone(), StatusLevel::Warning);
        text
    }

    /// Clears the plain message older than [`INFO_LIFETIME`] and the orange
    /// older than [`WARNING_LIFETIME`] (S-M5), and returns the delay left
    /// before the next deadline, to schedule **that one** repaint: no periodic
    /// wake-up at rest (#104). A red stays. The history keeps what faded.
    pub fn expire_status(&mut self, now: std::time::Instant) -> Option<std::time::Duration> {
        let message = self.status.as_ref()?;
        let lifetime = match message.level {
            StatusLevel::Info => INFO_LIFETIME,
            StatusLevel::Warning => WARNING_LIFETIME,
            StatusLevel::Error => return None,
        };
        let age = now.saturating_duration_since(message.at);
        if age >= lifetime {
            self.status = None;
            None
        } else {
            Some(lifetime - age)
        }
    }

    /// The latest messages, from oldest to newest (S-M6).
    pub fn status_history(&self) -> impl Iterator<Item = &StatusMessage> {
        self.status_log.iter()
    }

    /// Is the message history open?
    pub fn status_history_open(&self) -> bool {
        self.status_history_open
    }

    /// Is the Preferences window open?
    pub fn preferences_open(&self) -> bool {
        self.preferences_open
    }

    /// Is the keyboard shortcuts window open?
    pub fn keyboard_shortcuts_open(&self) -> bool {
        self.keyboard_shortcuts_open
    }

    /// Is the Formula Functions window open (#402)?
    pub fn formula_functions_open(&self) -> bool {
        self.formula_functions_open
    }

    /// The family the Formula Functions window shows (index into
    /// `formula_help::groups()`).
    pub fn formula_functions_family(&self) -> usize {
        self.formula_functions_family
    }

    /// Is the About window open?
    pub fn about_open(&self) -> bool {
        self.about_open
    }

    /// Window title: project name, "•" while it is not saved (S-R15):
    /// "essai.stf • — StokesForge".
    pub fn window_title(&self) -> String {
        if let Some(title) = self.object_window_title() {
            return title;
        }
        let name = if self.path.is_empty() {
            tr!("window-title-untitled")
        } else {
            std::path::Path::new(&self.path)
                .file_name()
                .map_or_else(|| self.path.clone(), |n| n.to_string_lossy().into_owned())
        };
        if self.has_unsaved_work(false) {
            tr!("window-title-project-unsaved", name = name)
        } else {
            tr!("window-title-project", name = name)
        }
    }

    /// Did THIS gesture fail? An error in the dialog footer, a blocking
    /// dialog, or a red message said by the gesture in progress (#453). It
    /// does not read the status line: another message of the same gesture, or
    /// the line of an earlier gesture, changes nothing to the answer. Outside
    /// any `dispatch`, each message is its own gesture, so the answer is that
    /// of the last message said.
    pub(crate) fn gesture_failed(&self) -> bool {
        // The low R² (#288) and no x' (#493) warnings are not failures: the
        // gesture that opened them succeeded.
        self.dialog_error.is_some()
            || self.alert.as_ref().is_some_and(|alert| {
                !matches!(alert.kind, AlertKind::LowRSquared | AlertKind::NoXPrime)
            })
            || self.last_error_gesture == Some(self.gesture_id)
    }

    /// Sends a command to the actor and reports the result.
    fn execute(&mut self, command: Command) {
        let command = self.with_fixed_frames(command);
        let grows_past_reserve = self.fixed_figure_grows(&command);
        // The label is computed on the tree from **before**: afterwards, a
        // deleted column has no name.
        let label = command.label(&self.snapshot.tree);
        // Interruptible (#239): the command is applied without waiting for the
        // formula recalculation, which Stop can halt.
        match self.handle.execute_interruptible(command) {
            Ok(revision) => {
                self.applied_revision = self.applied_revision.max(revision);
                self.notice(history_text(&label));
                if grows_past_reserve {
                    self.warn(tr!("status-figure-grew"));
                    self.figure_grew_in_window |= self.plot_macro_open;
                }
                self.settle_recalc();
            }
            Err(err) => self.fail(errors::session::error_message(&err)),
        }
    }

    /// True if `command` replaces the spec of a graph with a "Fixed" figure
    /// size whose image now grows beyond the reserve (#405, F1/F2): an axis
    /// beyond the one per side, a title, a Left or Top too small. The status
    /// bar says so at the moment of the change. Measured only for a Fixed
    /// figure (measuring a title builds the Typst engine).
    fn fixed_figure_grows(&self, command: &Command) -> bool {
        let (Command::SetPlotSpec { graph, spec } | Command::EditPlotSpec { graph, spec, .. }) =
            command
        else {
            return false;
        };
        if !spec.fixed_figure || crate::frame_sizes::is_legacy(spec) {
            return false;
        }
        let Some(after) = crate::frame_sizes::figure_layout_in(&self.snapshot.tree, spec) else {
            return false;
        };
        if !after.fixed_overflow {
            return false;
        }
        let Some(before) = self
            .plot_spec(*graph)
            .and_then(|before| crate::frame_sizes::figure_layout_in(&self.snapshot.tree, &before))
        else {
            return true;
        };
        after.size.0 >= before.size.0 && after.size.1 >= before.size.1 && after.size != before.size
    }

    /// The one door of the graph frames (#394, G7): a command that replaces
    /// the spec of a graph from an old file (nothing stored) carries the frames
    /// the graph is drawn with *now*, so that the edit — a title, an axis, a
    /// layer — changes the figure around the plot areas and never the plot
    /// areas. A graph created legacy fixes itself, so a new graph is exactly
    /// 480 x 360 pt and explicit. Nothing is written at load and nothing is
    /// added to the history: the frames ride in the very command of the edit.
    fn with_fixed_frames(&self, command: Command) -> Command {
        match command {
            Command::SetPlotSpec { graph, mut spec } => {
                if let Some(current) = self.plot_spec(graph) {
                    crate::frame_sizes::fix_from(&self.snapshot.tree, &current, &mut spec);
                }
                self.freeze_auto_ranges(&mut spec);
                Command::SetPlotSpec { graph, spec }
            }
            Command::EditPlotSpec {
                graph,
                mut spec,
                kind,
            } => {
                if let Some(current) = self.plot_spec(graph) {
                    crate::frame_sizes::fix_from(&self.snapshot.tree, &current, &mut spec);
                }
                self.freeze_auto_ranges(&mut spec);
                Command::EditPlotSpec { graph, spec, kind }
            }
            Command::AddGraph {
                parent,
                name,
                mut spec,
            } => {
                crate::frame_sizes::fix_new(&self.snapshot.tree, &mut spec);
                self.freeze_auto_ranges(&mut spec);
                Command::AddGraph { parent, name, spec }
            }
            Command::AddGraphThemed {
                parent,
                name,
                mut spec,
                theme,
            } => {
                crate::frame_sizes::fix_new(&self.snapshot.tree, &mut spec);
                self.freeze_auto_ranges(&mut spec);
                Command::AddGraphThemed {
                    parent,
                    name,
                    spec,
                    theme,
                }
            }
            other => other,
        }
    }

    /// The one door of the automatic axis ranges (#529): a spec written by a
    /// command carries, for every axis still on Auto that has data, the range
    /// drawn now with the user's margins, so that a graph never moves
    /// afterwards. The ranges ride in the very command of the gesture: no
    /// history step of their own. The snapshot is read as it is (invariant
    /// 11, #239): while a recalculation runs it may hold the old values of a
    /// formula column, so nothing is frozen then and the axes stay Auto, to
    /// freeze at the next command.
    fn freeze_auto_ranges(&self, spec: &mut PlotSpec) {
        // The base depends on no data: written even during a recalculation (#634).
        crate::frame_sizes::freeze_base(spec);
        if self.recalc_since.is_some() && self.handle.recalc_running().is_some() {
            return;
        }
        crate::frame_sizes::freeze_ranges(&self.snapshot.tree, spec, self.auto_margins());
    }

    /// Waits [`RECALC_WAIT`] for the end of the recalculation that the command
    /// has just started: a short recalculation stays invisible and the
    /// snapshot is fresh on return, as before #239. Beyond that, hand back
    /// control (the interface repaints with its indicator) and
    /// [`AppState::poll_recalc`] will resume.
    fn settle_recalc(&mut self) {
        if self.handle.wait_recalc(RECALC_WAIT) {
            self.finish_recalc();
        } else {
            self.recalc_since = Some(std::time::Instant::now() - RECALC_WAIT);
        }
    }

    /// The recalculation is done: reads how, refreshes, and says whether Stop
    /// undid the command.
    fn finish_recalc(&mut self) {
        self.recalc_since = None;
        let end = self.handle.take_recalc_end();
        self.refresh();
        self.column_use_caught_up(end == Some(RecalcEnd::Stopped));
        if end == Some(RecalcEnd::Stopped) {
            self.notice(tr!("status-recalc-stopped"));
        }
        // An update that Save asked for while the snapshot was behind (#577).
        self.release_deferred_send();
    }

    /// For the tests of the "edit this object" mode: as if a long recalculation
    /// had started (`true`: the snapshot stays one revision behind the commands
    /// applied) or ended (`false`: the snapshot is the truth).
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn pretend_recalculation(&mut self, running: bool) {
        if running {
            self.recalc_since = Some(std::time::Instant::now());
            self.applied_revision = self.snapshot.revision + 1;
        } else {
            self.recalc_since = None;
            self.applied_revision = 0;
        }
    }

    /// To call at every frame: resumes when a recalculation that the
    /// interface did not wait for has just finished. Never blocks.
    pub fn poll_recalc(&mut self) {
        self.background(|state| {
            state.check_session();
            if state.recalc_since.is_none() && state.handle.recalc_running().is_some() {
                // A recalculation another client of the session started (an
                // extension's write, #616): adopt it, so that the indicator
                // shows, Stop reaches it and the snapshot is refreshed at its
                // end, as for the interface's own.
                state.recalc_since = Some(std::time::Instant::now());
            }
            if state.recalc_since.is_some() && state.handle.recalc_running().is_none() {
                state.finish_recalc();
            } else if state.recalc_since.is_none() && state.handle.recalc_running().is_none() {
                // A foreign recalculation that began and ended between two
                // polls: its end is still there to collect, and the snapshot
                // is behind.
                if let Some(end) = state.handle.take_recalc_end() {
                    state.refresh();
                    if end == RecalcEnd::Stopped {
                        state.notice(tr!("status-recalc-stopped"));
                    }
                }
            }
        });
    }

    /// Has the session actor disappeared (panic, #310)? In that case, **once
    /// only**: the "running" recalculation is abandoned, a backup copy of the
    /// last snapshot is written (if a folder is known) and a blocking dialog
    /// announces it. Nothing goes through the actor afterwards: closing is the
    /// only way out.
    fn check_session(&mut self) {
        if self.session_lost || self.handle.actor_alive() {
            return;
        }
        self.session_lost = true;
        self.recalc_since = None;
        self.unsaved_pending = None;
        self.after_save = None;
        let detail = match self.recovery_dir.clone() {
            None => String::new(),
            Some(dir) => match crate::recovery::write_copy(&dir, &self.path, &self.snapshot) {
                Ok(path) => tr!(
                    "alert-session-lost-recovered",
                    path = path.display().to_string()
                ),
                Err(err) => tr!(
                    "alert-session-lost-no-recovery",
                    detail = match &err {
                        crate::recovery::RecoveryError::CreateDir(io) => {
                            errors::io::error_message(io)
                        }
                        crate::recovery::RecoveryError::Save(save) => {
                            errors::file::error_message(save)
                        }
                    }
                ),
            },
        };
        self.alert = Some(Alert {
            kind: AlertKind::SessionLost,
            message: detail,
        });
    }

    /// Sets the backup copies folder (`None`: none). By default the
    /// application data folder; a test or an integrator replaces it so as to
    /// write nothing outside its temporary folder.
    pub fn set_recovery_dir(&mut self, dir: Option<PathBuf>) {
        self.recovery_dir = dir;
    }

    /// Quit without asking to save (forced demo or `STOKESFORGE_SAVE_PROMPT=0`,
    /// see [`crate::startup::quit_without_prompt`]): the binary turns it on,
    /// nothing else. The backup
    /// copy goes away as for a Discard.
    pub fn set_quit_without_prompt(&mut self, on: bool) {
        self.quit_without_prompt = on;
    }

    /// Is the session actor dead (#310)? The window then has only to close.
    pub fn session_lost(&self) -> bool {
        self.session_lost
    }

    /// The running recalculation seen as work to show (#239): how long it has
    /// lasted.
    pub fn recalc_work(&self) -> Option<std::time::Duration> {
        let since = self.recalc_since?;
        self.handle.recalc_running()?;
        Some(since.elapsed())
    }

    /// Stop of the recalculation (#239, S-P2): it halts between two columns,
    /// the command that triggered it is undone, what had changed is
    /// recalculated. The message comes at the end ([`AppState::finish_recalc`]).
    pub fn stop_recalc(&mut self) {
        if let Some(id) = self.handle.recalc_running() {
            self.handle.stop_recalc(id);
        }
    }

    pub(super) fn undo(&mut self) {
        // The label disappears from the stack as soon as the undo is done: it
        // must be read before.
        let label = self.snapshot.history.undo_label.clone();
        match self.handle.undo() {
            Ok(Some(_)) => {
                self.notice(match &label {
                    Some(label) => tr!("history-undone", label = history_text(label)),
                    None => tr!("history-undone-last"),
                });
                self.refresh();
            }
            // Plain, although nothing was done (S-R18, #453): the refusal is
            // harmless and the button is already greyed. So a detached window
            // shows no band for it.
            Ok(None) => self.notice(tr!("status-nothing-to-undo")),
            Err(err) => self.fail(errors::session::error_message(&err)),
        }
    }

    fn redo(&mut self) {
        let label = self.snapshot.history.redo_label.clone();
        match self.handle.redo() {
            Ok(Some(_)) => {
                self.notice(match &label {
                    Some(label) => tr!("history-redone", label = history_text(label)),
                    None => tr!("history-redone-last"),
                });
                self.refresh();
            }
            // Plain like "Nothing to undo" (S-R18, #453).
            Ok(None) => self.notice(tr!("status-nothing-to-redo")),
            Err(err) => self.fail(errors::session::error_message(&err)),
        }
    }

    /// Commits the entries still open (cell, header, note) through their
    /// usual commands, so that a save or a gesture that may replace the
    /// project takes what is being typed (#465, #466). An entry the grid
    /// would refuse stays open and is left out. Never relies on the grid
    /// losing focus: a blocking dialog clears that action. Returns whether an
    /// entry was committed. Public so the shell can call it when a click in
    /// another window ends the entry (#475, L2).
    pub fn commit_open_entries(&mut self) -> bool {
        self.gesture(Self::commit_open_entries_in_gesture)
    }

    fn commit_open_entries_in_gesture(&mut self) -> bool {
        // While the Properties macro is open a commit would join it and Cancel
        // would roll it back: the entries stay open (#533).
        if self.plot_macro_open {
            return false;
        }
        let mut committed = false;
        if self.editing.is_some() && self.cell_edit_refusal().is_none() {
            self.commit_edit();
            committed = true;
        }
        if self.header_editing.is_some() && self.header_edit_issue().is_none() {
            self.commit_header_edit();
            committed = true;
        }
        if self.note_editing.is_some() {
            self.commit_note_edit();
            committed = true;
        }
        if self.settings_editing.is_some() {
            self.commit_settings_edit();
            committed = true;
        }
        committed
    }

    /// Saves; then carries on with the gesture that was waiting for the save
    /// (Save answer, S-F4). A failure is a serious failure (S-M8): blocking
    /// dialog, and the pending gesture is abandoned.
    fn save(&mut self) -> bool {
        // A script writes into the model from its thread: saving now would
        // freeze an intermediate state (#315). The button is disabled; this
        // refusal is the guard of the state.
        if self.script_running() {
            self.after_save = None;
            self.fail(tr!("error-save-script-running"));
            return false;
        }
        self.commit_open_entries();
        // The editor of an object of a document: Save updates the document (#577).
        if self.object_linked() {
            return self.object_save();
        }
        // Overwriting the source file of a read that discarded data would
        // delete it from disk: ask first (#309, F3). Waiting is not a
        // failure; `after_save` stays pending the answer.
        if self
            .discarded_source
            .as_ref()
            .is_some_and(|source| source.path == Path::new(&self.path))
        {
            self.pending_discarded_save = Some(PendingDiscardedSave { restore_path: None });
            return false;
        }
        self.write_save()
    }

    /// The write of [`AppState::save`], with no further question.
    fn write_save(&mut self) -> bool {
        let path = PathBuf::from(&self.path);
        match self.handle.save(&path) {
            Ok(()) => {
                self.refresh();
                self.saved_revision =
                    Some((self.snapshot.revision, self.snapshot.geometry_revision));
                // Saved: the backup copy no longer has a reason to exist.
                self.autosave_remove_slot();
                self.autosave_mark_clean();
                if self
                    .discarded_source
                    .as_ref()
                    .is_some_and(|source| source.path == path)
                {
                    self.discarded_source = None;
                }
                // A2 (#316): a file bigger than the opening cap can be saved,
                // but will not reopen as is: say so, and how to raise the
                // limit.
                let limit = self.object_manager_preferences.max_file_bytes();
                let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                if size > limit {
                    let size_mb = i64::try_from(size.div_ceil(1 << 20)).unwrap_or(i64::MAX);
                    let limit_mb = i64::from(self.object_manager_preferences.max_file_mb());
                    let text = crate::tr!(
                        "status-saved-over-limit",
                        path = self.path.as_str(),
                        size = size_mb,
                        limit = limit_mb
                    );
                    self.warn(text);
                } else {
                    let text = crate::tr!("status-saved", path = self.path.as_str());
                    self.notice(text);
                }
                if let Some(gesture) = self.after_save.take() {
                    self.perform_unsaved(gesture);
                }
                true
            }
            Err(err) => {
                self.after_save = None;
                self.alert = Some(Alert {
                    kind: AlertKind::SaveFailed,
                    message: errors::session::error_message(&err),
                });
                false
            }
        }
    }

    /// Saves as `path`. The path is replaced only if the save succeeds (model
    /// of [`AppState::open_project`]); it is restored **after** `save`, whose
    /// pending gesture may change the project.
    fn save_as(&mut self, path: String) {
        if self.object_linked() {
            self.object_save_copy(&path);
            return;
        }
        let previous = std::mem::replace(&mut self.path, path);
        if !self.save() {
            if let Some(pending) = self.pending_discarded_save.as_mut() {
                // To the source: the path is restored only if the answer is
                // Cancel or if the write fails.
                pending.restore_path = Some(previous);
            } else {
                self.path = previous;
            }
        }
    }

    /// Voir [`Action::ConfirmDiscardedSave`].
    fn confirm_discarded_save(&mut self, accept: bool) {
        let Some(pending) = self.pending_discarded_save.take() else {
            return;
        };
        let saved = accept && self.write_save();
        if !saved {
            if let Some(previous) = pending.restore_path {
                self.path = previous;
            }
            if !accept {
                self.after_save = None;
            }
        }
    }

    /// The file that saving would overwrite without what its read discarded,
    /// with what was discarded ("2 calculations and 1 correction record"),
    /// waiting for confirmation (#309, F3).
    pub fn pending_discarded_save(&self) -> Option<(String, String)> {
        self.pending_discarded_save.as_ref()?;
        let source = self.discarded_source.as_ref()?;
        let what = discarded_what(source.calculations, source.corrections)?;
        let name = source.path.file_name().map_or_else(
            || source.path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        Some((name, what))
    }

    /// Applies `change` to a clone of the spec of `graph` and sends it to the
    /// model ([`Command::SetPlotSpec`]) if it really changed something.
    fn edit_annotations(&mut self, graph: NodeId, change: impl FnOnce(&mut PlotSpec) -> bool) {
        let Some(mut spec) = self.plot_spec(graph) else {
            return;
        };
        let before = spec.clone();
        if change(&mut spec) && spec != before {
            self.execute(Command::SetPlotSpec { graph, spec });
        }
    }

    /// Same delta as the properties; the reason specifies the gesture in the history.
    fn edit_plot_object(
        &mut self,
        graph: NodeId,
        kind: PlotEditKind,
        change: impl FnOnce(&mut PlotSpec) -> bool,
    ) {
        let Some(mut spec) = self.plot_spec(graph) else {
            return;
        };
        let before = spec.clone();
        if change(&mut spec) && spec != before {
            self.execute(Command::EditPlotSpec { graph, spec, kind });
        }
    }

    /// Cap on the size of a `.stf` at opening, in MB (A2, #316).
    pub fn max_file_mb(&self) -> u32 {
        self.object_manager_preferences.max_file_mb()
    }

    /// Global budget of cells at opening, in millions (B1, #316).
    pub fn max_cells_m(&self) -> u32 {
        self.object_manager_preferences.max_cells_m()
    }

    /// Is the "Low R²" box allowed by the application (#288)?
    pub fn analysis_low_r2_dialog(&self) -> bool {
        self.object_manager_preferences.analysis_low_r2_dialog()
    }

    /// Applies `families` of `theme` to `graphs` (#538): one history step. A
    /// node that is not a graph, and a graph the application would not change,
    /// add nothing; with no change at all nothing is pushed.
    fn apply_theme(
        &mut self,
        theme: &stokesforge_plot::GraphTheme,
        families: stokesforge_plot::ThemeFamilies,
        graphs: &[NodeId],
        add_missing_layers: bool,
    ) {
        let mut seen = std::collections::HashSet::new();
        let changes: Vec<(NodeId, PlotSpec)> = graphs
            .iter()
            .filter(|graph| seen.insert(**graph))
            .filter_map(|graph| {
                let current = self.plot_spec(*graph)?;
                let next = crate::theme_apply::themed_spec(
                    &self.snapshot.tree,
                    &current,
                    theme,
                    families,
                    add_missing_layers,
                );
                (next != current).then_some((*graph, next))
            })
            .collect();
        if changes.is_empty() {
            return;
        }
        if let Err(err) = self.handle.begin_macro(MacroKind::ApplyTheme) {
            self.fail(tr!(
                "error-theme-undo-group",
                cause = errors::session::error_message(&err)
            ));
            return;
        }
        for (graph, spec) in changes {
            self.execute(Command::SetPlotSpec { graph, spec });
        }
        self.end_grouped_macro();
    }

    /// Do **new** graphs write their numbers with a decimal comma (R9, #148)?
    pub fn new_graph_decimal_comma(&self) -> bool {
        self.object_manager_preferences.new_graph_decimal_comma()
    }

    /// The texts of a figure with the user's margins of the automatic axis
    /// framing (#529): what every draw of the application (export, copy,
    /// screen) is given, so that all of them agree (invariant 5).
    pub fn figure_texts(&self) -> stokesforge_render::FigureTexts {
        crate::figure_texts::figure_texts().with_margins(self.auto_margins())
    }

    /// Margins of the automatic axis framing (#529), in percent of the data
    /// extent. A user preference, never in the project.
    pub fn auto_margins(&self) -> stokesforge_render::AutoMargins {
        self.object_manager_preferences.auto_margins()
    }

    /// « Text from » and custom template of the legend of new graphs (#499,
    /// #502).
    pub fn new_graph_legend_text(&self) -> stokesforge_plot::LegendText {
        self.object_manager_preferences
            .new_graph_legend_text()
            .clone()
    }

    /// A new graph spec carrying the defaults of a new graph: the legend
    /// setting of the Preferences (#499), no legend frame (#507, D6; an opened
    /// file keeps its own), and the axis titles read from the columns (#506,
    /// [`stokesforge_core::resolve::with_default_axis_titles`]). All of it
    /// rides in the creation command itself: one history step.
    fn with_new_graph_defaults(&self, spec: PlotSpec, themed: bool) -> PlotSpec {
        // The default theme (its parts, #635) was applied by the caller
        // (`add_graph_with_defaults`); what the Preferences say about the
        // legend text wins over it. A theme brings its own legend look, frame
        // included; without one the no-frame default stands.
        let mut spec = spec;
        let text = self.new_graph_legend_text();
        for panel in spec.panels.iter_mut() {
            panel.legend.text.from = text.from.clone();
            panel.legend.text.template = text.template.clone();
            if !themed {
                panel.legend.frame = false;
            }
        }
        stokesforge_core::resolve::with_default_axis_titles(&self.snapshot.tree, spec)
    }

    /// The default folder of a kind of file dialog, as written in the preferences
    /// (`None`: the last folder used, #148).
    pub fn default_folder(&self, kind: crate::default_folders::FolderKind) -> Option<&str> {
        self.object_manager_preferences.default_folder(kind)
    }

    /// The configuration folder (preferences, saved colors, import templates);
    /// `None` without a preferences file.
    pub fn config_folder(&self) -> Option<PathBuf> {
        self.object_manager_preferences
            .config_folder()
            .map(Path::to_path_buf)
    }

    /// The folder of the recovery copies, which lives outside the configuration
    /// folder; `None` where the machine's real data must not be touched (tests).
    pub fn recovery_folder(&self) -> Option<PathBuf> {
        self.recovery_dir.clone()
    }

    /// Where the picker of `request` starts, as plain paths: the file dialog's
    /// thread looks them up on the disk ([`crate::file_picker::FilePicker::start`]).
    /// Order: the session's last folder of its kind, the default of Preferences,
    /// then, for Import, the folder of the most recent imported file. Save As of a
    /// project that already has a file starts in that file's own folder.
    pub fn folder_candidates(
        &self,
        request: &crate::file_picker::PickRequest,
    ) -> crate::default_folders::FolderCandidates {
        use crate::default_folders::FolderKind;
        use crate::file_picker::PickRequest;
        let kind = request.folder_kind();
        let default = self
            .object_manager_preferences
            .default_folder(kind)
            .map(PathBuf::from);
        let mut session_last = self.folder_memory.last(kind).map(Path::to_path_buf);
        match request {
            PickRequest::SaveProjectAs { .. } if !self.path.is_empty() => {
                session_last = Path::new(&self.path).parent().map(Path::to_path_buf);
            }
            // Choosing a default is not using one: start in the current default.
            PickRequest::ChooseDefaultFolder { .. } => session_last = None,
            // #552: the folder of the last script run, never the import memory.
            PickRequest::RunScriptFile => {
                session_last = self
                    .last_script_file
                    .as_deref()
                    .and_then(Path::parent)
                    .map(Path::to_path_buf);
            }
            // #617: the folder the Extensions menu lists, when it exists.
            PickRequest::OpenExtensionFile => {
                session_last = self.extensions.folder.clone().filter(|dir| dir.is_dir());
            }
            // #641: a Python is not an imported file.
            PickRequest::ChoosePythonInterpreter { .. } => session_last = None,
            _ => {}
        }
        let fallback = (kind == FolderKind::Import
            && !matches!(
                request,
                PickRequest::RunScriptFile
                    | PickRequest::OpenExtensionFile
                    | PickRequest::ChoosePythonInterpreter { .. }
            ))
        .then(|| {
            self.import_state
                .as_ref()
                .and_then(|import| import.recent.last_dir())
                .map(Path::to_path_buf)
        })
        .flatten();
        crate::default_folders::FolderCandidates {
            session_last,
            default,
            fallback,
        }
    }

    /// A file dialog was answered: the folder of the chosen file becomes the
    /// session's last folder of its kind. A cancelled dialog never gets here, and
    /// neither do a drop or a recent file (only file dialogs feed the memory).
    pub fn remember_picked_folder(
        &mut self,
        request: &crate::file_picker::PickRequest,
        picked: &[PathBuf],
    ) {
        if !request.feeds_the_folder_memory() {
            return;
        }
        if let Some(folder) = picked
            .first()
            .and_then(|file| file.parent())
            .filter(|folder| !folder.as_os_str().is_empty())
        {
            self.folder_memory.record(request.folder_kind(), folder);
        }
    }

    /// The answer of Browse… in Preferences › Folders. The folder is stored as
    /// text: a name that is not valid UTF-8 changes nothing and says so.
    pub fn apply_default_folder_pick(
        &mut self,
        kind: crate::default_folders::FolderKind,
        folder: &Path,
    ) {
        match folder.to_str() {
            Some(text) => self.set_default_folder(kind, text),
            None => self.fail(tr!("error-folder-not-utf8")),
        }
    }

    fn set_default_folder(&mut self, kind: crate::default_folders::FolderKind, folder: &str) {
        let wanted = (!folder.is_empty()).then_some(folder);
        if self.object_manager_preferences.default_folder(kind) == wanted {
            return;
        }
        // The next dialog of this kind opens in the new default.
        self.folder_memory.forget(kind);
        if let Err(error) = self
            .object_manager_preferences
            .save_default_folder(kind, wanted)
        {
            self.fail(tr!(
                "error-preferences-not-saved",
                cause = errors::io::error_message(&error)
            ));
        }
    }

    /// The window layer could not open a folder in the file manager.
    pub fn report_folder_open_error(&mut self, error: &std::io::Error) {
        self.fail(tr!(
            "error-folder-open",
            cause = errors::io::error_message(error)
        ));
    }

    /// The remembered size and maximized state of the main window (#582).
    pub fn main_window(&self) -> Option<crate::preferences::MainWindowGeometry> {
        self.object_manager_preferences.main_window()
    }

    /// The remembered layout of the three fixed panels (#148).
    pub fn panel_layout(&self) -> crate::panel_layout::PanelLayout {
        self.object_manager_preferences.panel_layout()
    }

    /// Is the general box of the help icons ticked (#697)?
    pub fn show_help_icons(&self) -> bool {
        self.object_manager_preferences.show_help_icons()
    }

    /// Is the formula syntax help icon shown next to the formula fields (#148)?
    /// Its own box and the general box (#697) must both be ticked.
    pub fn show_formula_help(&self) -> bool {
        self.show_help_icons() && self.formula_help_ticked()
    }

    /// Is the "?" icon of the `F(x)=` cell shown while it is edited (#404)?
    /// Its own box and the general box (#697) must both be ticked.
    pub fn show_column_formula_help(&self) -> bool {
        self.show_help_icons() && self.column_formula_help_ticked()
    }

    /// The box of the formula syntax help, whatever the general box: what
    /// Preferences shows, greyed while the general box is unticked (#697).
    pub fn formula_help_ticked(&self) -> bool {
        self.object_manager_preferences.show_formula_help()
    }

    /// The box of the `F(x)=` help, whatever the general box (#697).
    pub fn column_formula_help_ticked(&self) -> bool {
        self.object_manager_preferences.show_column_formula_help()
    }

    /// Whether new workbooks show the Results row (#564).
    pub fn workbook_results_row_default(&self) -> bool {
        self.object_manager_preferences.workbook_results_row()
    }

    /// The header rows `(Metadata, x')` of new workbooks.
    pub fn workbook_header_defaults(&self) -> (bool, bool) {
        self.object_manager_preferences.workbook_header_rows()
    }

    /// How the text of SVG exports is written (#162).
    pub fn copy_formats(&self) -> &[crate::preferences::CopyFormatEntry] {
        self.object_manager_preferences.copy_formats()
    }

    /// The unit in which the sizes of a graph are shown and typed (#394).
    pub fn length_unit(&self) -> crate::length_unit::LengthUnit {
        self.object_manager_preferences.length_unit()
    }

    pub fn svg_text_mode(&self) -> stokesforge_render_svg::SvgTextMode {
        self.object_manager_preferences.svg_text_mode()
    }

    /// The scale-up of PNG exports.
    pub fn png_export_scale(&self) -> f32 {
        self.object_manager_preferences.png_export_scale()
    }

    /// See [`Action::ExportGraph`]. Measures and composes like the screen:
    /// same logical size (`stokesforge_render_svg::figure_size`, the one where
    /// `GraphView::paint_scaled` lays out the figure), same fonts.
    ///
    /// The native picker asks before overwriting the typed name; the extension
    /// added here gives another file, which it has not seen: if it exists, the
    /// export waits for confirmation (S-F3, [`Action::ConfirmOverwrite`]).
    fn export_graph(&mut self, mut path: PathBuf, spec: &PlotSpec, data: Option<NodeId>) {
        if path.extension().is_none() {
            path.set_extension("svg");
            if path.exists() {
                self.pending_overwrite = Some((path, Box::new(spec.clone()), data));
                return;
            }
        }
        self.write_graph_export(&path, spec, data);
    }

    /// The write of the export, with no further question. With `data`, an SVG
    /// or PNG also carries that graph and its books (#576); data that cannot
    /// travel leave a plain image and a warning.
    fn write_graph_export(
        &mut self,
        path: &std::path::Path,
        spec: &PlotSpec,
        data: Option<NodeId>,
    ) {
        let Some(format) = stokesforge_render_svg::ExportFormat::from_path(
            path,
            self.png_export_scale(),
            self.svg_text_mode(),
        ) else {
            self.fail(tr!(
                "error-export-unknown-format",
                path = path.display().to_string()
            ));
            return;
        };
        // The stored spec, before the variables of its texts are bound.
        let payload = data.map(|graph| self.graph_data(graph, spec));
        // #501: the variables of the texts, before the resolution and the size.
        let texts = self.figure_texts();
        let spec = &*stokesforge_render::bind_spec(&self.snapshot.tree, spec, &texts);
        let plot = stokesforge_core::resolve::resolve_spec(&self.snapshot.tree, spec);
        let measurer = stokesforge_render_svg::SvgTextMeasurer::default();
        let choice = stokesforge_render_svg::FontChoice::default();
        let bytes = match stokesforge_render_svg::export_bytes_with_texts(
            &plot,
            stokesforge_render_svg::figure_size(spec, &measurer, &choice),
            &measurer,
            &choice,
            format,
            &texts,
        ) {
            Ok(bytes) => bytes,
            Err(err) => {
                self.fail(errors::export::error_message(&err));
                return;
            }
        };
        use stokesforge_persistence::graph_payload::embed_svg;
        use stokesforge_render_svg::ExportFormat;
        // Why the file goes without the data that were asked for.
        let mut without = None;
        let mut carrying = None;
        match (payload, format) {
            (None, _) => {}
            (Some(_), ExportFormat::Png { .. } | ExportFormat::Pdf) => {
                without = Some(tr!("export-data-svg-only"));
            }
            (Some(payload), _) => match payload.and_then(|payload| embed_svg(&bytes, &payload)) {
                Ok(embedded) => carrying = Some(embedded),
                Err(err) => without = Some(errors::graph_payload::error_message(&err)),
            },
        }
        let path_text = path.display().to_string();
        if let Err(source) = std::fs::write(path, carrying.as_ref().unwrap_or(&bytes)) {
            self.fail(errors::export::error_message(
                &stokesforge_render_svg::ExportError::Write {
                    path: path_text,
                    source,
                },
            ));
            return;
        }
        if let Some(cause) = without {
            self.warn(tr!(
                "status-graph-exported-without-data",
                path = path_text,
                cause = cause
            ));
        } else if carrying.is_some() {
            self.notice(tr!("status-graph-exported-data", path = path_text));
        } else {
            self.notice(tr!("status-graph-exported", path = path_text));
        }
    }

    /// Lowers the cap of the data a copied figure carries (tests).
    #[doc(hidden)]
    pub fn set_graph_data_limit(&mut self, limit: usize) {
        self.graph_data_limit = limit;
    }

    /// The data of the figure of `graph` as `shown`. The warning switched off
    /// for this one image stays on in the carried graph.
    fn graph_data(
        &self,
        graph: NodeId,
        shown: &PlotSpec,
    ) -> Result<Vec<u8>, stokesforge_persistence::graph_payload::GraphPayloadError> {
        let tree = &self.snapshot.tree;
        let mut carried = shown.clone();
        if let Some(stored) = stokesforge_core::compose::current_plot_spec(tree, graph) {
            carried.stale_warning = stored.stale_warning;
        }
        stokesforge_persistence::graph_payload::build_graph(
            tree,
            graph,
            &carried,
            self.graph_data_limit,
        )
    }

    /// See [`Action::CopyGraphFigure`] and, with `data`,
    /// [`Action::CopyGraphWithData`]. Same size, measurement and fonts as
    /// the export to a file; the figure is composed only once for the three
    /// formats. A format that fails alone is omitted and named in the
    /// message; if none is ready, nothing is offered. Data that cannot travel
    /// leave a plain image and a warning.
    fn copy_graph_figure(&mut self, spec: &PlotSpec, data: CopyData) {
        use crate::preferences::CopyFormat;
        use stokesforge_persistence::graph_payload::embed_svg;
        use stokesforge_render_svg::ExportFormat;

        // Ctrl+C with the OLE object ticked (#661): the data travel only in the
        // LibreOffice object, the images stay plain.
        let listed = matches!(data, CopyData::Listed(_));
        let mut payload = match data {
            CopyData::Plain => None,
            CopyData::Listed(graph) | CopyData::Full(graph) => Some(self.graph_data(graph, spec)),
        };
        if self.copy_object_only {
            // The object of Windows (#579) alone, unless the data cannot
            // travel and the copy comes from the list: then the plain images
            // and the cause (a copy that offers nothing is never the answer).
            if let Some(found) = payload.take() {
                let object =
                    found.and_then(|bytes| stokesforge_persistence::ole_object::write(&bytes));
                match object {
                    Err(err) if listed => payload = Some(Err(err)),
                    object => {
                        self.copy_graph_object(spec, object);
                        return;
                    }
                }
            }
        }
        let texts = self.figure_texts();
        let spec = &*stokesforge_render::bind_spec(&self.snapshot.tree, spec, &texts);
        let plot = stokesforge_core::resolve::resolve_spec(&self.snapshot.tree, spec);
        let measurer = stokesforge_render_svg::SvgTextMeasurer::default();
        // The order and the choice are those of Preferences › Export: the
        // order of the representations is the one in which applications see
        // them.
        let mut wanted: Vec<(&str, ExportFormat)> = Vec::new();
        for entry in self.copy_formats().iter().filter(|entry| entry.on) {
            wanted.push(match entry.format {
                // The clipboard always takes the default, SVG text (#162).
                CopyFormat::Svg => (
                    "SVG",
                    ExportFormat::Svg {
                        text: stokesforge_render_svg::SvgTextMode::Text,
                    },
                ),
                CopyFormat::Png => (
                    "PNG",
                    ExportFormat::Png {
                        scale: self.png_export_scale(),
                    },
                ),
                CopyFormat::Pdf => ("PDF", ExportFormat::Pdf),
                // The object checkbox is not an image: the drawing is last (#661).
                CopyFormat::Object => continue,
            });
        }
        let formats: Vec<ExportFormat> = wanted.iter().map(|(_, format)| *format).collect();
        let choice = stokesforge_render_svg::FontChoice::default();
        let size = stokesforge_render_svg::figure_size(spec, &measurer, &choice);
        let results = match stokesforge_render_svg::export_bytes_many_with_options(
            &plot,
            size,
            &measurer,
            &choice,
            &formats,
            &texts,
            OFFICE_EXPORT,
        ) {
            Ok(results) => results,
            Err(err) => {
                self.fail(errors::export::error_message(&err));
                return;
            }
        };
        let mut figures = Vec::new();
        let mut offered = Vec::new();
        let mut missing = Vec::new();
        let mut first_error = None;
        for ((name, format), result) in wanted.iter().zip(results) {
            match result {
                Ok(bytes) => {
                    figures.push(FigureBytes {
                        format: *format,
                        bytes,
                    });
                    offered.push(*name);
                }
                Err(err) => {
                    missing.push(*name);
                    first_error.get_or_insert(err);
                }
            }
        }
        if let Some(err) = first_error.filter(|_| figures.is_empty()) {
            self.fail(errors::export::error_message(&err));
            return;
        }
        let mut data_error = None;
        let mut drawing = None;
        let mut carries_data = false;
        match payload {
            Some(Ok(payload)) => {
                // The preview of the LibreOffice object is the plain picture,
                // taken before the data go into the SVG; with only PDF or PNG
                // ticked an SVG is rendered for the drawing alone. The PNG and
                // the PDF stay plain (#661).
                let plain = |wanted: bool| {
                    figures
                        .iter()
                        .find(|figure| {
                            matches!(figure.format, ExportFormat::Svg { .. }) == wanted
                                && matches!(
                                    figure.format,
                                    ExportFormat::Svg { .. } | ExportFormat::Png { .. }
                                )
                        })
                        .map(|figure| figure.bytes.clone())
                };
                let preview = plain(true)
                    .map(|bytes| ("image/svg+xml", bytes))
                    .or_else(|| {
                        let svg = ExportFormat::Svg {
                            text: stokesforge_render_svg::SvgTextMode::Text,
                        };
                        stokesforge_render_svg::export_bytes_many_with_texts(
                            &plot,
                            size,
                            &measurer,
                            &choice,
                            &[svg],
                            &texts,
                        )
                        .ok()
                        .and_then(|mut done| done.pop())
                        .and_then(Result::ok)
                        .map(|bytes| ("image/svg+xml", bytes))
                    })
                    .or_else(|| plain(false).map(|bytes| ("image/png", bytes)));
                if let Some((mime, bytes)) = preview {
                    match crate::figure_drawing::drawing_document(&payload, mime, &bytes, size) {
                        Ok(document) => drawing = Some(document),
                        Err(err) => data_error = Some(err),
                    }
                }
                // The list's copy keeps the images plain: the data are in the
                // object only (#661).
                for figure in figures.iter_mut().filter(|_| !listed) {
                    let embedded = match figure.format {
                        ExportFormat::Svg { .. } => embed_svg(&figure.bytes, &payload),
                        ExportFormat::Png { .. } | ExportFormat::Pdf | ExportFormat::Emf => {
                            continue
                        }
                    };
                    match embedded {
                        Ok(bytes) => {
                            figure.bytes = bytes;
                            carries_data = true;
                        }
                        Err(err) => data_error = Some(err),
                    }
                }
                carries_data |= drawing.is_some();
            }
            Some(Err(err)) => data_error = Some(err),
            None => {}
        }
        self.figure_clipboard = Some(figures);
        self.figure_drawing = drawing;
        let text = if carries_data && missing.is_empty() {
            tr!("status-graph-copied-data", formats = offered.join(", "))
        } else if carries_data {
            tr!(
                "status-graph-copied-data-partly",
                formats = offered.join(", "),
                missing = missing.join(", ")
            )
        } else if missing.is_empty() {
            tr!("status-graph-copied", formats = offered.join(", "))
        } else {
            tr!(
                "status-graph-copied-partly",
                formats = offered.join(", "),
                missing = missing.join(", ")
            )
        };
        self.notice(text);
        if let Some(err) = data_error {
            self.warn(tr!(
                "status-graph-copied-without-data",
                formats = offered.join(", "),
                cause = errors::graph_payload::error_message(&err)
            ));
        }
    }

    /// Copy Graph with Data where only the object travels (#579, lot L4): the
    /// OLE object of the graph and its vector picture, and no SVG, PNG, PDF or
    /// LibreOffice drawing. Both are prepared before anything is kept: an
    /// object without a picture, or a picture without an object, is never offered.
    fn copy_graph_object(
        &mut self,
        spec: &PlotSpec,
        object: Result<Vec<u8>, stokesforge_persistence::graph_payload::GraphPayloadError>,
    ) {
        use stokesforge_render_svg::ExportFormat;

        let texts = self.figure_texts();
        let spec = &*stokesforge_render::bind_spec(&self.snapshot.tree, spec, &texts);
        let plot = stokesforge_core::resolve::resolve_spec(&self.snapshot.tree, spec);
        let measurer = stokesforge_render_svg::SvgTextMeasurer::default();
        let choice = stokesforge_render_svg::FontChoice::default();
        let size = stokesforge_render_svg::figure_size(spec, &measurer, &choice);
        let picture = match stokesforge_render_svg::export_bytes_many_with_options(
            &plot,
            size,
            &measurer,
            &choice,
            &[ExportFormat::Emf],
            &texts,
            OFFICE_EXPORT,
        ) {
            Ok(mut done) => done
                .pop()
                .unwrap_or(Err(stokesforge_render_svg::ExportError::Emf(
                    stokesforge_render_svg::EmfError::InvalidSize,
                ))),
            Err(err) => Err(err),
        };
        self.keep_object_copy(object, picture);
    }

    /// Keeps the two halves of a copy of the object, or none: the object (or the
    /// reason it could not be made) and its picture (or the reason it could
    /// not be made). A half that failed fails the copy with its usual sentence
    /// and nothing is offered; the earlier copy does not survive it.
    #[doc(hidden)]
    pub fn keep_object_copy(
        &mut self,
        object: Result<Vec<u8>, stokesforge_persistence::graph_payload::GraphPayloadError>,
        picture: Result<Vec<u8>, stokesforge_render_svg::ExportError>,
    ) {
        self.figure_clipboard = None;
        self.figure_drawing = None;
        self.figure_object = None;
        let object = match object {
            Ok(object) => object,
            Err(err) => {
                self.fail(errors::graph_payload::error_message(&err));
                return;
            }
        };
        let picture = match picture {
            Ok(picture) => picture,
            Err(err) => {
                self.fail(errors::export::error_message(&err));
                return;
            }
        };
        self.figure_clipboard = Some(vec![FigureBytes {
            format: stokesforge_render_svg::ExportFormat::Emf,
            bytes: picture,
        }]);
        self.figure_object = Some(FigureObject {
            bytes: object,
            preview_stream: stokesforge_persistence::ole_object::PREVIEW_STREAM,
        });
        self.notice(tr!("status-graph-copied-object"));
    }

    /// Makes Copy Graph with Data offer the OLE object and its picture only
    /// (the default on Windows), or the images and the LibreOffice drawing
    /// (the default elsewhere). For the tests of the other platform.
    #[doc(hidden)]
    pub fn set_copy_object_only(&mut self, on: bool) {
        self.copy_object_only = on;
    }

    /// Whether the object is copied alone, without the images (Windows):
    /// Preferences writes it under the checkbox (#788).
    pub fn copy_object_only(&self) -> bool {
        self.copy_object_only
    }

    /// The OLE object of the copy with data just prepared, to offer next to
    /// [`AppState::take_figure_clipboard`]; read only once.
    pub fn take_figure_object(&mut self) -> Option<FigureObject> {
        self.figure_object.take()
    }

    /// The LibreOffice drawing of the copy with data just prepared, to offer
    /// next to [`AppState::take_figure_clipboard`]; read only once.
    pub fn take_figure_drawing(&mut self) -> Option<Vec<u8>> {
        self.figure_drawing.take()
    }

    /// The shapes of the figure that [`Action::CopyGraphFigure`] has just
    /// prepared, to offer to the system clipboard by the window that received
    /// the gesture; read only once. Bytes labeled with their
    /// [`ExportFormat`](stokesforge_render_svg::ExportFormat): the MIME type
    /// and the offer to the system are the window's business
    /// (`figure_copy.rs`), which alone knows `stokesforge-clipboard`.
    pub fn take_figure_clipboard(&mut self) -> Option<Vec<FigureBytes>> {
        self.figure_clipboard.take()
    }

    /// The table of the "Copy All" just requested, to offer as text and HTML;
    /// read only once.
    pub fn take_table_clipboard(&mut self) -> Option<TableClipboard> {
        self.table_clipboard.take()
    }

    /// The system refused the offer of the figure: the "copied" message gives
    /// way to the cause, which the window has already put into a sentence.
    pub fn figure_clipboard_failed(&mut self, message: String) {
        self.fail(message);
    }

    /// #529: an old file's Auto axes are written once, with the user's
    /// margins, after the formulas were recalculated; no history. The counter
    /// says how many were written.
    fn load_normaliser(
        &self,
    ) -> (
        stokesforge_session::LoadNormaliser,
        std::sync::Arc<std::sync::atomic::AtomicUsize>,
    ) {
        let frozen = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let normaliser: stokesforge_session::LoadNormaliser = {
            let frozen = std::sync::Arc::clone(&frozen);
            let margins = self.auto_margins();
            Box::new(move |project| {
                let count = crate::frame_sizes::freeze_loaded_graphs(project, margins);
                frozen.store(count, std::sync::atomic::Ordering::Relaxed);
            })
        };
        (normaliser, frozen)
    }

    /// Reloads the current file. A read failure is a serious failure (S-M8):
    /// blocking dialog; returns `false`.
    fn load(&mut self) -> bool {
        let path = PathBuf::from(&self.path);
        let limits = self.object_manager_preferences.load_limits();
        let (normaliser, frozen) = self.load_normaliser();
        match self.handle.load_normalised(&path, limits, Some(normaliser)) {
            Ok((_, report)) => {
                // The identifiers of the file have nothing to do with those of
                // the previous tree: the selection must be revalidated, which
                // `refresh` does.
                self.editing = None;
                let text = crate::tr!("status-loaded", path = self.path.as_str());
                self.notice(text);
                // An unreadable calculation is discarded (invariant 10) but
                // reported: this orange stays on the line over "Loaded", whatever the order (S-R18, #278).
                if let Some(text) = discarded_calculations_text(&report) {
                    self.warn(text);
                }
                self.applied_revision = 0;
                self.refresh();
                self.saved_revision =
                    Some((self.snapshot.revision, self.snapshot.geometry_revision));
                // The old project is closed cleanly: its copy goes away.
                self.autosave_remove_slot();
                self.autosave_mark_clean();
                self.discarded_source = DiscardedSource::of(PathBuf::from(&self.path), &report);
                // #529: modified only when an axis was written; a file with no
                // Auto axis opens clean, with no message.
                self.mark_ranges_written(frozen.load(std::sync::atomic::Ordering::Relaxed));
                true
            }
            Err(err) => {
                self.alert = Some(Alert {
                    kind: AlertKind::OpenFailed,
                    message: errors::session::error_message(&err),
                });
                false
            }
        }
    }

    /// Opens `path`; an unreadable file leaves the current project **and**
    /// path (a following Ctrl+S does not overwrite the chosen file).
    fn open_project(&mut self, path: String) {
        if is_figure_path(Path::new(&path)) {
            self.open_figure(Path::new(&path));
            return;
        }
        let previous = std::mem::replace(&mut self.path, path);
        if !self.load() {
            self.path = previous;
        }
    }

    /// Changing project must not pick up an import or script result launched
    /// on the old project, nor interrupt a macro.
    pub fn can_new_project(&self) -> bool {
        !self.script_running()
            && !self.object_linked()
            && self.import_job.is_none()
            && !self.import_applying
            && !self.snapshot.history.in_macro
    }

    /// The gesture waiting for the "Discard Changes · Cancel · Save" answer
    /// (S-F4, #229).
    pub fn unsaved_pending(&self) -> Option<&UnsavedGesture> {
        self.unsaved_pending.as_ref()
    }

    /// The serious failure to report (S-M8, #229).
    pub fn alert(&self) -> Option<&Alert> {
        self.alert.as_ref()
    }

    /// The dropped script waiting for its confirmation (#552).
    pub fn pending_script_drop(&self) -> Option<&Path> {
        self.pending_script_drop.as_deref()
    }

    /// The last file run in this session, for "Run Again" (#552).
    pub fn last_script_file(&self) -> Option<&Path> {
        self.last_script_file.as_deref()
    }

    /// A file run asks the console to show itself: true once per run.
    pub fn take_script_reveal(&mut self) -> bool {
        std::mem::take(&mut self.script_reveal)
    }

    /// The file an export would overwrite, waiting for confirmation (S-F3).
    pub fn pending_overwrite(&self) -> Option<&std::path::Path> {
        self.pending_overwrite
            .as_ref()
            .map(|(path, ..)| path.as_path())
    }

    /// Is a blocking dialog of the application waiting for an answer
    /// (confirmation, axis choice, serious failure)? Nothing else acts then.
    pub fn blocking_dialog(&self) -> bool {
        self.unsaved_pending.is_some()
            || self.pending_row_drop.is_some()
            || self.alert.is_some()
            || self.pending_overwrite.is_some()
            || self.pending_discarded_save.is_some()
            || self.pending_script_drop.is_some()
            || self.recovery_delete_pending()
            || self.extensions.has_question()
            || self.extensions.pending_trust.is_some()
    }

    /// Nothing holds the application back any more (Quit accepted); once only.
    ///
    /// While the server thread is still writing the recovery copy (#475), Quit
    /// is held back and says why, once: the window stays open and closes as
    /// soon as the write ends (the slot is already removed, its file goes with
    /// the end of the write).
    pub fn take_quit_ready(&mut self) -> bool {
        if !self.quit_ready {
            return false;
        }
        if self.autosave.in_flight {
            if !self.autosave.quit_waiting {
                self.autosave.quit_waiting = true;
                self.notice(tr!("status-quit-waiting-autosave"));
            }
            return false;
        }
        self.autosave.quit_waiting = false;
        self.autosave.closing = true;
        self.quit_ready = false;
        true
    }

    /// Quit is accepted and waits for the end of the recovery copy's write
    /// (#475): the window keeps painting until it ends.
    pub fn quit_waits_for_autosave(&self) -> bool {
        self.quit_ready && self.autosave.in_flight
    }

    /// A gesture that would replace or close the project (S-F3): with no work
    /// to lose it applies, otherwise it waits for the "Discard Changes ·
    /// Cancel · Save" answer.
    fn request_unsaved(&mut self, gesture: UnsavedGesture, pending_edits: bool) {
        self.refresh();
        if gesture == UnsavedGesture::NewProject && !self.can_new_project() {
            return;
        }
        self.commit_open_entries();
        if self.has_unsaved_work(pending_edits) {
            self.unsaved_pending = Some(gesture);
        } else {
            self.perform_unsaved(gesture);
        }
    }

    /// See [`Action::ConfirmUnsaved`]. Save with no file: the gesture waits for
    /// the chosen file (the window opens the picker, then `Action::Save`);
    /// Cancel also forgets a gesture that was waiting for a save.
    fn confirm_unsaved(&mut self, choice: UnsavedChoice) {
        let gesture = self.unsaved_pending.take();
        if choice == UnsavedChoice::Cancel {
            self.after_save = None;
            return;
        }
        let Some(gesture) = gesture else {
            return;
        };
        match choice {
            UnsavedChoice::Discard => self.perform_unsaved(gesture),
            UnsavedChoice::Save => {
                self.after_save = Some(gesture);
                if !self.path.is_empty() || self.object_linked() {
                    self.save();
                }
            }
            UnsavedChoice::Cancel => {}
        }
    }

    fn perform_unsaved(&mut self, gesture: UnsavedGesture) {
        match gesture {
            UnsavedGesture::NewProject => self.new_project(),
            UnsavedGesture::Open(path) => self.open_project(path),
            UnsavedGesture::Quit => {
                // Clean close: the backup copy goes away.
                self.autosave_remove_slot();
                self.quit_ready = true;
            }
            UnsavedGesture::OpenRecovery(path) => self.open_recovery(path),
        }
    }

    /// Would work be lost: changes since the save, or an input in progress
    /// (here or in a view, `pending_edits`)?
    ///
    /// The compared revision is the highest of the snapshot and
    /// `applied_revision`: while a long recalculation runs, the snapshot keeps
    /// the old revision although the command is already in the actor (#239).
    fn has_unsaved_work(&self, pending_edits: bool) -> bool {
        let revision = self.snapshot.revision.max(self.applied_revision);
        let has_content = self
            .snapshot
            .tree
            .node(self.snapshot.tree.root())
            .is_some_and(|node| !node.children().is_empty());
        // Only the model counts (#632, as for the editor of an object of a
        // document, #577): a window that moves, a size or a width that changes
        // is a view setting (`geometry_revision`), never a reason to ask. A
        // save (Ctrl+S) still writes the current layout.
        let changed = if self.object_edit.is_some() {
            self.saved_revision
                .is_none_or(|(saved, _)| saved != revision)
        } else {
            self.saved_revision
                .map_or(has_content || revision != 0, |(saved, _)| saved != revision)
        };
        changed
            || pending_edits
            || self.editing.is_some()
            || self.note_editing.is_some()
            || self.settings_editing.is_some()
            || self.header_editing.is_some()
    }

    fn new_project(&mut self) {
        if !self.can_new_project() {
            return;
        }
        match self.handle.new_project() {
            Ok(_) => {
                self.start_untitled_project();
                self.notice(tr!("action-new-project"));
            }
            Err(err) => self.fail(errors::session::error_message(&err)),
        }
    }

    /// The actor has just replaced the project with one that has no file:
    /// forgets what belonged to the old one. The new one is clean.
    fn start_untitled_project(&mut self) {
        self.path.clear();
        self.saved_revision = None;
        self.discarded_source = None;
        self.selected_sheets.clear();
        self.selection.clear();
        self.editing = None;
        self.header_editing = None;
        self.note_editing = None;
        self.settings_editing = None;
        self.plot_edit = None;
        self.plot_settings = None;
        self.metadata_view = None;
        self.results_view = None;
        self.analysis = None;
        self.import_state = None;
        self.last_import = None;
        self.last_origin_import = None;
        self.origin_import = None;
        self.delete_repeat = None;
        self.export_graph_window = None;
        self.applied_revision = 0;
        self.refresh();
        self.saved_revision = Some((self.snapshot.revision, self.snapshot.geometry_revision));
        self.autosave_remove_slot();
        self.autosave_mark_clean();
    }

    fn select_sheet(&mut self, id: NodeId) {
        let node = self.snapshot.tree.node(id);
        if !node.is_some_and(|node| node.kind().is_worksheet()) {
            self.fail(tr!("error-sheet-gone"));
            return;
        }
        // A sheet is always the direct child of a workbook (the only parent
        // `accepts_child` allows): it is that workbook, not the sheet itself,
        // that is the key of `selected_sheets`.
        let Some(book) = node.and_then(Node::parent) else {
            self.fail(tr!("error-sheet-no-workbook"));
            return;
        };
        // The open entries are written before the sheet changes, whoever asks
        // (tab, menu, script): leaving them to be dropped lost what was typed
        // in a detached workbook, whose grid only commits on a click elsewhere
        // (#524). A cell value the column refuses is dropped silently, as a
        // click elsewhere does; a header field always writes (#433).
        self.gesture(|state| {
            if state.cell_edit_refusal().is_some() {
                state.cancel_edit();
            } else {
                state.commit_edit_in_gesture();
            }
            state.commit_header_edit_in_gesture();
        });
        self.selected_sheets.insert(book, id);
    }

    /// Transport to publish by the viewport that receives the copy gesture.
    pub fn take_object_clipboard_text(&mut self) -> Option<String> {
        self.object_clipboard_output.take()
    }

    /// The nodes of the last Cut that still exist (#423): the rows to paint
    /// dimmed until the paste. Empty without a Cut, after a Copy, a paste or a
    /// project change; a deleted node (Delete, Undo) drops out.
    pub fn cut_objects(&self) -> Vec<NodeId> {
        self.cut_mark.as_ref().map_or_else(Vec::new, |mark| {
            mark.ids
                .iter()
                .copied()
                .filter(|id| self.tree().node(*id).is_some())
                .collect()
        })
    }

    /// Copies created: source, destination and whether the view state is kept.
    pub fn take_copied_objects(&mut self) -> Vec<(NodeId, NodeId, bool)> {
        std::mem::take(&mut self.copied_objects)
    }

    /// **Remaining** graphs that use columns of the given subtrees (a graph
    /// deleted with them is not named).
    pub fn object_users(&self, ids: &[NodeId]) -> Vec<String> {
        let removed: std::collections::HashSet<_> = ids
            .iter()
            .flat_map(|id| self.tree().walk(*id).unwrap_or_default())
            .collect();
        self.tree()
            .walk_all()
            .into_iter()
            .filter(|id| !removed.contains(id))
            .filter_map(|id| self.tree().node(id))
            .filter(|node| match node.kind() {
                NodeKind::Graph { spec, .. } => removed.iter().any(|id| spec.references(*id)),
                _ => false,
            })
            .map(|node| node.name().to_string())
            .collect()
    }

    fn clipboard_origin(&self) -> String {
        format!("{}:{}", self.object_clipboard_origin, self.snapshot.epoch)
    }

    // Dropping duplicates and descendants of another target prevents deleting
    // or moving the same content twice. The order stays that of the tree.
    fn object_targets(&self, ids: &[NodeId]) -> Vec<NodeId> {
        self.tree()
            .walk_all()
            .into_iter()
            .filter(|id| ids.contains(id))
            .filter(|id| *id != self.tree().root())
            .filter(|id| {
                self.tree()
                    .node(*id)
                    .is_some_and(|n| n.kind().is_window() || n.kind().is_folder())
            })
            .filter(|id| {
                !self
                    .tree()
                    .ancestors(*id)
                    .unwrap_or_default()
                    .iter()
                    .any(|a| ids.contains(a))
            })
            .collect()
    }

    fn rename_object(&mut self, id: NodeId, name: &str) {
        if self.object_targets(&[id]).is_empty() {
            return;
        }
        let Some(node) = self.tree().node(id) else {
            return;
        };
        let name = name.trim();
        if node.name() == name {
            return;
        }
        if name.is_empty() {
            self.fail(tr!("object-rename-empty"));
            return;
        }
        self.execute(Command::Rename {
            id,
            name: name.into(),
        });
    }

    fn rename_objects(&mut self, changes: Vec<(NodeId, String)>) {
        let mut commands = Vec::new();
        for (id, name) in changes {
            let Some(node) = self.tree().node(id) else {
                continue;
            };
            if self.object_targets(&[id]).is_empty() {
                continue;
            }
            let name = name.trim();
            if name.is_empty() {
                self.fail(tr!("object-rename-empty"));
                return;
            }
            if name != node.name() {
                commands.push(Command::Rename {
                    id,
                    name: name.into(),
                });
            }
        }
        self.execute_object_group(MacroKind::RenameObjects, commands);
    }

    fn capture_objects(&self, ids: &[NodeId]) -> Vec<NodeCopy> {
        // One capture for the whole gesture: the roots read each other's
        // copies (#391, S1).
        NodeCopy::capture_all(self.tree(), &self.object_targets(ids)).unwrap_or_default()
    }

    /// Makes the given data workbooks visible and opens them: each book once,
    /// and the books revealed together are one history entry, "Show Data" (#705).
    fn reveal_books(&mut self, books: Vec<NodeId>) {
        let mut seen = Vec::new();
        let mut commands = Vec::new();
        for book in books {
            if seen.contains(&book) {
                continue;
            }
            seen.push(book);
            let Some(NodeKind::Workbook { meta, .. }) = self.tree().node(book).map(Node::kind)
            else {
                continue;
            };
            if meta.hidden {
                let mut meta = meta.clone();
                meta.hidden = false;
                commands.push(Command::SetWindowMeta { id: book, meta });
            }
            self.copied_objects.push((book, book, false));
        }
        // Always one `ShowData` entry, so the history label does not depend
        // on how many hidden books the gesture reveals.
        if !commands.is_empty() {
            self.execute_object_group(MacroKind::ShowData, commands);
        }
    }

    fn copy_objects(&mut self, ids: &[NodeId]) {
        let copies = self.capture_objects(ids);
        if copies.is_empty() {
            return;
        }
        match stokesforge_persistence::clipboard::encode_objects(&self.clipboard_origin(), &copies)
        {
            Ok(text) => self.object_clipboard_output = Some(text),
            Err(err) => self.fail(errors::file::error_message(&err)),
        }
    }

    /// Cut (#423): a copy, then the mark that turns the paste of that very
    /// text into a move.
    fn cut_objects_action(&mut self, ids: &[NodeId]) {
        self.cut_mark = None;
        self.consumed_cut = None;
        let targets = self.object_targets(ids);
        self.object_clipboard_output = None;
        self.copy_objects(&targets);
        if let Some(text) = self.object_clipboard_output.clone() {
            self.cut_mark = Some(CutMark {
                ids: targets,
                origin: self.clipboard_origin(),
                text,
            });
        }
    }

    /// Paste of the text of the last Cut into this project: moves the cut
    /// nodes into `parent` (#423). Provisional rules, each one isolated here:
    /// the cut folder itself selected (#391: beside it) moves nothing and keeps
    /// the mark; a destination inside a cut folder, or a name already taken
    /// there, is refused whole with a message; a successful move clears the
    /// mark.
    fn paste_cut_objects(&mut self, parent: NodeId, text: &str) {
        if self.cut_mark.is_none() {
            return;
        }
        let ids = self.cut_objects();
        if ids.is_empty() {
            self.cut_mark = None;
            return;
        }
        let Some(moving) = self.check_move_into(&ids, parent) else {
            return;
        };
        if let Some(mark) = self.cut_mark.take() {
            self.consumed_cut = Some((mark.origin, text.to_string()));
        }
        self.move_objects(&moving, parent, MovePlace::Inside);
    }

    /// The checks shared by the paste of a cut and the drop of a drag (#423,
    /// #425), so that the two cannot disagree: `Some(rows that change folder)`
    /// when the move may go ahead, `None` when it is refused. Moving onto itself
    /// is refused silently, a destination inside a moved folder or a name
    /// already taken in the destination with a message, the whole move at once.
    fn check_move_into(&mut self, ids: &[NodeId], parent: NodeId) -> Option<Vec<NodeId>> {
        if ids.contains(&parent) {
            return None;
        }
        let inside = self
            .tree()
            .ancestors(parent)
            .unwrap_or_default()
            .iter()
            .any(|ancestor| ids.contains(ancestor));
        if inside {
            self.fail(tr!("error-move-into-itself"));
            return None;
        }
        let moving: Vec<NodeId> = self
            .object_targets(ids)
            .into_iter()
            .filter(|id| {
                self.tree()
                    .node(*id)
                    .is_some_and(|node| node.parent() != Some(parent))
            })
            .collect();
        let existing: Vec<String> = self
            .tree()
            .children(parent)
            .unwrap_or_default()
            .iter()
            .filter_map(|id| self.tree().node(*id).map(|n| n.name().to_string()))
            .collect();
        let mut seen: Vec<String> = Vec::new();
        for id in &moving {
            let Some(name) = self.tree().node(*id).map(|n| n.name().to_string()) else {
                continue;
            };
            if existing
                .iter()
                .chain(seen.iter())
                .any(|other| same_name_ignoring_case(other, &name))
            {
                self.fail(tr!("error-move-name-taken", name = name));
                return None;
            }
            seen.push(name);
        }
        Some(moving)
    }

    /// Name of an object copy placed in `parent`: the original name when it
    /// is free there, otherwise `<base> copy N` (see [`unique_copy_name`]).
    fn next_object_copy_name(
        &self,
        parent: NodeId,
        origin: &str,
        taken: &[(NodeId, String)],
    ) -> String {
        let siblings: Vec<String> = self
            .tree()
            .children(parent)
            .unwrap_or_default()
            .iter()
            .filter_map(|id| self.tree().node(*id).map(|n| n.name().to_string()))
            .collect();
        unique_copy_name(origin, &copy_name_template, |name| {
            taken
                .iter()
                .all(|(at, other)| *at != parent || !same_name_ignoring_case(other, name))
                && siblings
                    .iter()
                    .all(|other| !same_name_ignoring_case(other, name))
        })
    }

    fn duplicate_objects(&mut self, ids: &[NodeId]) {
        let copies = self.capture_objects(ids);
        if copies.is_empty() {
            return;
        }
        self.insert_object_copies(copies, None, true);
    }

    fn paste_objects(&mut self, parent: NodeId, text: &str) {
        let (origin, copies) = match stokesforge_persistence::clipboard::decode_objects(text) {
            Ok(value) => value,
            Err(_) => {
                self.fail(tr!("object-clipboard-invalid"));
                return;
            }
        };
        let same_origin = origin == self.clipboard_origin();
        if same_origin
            && self
                .cut_mark
                .as_ref()
                .is_some_and(|mark| mark.origin == origin && mark.text == text)
        {
            self.paste_cut_objects(parent, text);
            return;
        }
        // Nothing left to paste: only retired objects (#785).
        if copies.is_empty() {
            return;
        }
        // A cut already pasted pastes once: the same text again does nothing.
        if same_origin
            && self
                .consumed_cut
                .as_ref()
                .is_some_and(|(consumed, done)| *consumed == origin && done == text)
        {
            return;
        }
        let copies = if same_origin {
            copies
        } else {
            copies.into_iter().map(NodeCopy::into_external).collect()
        };
        // Ctrl+V with the copied folder itself selected pastes the copy
        // beside it, not inside it (#391, C2); with any other folder
        // selected, inside that folder.
        let parent = if same_origin
            && copies
                .iter()
                .any(|copy| copy.root().id() == parent && copy.root().kind().is_folder())
        {
            self.tree().parent(parent).ok().flatten().unwrap_or(parent)
        } else {
            parent
        };
        self.insert_object_copies(copies, Some(parent), false);
    }

    fn insert_object_copies(
        &mut self,
        copies: Vec<NodeCopy>,
        parent: Option<NodeId>,
        duplicate: bool,
    ) {
        let kind = if duplicate {
            MacroKind::DuplicateObjects
        } else {
            MacroKind::PasteObjects
        };
        if self.handle.begin_macro(kind).is_err() {
            return;
        }
        // One command for the whole gesture, so that the copies read each
        // other (#391, S1); the macro only gives the history entry its label.
        let mut items: Vec<CopyInsertion> = Vec::new();
        let mut taken: Vec<(NodeId, String)> = Vec::new();
        let mut sources = Vec::new();
        // Per copy: the source nodes in prefix order and which folders were
        // manual, to give the new folders the same order mode (#425).
        let mut manual_sources: Vec<(Vec<NodeId>, Vec<NodeId>)> = Vec::new();
        for copy in copies {
            manual_sources.push((
                copy.nodes().iter().map(|n| n.id()).collect(),
                copy.manual_folders().to_vec(),
            ));
            let destination = parent
                .or(copy.root().parent())
                .unwrap_or(self.tree().root());
            let name = self.next_object_copy_name(destination, copy.root().name(), &taken);
            taken.push((destination, name.clone()));
            sources.push(copy.root().id());
            items.push(CopyInsertion {
                parent: destination,
                copy,
                name,
            });
        }
        let placed: Vec<(NodeId, String)> = items
            .iter()
            .map(|item| (item.parent, item.name.clone()))
            .collect();
        if let Err(err) = self.handle.execute(Command::InsertCopies { items }) {
            let _ = self.handle.abort_macro();
            self.refresh();
            self.fail(errors::session::error_message(&err));
            return;
        }
        self.refresh();
        let mut created = Vec::new();
        let mut manual_new: Vec<NodeId> = Vec::new();
        for ((source, (destination, name)), (nodes, manual)) in
            sources.into_iter().zip(placed).zip(manual_sources)
        {
            if let Some(id) = self
                .tree()
                .children(destination)
                .unwrap_or_default()
                .iter()
                .find(|id| {
                    self.tree()
                        .node(**id)
                        .is_some_and(|node| node.name() == name)
                })
            {
                created.push((source, *id, duplicate));
                if !manual.is_empty() {
                    // Same shape, same prefix order: the n-th new node is the
                    // copy of the n-th source node.
                    let new_nodes = self.tree().walk(*id).unwrap_or_default();
                    manual_new.extend(
                        nodes
                            .iter()
                            .zip(new_nodes)
                            .filter(|(old, _)| manual.contains(old))
                            .map(|(_, new)| new),
                    );
                }
            }
        }
        for folder in manual_new {
            if let Err(err) = self.handle.execute(Command::SetFolderOrder {
                folder,
                manual: true,
            }) {
                let _ = self.handle.abort_macro();
                self.refresh();
                self.fail(errors::session::error_message(&err));
                return;
            }
        }
        if let Err(err) = self.handle.end_macro() {
            self.fail(errors::session::error_message(&err));
        } else {
            self.copied_objects.extend(created);
            self.notice(history_text(&HistoryLabel::Macro(kind)));
        }
        self.refresh();
    }

    /// Deletes without confirmation (S-F3, #229): a single Ctrl+Z gives it all
    /// back. The message names the remaining graphs that used the data.
    fn delete_objects(&mut self, ids: &[NodeId]) {
        let targets = self.object_targets(ids);
        if targets.is_empty() {
            return;
        }
        let users = self.object_users(&targets);
        let readers = self.column_users_before(&targets);
        let commands = targets
            .into_iter()
            .map(|id| Command::RemoveNode { id })
            .collect();
        self.execute_object_group(MacroKind::DeleteObjects, commands);
        if !users.is_empty() && !self.gesture_failed() {
            self.notice(tr!("object-delete-used", graphs = users.join(", ")));
        }
        self.open_column_use(readers);
    }

    /// The rows of `ids` that can move, in the order the Project Manager shows them.
    fn targets_in_displayed_order(&self, ids: &[NodeId]) -> Vec<NodeId> {
        let targets = self.object_targets(ids);
        let tree = self.tree();
        let mut order = Vec::new();
        let mut stack = vec![tree.root()];
        while let Some(folder) = stack.pop() {
            let children = tree.displayed_children(folder).unwrap_or_default();
            for id in children.iter().rev() {
                stack.push(*id);
            }
            if folder != tree.root() {
                order.push(folder);
            }
        }
        let mut sorted: Vec<NodeId> = targets.clone();
        sorted.sort_by_key(|id| order.iter().position(|o| o == id).unwrap_or(usize::MAX));
        sorted
    }

    /// Moves `ids` into `parent` (already checked). `Inside` appends the rows
    /// that change folder. An insertion (`Before`, `AtEnd`) puts the folder in
    /// manual order, then makes its model order the order shown with the rows
    /// inserted: one group, so one Ctrl+Z gives back both the flag and the order
    /// (#425). Does nothing when the result is what the folder already shows.
    fn move_objects(&mut self, ids: &[NodeId], parent: NodeId, place: MovePlace) {
        let targets = self.targets_in_displayed_order(ids);
        let tree = Arc::clone(self.tree());
        let current = tree.children(parent).unwrap_or_default().to_vec();
        let commands: Vec<Command> =
            match place {
                MovePlace::Inside => targets
                    .into_iter()
                    .filter(|id| tree.node(*id).is_some_and(|n| n.parent() != Some(parent)))
                    .enumerate()
                    .map(|(offset, id)| Command::Move {
                        id,
                        new_parent: parent,
                        index: current.len() + offset,
                    })
                    .collect(),
                MovePlace::Before(_) | MovePlace::AtEnd => {
                    let manual = tree.is_manual_order(parent);
                    let displayed = tree.displayed_children(parent).unwrap_or_default();
                    let wanted = final_order(&displayed, &targets, place);
                    let from_elsewhere = targets.iter().any(|id| !current.contains(id));
                    let unchanged = if manual { &current } else { &displayed };
                    if !from_elsewhere && wanted == *unchanged {
                        return;
                    }
                    let mut commands = Vec::new();
                    if !manual {
                        commands.push(Command::SetFolderOrder {
                            folder: parent,
                            manual: true,
                        });
                    }
                    commands.extend(plan_moves(&current, &wanted).into_iter().map(
                        |(id, index)| Command::Move {
                            id,
                            new_parent: parent,
                            index,
                        },
                    ));
                    commands
                }
            };
        self.execute_object_group(MacroKind::MoveObjects, commands);
    }

    /// Puts a folder back in automatic order (#425). The model order is not
    /// touched: the folder is only shown sorted again.
    fn sort_folder(&mut self, folder: NodeId) {
        if self.tree().is_manual_order(folder) {
            self.execute(Command::SetFolderOrder {
                folder,
                manual: false,
            });
        }
    }

    fn execute_object_group(&mut self, kind: MacroKind, commands: Vec<Command>) {
        if commands.is_empty() || self.handle.begin_macro(kind).is_err() {
            return;
        }
        for command in commands {
            if let Err(err) = self.handle.execute(command) {
                let _ = self.handle.abort_macro();
                self.refresh();
                self.fail(errors::session::error_message(&err));
                return;
            }
        }
        if let Err(err) = self.handle.end_macro() {
            self.fail(errors::session::error_message(&err));
        } else {
            self.notice(history_text(&HistoryLabel::Macro(kind)));
        }
        self.refresh();
    }

    /// Sheet whose tab is being renamed.
    pub fn renaming_sheet(&self) -> Option<NodeId> {
        self.renaming_sheet
    }

    /// The last sheet of a workbook cannot be deleted.
    pub fn can_delete_sheet(&self, sheet: NodeId) -> bool {
        self.sheet_book(sheet)
            .is_some_and(|book| self.worksheets_of(book).len() > 1)
    }

    /// Names of the graphs that plot at least one column of `sheet`.
    pub fn sheet_users(&self, sheet: NodeId) -> Vec<String> {
        let tree = &self.snapshot.tree;
        let Some(node) = tree.node(sheet) else {
            return Vec::new();
        };
        let columns = node.children();
        tree.walk_all()
            .into_iter()
            .filter_map(|id| tree.node(id))
            .filter(|node| match node.kind() {
                NodeKind::Graph { spec, .. } => columns.iter().any(|c| spec.references(*c)),
                _ => false,
            })
            .map(|node| node.name().to_string())
            .collect()
    }

    /// Parent workbook of `sheet`, if it is indeed one.
    fn sheet_book(&self, sheet: NodeId) -> Option<NodeId> {
        let node = self.snapshot.tree.node(sheet)?;
        node.kind().is_worksheet().then(|| node.parent()).flatten()
    }

    fn begin_rename_sheet(&mut self, sheet: NodeId) {
        if self.sheet_book(sheet).is_none() {
            self.fail(tr!("sheet-invalid", id = sheet.to_string()));
            return;
        }
        self.select_sheet(sheet);
        self.renaming_sheet = Some(sheet);
    }

    fn commit_rename_sheet(&mut self, sheet: NodeId, name: &str) {
        self.renaming_sheet = None;
        let Some(book) = self.sheet_book(sheet) else {
            return;
        };
        let name = name.trim();
        let current = self
            .snapshot
            .tree
            .node(sheet)
            .map(|node| node.name().to_string())
            .unwrap_or_default();
        if name == current {
            return;
        }
        // The sibling rule of the model (#494): case and `ᵀ` read as `T`; the
        // message names the sheet that holds the name.
        let taken = self
            .worksheets_of(book)
            .into_iter()
            .find(|(id, other)| {
                *id != sheet && stokesforge_core::same_name_ignoring_case(other, name)
            })
            .map(|(_, other)| other);
        if name.is_empty() {
            self.fail(tr!("sheet-rename-empty", name = current));
        } else if let Some(taken) = taken {
            self.fail(tr!("sheet-rename-taken", name = taken, old = current));
        } else {
            self.execute(Command::Rename {
                id: sheet,
                name: name.to_string(),
            });
        }
    }

    fn duplicate_sheet(&mut self, sheet: NodeId) {
        let Some(book) = self.sheet_book(sheet) else {
            self.fail(tr!("sheet-invalid", id = sheet.to_string()));
            return;
        };
        let origin = self
            .snapshot
            .tree
            .node(sheet)
            .map(|node| node.name().to_string())
            .unwrap_or_default();
        let existing = self.worksheets_of(book);
        // The origin is in the book, so its own name is never free here.
        let name = unique_copy_name(&origin, &copy_name_template, |candidate| {
            existing
                .iter()
                .all(|(_, other)| !same_name_ignoring_case(other, candidate))
        });
        let before: Vec<NodeId> = existing.iter().map(|(id, _)| *id).collect();
        self.execute(Command::DuplicateWorksheet { sheet, name });
        let copy = self
            .worksheets_of(book)
            .into_iter()
            .map(|(id, _)| id)
            .find(|id| !before.contains(id));
        if let Some(copy) = copy {
            self.select_sheet(copy);
        }
    }

    /// Voir [`Action::DeleteSheet`].
    fn delete_sheet(&mut self, sheet: NodeId) {
        if self.sheet_book(sheet).is_none() {
            self.fail(tr!("sheet-invalid", id = sheet.to_string()));
        } else if !self.can_delete_sheet(sheet) {
            self.fail(tr!("sheet-delete-last"));
        } else {
            let users = self.sheet_users(sheet);
            // The readers of its columns, computed on the tree from before
            // (#306, #403: a formula of another sheet reads them too).
            let readers = self.column_users_before(&[sheet]);
            self.editing = None;
            self.execute(Command::RemoveNode { id: sheet });
            if !users.is_empty() && !self.gesture_failed() {
                self.notice(tr!("sheet-delete-used", graphs = users.join(", ")));
            }
            self.open_column_use(readers);
        }
    }

    /// Returns `true` if the input was accepted (including a no-op because the
    /// text did not change), `false` only on a validation failure (unknown
    /// column, unparsable numeric text); this is what
    /// [`AppState::commit_cell_and_advance`] uses to decide whether Enter
    /// should add a row.
    fn commit_cell(&mut self, column: NodeId, row: usize, text: String) -> bool {
        // B6 + A9 (option 1, `guide-de-correction-robustesse.md` §F5): a
        // single fix for two anomalies: if the validated text is exactly the
        // one already displayed, nothing was typed, and no command is
        // dispatched. Without this early exit, passing through a cell without
        // typing a keystroke still wrote (B6: revision, column version and
        // history entry for nothing), and an empty string that is present
        // (`Text(Some(""))`, displayed "" like `Text(None)`) was rewritten as
        // an absent value at the slightest pass-through (A9): an input cell
        // never tells the two apart on input. Comparing with the displayed
        // text avoids both without introducing a new convention: the case
        // where the user retypes the same thing never needs to write.
        if text == self.cell_text(column, row) {
            return true;
        }
        let Some(kind) = self
            .snapshot
            .tree
            .node(column)
            .and_then(Node::as_column)
            .map(Column::column_type)
        else {
            self.fail(tr!("error-column-gone"));
            return false;
        };
        // #429: a number that an f64 cannot hold is refused, nothing is written
        // (the grid keeps the cell open with the same sentence).
        if let Some(error) = self.cell_entry_range_error(column, row, &text) {
            self.fail(errors::number::error_message(&error));
            return false;
        }
        // An input that does not fit the column type no longer makes it fail:
        // it **widens** the column to `ColumnType::Mixed`, through
        // `Command::SetCellsPromoting`, which groups the conversion and the
        // write in a single history entry. Typing "n/a" under a column of
        // measurements is the usual gesture of a lab notebook; refusing it
        // forced retyping the whole column as text, hence making everything
        // else untraceable.
        // The single rule for typed text (`ValueBlock::from_texts`, #258): the
        // same as paste. A text that does not fit a numeric column returns a
        // text block, and `SetCellsPromoting` then widens the column to
        // `Mixed` to hold it; an empty box is a missing value, not zero (the
        // way to clear a cell).
        let (values, promoting) = ValueBlock::from_texts(kind, &[text.as_str()]);
        self.execute(if promoting {
            Command::SetCellsPromoting {
                column,
                start: row,
                values,
                expected_version: None,
            }
        } else {
            Command::SetCells {
                column,
                start: row,
                values,
                expected_version: None,
            }
        });
        // A mixed column whose present values all turned out numeric converts
        // itself to numeric, the counterpart of the opposite direction already
        // handled above (`SetCellsPromoting`: a numeric column that receives
        // text widens to `Mixed`). There is no homogeneous `Text` type left to
        // promote: it is now a mixed column, filled cell by cell, that can end
        // up entirely numeric without any of its cells ever having been
        // explicitly "number", typically after fixing an "n/a" left as the
        // only non-numeric value.
        // Not after a refused write: the conversion would say a success next to the
        // error.
        if kind == ColumnType::Mixed && !self.gesture_failed() {
            self.auto_promote_mixed_column_if_all_numeric(column);
        }
        // Discreet notice (#311, S-R6): "1,234" is read as 1.234, not one
        // thousand two hundred thirty-four. Only for a Numeric or Mixed cell input that
        // succeeded.
        if matches!(kind, ColumnType::Numeric | ColumnType::Mixed)
            && !self.gesture_failed()
            && stokesforge_core::number_format::looks_like_thousands_separator(&text)
        {
            if let Some(value) = stokesforge_core::number_format::parse_input(&text) {
                self.notice(tr!(
                    "status-cell-decimal-comma",
                    text = text.trim().to_string(),
                    value = stokesforge_core::number_format::format_exact(value)
                ));
            }
        }
        true
    }

    /// Converts `column` (assumed `Mixed`) to `Numeric` if all its present
    /// cells are numbers; see the call in [`AppState::commit_cell`] and, for
    /// paste (#258), [`AppState::execute_pasted_cells`].
    fn auto_promote_mixed_column_if_all_numeric(&mut self, column: NodeId) {
        let Some(col) = self.snapshot.tree.node(column).and_then(Node::as_column) else {
            return;
        };
        if column_all_numeric_after(col, None) {
            self.execute(Command::SetColumnType {
                column,
                column_type: ColumnType::Numeric,
            });
        }
    }

    /// Validates a cell input then, if it was accepted, moves the cursor to the
    /// row below in the same column: Enter in a cell. It never adds a row by
    /// itself. On the last data row the cursor lands on the entry row
    /// ([`AppState::entry_row`]); a commit made *in* the entry row creates the
    /// row (`SetCells`) and the cursor lands on the new entry row. Unchanged
    /// text on the entry row writes nothing and the cursor stays there. A
    /// refused commit (read-only formula column…) leaves the cursor where it was.
    fn commit_cell_and_advance(&mut self, column: NodeId, row: usize, text: String, sheet: NodeId) {
        // Nothing typed is not a refusal; a write that the actor refused (read-only
        // formula column…) leaves `applied_revision` where it was.
        let unchanged = text == self.cell_text(column, row);
        let revision = self.applied_revision;
        if self.commit_cell(column, row, text) && (unchanged || self.applied_revision > revision) {
            let target = (row + 1).min(self.entry_row(sheet));
            self.select_cell(sheet, column, target);
        }
    }

    /// Clears the content of the selected cells or header fields of `sheet`
    /// (never both at once, a selection no longer mixes the two; see the head
    /// doc of [`crate::selection`]), without shifting what follows
    /// (Backspace/Ctrl+X): a single `Command::SetCells` per touched column for
    /// a data selection, one `Command::SetColumnMeta` (via
    /// [`AppState::set_column_meta_field`]) per touched field for a header
    /// selection (see
    /// [`crate::selection::Selection::cleared_header_fields`]). Everything is
    /// grouped in a single history entry as soon as more than one operation
    /// is involved (`History::begin_macro`/`end_macro`), so that undo restores
    /// everything at once.
    fn clear_selected_cells(&mut self, sheet: NodeId) {
        let Some(selection) = self.selection.get(&sheet) else {
            return;
        };
        let tree = &self.snapshot.tree;
        let ranges = selection.clear_ranges(tree, sheet);
        let header_fields = selection.cleared_header_fields(tree, sheet);
        if ranges.is_empty() && header_fields.is_empty() {
            return;
        }
        let grouped = ranges.len() + header_fields.len() > 1;
        if grouped && self.handle.begin_macro(MacroKind::ClearSelection).is_err() {
            self.fail(tr!("error-clear-group"));
            return;
        }
        for (column, start, count) in ranges {
            let Some(kind) = self
                .snapshot
                .tree
                .node(column)
                .and_then(Node::as_column)
                .map(Column::column_type)
            else {
                continue;
            };
            self.execute(Command::SetCells {
                column,
                start,
                values: ValueBlock::missing_for(kind, count),
                expected_version: None,
            });
        }
        for (column, field) in header_fields {
            let tree = Arc::clone(&self.snapshot.tree);
            self.set_column_meta_field(column, |meta| {
                // An empty text is always accepted.
                let _ = field.write_text(&tree, column, meta, String::new());
            });
        }
        if grouped {
            self.end_grouped_macro();
        }
    }

    /// Reacts to a press on Delete in two steps; see [`AppState::
    /// delete_repeat`] for the state that carries the memory of a previous
    /// press. The first press on a selection clears the boxes
    /// ([`Action::ClearSelectedCells`], like Backspace); the second,
    /// *only* if it targets exactly the same selection of the same sheet with
    /// no other grid mutation slipped in between (see [`AppState::
    /// forget_delete_repeat`]), deletes for good
    /// ([`Action::DeleteSelectedCells`]) and shifts what follows; never both
    /// on the first press, so as never to shift data out of a spreadsheet
    /// habit where Delete clears without shifting. `None` if `sheet` has no
    /// selection: nothing to do.
    pub fn consume_delete_key(&mut self, sheet: NodeId) -> Option<Action> {
        let selection = self.selection.get(&sheet)?.clone();
        if self.delete_repeat.as_ref() == Some(&(sheet, selection.clone())) {
            self.delete_repeat = None;
            Some(Action::DeleteSelectedCells { sheet })
        } else {
            self.delete_repeat = Some((sheet, selection));
            Some(Action::ClearSelectedCells { sheet })
        }
    }

    /// Forgets a possible double press on Delete in progress for `sheet`; to
    /// call before any other grid mutation that could slip in between the two
    /// steps of [`AppState::consume_delete_key`] (Cut, Backspace, paste...), so
    /// that a following press on Delete starts again at the first step (clear)
    /// rather than deleting by surprise on a selection that has not changed
    /// but whose content has moved in the meantime.
    pub fn forget_delete_repeat(&mut self, sheet: NodeId) {
        if matches!(&self.delete_repeat, Some((s, _)) if *s == sheet) {
            self.delete_repeat = None;
        }
    }

    /// Clears the content of the selected cells of `sheet` **and** moves up
    /// the following cells of each touched column, independently (Delete
    /// key): a single `Command::DeleteCells`, already multi-column.
    ///
    /// On a selection entirely in the header, there is nothing to move up (a
    /// field is not repeated per row, see
    /// [`crate::selection::Selection::delete_at_count`]): Delete clears the
    /// fields there, like Backspace. Without that, the key would stay without
    /// effect in the header, whereas it cleared the field there before the
    /// unification of the keyboard block.
    fn delete_selected_cells(&mut self, sheet: NodeId) {
        let Some(selection) = self.selection.get(&sheet) else {
            return;
        };
        if selection.is_columns() {
            let columns = selection.columns(&self.snapshot.tree, sheet);
            self.delete_columns(&columns);
            return;
        }
        let (columns, at, count) = selection.delete_at_count(&self.snapshot.tree, sheet);
        if columns.is_empty() || count == 0 {
            self.clear_selected_cells(sheet);
            return;
        }
        // The followed transposed sheets that lose their data, on the tree from
        // before (#773).
        let shifted = column_use::shifted_rows(&self.snapshot.tree, sheet, &columns, at);
        self.execute(Command::DeleteCells { columns, at, count });
        self.open_row_shift(shifted);
    }

    /// See [`Action::MoveColumns`]: the sequence of `Command::Move` computed
    /// by [`crate::column_move::plan`], a single `execute` for one column, a
    /// `MoveColumns` macro for several. Neither `column_users_before` nor
    /// `open_column_use`: a move does not change what a calculation reads
    /// (formulas and analyses designate their columns by identifier).
    fn move_columns(
        &mut self,
        sheet: NodeId,
        columns: &[NodeId],
        to: crate::column_move::ColumnMove,
    ) {
        let order: Vec<NodeId> = self
            .visible_columns(sheet)
            .into_iter()
            .map(|(id, _, _)| id)
            .collect();
        let children: Vec<NodeId> = self
            .snapshot
            .tree
            .children(sheet)
            .map(<[NodeId]>::to_vec)
            .unwrap_or_default();
        let Some(steps) = crate::column_move::plan(&children, &order, columns, to) else {
            return;
        };
        let moved = columns.iter().filter(|id| order.contains(id)).count();
        let step_command = |step: crate::column_move::MoveStep| Command::Move {
            id: step.id,
            new_parent: sheet,
            index: step.index,
        };
        if moved <= 1 {
            for step in steps {
                self.execute(step_command(step));
            }
            return;
        }
        if self.handle.begin_macro(MacroKind::MoveColumns).is_err() {
            self.fail(tr!("error-columns-group"));
            return;
        }
        for step in steps {
            self.execute(step_command(step));
        }
        self.end_grouped_macro();
    }

    /// Removes whole columns from their sheet ("Delete" menu of the column
    /// letters, Delete as a second press on a range of columns): one
    /// `Command::DeleteColumn` per column, grouped so that a single Undo gives
    /// them all back. The series that cited them stay plotted in grey
    /// (invariant 10), nothing else to clean.
    fn delete_columns(&mut self, columns: &[NodeId]) {
        // The list of readers is computed on the tree from before (#306).
        let users = self.column_users_before(columns);
        match columns {
            [] => {}
            [column] => self.execute(Command::DeleteColumn { column: *column }),
            _ => {
                if self.handle.begin_macro(MacroKind::DeleteColumns).is_err() {
                    self.fail(tr!("error-columns-group"));
                    return;
                }
                for &column in columns {
                    self.execute(Command::DeleteColumn { column });
                }
                self.end_grouped_macro();
            }
        }
        self.open_column_use(users);
    }

    /// Pastes `text` from the anchor of the current selection of `sheet`:
    /// Ctrl+V ([`Action::Paste`]). Replays [`AppState::grid_clipboard`] if
    /// `text` is exactly what [`AppState::copy_selection`]/
    /// [`AppState::copy_full_columns`] last pushed to the system clipboard
    /// ([`AppState::clipboard_text`]); otherwise `text` is an external text,
    /// rebuilt into a [`GridClipboard`] by [`external_clipboard_from_text`].
    /// See [`AppState::apply_paste`] for the full behavior matrix.
    fn paste(&mut self, sheet: NodeId, text: String) {
        let Some((anchor, clipboard, external)) = self.paste_source(sheet, &text) else {
            return;
        };
        if external {
            if let Some(error) = self.external_paste_range_error(sheet, anchor, &clipboard) {
                self.fail(errors::number::paste_error_message(&error));
                return;
            }
        }
        self.apply_paste(sheet, anchor, &clipboard, false);
    }

    /// What a paste reads: the anchor of the selection and the block to paste,
    /// and whether it is an **external** text (not our own copy). `None`, with
    /// the message said, if the target is ambiguous, the text is an object
    /// clipboard or nothing is selected. Shared by [`AppState::paste`] and
    /// [`AppState::paste_transposed`].
    fn paste_source(
        &mut self,
        sheet: NodeId,
        text: &str,
    ) -> Option<(GridCursor, GridClipboard, bool)> {
        if !self.paste_target_is_unambiguous(sheet) {
            return None;
        }
        if stokesforge_persistence::clipboard::is_object_clipboard(text) {
            self.fail(tr!("object-clipboard-use-manager"));
            return None;
        }
        let anchor = self
            .selection
            .get(&sheet)
            .and_then(|selection| selection.anchor(&self.snapshot.tree, sheet));
        let Some(anchor) = anchor else {
            self.fail(tr!("error-paste-no-cell"));
            return None;
        };
        let internal = if self.clipboard_text.as_deref() == Some(text) {
            self.grid_clipboard.clone()
        } else {
            None
        };
        let external = internal.is_none();
        let clipboard = internal.unwrap_or_else(|| external_clipboard_from_text(text));
        Some((anchor, clipboard, external))
    }

    /// Paste Transposed ([`Action::PasteTransposed`], #495): the block of
    /// [`AppState::paste_source`] rotated a quarter turn
    /// ([`transposed_clipboard`]), then pasted like Paste from the anchor
    /// (columns created beyond the edge, one undo step). On an x' cell, the
    /// first row of the block goes into the x' of the successive columns.
    fn paste_transposed(&mut self, sheet: NodeId, text: String) {
        let Some((anchor, clipboard, external)) = self.paste_source(sheet, &text) else {
            return;
        };
        // Header rows other than x' have no place once transposed.
        let dropped_rows = match &clipboard {
            GridClipboard::Relative(RelativeCopy::HeaderFields { start, rows }) => {
                rows.len() - usize::from(*start == HeaderField::XPrime && !rows.is_empty())
            }
            _ => 0,
        };
        let Some(transposed) = transposed_clipboard(&clipboard) else {
            self.notice(tr!("status-paste-transposed-nothing"));
            return;
        };
        if external {
            if let Some(error) = self.external_paste_range_error(sheet, anchor, &transposed) {
                self.fail(errors::number::paste_error_message(&error));
                return;
            }
        }
        // An x' anchor takes the first row: the one branch of `apply_paste`.
        self.apply_paste(sheet, anchor, &transposed, false);
        if dropped_rows > 0 {
            self.warn(tr!(
                "status-paste-header-rows-dropped",
                count = dropped_rows
            ));
        }
    }

    /// Transposed paste anchored on an x' cell: the first row of `rows` goes
    /// into the x' of the successive columns from `anchor_column`, creating
    /// the missing ones like any paste; a cell that is not a number is refused
    /// by itself (red message), an empty one clears x'; the other rows are
    /// dropped and counted as fields.
    fn paste_x_prime_row(&mut self, sheet: NodeId, anchor_column: NodeId, rows: &[Vec<String>]) {
        let Some(first) = rows.first() else {
            return;
        };
        let order = self.column_order(sheet);
        let Some(position) = order.iter().position(|&id| id == anchor_column) else {
            self.fail(tr!("error-column-gone"));
            return;
        };
        let order_from_anchor = &order[position..];
        let created = Self::plan_paste_columns(order_from_anchor.len(), first.len());
        let grouped = first.len() > 1 || created > 0;
        if grouped && self.handle.begin_macro(MacroKind::PasteCells).is_err() {
            self.fail(tr!("error-paste-group"));
            return;
        }
        let targets = self.paste_targets(sheet, order_from_anchor, first.len(), created);
        for (&column, text) in targets.iter().zip(first) {
            let _ = self.paste_header_text(column, HeaderField::XPrime, text.clone());
        }
        if grouped {
            self.end_grouped_macro();
        }
        self.notice_columns_added(created);
        self.warn_dropped(rows.len() - 1);
    }

    /// The first number of an **external** text paste that a column reading
    /// numbers cannot hold (#429, S1), in reading order; `None` when the block
    /// is fine. Scans the whole block before any write, so a refusal pastes
    /// nothing, creates no row and leaves no history entry. A paste of
    /// StokesForge's own clipboard never comes here (its texts are stored
    /// values), nor does a header field paste.
    fn external_paste_range_error(
        &self,
        sheet: NodeId,
        anchor: GridCursor,
        clipboard: &GridClipboard,
    ) -> Option<errors::number::PasteOutOfRange> {
        let GridCursor::Data(anchor_column, anchor_row) = anchor else {
            return None;
        };
        let single;
        let rows: Vec<&[String]> = match clipboard {
            GridClipboard::Text(text) => {
                single = [text.clone()];
                vec![&single[..]]
            }
            GridClipboard::Relative(RelativeCopy::DataRows { rows, .. }) => {
                rows.iter().map(Vec::as_slice).collect()
            }
            _ => return None,
        };
        let order = self.column_order(sheet);
        let first = order.iter().position(|&id| id == anchor_column)?;
        for (i, row) in rows.iter().enumerate() {
            for (offset, text) in row.iter().enumerate() {
                // Columns beyond the sheet are created by the paste (Numeric,
                // #495), up to the cap; the rest is dropped.
                let kind = match order.get(first + offset) {
                    Some(&column) => {
                        let Some(kind) = self
                            .snapshot
                            .tree
                            .node(column)
                            .and_then(Node::as_column)
                            .map(Column::column_type)
                        else {
                            continue;
                        };
                        kind
                    }
                    None => ColumnType::Numeric,
                };
                if text.trim().is_empty()
                    || (kind == ColumnType::DateTime
                        && stokesforge_core::datetime::parse_datetime(text.trim()).is_some())
                {
                    continue;
                }
                if let Err(number) = stokesforge_core::number_format::check_range(text) {
                    return Some(errors::number::PasteOutOfRange {
                        number,
                        row: anchor_row + i + 1,
                    });
                }
            }
        }
        None
    }

    /// False, with a status message, if the selection of `sheet` is
    /// non-contiguous (#159): a paste then has no unambiguous target.
    fn paste_target_is_unambiguous(&mut self, sheet: NodeId) -> bool {
        let contiguous = self
            .selection
            .get(&sheet)
            .is_none_or(|selection| selection.is_contiguous(&self.snapshot.tree, sheet));
        if !contiguous {
            self.fail(tr!("status-paste-non-contiguous"));
        }
        contiguous
    }

    /// Pastes in absolute position from [`AppState::grid_clipboard`]:
    /// Ctrl+Shift+V ([`Action::PasteAbsolute`]), which never has a text of its
    /// own (see the doc of the action). No effect if nothing has been copied
    /// yet in this session: an external text has no original rank to replay.
    fn paste_absolute(&mut self, sheet: NodeId) {
        if !self.paste_target_is_unambiguous(sheet) {
            return;
        }
        let Some(selection) = self.selection.get(&sheet) else {
            self.fail(tr!("error-paste-no-cell"));
            return;
        };
        let Some(anchor) = selection.anchor(&self.snapshot.tree, sheet) else {
            self.fail(tr!("error-paste-no-cell"));
            return;
        };
        let Some(clipboard) = self.grid_clipboard.clone() else {
            self.notice(tr!("status-paste-absolute-empty"));
            return;
        };
        self.apply_paste(sheet, anchor, &clipboard, true);
    }

    /// Core of paste, shared by [`AppState::paste`] (`absolute: false`) and
    /// [`AppState::paste_absolute`] (`absolute: true`); the full behavior
    /// matrix (copy/paste section at the head of this module):
    ///
    /// - [`GridClipboard::Text`] is written into the anchored box, whatever it
    ///   is (header field or data cell); `absolute` makes no sense for a
    ///   single box, ignored;
    /// - [`GridClipboard::Relative`] shifts onto the anchor if it is of the
    ///   same kind (fields on a field, data on a cell); nothing is pasted if
    ///   the anchor is of the other kind; in absolute, each row falls back on
    ///   its original rank rather than on the anchor;
    /// - [`GridClipboard::FullColumns`] pastes the header from the field
    ///   anchored field (nothing above) and the body without shifting if the
    ///   anchor is a field; drops the header and shifts the body onto the
    ///   anchor if it is a cell, except a Formulas copy (some column carries a
    ///   formula), which on a cell, entry row included, acts as on the
    ///   Formula field of that column (#432); in absolute, everything falls
    ///   back on its original rank whatever the anchor.
    ///
    /// Paste of data rows (#311): an **absent** box (shorter row) keeps the
    /// existing value, a present and empty box is a missing value; columns
    /// copied beyond the sheet are dropped, the status gives their number.
    ///
    /// A formula column naturally refuses the write of data
    /// (`CoreError::FormulaColumnReadOnly`): reported by the status, without
    /// blocking the other columns already pasted. A full-column paste does not
    /// try it on the columns whose formula it has just written, kept or not
    /// (#432, #433). A pasted formula that cannot be read is **kept** like a
    /// typed one, through the same write (`AppState::write_formula_text`, `formula_entry::read`: comma range rewritten and orange too): framed,
    /// the column emptied, the status bar names the columns that do not compute
    /// and the reason of the first; only `pyst` is strict. A paste that touches several
    /// columns or several fields stays grouped in a single history entry.
    fn apply_paste(
        &mut self,
        sheet: NodeId,
        anchor: GridCursor,
        clipboard: &GridClipboard,
        absolute: bool,
    ) {
        // The x' row is a row of values (#495): a data block on an x' cell
        // fills the x' of the successive columns; a header copy that holds the
        // x' row, pasted on a data cell, writes that row as data and drops the
        // other header rows with a notice. Paste in Place keeps its ranks.
        if !absolute {
            match (clipboard, anchor) {
                (
                    GridClipboard::Relative(RelativeCopy::DataRows { rows, .. }),
                    GridCursor::Header(column, HeaderField::XPrime),
                ) => return self.paste_x_prime_row(sheet, column, rows),
                (
                    GridClipboard::Relative(RelativeCopy::HeaderFields {
                        start: HeaderField::XPrime,
                        rows,
                    }),
                    GridCursor::Data(..),
                ) if !rows.is_empty() => {
                    let as_data = GridClipboard::Relative(RelativeCopy::DataRows {
                        start: 0,
                        rows: vec![rows[0].clone()],
                    });
                    self.apply_paste(sheet, anchor, &as_data, false);
                    let dropped = rows.len() - 1;
                    if dropped > 0 {
                        self.warn(tr!("status-paste-header-rows-dropped", count = dropped));
                    }
                    return;
                }
                _ => {}
            }
        }
        let order = self.column_order(sheet);
        let anchor_column = grid_cursor_column(anchor);
        let Some(anchor_index) = order.iter().position(|&id| id == anchor_column) else {
            self.fail(tr!("error-column-gone"));
            return;
        };
        let order_from_anchor = &order[anchor_index..];
        match clipboard {
            GridClipboard::Text(text) => self.paste_single_value(anchor, text),
            GridClipboard::Relative(relative) => {
                self.paste_relative(sheet, anchor, order_from_anchor, relative, absolute)
            }
            GridClipboard::FullColumns(columns) => {
                self.paste_full_columns(sheet, anchor, order_from_anchor, columns, absolute)
            }
        }
    }

    /// [`GridClipboard::Text`]: writes `text` into the anchored box, header
    /// field or data cell depending on `anchor`; a single command, never
    /// grouped (a single field/cell touched).
    fn paste_single_value(&mut self, anchor: GridCursor, text: &str) {
        match anchor {
            GridCursor::Header(column, field) => {
                let refusal = self.paste_header_text(column, field, text.to_string());
                let refusals: Vec<(NodeId, String)> =
                    refusal.map(|reason| (column, reason)).into_iter().collect();
                self.fail_formula_paste(&refusals);
            }
            GridCursor::Data(column, row) => {
                let Some(kind) = self
                    .snapshot
                    .tree
                    .node(column)
                    .and_then(Node::as_column)
                    .map(Column::column_type)
                else {
                    return;
                };
                let (values, promoting) =
                    value_block_from_tsv_column(kind, &[vec![text.to_string()]], 0);
                self.execute_pasted_cells(column, row, values, promoting, kind, false);
            }
        }
    }

    /// Writes a block of pasted cells from [`value_block_from_tsv_column`]:
    /// `Command::SetCellsPromoting` rather than `Command::SetCells` when
    /// `promoting` asks to widen the column to `Mixed` (see the doc of
    /// [`value_block_from_tsv_column`]), otherwise the same strict command as
    /// before. Shared by the three paste points into data cells
    /// ([`AppState::paste_single_value`], [`AppState::
    /// paste_relative`], [`AppState::paste_full_columns`]).
    ///
    /// `kind` is the type of the column **before** the paste. If it was
    /// `Mixed` and all its present boxes are numbers after the write, it goes
    /// back to `Numeric` (#258), as after an input
    /// (`Command::SetColumnType`, invariant 1). A paste stays **one** history
    /// entry (invariant 8): `grouped` says that a `PasteCells` macro is
    /// already open by the caller, the re-promotion slips into it before it
    /// closes; otherwise, a macro of its own is opened only if a re-promotion
    /// will happen (a simple paste stays a simple entry).
    fn execute_pasted_cells(
        &mut self,
        column: NodeId,
        start: usize,
        values: ValueBlock,
        promoting: bool,
        kind: ColumnType,
        grouped: bool,
    ) {
        let repromote = kind == ColumnType::Mixed
            && self
                .snapshot
                .tree
                .node(column)
                .and_then(Node::as_column)
                .is_some_and(|col| column_all_numeric_after(col, Some((start, &values))));
        let own_macro = repromote && !grouped;
        if own_macro && self.handle.begin_macro(MacroKind::PasteCells).is_err() {
            self.fail(tr!("error-paste-group"));
            return;
        }
        self.execute(if promoting {
            Command::SetCellsPromoting {
                column,
                start,
                values,
                expected_version: None,
            }
        } else {
            Command::SetCells {
                column,
                start,
                values,
                expected_version: None,
            }
        });
        // A refused write (formula column) is followed by no conversion.
        if repromote && !self.gesture_failed() {
            self.auto_promote_mixed_column_if_all_numeric(column);
        }
        if own_macro {
            self.end_grouped_macro();
        }
    }

    /// Orange said when the copy overflows the sheet (#311): `fields` header
    /// rows beyond Formula (field paste anchored low, or a header row an x'
    /// anchor has no place for). Missing columns are never an overflow: they
    /// are created (#495). What overflows is dropped, never added: done, but
    /// not as asked, so it is an orange (S-R18, #453) that stays over the
    /// plain messages of the same paste. A red of the same paste still wins.
    fn warn_dropped(&mut self, fields: usize) {
        if fields > 0 {
            self.warn(tr!("status-paste-fields-dropped", count = fields));
        }
    }

    /// Columns to create for a paste of `wanted` columns on a sheet with
    /// `available` columns from the anchor on (#495): all the missing ones.
    fn plan_paste_columns(available: usize, wanted: usize) -> usize {
        wanted.saturating_sub(available)
    }

    /// The columns a paste writes into: `order_from_anchor` plus the
    /// `created` columns added now at the end of `sheet` (same command as Add
    /// Column: automatic letter name, default role). The caller has opened its
    /// `PasteCells` macro BEFORE, so one Undo removes the columns and the
    /// values, and calls this BEFORE writing headers (a pasted formula reads
    /// letters of the destination sheet). `wanted` caps the answer.
    fn paste_targets(
        &mut self,
        sheet: NodeId,
        order_from_anchor: &[NodeId],
        wanted: usize,
        created: usize,
    ) -> Vec<NodeId> {
        let mut targets: Vec<NodeId> = order_from_anchor.iter().copied().take(wanted).collect();
        if created == 0 {
            return targets;
        }
        for _ in 0..created {
            self.execute(Command::AddColumn {
                sheet,
                index: None,
                name: None,
                column: Column::new(ColumnType::Numeric),
            });
        }
        let order = self.column_order(sheet);
        let known = order_from_anchor.len();
        let anchor_position = order.len().saturating_sub(known + created);
        // The columns after the old last one are the new ones.
        targets.extend(
            order
                .iter()
                .skip(anchor_position + known)
                .copied()
                .take(created),
        );
        targets
    }

    /// The plain notice of the columns a paste added (#495).
    fn notice_columns_added(&mut self, created: usize) {
        if created > 0 {
            self.notice(tr!("status-paste-columns-added", count = created));
        }
    }

    /// [`GridClipboard::Relative`]: see [`AppState::apply_paste`] for the
    /// rule. Nothing is pasted if `anchor` is not of the same kind as
    /// `relative` (fields against a data cell, or the reverse).
    fn paste_relative(
        &mut self,
        sheet: NodeId,
        anchor: GridCursor,
        order_from_anchor: &[NodeId],
        relative: &RelativeCopy,
        absolute: bool,
    ) {
        match (anchor, relative) {
            (GridCursor::Header(_, anchor_field), RelativeCopy::HeaderFields { start, rows }) => {
                let column_count = rows.iter().map(Vec::len).max().unwrap_or(0);
                if order_from_anchor.is_empty() || column_count == 0 {
                    return;
                }
                let created = Self::plan_paste_columns(order_from_anchor.len(), column_count);
                let shift = if absolute {
                    0
                } else {
                    anchor_field.index() as isize - start.index() as isize
                };
                let writes: Vec<(HeaderField, &Vec<String>)> = rows
                    .iter()
                    .enumerate()
                    .filter_map(|(i, cells)| {
                        let origin = start.index() as isize + i as isize;
                        let target = origin + shift;
                        (0..HeaderField::COUNT as isize)
                            .contains(&target)
                            .then(|| (HeaderField::from_index(target as usize), cells))
                    })
                    .collect();
                let target_count = column_count;
                let grouped = writes.len() * target_count > 1 || created > 0;
                if grouped && self.handle.begin_macro(MacroKind::PasteCells).is_err() {
                    self.fail(tr!("error-paste-group"));
                    return;
                }
                let targets = self.paste_targets(sheet, order_from_anchor, column_count, created);
                let mut refusals: Vec<(NodeId, String)> = Vec::new();
                for &(field, cells) in &writes {
                    for (index, &column) in targets.iter().enumerate() {
                        let text = cells.get(index).cloned().unwrap_or_default();
                        let refused = self.paste_header_text(column, field, text);
                        if let Some(reason) = refused {
                            refusals.push((column, reason));
                        }
                    }
                }
                if grouped {
                    self.end_grouped_macro();
                }
                // Header rows dropped: the low anchor pushes them beyond
                // Formula (`writes` keeps only those that fit).
                self.notice_columns_added(created);
                self.warn_dropped(rows.len() - writes.len());
                // The refusal of a formula goes last: it wins over the
                // overflow notice, the other fields are pasted.
                self.fail_formula_paste(&refusals);
            }
            (GridCursor::Data(_, anchor_row), RelativeCopy::DataRows { start, rows }) => {
                let column_count = rows.iter().map(Vec::len).max().unwrap_or(0);
                if order_from_anchor.is_empty() || column_count == 0 || rows.is_empty() {
                    return;
                }
                let created = Self::plan_paste_columns(order_from_anchor.len(), column_count);
                let paste_row = if absolute { *start } else { anchor_row };
                let grouped = column_count > 1;
                if grouped && self.handle.begin_macro(MacroKind::PasteCells).is_err() {
                    self.fail(tr!("error-paste-group"));
                    return;
                }
                let targets = self.paste_targets(sheet, order_from_anchor, column_count, created);
                for (index, &column) in targets.iter().enumerate() {
                    let Some(col) = self.snapshot.tree.node(column).and_then(Node::as_column)
                    else {
                        continue;
                    };
                    let kind = col.column_type();
                    let Some((values, promoting)) =
                        value_block_keeping_absent_cells(col, paste_row, rows, index)
                    else {
                        continue;
                    };
                    self.execute_pasted_cells(column, paste_row, values, promoting, kind, grouped);
                }
                if grouped {
                    self.end_grouped_macro();
                }
                self.notice_columns_added(created);
                self.warn_dropped(0);
            }
            // Copied fields + anchor on a data cell, or copied data rows +
            // anchor on a header field: different kinds, nothing is pasted
            // (see the behavior matrix at the head of this module).
            _ => {}
        }
    }

    /// [`GridClipboard::FullColumns`]: see [`AppState::apply_paste`] for the
    /// rule; depends on `anchor` (field or cell) and on `absolute`. The body
    /// of a column whose Formula field this paste wrote and the formula
    /// accepted is not written (it is recomputed).
    fn paste_full_columns(
        &mut self,
        sheet: NodeId,
        anchor: GridCursor,
        order_from_anchor: &[NodeId],
        columns: &[FullColumnCopy],
        absolute: bool,
    ) {
        if order_from_anchor.is_empty() || columns.is_empty() {
            return;
        }
        let created = Self::plan_paste_columns(order_from_anchor.len(), columns.len());
        // Starting field of the header to write: all of them in absolute, from
        // the anchored field (nothing above) in relative if the anchor is a
        // field, none (header dropped) in relative if the anchor is a cell.
        //
        // A Formulas copy (some column carries a formula; a Values copy has
        // none) pasted on a data cell, entry row included, behaves as if it
        // were pasted on the Formula field of that column (#432, S1).
        let formulas_copy = columns.iter().any(|c| c.formula.is_some());
        let anchor = match anchor {
            GridCursor::Data(column, _) if !absolute && formulas_copy => {
                GridCursor::Header(column, HeaderField::Formula)
            }
            other => other,
        };
        let header_from: Option<usize> = if absolute {
            Some(0)
        } else {
            match anchor {
                GridCursor::Header(_, field) => Some(field.index()),
                GridCursor::Data(..) => None,
            }
        };
        // Starting row of the body: never shifted, except in relative anchored
        // on a data cell (shift onto the anchor).
        let body_start = match (absolute, anchor) {
            (false, GridCursor::Data(_, row)) => row,
            _ => 0,
        };
        // One more write per target for its metadata (#565): the paste is
        // always grouped, the metadata and the values are one history entry.
        if self.handle.begin_macro(MacroKind::PasteCells).is_err() {
            self.fail(tr!("error-paste-group"));
            return;
        }
        let targets = self.paste_targets(sheet, order_from_anchor, columns.len(), created);
        // The formulas refused by this paste: the column, and why (#433).
        let mut refusals: Vec<(NodeId, String)> = Vec::new();
        // Per target, what this paste did with the Formula field. A column
        // that now carries a formula skips the body below, kept formula
        // included: no frozen values, ever (#433).
        let mut formula_outcomes = vec![FormulaPaste::NotWritten; targets.len()];
        if let Some(from) = header_from {
            for field_index in from..HeaderField::COUNT {
                let field = HeaderField::from_index(field_index);
                for ((&column, source), outcome) in
                    targets.iter().zip(columns).zip(&mut formula_outcomes)
                {
                    let value = match field {
                        HeaderField::XPrime => source.x_prime.clone(),
                        HeaderField::LongName => source.long_name.clone(),
                        HeaderField::Unit => source.unit.clone(),
                        HeaderField::Comment => source.comment.clone(),
                        HeaderField::Formula => source.formula.clone().unwrap_or_default(),
                    };
                    let refused = self.paste_header_text(column, field, value);
                    if field == HeaderField::Formula && source.formula.is_some() {
                        // `None` alone is ambiguous (column gone, refused x'):
                        // it is accepted only if the column now carries a
                        // formula.
                        *outcome = if self.column_meta(column).formula.is_some() {
                            FormulaPaste::Accepted
                        } else {
                            FormulaPaste::NotWritten
                        };
                    }
                    if let Some(reason) = refused {
                        refusals.push((column, reason));
                    }
                }
            }
        }
        // The metadata the copy carries (#565) replaces the target's: the role,
        // the display format and the original file's metadata. Read from the
        // target as it is now (the header writes above changed it), one
        // `SetColumnMeta` per target, inside the same macro.
        for (&column, source) in targets.iter().zip(columns) {
            let Some(mut meta) = self
                .snapshot
                .tree
                .node(column)
                .and_then(Node::as_column)
                .map(|c| c.meta().clone())
            else {
                continue;
            };
            meta.role = source.role;
            meta.display_format = source.display_format.clone();
            meta.file_metadata = source.file_metadata.clone();
            meta.original_header = source.original_header.clone();
            self.execute(Command::SetColumnMeta { column, meta });
        }
        for ((&column, source), outcome) in targets.iter().zip(columns).zip(&formula_outcomes) {
            // The column whose formula this paste just wrote is recomputed:
            // its frozen values would only be refused as read-only.
            // A kept formula that does not compute stays empty (#433): frozen
            // values would look like its result.
            if source.data.is_empty() || *outcome != FormulaPaste::NotWritten {
                continue;
            }
            let Some(kind) = self
                .snapshot
                .tree
                .node(column)
                .and_then(Node::as_column)
                .map(Column::column_type)
            else {
                continue;
            };
            let rows: Vec<Vec<String>> = source.data.iter().map(|v| vec![v.clone()]).collect();
            let (values, promoting) = value_block_from_tsv_column(kind, &rows, 0);
            self.execute_pasted_cells(column, body_start, values, promoting, kind, true);
        }
        self.end_grouped_macro();
        self.notice_columns_added(created);
        self.warn_dropped(0);
        // The other fields and the values are pasted, the status bar says what
        // is not.
        self.fail_formula_paste(&refusals);
    }

    /// The status bar sentence of the formulas a paste kept without being
    /// able to compute them (#433), naming the columns, like typing: the
    /// formulas are stored, framed, the other columns went through. Nothing if
    /// every formula computes.
    fn fail_formula_paste(&mut self, refusals: &[(NodeId, String)]) {
        let Some((first, reason)) = refusals.first() else {
            return;
        };
        let letters = |column: &NodeId| {
            self.snapshot
                .tree
                .column_letters(*column)
                .unwrap_or_default()
        };
        let sentence = if refusals.len() == 1 {
            let column = letters(first);
            tr!(
                "error-paste-formula-kept",
                column = column.as_str(),
                reason = reason.as_str()
            )
        } else {
            let columns: Vec<String> = refusals.iter().map(|(c, _)| letters(c)).collect();
            let columns = columns.join(", ");
            // Every refused column is named, then the reason of the first.
            let first = letters(first);
            tr!(
                "error-paste-formulas-kept",
                columns = columns.as_str(),
                first = first.as_str(),
                reason = reason.as_str()
            )
        };
        self.fail(sentence);
    }

    /// Re-reads the current metadata of `column`, lets `update` modify a
    /// single field, then replaces them as a block
    /// (`Command::SetColumnMeta`: the "block replacement, never by subfield"
    /// doctrine of the `stokesforge-commands` crate, see its head doc).
    /// Writes `text` into the header field `field` of `column`. Non-numeric x':
    /// refused, the status bar says so right away. A formula that does not
    /// compute (unknown letter, self-read, `#REF`, loop...) is **kept** as
    /// typed, the column emptied, and the **sentence** of why is returned; the
    /// caller sets it, **after** the writes of the whole paste (the other
    /// fields are pasted, the status bar keeps it). `None` does not mean
    /// written: it is also returned for a column gone and for a refused x'
    /// (both already reported); the caller reads the column back.
    fn paste_header_text(
        &mut self,
        column: NodeId,
        field: HeaderField,
        text: String,
    ) -> Option<String> {
        let Some(mut meta) = self
            .snapshot
            .tree
            .node(column)
            .and_then(Node::as_column)
            .map(|c| c.meta().clone())
        else {
            self.fail(tr!("error-column-gone"));
            return None;
        };
        // A formula text goes through the one write of the Formula field, the
        // same as typing (#433): rewrite, memory of the orange, kept error.
        if field == HeaderField::Formula && !text.trim().is_empty() {
            return match self.write_formula_text(column, &text) {
                FormulaWrite::Clean => None,
                // Said at once: within the paste, the orange stays on the line
                // over the plain messages of the writes that follow (S-R18).
                FormulaWrite::Warned(sentence) => {
                    self.warn(sentence);
                    None
                }
                FormulaWrite::Kept(sentence) => Some(sentence),
            };
        }
        match field.write_text(&self.snapshot.tree, column, &mut meta, text) {
            Ok(()) => {}
            Err(HeaderTextRefused::NotANumber) => {
                self.fail(crate::tr!("status-x-prime-invalid"));
                return None;
            }
        }
        self.set_meta_dropping_formula_data(column, meta, false);
        None
    }

    /// [`Action::SetColumnXPrime`].
    fn set_column_x_prime(&mut self, column: NodeId, text: String) {
        let _ = self.paste_header_text(column, HeaderField::XPrime, text);
    }

    fn set_column_meta_field(&mut self, column: NodeId, update: impl FnOnce(&mut ColumnMeta)) {
        let Some(mut meta) = self
            .snapshot
            .tree
            .node(column)
            .and_then(Node::as_column)
            .map(|c| c.meta().clone())
        else {
            self.fail(tr!("error-column-gone"));
            return;
        };
        update(&mut meta);
        self.set_meta_dropping_formula_data(column, meta, false);
    }

    /// [`Action::SetColumnNote`] (#565): writes the free note of a column as one
    /// undoable `SetColumnMeta`; an unchanged text writes nothing.
    fn set_column_note(&mut self, column: NodeId, note: String) {
        if self.column_meta(column).note == note {
            return;
        }
        self.set_column_meta_field(column, |meta| meta.note = note);
    }

    /// At least one of the `columns` carries a formula.
    pub fn any_formula(&self, columns: &[NodeId]) -> bool {
        columns
            .iter()
            .any(|&column| self.column_meta(column).formula.is_some())
    }

    /// Columns whose Formula field is selected and carries a formula.
    fn formula_columns_selected(&self, sheet: NodeId) -> Vec<NodeId> {
        let Some(selection) = self.selection.get(&sheet) else {
            return Vec::new();
        };
        let tree = &self.snapshot.tree;
        selection
            .cleared_header_fields(tree, sheet)
            .into_iter()
            .filter(|&(column, field)| {
                field == HeaderField::Formula && self.column_meta(column).formula.is_some()
            })
            .map(|(column, _)| column)
            .collect()
    }

    /// [`Action::RemoveFormulaKeepData`].
    fn remove_formulas_keep_data(&mut self, columns: &[NodeId]) {
        let grouped = columns
            .iter()
            .filter(|&&column| self.column_meta(column).formula.is_some())
            .count()
            > 1;
        if grouped && self.handle.begin_macro(MacroKind::RemoveFormula).is_err() {
            self.fail(tr!("error-columns-group"));
            return;
        }
        for &column in columns {
            if self.column_meta(column).formula.is_none() {
                continue;
            }
            let mut meta = self.column_meta(column);
            meta.formula = None;
            self.set_meta_dropping_formula_data(column, meta, true);
        }
        if grouped {
            self.end_grouped_macro();
        }
    }

    /// **The** write path for a column's metadata (#236): when they remove a
    /// formula, the computed values leave with it (`DeleteCells` of the whole
    /// column) except `keep_data`, all in a single history entry
    /// (`MacroKind::RemoveFormula`) so that Ctrl+Z gives back formula and data
    /// together. Every way of clearing the formula (header, Delete, paste,
    /// clearing the field, several columns) goes through here.
    fn set_meta_dropping_formula_data(
        &mut self,
        column: NodeId,
        meta: ColumnMeta,
        keep_data: bool,
    ) {
        let removes_formula = meta.formula.is_none() && self.column_meta(column).formula.is_some();
        let len = self
            .snapshot
            .tree
            .node(column)
            .and_then(Node::as_column)
            .map_or(0, Column::len);
        if !removes_formula || keep_data || len == 0 {
            if removes_formula && keep_data {
                // A single command, but the entry still carries the
                // "Remove Formula" label.
                if self.handle.begin_macro(MacroKind::RemoveFormula).is_ok() {
                    self.execute(Command::SetColumnMeta { column, meta });
                    self.end_grouped_macro();
                    return;
                }
            }
            self.execute(Command::SetColumnMeta { column, meta });
            return;
        }
        if self.handle.begin_macro(MacroKind::RemoveFormula).is_err() {
            self.fail(tr!("error-clear-group"));
            return;
        }
        self.execute(Command::SetColumnMeta { column, meta });
        self.execute(Command::DeleteCells {
            columns: vec![column],
            at: 0,
            count: len,
        });
        self.end_grouped_macro();
    }

    fn add_column(&mut self, sheet: NodeId) {
        self.execute(Command::AddColumn {
            sheet,
            index: None,
            name: None,
            column: Column::new(ColumnType::Numeric),
        });
    }

    /// New empty note (#664): one command, one history entry, in the folder of
    /// the Project Manager selection like a workbook. The window layer opens it.
    fn add_note(&mut self) {
        let parent = self.creation_folder();
        self.execute(Command::AddNote {
            parent,
            name: None,
            text: String::new(),
        });
    }

    /// New workbook of the user (File menu): its first sheet already gets an
    /// X column and a Y column, in a single history entry. Import, for its
    /// part, creates its workbooks empty (`create_import_book`): the file
    /// provides the columns.
    fn add_workbook(&mut self) {
        let root = self.creation_folder();
        if !self.begin_creation_macro(MacroKind::AddWorkbook) {
            return;
        }
        let previous = self
            .snapshot
            .tree
            .node(root)
            .and_then(|node| node.children().last().copied());
        self.execute(Command::AddWorkbook {
            parent: root,
            name: None,
        });
        let book = self
            .snapshot
            .tree
            .node(root)
            .and_then(|node| node.children().last().copied())
            .filter(|book| Some(*book) != previous);
        if let Some(sheet) =
            book.and_then(|book| self.worksheets_of(book).first().map(|(id, _)| *id))
        {
            self.add_xy_columns(sheet);
        }
        self.end_creation_macro();
    }

    /// New folder of the user (#326): "FolderN" is the first free name among
    /// the children of `parent` (uniqueness is among siblings). A vanished
    /// parent fails in the status bar, with no history entry.
    fn add_folder(&mut self, parent: NodeId) {
        let tree = &self.snapshot.tree;
        let taken = |name: &str| {
            tree.node(parent).is_some_and(|node| {
                node.children()
                    .iter()
                    .filter_map(|child| tree.node(*child))
                    .any(|child| same_name_ignoring_case(child.name(), name))
            })
        };
        let mut n = 1u64;
        let mut name = format!("Folder{n}");
        while taken(&name) {
            n += 1;
            name = format!("Folder{n}");
        }
        self.execute(Command::AddFolder { parent, name });
    }

    /// New sheet of the user: like [`AppState::add_workbook`], it is born with
    /// an X column and a Y column.
    fn add_worksheet(&mut self, book: NodeId) {
        if !self.begin_creation_macro(MacroKind::AddWorksheet) {
            return;
        }
        let previous = self
            .snapshot
            .tree
            .node(book)
            .and_then(|node| node.children().last().copied());
        self.execute(Command::AddWorksheet { book, name: None });
        let sheet = self
            .snapshot
            .tree
            .node(book)
            .and_then(|node| node.children().last().copied())
            .filter(|sheet| Some(*sheet) != previous);
        if let Some(sheet) = sheet {
            self.add_xy_columns(sheet);
        }
        self.end_creation_macro();
    }

    fn begin_creation_macro(&mut self, kind: MacroKind) -> bool {
        if self.handle.begin_macro(kind).is_err() {
            self.fail(tr!("error-create-group"));
            return false;
        }
        true
    }

    fn end_creation_macro(&mut self) {
        self.end_grouped_macro();
    }

    /// **Common** closing of every grouped operation (paste, clearing,
    /// creation, graph properties): closes the macro, raises the error into a
    /// [`StatusMessage`], then refreshes the snapshot. `end_macro` refreshes
    /// nothing, and `execute` did so only **during** the macro: without this
    /// last `refresh`, `can_undo`/`undo_label` stay those from before the
    /// closing until an incidental refresh (issue #22).
    fn set_columns_grouped(
        &mut self,
        kind: MacroKind,
        columns: &[NodeId],
        command: impl Fn(NodeId) -> Command,
    ) {
        let grouped = columns.len() > 1;
        if grouped && self.handle.begin_macro(kind).is_err() {
            self.fail(tr!("error-columns-group"));
            return;
        }
        for &column in columns {
            self.execute(command(column));
        }
        if grouped {
            self.end_grouped_macro();
        }
    }

    /// Role of several columns, in a single undoable group.
    fn set_columns_role_grouped(&mut self, columns: &[NodeId], role: ColumnRole) {
        let grouped = columns.len() > 1;
        if grouped && self.handle.begin_macro(MacroKind::SetColumnsRole).is_err() {
            self.fail(tr!("error-columns-group"));
            return;
        }
        for &column in columns {
            self.set_column_meta_field(column, |meta| meta.role = role);
        }
        if grouped {
            self.end_grouped_macro();
        }
    }

    /// Closes a group opened by `begin_macro` (see the common closing above).
    /// The status bar then says the label **of the group**, put into a
    /// sentence by `history_text` as undo does ("Move Columns"), and not that
    /// of the last step that `execute` had set there ("Move “B”"). A failure
    /// (of the closing or of a step) keeps its place. The label is that of
    /// the history entry that has just been pushed: an empty group pushes
    /// none, and then replaces nothing (only a group entry is taken over).
    fn end_grouped_macro(&mut self) {
        let closed = self.handle.end_macro();
        if let Err(err) = &closed {
            self.fail(tr!(
                "error-group-close",
                cause = errors::session::error_message(err)
            ));
        }
        self.refresh();
        if closed.is_ok() && !self.gesture_failed() {
            if let Some(label @ HistoryLabel::Macro(_)) = self.snapshot.history.undo_label.clone() {
                self.notice(history_text(&label));
            }
        }
    }

    /// Adds an X column (abscissa role) then a Y column to `sheet`.
    fn add_xy_columns(&mut self, sheet: NodeId) {
        self.add_column(sheet);
        self.add_column(sheet);
        let columns = self.visible_columns(sheet);
        if let Some((x, ..)) = columns.first() {
            let mut meta = self.column_meta(*x);
            meta.role = ColumnRole::X;
            self.execute(Command::SetColumnMeta { column: *x, meta });
        }
    }

    /// Adds a column at the end of `sheet` then selects `row` in it; see
    /// [`Action::AddColumnAndSelect`]. `self.execute` has already refreshed
    /// `self.snapshot` on return: the new column, last of the visible
    /// columns, therefore already exists for `select_cell`.
    fn add_column_and_select(&mut self, sheet: NodeId, row: usize) {
        self.add_column(sheet);
        if let Some((column, ..)) = self.visible_columns(sheet).into_iter().next_back() {
            self.select_cell(sheet, column, row);
        }
    }

    /// Adds a column at the end of `sheet` then selects `field` in it; see
    /// [`Action::AddColumnAndSelectHeaderField`], the header-side counterpart
    /// of [`AppState::add_column_and_select`].
    fn add_column_and_select_header_field(&mut self, sheet: NodeId, field: HeaderField) {
        self.add_column(sheet);
        if let Some((column, ..)) = self.visible_columns(sheet).into_iter().next_back() {
            self.select_header_field(sheet, column, field);
        }
    }

    /// Insertion (`insert`) or deletion of rows on `sheet`.
    fn rows(&mut self, sheet: NodeId, at: usize, count: usize, insert: bool) {
        let command = if insert {
            Command::InsertRows { sheet, at, count }
        } else {
            Command::DeleteRows { sheet, at, count }
        };
        self.execute(command);
    }

    /// Imports each file of `paths` into its own new sheet, according to
    /// `destination`, with `recipe`: [`Action::ImportFiles`]. An unreadable
    /// or unparsable file becomes a [`StatusMessage`] and moves on to the
    /// next, never a complete abandon of the batch. The whole batch fits in a
    /// single history entry: `self.handle.begin_macro`/`end_macro` frame the
    /// whole loop, even if a single file succeeds; see
    /// `History::begin_macro`/`end_macro` (`stokesforge-commands/src/
    /// history.rs`) for the absorption of a macro that would end up empty.
    fn import_files(
        &mut self,
        destination: ImportDestination,
        recipe: stokesforge_import::ImportRecipe,
        paths: Vec<PathBuf>,
    ) {
        // An Origin project is never read here, on the calling thread: it goes
        // to the chooser through the background import (#490).
        let (origin, paths): (Vec<PathBuf>, Vec<PathBuf>) = paths
            .into_iter()
            .partition(|path| stokesforge_importer::is_origin_file(path));
        self.route_origin_paths(origin);
        if paths.is_empty() {
            return;
        }
        let items = paths
            .iter()
            .flat_map(|path| import_items(path, &recipe))
            .collect();
        let folder = self.import_default_folder();
        self.apply_import(destination, &folder, items);
    }

    /// Creates the sheets and columns of a batch **already parsed** (by
    /// [`AppState::import_files`], or in the background by
    /// [`AppState::start_import`]), in a single history entry "Import".
    ///
    /// Three decisions, all read from the recipe of the first readable file:
    /// the **layout** of the files into sheets ([`stokesforge_import::FilesLayout`]),
    /// the **mode** in the active workbook ([`stokesforge_import::ImportMode`]), and the
    /// destination. The plan (which columns of which files, on which
    /// sheet) is computed first ([`plan_import`]), then executed.
    fn apply_import(
        &mut self,
        destination: ImportDestination,
        folder: &ImportFolder,
        items: Vec<ImportItem>,
    ) {
        let mut folder_gone = false;
        let mut own_x: Vec<String> = Vec::new();
        // Distinct files (a file with several blocks counts as one).
        let mut paths: Vec<PathBuf> = Vec::new();
        for item in &items {
            if !paths.contains(&item.path) {
                paths.push(item.path.clone());
            }
        }
        if self.handle.begin_macro(MacroKind::Import).is_err() {
            self.fail(tr!("error-import-group"));
            return;
        }
        // Accumulated rather than passed to `self.fail` along the loop: a red
        // per failing file would leave only the last one on the line.
        // Everything ends up in a single message, a failure as soon as at least
        // one file failed.
        let mut failures: Vec<String> = Vec::new();
        for item in &items {
            if let Err(failure) = &item.table {
                failures.push(errors::import::failure_message(failure));
            }
        }
        let mut done_paths: Vec<PathBuf> = Vec::new();
        let first_ok = items.iter().find(|item| item.table.is_ok());
        if let Some(ImportItem {
            recipe: first_recipe,
            ..
        }) = first_ok
        {
            let plans = plan_import(&items, first_recipe.files_layout);
            for plan in &plans {
                for &item in &plan.own_x {
                    let label = import_item_label(&items[item]);
                    if !own_x.contains(&label) {
                        own_x.push(label);
                    }
                }
            }
            let merge_sheet = match (destination, first_recipe.import_mode) {
                (_, stokesforge_import::ImportMode::NewSheet) => None,
                (ImportDestination::ActiveBook(book), _) => self
                    .selected_sheet_in(book)
                    .or_else(|| self.worksheets_of(book).first().map(|(id, _)| *id)),
                _ => None,
            };
            if let Some(sheet) = merge_sheet {
                // All the plans merge into the active sheet.
                let columns: Vec<PlannedColumn> = plans
                    .iter()
                    .flat_map(|plan| plan.columns.iter().copied())
                    .collect();
                self.fill_existing_sheet(sheet, first_recipe.import_mode, &items, &columns);
                for plan in &plans {
                    for &item in &plan.items {
                        if !done_paths.contains(&items[item].path) {
                            done_paths.push(items[item].path.clone());
                        }
                    }
                }
            } else {
                // One file into « New Workbook » is one new workbook for that
                // file: it is named and filled like « One Workbook per File ».
                let destination =
                    if destination == ImportDestination::NewBookForAll && plans.len() == 1 {
                        ImportDestination::NewBookPerFile
                    } else {
                        destination
                    };
                // A new workbook per file holds one sheet per file: the
                // workbook takes the name of the file, the sheet is "Raw Data"
                // until a value of an imported column changes (#488).
                let raw_data_sheet = matches!(destination, ImportDestination::NewBookPerFile)
                    && first_recipe.files_layout == stokesforge_import::FilesLayout::SheetPerFile;
                let sheet_of = |plan: &ImportPlan| SheetApply {
                    name: if raw_data_sheet {
                        tr!("import-sheet-raw-data")
                    } else {
                        plan.name.clone()
                    },
                    columns: plan.columns.clone(),
                    raw: raw_data_sheet,
                };
                let books: Vec<BookApply<PlannedColumn>> = match destination {
                    ImportDestination::ActiveBook(book) => plans
                        .iter()
                        .map(|plan| BookApply {
                            target: BookTarget::Existing(book),
                            sheets: vec![sheet_of(plan)],
                        })
                        .collect(),
                    ImportDestination::NewBookForAll => vec![BookApply {
                        target: BookTarget::New {
                            name: None,
                            failed_names: plans.iter().map(|plan| plan.name.clone()).collect(),
                        },
                        sheets: plans.iter().map(sheet_of).collect(),
                    }],
                    ImportDestination::NewBookPerFile => plans
                        .iter()
                        .map(|plan| BookApply {
                            target: BookTarget::New {
                                name: Some(plan.name.clone()),
                                failed_names: vec![plan.name.clone()],
                            },
                            sheets: vec![sheet_of(plan)],
                        })
                        .collect(),
                };
                let parent = match destination {
                    ImportDestination::ActiveBook(_) => self.snapshot.tree.root(),
                    _ => self.import_parent(folder, &mut folder_gone),
                };
                let outcomes = self.apply_book_plans(
                    parent,
                    Naming::Classic,
                    books,
                    &mut failures,
                    &mut |&planned| stokesforge_importer::make_import_column(&items, planned, 0),
                );
                // The plans, in the order of the books and sheets above.
                let created: Vec<bool> = outcomes
                    .iter()
                    .flat_map(|outcome| outcome.sheets.iter().copied())
                    .collect();
                for (plan, _) in plans.iter().zip(created).filter(|(_, ok)| *ok) {
                    for &item in &plan.items {
                        if !done_paths.contains(&items[item].path) {
                            done_paths.push(items[item].path.clone());
                        }
                    }
                }
            }
        }
        let imported = done_paths.len();
        if self.handle.end_macro().is_err() {
            failures.push(tr!("error-import-close-group"));
        }
        if imported > 0 {
            // Material for "Reopen Last Import…" and the recent files.
            self.recent_to_record.extend(done_paths.iter().cloned());
            let each: Vec<(PathBuf, stokesforge_import::ImportRecipe)> = done_paths
                .iter()
                .filter_map(|path| {
                    items
                        .iter()
                        .find(|item| item.path == *path && item.table.is_ok())
                        .map(|item| (path.clone(), item.recipe.clone()))
                })
                .collect();
            if !each.is_empty() {
                self.last_origin_import = None;
                self.last_import = Some(LastImport {
                    destination,
                    folder: folder.clone(),
                    each,
                });
            }
        }
        // `self.execute` refreshes the snapshot at each command, but always
        // **while** the macro is open: without this last refresh, `can_undo`
        // would stay on the state from before the closing.
        self.refresh();
        if failures.is_empty() {
            self.notice(tr!(
                "status-import-done",
                imported = imported,
                total = paths.len()
            ));
        } else {
            self.fail(tr!(
                "error-import-partial",
                imported = imported,
                total = paths.len(),
                failures = failures.join(" ; ")
            ));
        }
        if failures.is_empty() && !own_x.is_empty() {
            self.warn(tr!("status-import-own-x", names = own_x.join(", ")));
        }
        if folder_gone {
            self.warn(tr!("status-import-folder-gone"));
        }
    }

    /// Adds a sheet to `book` and names it `name` (best effort: if the name is
    /// taken, it keeps its automatic name; this is not an import failure).
    ///
    /// `Command::AddWorksheet` returns only the `Revision`, never the
    /// identifier of the created sheet. `Project::add_worksheet` always
    /// inserts the sheet in last position among the children of `book`, and
    /// `self.execute` has already refreshed the snapshot: the last child just
    /// after is the new sheet, the only way to find it again from this bench,
    /// which only has a frozen `Arc<Tree>`.
    fn add_named_sheet(
        &mut self,
        book: NodeId,
        name: &str,
        failures: &mut Vec<String>,
    ) -> Option<NodeId> {
        let Some(sheet) = self.add_bare_sheet(book) else {
            failures.push(tr!("error-import-create-sheet", name = name));
            return None;
        };
        // A title already used in this workbook: the new sheet takes a free
        // name ("Title (2)") instead of a red « Name already used » for an
        // import that worked.
        let taken: Vec<String> = self
            .snapshot
            .tree
            .node(book)
            .map(|node| {
                node.children()
                    .iter()
                    .filter(|id| **id != sheet)
                    .filter_map(|id| self.snapshot.tree.node(*id))
                    .map(|child| child.name().to_lowercase())
                    .collect()
            })
            .unwrap_or_default();
        let is_taken = |candidate: &str| taken.contains(&candidate.to_lowercase());
        let free = if is_taken(name) {
            (2u64..)
                .map(|n| format!("{name} ({n})"))
                .find(|candidate| !is_taken(candidate))
                .unwrap_or_else(|| name.to_string())
        } else {
            name.to_string()
        };
        self.execute(Command::Rename {
            id: sheet,
            name: free,
        });
        Some(sheet)
    }

    /// Adds a sheet with its automatic name to `book` and finds it again.
    fn add_bare_sheet(&mut self, book: NodeId) -> Option<NodeId> {
        let previous = self
            .snapshot
            .tree
            .node(book)
            .and_then(|node| node.children().last().copied());
        self.execute(Command::AddWorksheet { book, name: None });
        self.snapshot
            .tree
            .node(book)
            .and_then(|node| node.children().last().copied())
            .filter(|sheet| Some(*sheet) != previous)
    }

    /// "Active workbook" mode outside a new sheet: replaces the content of
    /// `sheet`, adds columns after it, or extends its columns.
    fn fill_existing_sheet(
        &mut self,
        sheet: NodeId,
        mode: stokesforge_import::ImportMode,
        items: &[ImportItem],
        columns: &[PlannedColumn],
    ) {
        use stokesforge_import::ImportMode;
        match mode {
            ImportMode::NewSheet => {}
            ImportMode::ReplaceSheet | ImportMode::AddColumns => {
                if mode == ImportMode::ReplaceSheet {
                    for (column, ..) in self.visible_columns(sheet) {
                        self.execute(Command::DeleteColumn { column });
                    }
                }
                for &planned in columns {
                    if let Some(column) =
                        stokesforge_importer::make_import_column(items, planned, 0)
                    {
                        self.execute(Command::AddColumn {
                            sheet,
                            index: None,
                            name: None,
                            column,
                        });
                    }
                }
            }
            ImportMode::AddRows => {
                // After the last **ordinary** row: a formula column that reads
                // a longer column of another sheet (#556) may reach below it,
                // and its tail is not data to append to.
                let tree = self.tree();
                let start = tree
                    .children(sheet)
                    .map(|ids| {
                        ids.iter()
                            .filter_map(|id| tree.node(*id).and_then(|node| node.as_column()))
                            .filter(|column| column.meta().formula.is_none())
                            .map(Column::len)
                            .max()
                            .unwrap_or(0)
                    })
                    .unwrap_or(0);
                let existing: Vec<NodeId> = self
                    .visible_columns(sheet)
                    .into_iter()
                    .map(|(id, ..)| id)
                    .collect();
                let added = columns
                    .iter()
                    .filter_map(|&planned| {
                        items[planned.item].table.as_ref().ok().map(|table| {
                            table
                                .columns
                                .get(planned.column)
                                .map_or(0, |c| c.values.len())
                        })
                    })
                    .max()
                    .unwrap_or(0);
                if added > 0 {
                    self.execute(Command::InsertRows {
                        sheet,
                        at: start,
                        count: added,
                    });
                }
                for (position, &planned) in columns.iter().enumerate() {
                    match existing.get(position) {
                        Some(&target) => {
                            if let Some(block) = stokesforge_importer::import_block(items, planned)
                            {
                                self.execute(Command::SetCellsPromoting {
                                    column: target,
                                    start,
                                    values: block,
                                    expected_version: None,
                                });
                            }
                        }
                        // More columns in the file than in the sheet: the new
                        // column starts with as many empty boxes.
                        None => {
                            if let Some(column) =
                                stokesforge_importer::make_import_column(items, planned, start)
                            {
                                self.execute(Command::AddColumn {
                                    sheet,
                                    index: None,
                                    name: None,
                                    column,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    /// `AddEmptyWorkbook` avoids the "Sheet1" sheet that `AddWorkbook` would
    /// add on top of the imported sheets.
    /// The new workbook goes into `parent` and its id is recorded in
    /// `created_books` (#537).
    fn create_import_book(&mut self, parent: NodeId, file_stem: Option<&str>) -> Option<NodeId> {
        let previous = self.snapshot.tree.node(parent)?.children().last().copied();
        self.execute(Command::AddEmptyWorkbook { parent, name: None });
        let book = self
            .snapshot
            .tree
            .node(parent)?
            .children()
            .last()
            .copied()?;
        if Some(book) == previous {
            return None;
        }
        self.created_books.push(book);
        if let Some(stem) = file_stem {
            self.execute(Command::Rename {
                id: book,
                name: stem.to_string(),
            });
        }
        Some(book)
    }

    /// Creates a graph from the selected columns of `sheet`; see
    /// [`Action::PlotColumns`]. The graph is added in the folder that
    /// contains the workbook of `sheet` (the parent of the workbook, not of
    /// the sheet). No command sent if no Y column is present in `columns`:
    /// this plot action creates nothing without a Y. An empty graph is
    /// created explicitly by [`Action::AddGraph`].
    fn plot_columns(&mut self, sheet: NodeId, columns: Vec<NodeId>, plot_type: PlotType) {
        let planned = series_from_columns(
            &self.snapshot.tree,
            sheet,
            &columns,
            &plot_type,
            0,
            [0; OVERLAY_ROLES],
        );
        if planned.is_empty() {
            self.fail(tr!("error-plot-no-y"));
            return;
        }
        let Some(book) = self.snapshot.tree.node(sheet).and_then(Node::parent) else {
            self.fail(tr!("error-sheet-gone"));
            return;
        };
        let Some(parent) = self.snapshot.tree.node(book).and_then(Node::parent) else {
            self.fail(tr!("error-workbook-no-folder"));
            return;
        };
        // Curves plotted together form a group (#177).
        let mut panel = PanelSpec::default();
        panel.push_series_batch(planned.primary);
        // The Y2, Y3 and Y4 columns each go on their own overlaid layer:
        // X axis on top, Y axis on the right, own scales (#167, #168).
        let mut panels = vec![panel.clone()];
        for (slot, series) in planned.overlays.into_iter().enumerate() {
            if series.is_empty() {
                continue;
            }
            let mut layer = PanelSpec::overlay_on(
                &panel,
                OverlaySpec::role_layer(OverlaySpec::FIRST_ROLE_LAYER + slot as u8),
            );
            layer.push_series_batch(series);
            panels.push(layer);
        }
        // The new-graph default of the Preferences rides in the spec of the
        // creation itself: one command, one history step.
        // A fresh layer shows no mirror, so there is nothing to switch off.
        let spec = PlotSpec {
            panels: Panels::new(panels),
            decimal_comma: self.new_graph_decimal_comma(),
            ..PlotSpec::default()
        };
        self.add_graph_with_defaults(parent, spec);
    }

    /// Adds series built from `columns` to the layer `panel` of the current
    /// `PlotSpec` of `graph`; see [`Action::AddSeriesToGraph`].
    /// Same X/Y pairing rule as [`AppState::plot_columns`], but the
    /// sheet the columns come from is deduced from their own parent
    /// (the open workbook is not carried by this action): all the
    /// columns of `columns` must therefore belong to the same sheet. Without
    /// `plot_type`, the series take that of the layer ([`panel_plot_type`]).
    /// The new series extend the palette after those already present,
    /// without touching the existing series, in a single undoable command.
    /// No command sent if `columns` is empty, if none has the Y role, if
    /// `panel` does not exist, or if `graph` is not a graph of this
    /// project.
    fn add_series_to_graph(
        &mut self,
        graph: NodeId,
        panel: usize,
        columns: Vec<NodeId>,
        plot_type: Option<PlotType>,
    ) -> bool {
        if columns.is_empty() {
            return false;
        }
        let Some(mut spec) = current_plot_spec(&self.snapshot.tree, graph) else {
            self.fail(tr!("error-graph-gone"));
            return false;
        };
        match self.add_columns_to_spec(&mut spec, panel, &columns, plot_type) {
            Ok(()) => {
                self.execute(Command::SetPlotSpec { graph, spec });
                true
            }
            Err(message) => {
                self.fail(message);
                false
            }
        }
    }

    /// [`Self::add_series_to_graph`] with an explicit X for some of the added
    /// curves: the results of a calculation written into a new workbook (#631)
    /// are plotted against the X copied next to them, whatever the sheet order.
    pub(crate) fn add_series_to_graph_against(
        &mut self,
        graph: NodeId,
        panel: usize,
        columns: Vec<NodeId>,
        x_of_column: &std::collections::BTreeMap<NodeId, NodeId>,
    ) -> bool {
        if x_of_column.is_empty() {
            return self.add_series_to_graph(graph, panel, columns, None);
        }
        if columns.is_empty() {
            return false;
        }
        let Some(mut spec) = current_plot_spec(&self.snapshot.tree, graph) else {
            self.fail(tr!("error-graph-gone"));
            return false;
        };
        match self.add_columns_to_spec(&mut spec, panel, &columns, None) {
            Ok(()) => {
                for series in spec.panels.iter_mut().flat_map(|p| p.series.iter_mut()) {
                    if let Some(x) = x_of_column.get(&series.y) {
                        series.x = Some(*x);
                    }
                }
                self.execute(Command::SetPlotSpec { graph, spec });
                true
            }
            Err(message) => {
                self.fail(message);
                false
            }
        }
    }

    /// The second step of an add (#529, L5): the series just added goes
    /// beyond the written ranges, so the exceeded sides widen at once, with the
    /// margins, as a history entry of their own ([`PlotEditKind::WidenRanges`]).
    /// The first Ctrl+Z restores the old ranges and keeps the series, the second
    /// removes it. Nothing exceeded: no step, no message. Sent only after the
    /// add is done and closed (never inside a macro: it would join the entry of
    /// the add), and not while a recalculation runs: the values may be stale.
    /// `pyst` adds a series without it.
    pub(crate) fn widen_after_add(&mut self, graph: NodeId, before: Option<PlotSpec>) {
        if self.gesture_failed()
            || self.snapshot.history.in_macro
            || (self.recalc_since.is_some() && self.handle.recalc_running().is_some())
        {
            return;
        }
        let Some(spec) = self.plot_spec(graph) else {
            return;
        };
        let before = before.unwrap_or_else(|| spec.clone());
        let Some(widened) =
            crate::widen::widen_to_data(&self.snapshot.tree, &before, &spec, self.auto_margins())
        else {
            return;
        };
        self.execute(Command::EditPlotSpec {
            graph,
            spec: widened.spec,
            kind: PlotEditKind::WidenRanges,
        });
        if self.gesture_failed() {
            return;
        }
        use crate::widen::WidenedAxis;
        let axes = widened
            .axes
            .iter()
            .map(|axis| match axis {
                WidenedAxis::X => tr!("widen-axis-x"),
                WidenedAxis::Y => tr!("widen-axis-y"),
                WidenedAxis::TopX => tr!("widen-axis-top-x"),
                WidenedAxis::RightY => tr!("widen-axis-right-y"),
            })
            .collect::<Vec<_>>()
            .join(", ");
        self.warn(tr!(
            "status-axes-widened",
            count = widened.axes.len(),
            axes = axes
        ));
    }

    /// The body of [`Self::add_series_to_graph`], on a spec: plans the series
    /// of `columns` and pushes them on layer `panel` (those of the roles
    /// Y2-Y4 on the role layers of its cell, created if need be). `Err` carries
    /// the sentence to show; `spec` is then partly edited and must be dropped.
    fn add_columns_to_spec(
        &self,
        spec: &mut PlotSpec,
        panel: usize,
        columns: &[NodeId],
        plot_type: Option<PlotType>,
    ) -> Result<(), String> {
        let Some(&first) = columns.first() else {
            return Ok(());
        };
        let Some(sheet) = self.snapshot.tree.node(first).and_then(Node::parent) else {
            return Err(tr!("error-column-gone"));
        };
        let Some(target) = spec.panels.get_mut(panel) else {
            return Err(tr!("error-layer-gone"));
        };
        let plot_type = plot_type.unwrap_or_else(|| panel_plot_type(target));
        // The layer of each role Y2, Y3, Y4: the one of that number that
        // already covers the target layer, to be created otherwise (#167, #168).
        let base = overlay_base(spec, panel);
        let existing: [Option<usize>; OVERLAY_ROLES] = std::array::from_fn(|slot| {
            role_layer_of(spec, base, OverlaySpec::FIRST_ROLE_LAYER + slot as u8)
        });
        let overlay_starts: [usize; OVERLAY_ROLES] = std::array::from_fn(|slot| {
            existing[slot]
                .and_then(|index| spec.panels.get(index))
                .map_or(0, |layer| layer.series.len())
        });
        let Some(target) = spec.panels.get(panel) else {
            return Ok(());
        };
        let planned = series_from_columns(
            &self.snapshot.tree,
            sheet,
            columns,
            &plot_type,
            target.series.len(),
            overlay_starts,
        );
        if planned.is_empty() {
            return Err(tr!("error-add-no-y"));
        }
        if let Some(target) = spec.panels.get_mut(panel) {
            target.push_series_batch(planned.primary);
        }
        for (slot, series) in planned.overlays.into_iter().enumerate() {
            if series.is_empty() {
                continue;
            }
            let index = match existing[slot] {
                Some(index) => index,
                None => {
                    let Some(base_panel) = spec.panels.get(base).cloned() else {
                        return Ok(());
                    };
                    spec.panels.push(PanelSpec::overlay_on(
                        &base_panel,
                        OverlaySpec::role_layer(OverlaySpec::FIRST_ROLE_LAYER + slot as u8),
                    ));
                    spec.panels.len() - 1
                }
            };
            if let Some(layer) = spec.panels.get_mut(index) {
                layer.push_series_batch(series);
            }
        }
        // A new overlay axis takes the cell's mirror in the same command (#396).
        cell_sides::switch_off_mirrors_under_overlays(spec);
        Ok(())
    }

    /// [`Action::AddCell`]: a new cell beside the cell of layer `panel`; with
    /// `columns`, the series they plan go in it (the plot type is that of the
    /// reference layer, like a drop on the graph). One `EditPlotSpec`, one undo
    /// step; nothing sent, and a message, if the grid is full, the layer is gone
    /// or the columns have no Y.
    fn add_cell(
        &mut self,
        graph: NodeId,
        anchor: CellAnchor,
        side: CellSide,
        columns: Vec<NodeId>,
    ) {
        let Some(mut spec) = current_plot_spec(&self.snapshot.tree, graph) else {
            self.fail(tr!("error-graph-gone"));
            return;
        };
        // The layer whose plot type the new cell takes: the anchor itself, or
        // for a grid position the graph there, else one of its row or column.
        let reference = match anchor {
            CellAnchor::Layer(panel) => Some(panel),
            CellAnchor::Position(row, column) => spec
                .cell_bases()
                .into_iter()
                .filter_map(|base| spec.panels.get(base).map(|p| (base, p.row, p.column)))
                .min_by_key(|(_, r, c)| {
                    (
                        (*r, *c) != (row, column),
                        *r != row && *c != column,
                        r.abs_diff(row) + c.abs_diff(column),
                    )
                })
                .map(|(base, _, _)| base),
        };
        let Some(panel) = reference.filter(|panel| spec.panels.get(*panel).is_some()) else {
            self.fail(tr!("error-layer-gone"));
            return;
        };
        let plot_type = panel_plot_type(&spec.panels[panel]);
        // The new cell keeps the frame of its reference: the frames are fixed
        // before the grid changes.
        crate::frame_sizes::fix_new(&self.snapshot.tree, &mut spec);
        // Free placement (#398, L8): the new layer is placed beside the
        // reference, never over another one, in the same command.
        let beside = crate::frame_sizes::place_beside(&self.snapshot.tree, &spec, panel, side);
        let gutters = crate::frame_sizes::grid_gutters(&self.snapshot.tree, &spec);
        let inserted = match anchor {
            CellAnchor::Layer(panel) => insert_cell_with(&mut spec, panel, side, &gutters),
            CellAnchor::Position(row, column) => {
                insert_cell_at_with(&mut spec, (row, column), side, &gutters)
            }
        };
        let Some(new_cell) = inserted else {
            self.fail(tr!("error-layer-grid-full"));
            return;
        };
        if let Some(frame) = beside {
            if let Some(target) = spec.panels.get_mut(new_cell) {
                // The stacking key the cell got (in front) is kept.
                let stack = target.free_frame.map_or(0, |f| f.stack);
                target.free_frame = Some(FreeFrame { stack, ..frame });
            }
        }
        if !columns.is_empty() {
            if let Err(message) =
                self.add_columns_to_spec(&mut spec, new_cell, &columns, Some(plot_type))
            {
                self.fail(message);
                return;
            }
        }
        self.execute(Command::EditPlotSpec {
            graph,
            spec,
            kind: PlotEditKind::AddCell,
        });
    }

    /// [`Action::SetFrameSize`]: every size is
    /// applied to one spec and committed as one step; nothing is sent if one of
    /// them is refused or if the result is the spec as it is.
    fn set_frame_sizes(
        &mut self,
        graph: NodeId,
        sizes: impl IntoIterator<Item = (stokesforge_core::compose::FrameAxis, usize, f64)>,
    ) {
        let Some(mut spec) = self.plot_spec(graph) else {
            return;
        };
        crate::frame_sizes::fix_new(&self.snapshot.tree, &mut spec);
        for (axis, index, size) in sizes {
            if !stokesforge_core::compose::set_frame_size(&mut spec, axis, index, size) {
                return;
            }
        }
        if self.plot_spec(graph).is_some_and(|before| before == spec) {
            return;
        }
        self.execute(Command::EditPlotSpec {
            graph,
            spec,
            kind: PlotEditKind::ResizeCell,
        });
    }

    /// The closed ratio lock of `graph`, if any (#426).
    pub fn size_lock(&self, graph: NodeId) -> Option<crate::frame_sizes::SizeLock> {
        self.size_locks.get(&graph).copied()
    }

    /// Every closed ratio lock, by graph (#426): the shell publishes them to
    /// the graph windows, detached ones included.
    pub fn size_locks(&self) -> &std::collections::HashMap<NodeId, crate::frame_sizes::SizeLock> {
        &self.size_locks
    }

    /// Closes (`Some`) or opens (`None`) the ratio lock of `graph`
    /// ([`Action::SetSizeLock`]).
    pub fn set_size_lock(&mut self, graph: NodeId, lock: Option<crate::frame_sizes::SizeLock>) {
        match lock {
            Some(lock) => {
                self.size_locks.insert(graph, lock);
            }
            None => {
                self.size_locks.remove(&graph);
            }
        }
    }

    /// The image of `graph` is about to change by the edit being committed:
    /// its lock keeps the ratio it has instead of taking the new image's.
    fn adopt_size_lock(&mut self, graph: NodeId) {
        if let Some(lock) = self.size_locks.get_mut(&graph) {
            lock.adopt_next();
        }
    }

    /// [`Action::SetFigureTotal`].
    fn set_figure_total(
        &mut self,
        graph: NodeId,
        axis: stokesforge_render::pipeline::SizeAxis,
        target: f64,
        ratio: Option<f64>,
    ) {
        let Some(before) = self.plot_spec(graph) else {
            return;
        };
        if before.layer_placement != stokesforge_plot::LayerPlacement::Grid {
            return;
        }
        let mut spec = before.clone();
        if crate::frame_sizes::set_total_in_draft(
            &self.snapshot.tree,
            &mut spec,
            axis,
            target,
            ratio,
        )
        .is_none()
            || spec == before
        {
            return;
        }
        self.adopt_size_lock(graph);
        self.execute(Command::EditPlotSpec {
            graph,
            spec,
            kind: PlotEditKind::ResizeFigure,
        });
    }

    /// [`Action::SetFigureFixed`]: the setter of Graph Properties, on a draft
    /// given the frames the graph is drawn with.
    fn set_figure_fixed(&mut self, graph: NodeId, fixed: bool) {
        let Some(before) = self.plot_spec(graph) else {
            return;
        };
        let mut spec = before.clone();
        let drawn = crate::frame_sizes::figure_layout_in(&self.snapshot.tree, &spec);
        let (widths, heights) = drawn.map_or_else(Default::default, |layout| {
            (layout.frame_widths, layout.frame_heights)
        });
        if !crate::frame_sizes::set_fixed_in_draft(&mut spec, (&widths, &heights), fixed)
            || spec == before
        {
            return;
        }
        self.execute(Command::SetPlotSpec { graph, spec });
    }

    /// [`Action::SetGridFrames`]: both vectors written into one spec and
    /// committed as one step. A legacy graph is first given the frames it is
    /// drawn with, so the vectors always have the grid's lengths.
    fn set_grid_frames(
        &mut self,
        graph: NodeId,
        widths: &[f64],
        heights: &[f64],
        figure: bool,
        slack: Option<stokesforge_plot::GridSlack>,
    ) {
        let Some(mut spec) = self.plot_spec(graph) else {
            return;
        };
        if spec.layer_placement != stokesforge_plot::LayerPlacement::Grid {
            return;
        }
        crate::frame_sizes::fix_new(&self.snapshot.tree, &mut spec);
        let bounds = |size: &f64| {
            size.clamp(
                stokesforge_plot::MIN_FRAME_SIZE,
                stokesforge_plot::MAX_FRAME_SIZE,
            )
        };
        if widths.len() != spec.frame_widths.len()
            || heights.len() != spec.frame_heights.len()
            || widths.iter().chain(heights).any(|size| !size.is_finite())
        {
            return;
        }
        spec.frame_widths = widths.iter().map(bounds).collect();
        spec.frame_heights = heights.iter().map(bounds).collect();
        if let Some(slack) = slack {
            // Stored sanitized: a hostile number never reaches the model.
            spec.grid_slack = Some(slack.sanitized()).filter(|slack| !slack.is_zero());
        }
        if self.plot_spec(graph).is_some_and(|before| before == spec) {
            return;
        }
        // Only the L corners (`figure`) keep the padlock's ratio. An outer edge
        // or an Alt line pulled past the empty space grows the page (#512): the
        // padlock is ignored by the gesture and then takes the new proportions
        // from the image (`SizeLock::follow`), so nothing is announced to it.
        if figure {
            self.adopt_size_lock(graph);
        }
        self.execute(Command::EditPlotSpec {
            graph,
            spec,
            kind: if figure {
                PlotEditKind::ResizeFigure
            } else {
                PlotEditKind::ResizeCell
            },
        });
    }

    /// [`Action::FitPageToLayout`]: the fitted spec committed as one step, or
    /// nothing when the page already fits.
    fn fit_page_to_layout(&mut self, graph: NodeId) {
        let Some(before) = self.plot_spec(graph) else {
            return;
        };
        let Some(spec) = crate::frame_sizes::spec_fitted_to_layers(&self.snapshot.tree, &before)
        else {
            return;
        };
        self.adopt_size_lock(graph);
        self.execute(Command::EditPlotSpec {
            graph,
            spec,
            kind: PlotEditKind::FitPage,
        });
    }

    /// [`Action::FitLayoutToPage`]: the fitted spec committed as one step, or
    /// nothing when the graphs already fill the page.
    fn fit_layout_to_page(&mut self, graph: NodeId) {
        let Some(before) = self.plot_spec(graph) else {
            return;
        };
        let Some(spec) =
            crate::frame_sizes::spec_layout_fitted_to_page(&self.snapshot.tree, &before)
        else {
            return;
        };
        self.execute(Command::EditPlotSpec {
            graph,
            spec,
            kind: PlotEditKind::FitLayout,
        });
    }

    /// [`Action::MoveGridCell`]: the move applied to one spec and committed as
    /// one step. A legacy graph is first given the frames it is drawn with, so
    /// the emptied column or row takes its size with it.
    fn move_grid_cell(
        &mut self,
        graph: NodeId,
        panel: usize,
        target: stokesforge_core::compose::MoveTarget,
    ) {
        let Some(before) = self.plot_spec(graph) else {
            return;
        };
        if before.layer_placement != stokesforge_plot::LayerPlacement::Grid {
            return;
        }
        let mut spec = before.clone();
        crate::frame_sizes::fix_new(&self.snapshot.tree, &mut spec);
        let gutters = crate::frame_sizes::grid_gutters(&self.snapshot.tree, &spec);
        if !stokesforge_core::compose::move_cell_with(&mut spec, panel, target, &gutters) {
            return;
        }
        self.execute(Command::EditPlotSpec {
            graph,
            spec,
            kind: PlotEditKind::MoveLayer,
        });
    }

    /// [`Action::SetFreeLayout`] and [`Action::SetFreeFigure`]: every frame and
    /// the page applied to one spec and committed as one step. `figure`: the
    /// step is a resize of the figure (typed size), so a page whose size
    /// changes names it; otherwise the label is the gesture's own (#512).
    fn set_free_layout(
        &mut self,
        graph: NodeId,
        frames: &[(usize, FreeFrame)],
        page: Option<FreePage>,
        figure: bool,
    ) {
        use stokesforge_core::compose::{set_free_frame, FreeField};
        let Some(before) = self.plot_spec(graph) else {
            return;
        };
        if before.layer_placement != stokesforge_plot::LayerPlacement::Free {
            return;
        }
        let mut spec = before.clone();
        let mut frame_resized = false;
        for &(base, frame) in frames {
            let Some(&known) = spec.cell_bases().get(base) else {
                return;
            };
            let old = spec.panels[known].sanitized_free_frame();
            for (field, value) in [
                (FreeField::Left, frame.left),
                (FreeField::Top, frame.top),
                (FreeField::Width, frame.width),
                (FreeField::Height, frame.height),
            ] {
                if !set_free_frame(&mut spec, base, field, value) {
                    return;
                }
            }
            let new = spec.panels[known].sanitized_free_frame();
            frame_resized |= (new.width, new.height) != (old.width, old.height);
        }
        let mut page_resized = false;
        if let Some(page) = page {
            let Some(page) = page.sanitized() else {
                return;
            };
            // Without a stored page, the page is the figure as drawn.
            let old = before.sanitized_free_page().or_else(|| {
                crate::frame_sizes::figure_layout_in(&self.snapshot.tree, &before)
                    .and_then(|layout| layout.free_page_rect())
            });
            page_resized =
                old.is_none_or(|old| (old.width, old.height) != (page.width, page.height));
            spec.free_page = Some(page);
        }
        if spec == before {
            return;
        }
        if page.is_some() {
            self.adopt_size_lock(graph);
        }
        let kind = if figure && page_resized {
            PlotEditKind::ResizeFigure
        } else if frame_resized {
            PlotEditKind::ResizeLayer
        } else {
            PlotEditKind::MoveLayer
        };
        self.execute(Command::EditPlotSpec { graph, spec, kind });
    }

    /// [`Action::RemovePlotObject`] of a layer: see
    /// [`stokesforge_core::compose::remove_cell`]. Refused with a message for
    /// the last cell. Pending drops and the open properties window forget
    /// the layers that moved.
    fn remove_layer(&mut self, graph: NodeId, panel: usize) {
        let Some(mut spec) = self.plot_spec(graph) else {
            return;
        };
        crate::frame_sizes::fix_new(&self.snapshot.tree, &mut spec);
        // The texts and shapes of an axis layer stay, on its plot's ordinary
        // layer (#775).
        let axis_layer = spec
            .panels
            .get(panel)
            .filter(|layer| layer.overlay.is_some() && spec.plot_base(panel) != panel)
            .cloned()
            .map(|layer| {
                let transforms = crate::frame_sizes::layer_transforms(&self.snapshot.tree, &spec);
                let old = transforms
                    .into_iter()
                    .find(|(index, _)| *index == panel)
                    .map(|(_, transform)| transform);
                // Its index once the layer above it is gone.
                let base = spec.plot_base(panel);
                (layer, old, base - usize::from(base > panel))
            });
        if !remove_cell(&mut spec, panel) {
            if spec.panels.get(panel).is_some() {
                self.fail(tr!("error-last-layer"));
            }
            return;
        }
        if let Some((layer, old, base)) = axis_layer {
            let new = crate::frame_sizes::layer_transforms(&self.snapshot.tree, &spec);
            crate::object_frame::hand_over_objects(&mut spec, base, &layer, old.as_ref(), &new);
        }
        if self
            .pending_row_drop
            .as_ref()
            .is_some_and(|pending| pending.graph == graph)
        {
            self.pending_row_drop = None;
        }
        if let Some(edit) = self.plot_edit.as_mut().filter(|edit| edit.graph == graph) {
            edit.selected_panel = 0;
            edit.selected_series = 0;
            edit.selected_group = None;
        }
        self.execute(Command::EditPlotSpec {
            graph,
            spec,
            kind: PlotEditKind::RemoveCell,
        });
    }

    /// Adds an overlaid layer to the base layer of `panel`; see
    /// [`Action::AddLayer`]. No command if `graph` is not a graph of this
    /// project or if `panel` does not exist.
    fn add_layer(&mut self, graph: NodeId, panel: usize, x_top: bool, y_right: bool) {
        let Some(mut spec) = current_plot_spec(&self.snapshot.tree, graph) else {
            self.fail(tr!("error-graph-gone"));
            return;
        };
        let base = overlay_base(&spec, panel);
        if spec.panels.get(base).is_none() {
            self.fail(tr!("error-layer-gone"));
            return;
        }
        if overlays_full(&spec, base) {
            self.fail(tr!("error-layers-full"));
            return;
        }
        // A two-axis layer takes the first free role number: the Xn/Yn columns
        // of that number are then stored in it (#168).
        let axes = match free_role_layer(&spec, base) {
            Some(layer) if x_top && y_right => OverlaySpec::role_layer(layer),
            _ => OverlaySpec::new(x_top, y_right),
        };
        push_overlay(&mut spec, base, axes);
        // The new axis takes the mirror of the cell on its side, in the same
        // command: one Undo gives both back (#396).
        cell_sides::switch_off_mirrors_under_overlays(&mut spec);
        self.execute(Command::SetPlotSpec { graph, spec });
    }

    /// [`Action::AddRowsToGraph`]: one "row" series per row of `rows`,
    /// anchored on the first x' column of `sheet` (the sheet of a row series
    /// is read from its `y` column, see [`SeriesSpec::row`]).
    ///
    /// [`RowAxis::Ask`]: a graph that already has an X (a series with abscissa
    /// from an X column, or a row series) asks the question instead of
    /// acting ([`AppState::pending_row_drop`]); with no X, the main axis.
    /// [`RowAxis::New`] adds an overlaid layer whose X axis is on top
    /// (the Y axis follows that of the covered layer); [`RowAxis::Present`] adds
    /// the series to the target layer. A single command, hence a single undo
    /// step.
    fn add_rows_to_graph(
        &mut self,
        graph: NodeId,
        panel: usize,
        sheet: NodeId,
        rows: Vec<usize>,
        axis: RowAxis,
    ) -> bool {
        let Some(mut spec) = current_plot_spec(&self.snapshot.tree, graph) else {
            self.fail(tr!("error-graph-gone"));
            return false;
        };
        if spec.panels.get(panel).is_none() {
            self.fail(tr!("error-layer-gone"));
            return false;
        }
        let Some(&anchor) = x_prime_columns(&self.snapshot.tree, sheet).first() else {
            self.fail(crate::tr!("status-row-no-x-prime"));
            return false;
        };
        let row_count = self.row_count(sheet);
        let mut rows: Vec<usize> = rows.into_iter().filter(|row| *row < row_count).collect();
        rows.sort_unstable();
        rows.dedup();
        if rows.is_empty() {
            return false;
        }
        let axis = match axis {
            RowAxis::Ask if spec_has_x(&spec) => {
                self.pending_row_drop = Some(PendingRowDrop {
                    graph,
                    panel,
                    sheet,
                    rows,
                });
                return false;
            }
            RowAxis::Ask => RowAxis::Present,
            chosen => chosen,
        };
        let target = match axis {
            RowAxis::New => {
                let base = overlay_base(&spec, panel);
                let Some(base_panel) = spec.panels.get(base).cloned() else {
                    return false;
                };
                spec.panels
                    .push(PanelSpec::overlay_on(&base_panel, OverlaySpec::TOP_X));
                spec.panels.len() - 1
            }
            _ => panel,
        };
        let plot_type = spec
            .panels
            .get(panel)
            .map_or(PlotType::Line, panel_plot_type);
        let Some(layer) = spec.panels.get_mut(target) else {
            return false;
        };
        let start = layer.series.len();
        layer.push_series_batch(row_series(
            anchor,
            &rows,
            start,
            &plot_type,
            row_series_name,
        ));
        cell_sides::switch_off_mirrors_under_overlays(&mut spec);
        self.execute(Command::SetPlotSpec { graph, spec });
        true
    }

    /// [`Action::PlotRows`]: a new graph, in the folder of the workbook of
    /// `sheet`, whose series are the requested rows.
    fn plot_rows(&mut self, sheet: NodeId, rows: Vec<usize>, plot_type: PlotType) {
        let Some(&anchor) = x_prime_columns(&self.snapshot.tree, sheet).first() else {
            self.fail(crate::tr!("status-row-no-x-prime"));
            return;
        };
        let row_count = self.row_count(sheet);
        let mut rows: Vec<usize> = rows.into_iter().filter(|row| *row < row_count).collect();
        rows.sort_unstable();
        rows.dedup();
        if rows.is_empty() {
            return;
        }
        let Some(parent) = self
            .snapshot
            .tree
            .node(sheet)
            .and_then(Node::parent)
            .and_then(|book| self.snapshot.tree.node(book).and_then(Node::parent))
        else {
            self.fail(tr!("error-sheet-gone"));
            return;
        };
        let mut panel = PanelSpec::default();
        panel.push_series_batch(row_series(anchor, &rows, 0, &plot_type, row_series_name));
        let spec = PlotSpec {
            panels: Panels::new(vec![panel]),
            decimal_comma: self.new_graph_decimal_comma(),
            ..PlotSpec::default()
        };
        self.add_graph_with_defaults(parent, spec);
    }

    /// [`Action::ConfirmRowDrop`]: replays the pending drop with the chosen
    /// axis, or abandons it.
    fn confirm_row_drop(&mut self, choice: Option<RowAxis>) {
        let Some(pending) = self.pending_row_drop.take() else {
            return;
        };
        if let Some(axis) = choice.filter(|axis| *axis != RowAxis::Ask) {
            let before = self.plot_spec(pending.graph);
            if self.add_rows_to_graph(
                pending.graph,
                pending.panel,
                pending.sheet,
                pending.rows,
                axis,
            ) {
                self.widen_after_add(pending.graph, before);
            }
        }
    }

    /// Replaces the text of a note, unless it is already exactly that: the
    /// same guard as [`AppState::commit_cell`] (B6/A9 option 1): passing
    /// through a note editor without typing a keystroke must not write a
    /// history entry for nothing.
    fn set_note_text(&mut self, note: NodeId, text: String) {
        if self.note_text(note).as_ref() == Some(&text) {
            return;
        }
        self.execute(Command::SetNoteText { id: note, text });
    }

    /// Runs the text of the console (see [`AppState::start_script`]).
    fn run_script(&mut self) {
        let source = self.script_source.clone();
        self.start_script(ScriptJob::Text(source));
    }

    /// Runs a file with its folder importable (#552). The session remembers
    /// it for "Run Again" and the console shows itself, once the run is
    /// accepted; the file itself is read by the detached thread.
    fn run_script_file(&mut self, path: PathBuf) {
        if self.start_script(ScriptJob::File(path.clone())) {
            self.last_script_file = Some(path);
            self.script_reveal = true;
        }
    }

    /// Starts a script run on a detached thread, reusing the engine if it
    /// already exists or creating it lazily otherwise: both the creation and
    /// the run happen **off the calling thread**, so that even the very first
    /// script (interpreter startup cost included) never freezes the window.
    /// The result is only collected by [`AppState::poll_script`]. Returns
    /// whether the run started.
    fn start_script(&mut self, job: ScriptJob) -> bool {
        if self.pending_script.is_some() {
            self.fail(tr!("error-script-running"));
            return false;
        }
        // Read here, on the calling thread: the thread below must not depend on
        // the environment of a later moment.
        let fixed_python = std::env::var_os(script_python::SCRIPT_PYTHON_VARIABLE);
        let slot = Arc::clone(&self.engine);
        // The first run prepares Python (uv: minutes the very first time):
        // the status bar says so until it is ready (#641).
        let first_run = slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_none();
        let prepared = first_run.then(|| Arc::new(std::sync::atomic::AtomicBool::new(false)));
        let prepared_in_thread = prepared.clone();
        self.script_ranges_before = Some(graph_ranges(self.snapshot().tree.as_ref()));
        self.script_stop_pending = false;
        // Identity of the script's own: a macro opened by the interface
        // (graph properties) does not absorb it and does not undo it (#21).
        let handle = self.handle.with_new_identity();
        // The path that `pyst.save()` will write: the project's, if it has one.
        let project_path = (!self.path.is_empty()).then(|| PathBuf::from(&self.path));
        // Guard #309: `pyst.save()` does not overwrite the source of a read that
        // discarded data (`save_as` stays allowed).
        let protected_path = self
            .discarded_source
            .as_ref()
            .map(|source| source.path.clone());
        // #546: the themes a script can name, read now and set before this run
        // (the engine outlives the run, the library changes between runs).
        let theme_library = self.script_theme_library();
        let (reply_tx, reply_rx) = mpsc::channel();
        let waker = self.waker.clone();

        let spawned = thread::Builder::new()
            .name("stokesforge-app-script".to_owned())
            .spawn(move || {
                let existing = slot.lock().unwrap_or_else(PoisonError::into_inner).clone();
                let engine = match existing {
                    Some(engine) => Ok(engine),
                    // The Python is prepared here, never at construction: the first
                    // run may wait for uv, the window does not.
                    None => {
                        let prepared_python = script_python::prepare(fixed_python);
                        // No wake: the end of the run is the only wake of a
                        // script (#475); the poll of every frame while it
                        // runs moves the status bar on.
                        if let Some(flag) = &prepared_in_thread {
                            flag.store(true, std::sync::atomic::Ordering::Release);
                        }
                        match prepared_python {
                            Err(failure) => Err(ScriptFailure::Environment(failure.log)),
                            Ok(python) => ScriptEngine::spawn(handle, python)
                                .map(Arc::new)
                                .map_err(ScriptFailure::Engine)
                                .inspect(|engine| {
                                    // Reachable by Stop from now on, not at the end of the run.
                                    *slot.lock().unwrap_or_else(PoisonError::into_inner) =
                                        Some(Arc::clone(engine));
                                }),
                        }
                    }
                };
                let reply = match engine {
                    Ok(engine) => {
                        engine.set_project_path(project_path);
                        engine.set_protected_path(protected_path);
                        engine.set_theme_library(Some(theme_library));
                        let outcome = match &job {
                            ScriptJob::Text(source) => engine.run(source),
                            ScriptJob::File(path) => engine.run_file(path),
                        };
                        (Some(engine), outcome.map_err(ScriptFailure::Engine))
                    }
                    Err(message) => (None, Err(message)),
                };
                // Nobody to warn if `AppState` has disappeared in the meantime
                // (window closed during the run): the channel is then simply
                // dropped.
                let _ = reply_tx.send(reply);
                // The server thread notices the end at once (#475).
                if let Some(wake) = waker {
                    wake();
                }
            });

        match spawned {
            Ok(_detached) => {
                self.pending_script = Some(reply_rx);
                self.notice(if prepared.is_some() {
                    tr!("status-script-preparing")
                } else {
                    tr!("status-script-running")
                });
                self.script_prepared = prepared;
                true
            }
            Err(err) => {
                self.fail(tr!(
                    "error-script-start",
                    cause = errors::io::error_message(&err)
                ));
                false
            }
        }
    }

    /// Applies the result of a finished script: remembers its output, sets a
    /// status message (short, an error for an exception (S-M10, #230); its
    /// trace is read in the output, never in the status bar) then refreshes
    /// the snapshot (this is the trap of this task: without this gesture, the
    /// grid would stay frozen although the model changed).
    ///
    /// If the refresh that follows fails (actor unreachable), its red wins over
    /// this plain message, whatever the order (S-R18).
    fn finish_script_run(&mut self, outcome: ScriptOutcome) {
        let interrupted = outcome.interrupted;
        let failed = outcome.error.is_some();
        self.script_output = Some(ScriptOutput::from(outcome));
        if failed && !interrupted {
            // S-M10: a script exception is an error, the trace is in the
            // console (the only exception written to "a single channel", S-R13).
            self.fail(tr!("status-script-exception"));
        } else {
            self.notice(if interrupted {
                tr!("status-script-interrupted")
            } else {
                tr!("status-script-done")
            });
        }
        self.refresh();
        if let Some(before) = self.script_ranges_before.take() {
            let after = graph_ranges(self.snapshot().tree.as_ref());
            self.script_range_writes
                .extend(range_writes_between(&before, &after));
        }
    }

    /// Requests the stop of the running script. Does not block: sets a flag
    /// that the detached thread consults at its next checkpoint (see
    /// `stokesforge_script::ScriptEngine::interrupt`). No effect if there is
    /// no running script.
    fn interrupt_script(&mut self) {
        // The `Arc` is cloned then the borrow released before `notice`: the two
        // fields of `self` cannot be borrowed at the same time as
        // `self.notice` needs an exclusive borrow.
        if self.pending_script.is_none() {
            self.notice(tr!("status-script-none-running"));
            return;
        }
        // The run may not have entered the script yet (engine or Python still
        // starting): the request is kept and applied by `poll_script` as soon
        // as it does, since an interruption sent earlier is erased by the
        // start-of-run reset of the engine.
        self.script_stop_pending = true;
        self.apply_pending_script_stop();
        self.notice(tr!("status-script-interrupt-requested"));
    }

    /// Forwards a pending Stop to the engine once its script is running.
    fn apply_pending_script_stop(&mut self) {
        if !self.script_stop_pending || self.pending_script.is_none() {
            return;
        }
        let engine = self
            .engine
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(engine) = engine.filter(|engine| engine.is_running()) {
            engine.interrupt();
            self.script_stop_pending = false;
        }
    }
}

/// The axes of a graph that a script wrote a range on (#583), per layer and
/// field, for the app to remove their zoom. Undo, redo and the widening of an
/// added curve do not feed it: only a script run does.
type GraphRanges = std::collections::HashMap<NodeId, Vec<[(bool, Option<f64>, Option<f64>); 4]>>;

const RANGE_SIDES: [stokesforge_plot::AxisSide; 4] = [
    stokesforge_plot::AxisSide::Bottom,
    stokesforge_plot::AxisSide::Left,
    stokesforge_plot::AxisSide::Right,
    stokesforge_plot::AxisSide::Top,
];

fn graph_ranges(tree: &Tree) -> GraphRanges {
    let mut out = GraphRanges::new();
    for (id, node) in tree.iter() {
        if let NodeKind::Graph { spec, .. } = node.kind() {
            let layers = spec
                .panels
                .iter()
                .map(|panel| {
                    RANGE_SIDES.map(|side| {
                        let axis = panel.axis(side);
                        (axis.auto_range, axis.range_min, axis.range_max)
                    })
                })
                .collect();
            out.insert(id, layers);
        }
    }
    out
}

fn range_writes_between(
    before: &GraphRanges,
    after: &GraphRanges,
) -> Vec<(NodeId, usize, stokesforge_plot::AxisSide)> {
    let mut out = Vec::new();
    for (graph, layers) in after {
        let Some(old) = before.get(graph) else {
            continue;
        };
        for (layer, sides) in layers.iter().enumerate() {
            let Some(old) = old.get(layer) else { continue };
            for (i, side) in RANGE_SIDES.iter().enumerate() {
                if sides[i] != old[i] {
                    out.push((*graph, layer, *side));
                }
            }
        }
    }
    out
}

/// Workbooks referenced by a graph; usable from all viewports.
pub fn graph_data_books(tree: &Tree, graph: NodeId) -> Vec<NodeId> {
    let Some(NodeKind::Graph { spec, .. }) = tree.node(graph).map(Node::kind) else {
        return Vec::new();
    };
    workbooks_of_columns(
        tree,
        spec.panels
            .iter()
            .flat_map(|p| &p.series)
            .flat_map(|s| s.referenced_columns()),
    )
}

/// Workbooks of the columns of a single curve; empty if the curve no longer exists.
pub fn series_data_books(
    tree: &Tree,
    graph: NodeId,
    series: stokesforge_plot::SeriesRef,
) -> Vec<NodeId> {
    let Some(NodeKind::Graph { spec, .. }) = tree.node(graph).map(Node::kind) else {
        return Vec::new();
    };
    spec.series_at(series)
        .map(|s| workbooks_of_columns(tree, s.referenced_columns()))
        .unwrap_or_default()
}

fn workbooks_of_columns(tree: &Tree, columns: impl IntoIterator<Item = NodeId>) -> Vec<NodeId> {
    let mut books = Vec::new();
    for column in columns {
        let Some(book) = tree
            .node(column)
            .filter(|n| n.as_column().is_some())
            .and_then(Node::parent)
            .and_then(|id| tree.node(id))
            .and_then(Node::parent)
        else {
            continue;
        };
        if tree
            .node(book)
            .is_some_and(|n| matches!(n.kind(), NodeKind::Workbook { .. }))
            && !books.contains(&book)
        {
            books.push(book);
        }
    }
    books
}

/// Renders the `sheet-copy-name` template of the current language.
fn copy_name_template(name: &str, number: &str) -> String {
    tr!("sheet-copy-name", name = name, number = number)
}

/// Drops a trailing copy suffix from `name`, in the language of `template` or
/// in English (a project made in another language keeps its suffixes). The
/// suffix shape is read off the template itself, by rendering it with
/// sentinels, so a translation needs no code change. A name that merely ends
/// with digits (`Graph10`) is left untouched.
fn strip_copy_suffix<'a>(name: &'a str, template: &dyn Fn(&str, &str) -> String) -> &'a str {
    const NAME: &str = "\u{1}";
    const NUMBER: &str = "\u{2}";
    // The English fallback is explicit: `en` is the catalog a project made
    // in another language than the current one most likely carries.
    let english = format!("{NAME} copy {NUMBER}");
    let current = template(NAME, NUMBER);
    for shape in [current.as_str(), english.as_str()] {
        let Some((head, rest)) = shape.split_once(NAME) else {
            continue;
        };
        let Some((between, tail)) = rest.split_once(NUMBER) else {
            continue;
        };
        let Some(inner) = name.strip_prefix(head).and_then(|n| n.strip_suffix(tail)) else {
            continue;
        };
        let digits = inner.len() - inner.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        if digits == 0 {
            continue;
        }
        let Some(base) = inner[..inner.len() - digits].strip_suffix(between) else {
            continue;
        };
        if !base.is_empty() {
            return base;
        }
    }
    name
}

/// #423: the copy keeps `origin` when `is_free(origin)`; otherwise it is
/// `<base> copy N` for the smallest free `N >= 1`, `base` being `origin`
/// without its own copy suffix, so suffixes never stack.
fn unique_copy_name(
    origin: &str,
    template: &dyn Fn(&str, &str) -> String,
    is_free: impl Fn(&str) -> bool,
) -> String {
    if is_free(origin) {
        return origin.to_string();
    }
    let base = strip_copy_suffix(origin, template);
    (1u64..)
        .map(|n| template(base, &n.to_string()))
        .find(|name| is_free(name))
        .unwrap_or_else(|| origin.to_string())
}

/// Seeds a list's click state with the lead and the other selected rows, the
/// others in the order they were added (#705).
fn seed_click<T: Copy + Eq + std::hash::Hash>(
    click: &mut crate::click_select::ClickState<T>,
    lead: T,
    others: &[T],
) {
    click.reset_to(lead);
    for other in others.iter().filter(|other| **other != lead) {
        click.selection.insert(*other);
        click.added.insert(0, *other);
    }
}

#[cfg(test)]
mod tests {
    //! Unit tests targeted at what depends on no session nor project: the
    //! value ↔ text boundary itself (A9 option 2 and C4,
    //! `guide-de-correction-robustesse.md` §F1/§F8). The rest of the file
    //! (dispatch, history, save...) is covered in integration by
    //! `tests/shell.rs` and by the `stokesforge-robustness` bench (battery 15),
    //! which need a real session.

    use super::{strip_copy_suffix, unique_copy_name};

    fn en(name: &str, number: &str) -> String {
        format!("{name} copy {number}")
    }

    fn fr(name: &str, number: &str) -> String {
        format!("{name} copie {number}")
    }

    /// #423: suffixes never stack, in either language, and a plain trailing
    /// number is not a suffix. Witness: returning `origin` as the base gives
    /// "Folder copy 1 copy 1".
    #[test]
    fn copy_suffixes_do_not_stack() {
        let taken = |names: &'static [&'static str]| {
            move |n: &str| !names.iter().any(|t| t.eq_ignore_ascii_case(n))
        };
        assert_eq!(
            unique_copy_name("Folder copy 1", &en, taken(&["Folder copy 1"])),
            "Folder copy 2"
        );
        assert_eq!(
            unique_copy_name("Workbooks copie 1", &fr, taken(&["Workbooks copie 1"])),
            "Workbooks copie 2"
        );
        // An English suffix is recognised under the French template, and back.
        assert_eq!(strip_copy_suffix("Workbooks copy 3", &fr), "Workbooks");
        assert_eq!(
            strip_copy_suffix("Workbooks copie 3", &en),
            "Workbooks copie 3"
        );
        assert_eq!(strip_copy_suffix("Graph10", &en), "Graph10");
        assert_eq!(strip_copy_suffix("copy 1", &en), "copy 1");
        assert_eq!(unique_copy_name("Graph1", &en, taken(&[])), "Graph1");
    }

    use super::{
        external_clipboard_from_text, grid_clipboard_to_text, transposed_clipboard, FullColumnCopy,
        GridClipboard, HeaderField, RelativeCopy, MISSING_TEXT_DISPLAY,
    };
    use stokesforge_core::number_format::format_exact as format_f64_for_display;

    /// A9 (option 2): the display convention on its own: an absent value
    /// must never display as the empty string that represents a **present**
    /// empty string, whatever the caller.
    #[test]
    fn a9_option2_the_absence_marker_is_not_the_empty_string() {
        assert_ne!(
            MISSING_TEXT_DISPLAY, "",
            "otherwise an absent value and a present empty string \
             display identically (anomaly A9)"
        );
        assert_eq!(
            MISSING_TEXT_DISPLAY, "\u{00A0}",
            "chosen convention: a single non-breaking space"
        );
    }

    /// C4: the bench reproduction (`b15_a_scientific_measurement_fits_in_a_cell`)
    /// fixes the specification; this test pins the same three values at the
    /// level of the formatting function itself, without going through a session.
    #[test]
    fn c4_the_three_reproduction_measures_fit_in_24_characters() {
        const READABLE: usize = 24;
        for value in [1.602_176_634e-19_f64, 6.022_140_76e23, 0.1 + 0.2] {
            let shown = format_f64_for_display(value);
            assert!(
                shown.len() <= READABLE,
                "{value} → \"{shown}\" ({} characters)",
                shown.len()
            );
        }
    }

    /// C4: the round trip stays bit-exact; this is what §F8 of the guide
    /// already checks for the default `Display`, and which must stay true
    /// for scientific notation.
    #[test]
    fn c4_the_text_round_trip_is_bit_exact() {
        for value in [
            1.602_176_634e-19_f64,
            6.022_140_76e23,
            0.1 + 0.2,
            0.0,
            -0.0,
            f64::MIN_POSITIVE,
            f64::MAX,
        ] {
            let shown = format_f64_for_display(value);
            let reread: f64 = shown
                .parse()
                .unwrap_or_else(|e| panic!("\"{shown}\" (from {value:e}) does not reparse: {e}"));
            assert_eq!(
                reread.to_bits(),
                value.to_bits(),
                "{value:e} → \"{shown}\" → {reread:e}: different bits"
            );
        }
    }

    /// C4: zero never switches to scientific notation (`"0e0"` would be
    /// correct but unreadable for such a common case).
    #[test]
    fn c4_zero_stays_decimal() {
        assert_eq!(format_f64_for_display(0.0), "0");
        assert_eq!(format_f64_for_display(-0.0), "-0");
    }

    /// C4: an ordinary value (the one the grid displays most often) is not
    /// touched by the threshold.
    #[test]
    fn c4_an_ordinary_value_stays_decimal() {
        assert_eq!(format_f64_for_display(42.5), "42.5");
        assert_eq!(format_f64_for_display(0.0), "0");
        assert_eq!(format_f64_for_display(1.0), "1");
    }

    /// [`external_clipboard_from_text`]: rule 1 of the behavior matrix: an
    /// external text with no tab or line break becomes a
    /// [`GridClipboard::Text`], whatever its content (including empty).
    #[test]
    fn external_clipboard_from_text_plain_text_becomes_text() {
        assert_eq!(
            external_clipboard_from_text("Sensor 1"),
            GridClipboard::Text("Sensor 1".to_string())
        );
        assert_eq!(
            external_clipboard_from_text(""),
            GridClipboard::Text(String::new())
        );
    }

    /// A tabbed external text (even with no line break) or a multi-line one
    /// becomes a relative rectangle of data, starting from row 0; never a
    /// header field from an external text.
    #[test]
    fn external_clipboard_from_text_tabbed_or_multiline_text_becomes_data() {
        assert_eq!(
            external_clipboard_from_text("0\t10\n0.5\t\n"),
            GridClipboard::Relative(RelativeCopy::DataRows {
                start: 0,
                rows: vec![
                    vec!["0".to_string(), "10".to_string()],
                    vec!["0.5".to_string(), String::new()],
                ],
            })
        );
        assert_eq!(
            external_clipboard_from_text("a\tb"),
            GridClipboard::Relative(RelativeCopy::DataRows {
                start: 0,
                rows: vec![vec!["a".to_string(), "b".to_string()]],
            })
        );
    }

    /// #259: an external spreadsheet ends its lines with `\r\n` and quotes a
    /// box that carries a line break; this box stays a box, and a lone box
    /// (even multiline) stays a text.
    #[test]
    fn external_clipboard_from_text_reads_the_spreadsheet_format() {
        assert_eq!(
            external_clipboard_from_text("a\t\"b\nc\"\r\nd\te\r\n"),
            GridClipboard::Relative(RelativeCopy::DataRows {
                start: 0,
                rows: vec![
                    vec!["a".to_string(), "b\nc".to_string()],
                    vec!["d".to_string(), "e".to_string()],
                ],
            })
        );
        assert_eq!(
            external_clipboard_from_text("\"a\nb\""),
            GridClipboard::Text("a\nb".to_string())
        );
    }

    fn texts(rows: &[&[&str]]) -> Vec<Vec<String>> {
        rows.iter()
            .map(|row| row.iter().map(|text| text.to_string()).collect())
            .collect()
    }

    /// #495: a data rectangle is rotated, a ragged one is padded with empty
    /// cells, a single value stays a value, nothing at all gives `None`.
    #[test]
    fn transposed_clipboard_rotates_data_rows() {
        let rows = |rows: Vec<Vec<String>>| {
            GridClipboard::Relative(RelativeCopy::DataRows { start: 7, rows })
        };
        assert_eq!(
            transposed_clipboard(&rows(texts(&[&["a", "b", "c"], &["d", "e", "f"]]))),
            Some(GridClipboard::Relative(RelativeCopy::DataRows {
                start: 0,
                rows: texts(&[&["a", "d"], &["b", "e"], &["c", "f"]]),
            }))
        );
        assert_eq!(
            transposed_clipboard(&rows(texts(&[&["a", "b"], &["c"]]))),
            Some(GridClipboard::Relative(RelativeCopy::DataRows {
                start: 0,
                rows: texts(&[&["a", "c"], &["b", ""]]),
            })),
            "a missing cell becomes an empty one"
        );
        assert_eq!(transposed_clipboard(&rows(Vec::new())), None);
        assert_eq!(
            transposed_clipboard(&GridClipboard::Text("x".into())),
            Some(GridClipboard::Text("x".into()))
        );
    }

    /// #495: a full column gives its body as a row, header and formula
    /// dropped; columns of different lengths are padded.
    #[test]
    fn transposed_clipboard_takes_the_body_of_full_columns() {
        let column = |data: &[&str]| FullColumnCopy {
            x_prime: "9".into(),
            long_name: "name".into(),
            unit: "u".into(),
            comment: "c".into(),
            formula: Some("A*2".into()),
            data: data.iter().map(|text| text.to_string()).collect(),
            ..Default::default()
        };
        assert_eq!(
            transposed_clipboard(&GridClipboard::FullColumns(vec![
                column(&["1", "2", "3"]),
                column(&["4"]),
            ])),
            Some(GridClipboard::Relative(RelativeCopy::DataRows {
                start: 0,
                rows: texts(&[&["1", "2", "3"], &["4", "", ""]]),
            }))
        );
        assert_eq!(
            transposed_clipboard(&GridClipboard::FullColumns(vec![column(&[])])),
            None
        );
    }

    /// #495: of the copied header fields only the x' row becomes a data row.
    #[test]
    fn transposed_clipboard_keeps_only_the_x_prime_row() {
        let fields =
            |start, rows| GridClipboard::Relative(RelativeCopy::HeaderFields { start, rows });
        assert_eq!(
            transposed_clipboard(&fields(
                HeaderField::XPrime,
                texts(&[&["1", "2", "3"], &["n1", "n2", "n3"]])
            )),
            Some(GridClipboard::Relative(RelativeCopy::DataRows {
                start: 0,
                rows: texts(&[&["1"], &["2"], &["3"]]),
            }))
        );
        assert_eq!(
            transposed_clipboard(&fields(HeaderField::LongName, texts(&[&["a", "b"]]))),
            None,
            "no x' row among the copied fields"
        );
    }

    /// #259: the text pushed to the system quotes the boxes that carry a
    /// tab, line break or quote.
    #[test]
    fn grid_clipboard_to_text_quotes_the_special_boxes() {
        let clipboard = GridClipboard::Relative(RelativeCopy::DataRows {
            start: 0,
            rows: vec![vec!["a\nb".to_string(), "c".to_string()]],
        });
        assert_eq!(grid_clipboard_to_text(&clipboard), "\"a\nb\"\tc\n");
        assert_eq!(
            grid_clipboard_to_text(&GridClipboard::Text("x\ty".to_string())),
            "\"x\ty\""
        );
        assert_eq!(
            grid_clipboard_to_text(&GridClipboard::Text("simple".to_string())),
            "simple"
        );
    }

    /// [`grid_clipboard_to_text`]: the text pushed to the system clipboard
    /// never carries a control character any more (unlike the former
    /// `HEADER_LINE_MARKER`): a copy of header fields reads like an ordinary
    /// TSV.
    #[test]
    fn grid_clipboard_to_text_contains_no_control_character() {
        let clipboard = GridClipboard::Relative(RelativeCopy::HeaderFields {
            start: HeaderField::Unit,
            rows: vec![vec!["nm".to_string()], vec!["a comment".to_string()]],
        });
        let text = grid_clipboard_to_text(&clipboard);
        assert_eq!(text, "nm\na comment\n");
        assert!(text.chars().all(|c| !c.is_control() || c == '\n'));
    }
}
