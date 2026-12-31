//! The `eframe` glue: the **orchestration** of a frame. [`StokesForgeApp`]
//! carries the presentation state (floating and detached windows, graph
//! views, Project Manager selection) around the [`AppState`], the sole
//! holder of the logic: everything that decides is in
//! [`stokesforge_app_state::state`], which is tested without a window. This
//! module keeps only what a move would break (#115, #122); each surface
//! lives in its module of `src/app/`, with its own top doc.
//!
//! # What stays here
//!
//! [`StokesForgeApp::ui`](eframe::App::ui), and with it:
//!
//! - **the order of the panels**, which makes the layout: with `egui::Panel`,
//!   the first panel placed is the outermost, each following one slots into
//!   what the previous ones leave. The order is: menu bar (`Panel::top`) →
//!   toolbars → status bar (`Panel::bottom`) → script console
//!   (`Panel::bottom`) → Project Manager (`Panel::left`, unless detached) →
//!   Object Manager (`Panel::right`, or floating) → `CentralPanel` last. The
//!   console, placed before the Project Manager, runs under it across the
//!   whole width; the Project Manager, placed before the `CentralPanel`, is
//!   never covered by the floating windows nor covers them. This order also
//!   gives `viewport_rect` its extent: what the fixed panels leave — the
//!   *visible* portion of the workspace, to be told apart from its fixed
//!   logical extent (`workspace_extent`, no fixed size). Held by
//!   `fixed_panels_are_placed_in_the_order_of_ui`;
//! - **the disjoint borrows**: a `&mut self` method called in a closure that
//!   already borrows fields no longer compiles, hence the fields passed one by
//!   one (`show_workspace`);
//! - **the deferred application**: openings, detachments, closings and
//!   actions collected during painting are applied only once the frame is
//!   painted (mutating `floating_tabs` in the middle of the traversal would
//!   invalidate it), in the dispatch loop and its application-bound cases
//!   (Save without a path, New Project with entries in progress, opening of
//!   the plotted graph or the imported workbook);
//! - **the blocking confirmations** (new project, sheet deletion): they empty
//!   the frame's actions and cut the shortcuts, in a single place;
//! - **the global shortcuts** ([`StokesForgeApp::collect_shortcuts`]),
//!   consumed at the context level, before the widgets;
//! - the **draining of the detached windows** (Project Manager and content
//!   tabs), and the scheduled root frame when a command applied after
//!   painting changes the snapshot; the publication itself, which wakes the
//!   reader viewports, lives in `window_detach.rs` (#104).
//!
//! The `tests` module at the end of the file tests only this orchestration;
//! each surface has its tests in its module (tests follow their code, #123).
//! Since #124, `ui()` makes this order explicit and delegates the recovery,
//! dialog and deferred application phases to private methods. These
//! extractions add neither a sub-Ui nor an egui id.
//!
//! # The server thread (#475)
//!
//! The follow-up of autosave, scripts, recalculations and the progress of an
//! import runs in a background thread (`server.rs`) over the same `AppState`,
//! behind one lock that this struct holds during a pass. `logic` keeps only the
//! close request; applying a finished import and the busy-indicator repaints stay
//! in the paint pass.
//!
//! # Where the rest lives
//!
//! The complete module → role table is in
//! `docs/application/shell-and-code.md`, § Code split.
//!
//! - menus and status bar: `menus.rs` ([`StokesForgeApp::menu_bar`],
//!   [`StokesForgeApp::status_bar`]); format bars and contextual bar:
//!   `format.rs`; the bars themselves: `crate::toolbar`;
//! - fixed panels, with their content: `project_manager.rs`
//!   (`project_manager_panel`, the tree `project_manager_contents_from_tree`),
//!   `script_console.rs` (`script_panel`), `object_manager_ui.rs`
//!   (`object_manager_panel`, `run_object_manager_request`);
//! - content windows: `tab.rs` (the four kinds, [`Tab::Book`], [`Tab::Graph`],
//!   [`Tab::Matrix`], [`Tab::Note`]), `contents.rs` (`tab_contents`, the note,
//!   and `matrix_contents`, documented placeholder), `workbook.rs`, `grid.rs`,
//!   `graph_window.rs`, `graph_text_edit.rs`, `file_drop.rs`; placement,
//!   stack, maximization and frame: `window_placement.rs`, `window_stack.rs`,
//!   `window_chrome.rs`; detaching into OS windows: `window_detach.rs`;
//! - dialogs: `dialogs.rs` (common building block), `import_wizard.rs` and
//!   `origin_import.rs` (the windows; their bodies are in
//!   `stokesforge-import-wizard`), `plot_settings.rs`; declared shortcuts: `keys.rs`, consumed in `shortcuts.rs`.
//!
//! [`StokesForgeApp::open_tab`] (`window_stack.rs`) is the only place that
//! decides "open" vs "focus" a tab, whatever its kind.
//!
//! # What Qt gave for free and has to be written here
//!
//! A `QAction` linked to a `QUndoStack` carried at once the keyboard shortcut,
//! the menu entry, its graying and its label ("Undo *Rename*"). Here the four
//! are separate: the shortcut is declared (`keys.rs`) and consumed by
//! hand ([`StokesForgeApp::collect_shortcuts`]), the entry and its graying
//! (`add_enabled`) are in `menus.rs`, the label comes from
//! [`AppState::undo_label`], and nothing guarantees their consistency except
//! proofreading — and the tests of `menus.rs`, which read the graying of each
//! top-level menu.
//!
//! # Fixed panels (#100)
//!
//! PM stays on the left, OM on the right and the console at the bottom.
//! Collapsing keeps a visible handle; hiding is commanded from View. The
//! dimensions of the expanded panel are kept by distinct strip ids. Each
//! panel can detach into an OS window with Reattach only; no side switch nor
//! internal floating. `panel_header` and the reads and requests of
//! `window_detach.rs` ensure the agreement between the two modes.
//!
//! # Native file picker
//!
//! The "File" menu opens the native `rfd::FileDialog` for "Open…" and
//! "Save As…" (modal, like any desktop file picker — blocking the rendering
//! while the user chooses a file is the expected behavior, not to be confused
//! with the blocking that `RunScript` avoids, which has no reason to last).
//! Ctrl+O follows "Open…" exactly, Ctrl+Shift+S "Save As…", while Ctrl+S
//! keeps the quick gesture of saving to the already known path.
//!
//! # Accepted limits of the bench
//!
//! - **Shortcuts are consumed at the context level**, hence *before* the
//!   widgets. Measurable consequence: Ctrl+Z while typing in a cell undoes the
//!   last **model command**, not the last keystroke in the field — the
//!   internal undo of egui's `TextEdit`s is masked. This is the expected
//!   behavior of a spreadsheet, and it is also the limit: the bench cannot
//!   tell "undo my entry in progress" from "undo the last command".
//! - **Only one cell is editable at a time** (all grids of all open
//!   workbooks together). The grid is virtualized
//!   (`TableBuilder::body().rows()`), so there is no question of keeping a
//!   buffer per cell: a sheet can have a million rows.
//! - **No persistence of the layout between two launches** —
//!   `StokesForgeApp::new` rebuilds it at every startup.
//!
//! # The script console does not freeze the window
//!
//! `ScriptEngine::run` **blocks** until the script ends; calling it from this
//! render loop would freeze the whole window, "Stop" button included — the
//! most visible defect this console could have. The remedy is **not** here: it
//! lives in [`stokesforge_app_state::state::AppState::dispatch`], which
//! handles `RunScript` by launching the work on a detached thread and
//! returning at once (see the top doc of `stokesforge_app_state::state`). This
//! module thus has only two things to do, every frame: call
//! [`AppState::poll_script`] to collect a ready result, and request a new
//! rendering ([`egui::Context::request_repaint`]) as long as a script runs —
//! without which, egui redrawing only on an input event, the end of the
//! script would appear only at the next mouse movement.

mod about_window;
mod analysis_dialog;
mod analysis_handles;
mod analysis_menu;
mod apply_theme_window;
mod column_use;
mod confirmations;
mod contents;
mod detached_book;
mod detached_graph;
#[cfg(test)]
mod detached_keys;
mod detached_panel;
mod dialogs;
mod document_graphs;
mod export_graph_window;
mod extension_panel;
mod figure_copy;
mod file_drop;
mod format;
mod formula_functions_window;
#[cfg(test)]
mod front_keys_tests;
mod graph_targets;
mod graph_text_edit;
mod graph_window;
mod import_wizard;
mod keyboard_shortcuts_window;
#[cfg(test)]
mod layout_sweep;
mod layout_window;
#[cfg(test)]
mod main_dialogs;
mod main_window_memory;
#[cfg(test)]
mod manual_pages;
#[cfg(test)]
mod manual_screenshots;
mod menus;
#[cfg(test)]
mod object_manager_gestures;
mod object_manager_ui;
mod origin_formulas;
mod origin_import;
mod os_gesture;
mod page_layout;
mod panel_memory;
#[cfg(test)]
mod panel_tests;
mod pick_mode;
mod plot_settings;
#[cfg(test)]
mod preferences_proto;
mod preferences_window;
mod project_dnd;
mod project_manager;
mod recovery;
mod rename_theme_window;
mod results_pane;
mod save_theme_window;
mod script_console;
#[cfg(test)]
mod selection_keys_tests;
mod server;
mod server_stats;
mod settings_contents;
mod shortcuts;
mod stale_export;
mod status_history;
mod tab;
#[cfg(test)]
pub(crate) mod test_support;
mod theme_menu;
mod transpose_ui;
mod viewport_ghosts;
mod window_band;
mod window_chrome;
mod window_column_results;
mod window_detach;
mod window_placement;
mod window_stack;
#[cfg(test)]
mod window_stress;
mod workbook;
#[cfg(test)]
mod workbook_grid_tests;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub use server::{
    install_finish_exit, install_window_raiser, BenchState, FinishExit, PassHook, ServedApp,
    WindowRaiser,
};
#[doc(hidden)]
pub use server_stats::{bench_flush_stats, bench_write_in_flight};

use about_window::about_window;
use analysis_dialog::{analysis_replace_window, analysis_window, calculation_delete_window};
use column_use::{column_use_window, full_copy_window};
use document_graphs::document_graphs_window;
use file_drop::{
    begin_file_drop, finish_file_drop, open_project_in_new_window, remember_recent_imports,
};
use formula_functions_window::formula_functions_window;
use graph_text_edit::{forget_text_editing, is_editing_text};
use graph_window::request_graph_export;
use import_wizard::import_window;
use keyboard_shortcuts_window::keyboard_shortcuts_window;
use object_manager_ui::{object_ref_of, select_manager_target, selected_manager_target};
use origin_formulas::origin_formulas_window;
use origin_import::origin_import_window;
use plot_settings::{column_metadata_window, plot_settings_window};
use preferences_window::preferences_window;
use recovery::recovery_window;
use shortcuts::collect_undo_redo_shortcuts;
use stale_export::stale_export_window;
use status_history::{low_r2_list_window, status_history_window};
use stokesforge_app_state::file_picker::{FilePicker, PickRequest};
use stokesforge_grid::grid::keyboard_focus_outside_grid;
use stokesforge_widgets::keys::{
    SHORTCUT_DUPLICATE_SHEET, SHORTCUT_EXPORT_GRAPH, SHORTCUT_IMPORT, SHORTCUT_IMPORT_QWERTY,
    SHORTCUT_IMPORT_TEXT, SHORTCUT_NEW_PROJECT, SHORTCUT_OPEN, SHORTCUT_REDO_Y,
    SHORTCUT_RUN_SCRIPT, SHORTCUT_SAVE, SHORTCUT_SAVE_AS, SHORTCUT_UNDO,
};
use tab::{active_tab_kind, tab_for_window, tab_node, Tab};
use transpose_ui::{follow_rows_window, transpose_relink_window};
use window_detach::snapshot_stamp;
use window_stack::window_nodes;

use eframe::egui;
use stokesforge_app_state::panel_layout::PanelKind;
use stokesforge_core::{Node, NodeId};
use stokesforge_render_egui::GraphView;
use stokesforge_session::WindowGeometry;

use crate::toolbar::publish_saved_colors;
use crate::toolbar::{BarEnv, ToolbarLayout, ToolbarState};
use stokesforge_app_state::errors;
use stokesforge_app_state::i18n;
use stokesforge_app_state::preferences::Preferences;
use stokesforge_app_state::state::{
    active_graph, Action, AppState, ImportDestination, StatusLevel, UnsavedChoice,
};
use stokesforge_app_state::tr;

/// Environment variable of the auto-close mechanism (see
/// [`StokesForgeApp::new`]).
pub const AUTOQUIT_ENV: &str = "STOKESFORGE_APP_AUTOQUIT_MS";
/// Environment variable of the capture mechanism (see
/// [`StokesForgeApp::screenshot`]).
pub const SCREENSHOT_ENV: &str = "STOKESFORGE_APP_SCREENSHOT";
/// Frames let through before requesting a capture.
///
/// egui resolves the size of its panels over two or three frames: capturing
/// the first would show a transient layout — and, for a graph tab, a cache
/// counter that has not yet had the chance to serve an unchanged frame. We
/// look at the steady state, not the startup.
const SCREENSHOT_SETTLE_FRAMES: u32 = 8;

/// The `eframe` application: the bench's state, the layout in confined
/// floating windows, and the strict minimum for rendering.
pub struct StokesForgeApp {
    /// The state, sole holder of the logic.
    state: AppState,
    /// The windows `ui` wants published this pass (#475, step 2): `Some` when a
    /// [`ServedApp`] publishes them after releasing the lock, `None`: published
    /// at once (a test that drives `ui` on a plain app).
    pending_viewports: Option<Vec<window_detach::PendingViewport>>,
    /// The handle the windows take the application through, set when the
    /// application is put behind its lock ([`server::AppSlot`]); weak, the
    /// application does not keep itself alive.
    shared_self: std::sync::Weak<parking_lot::Mutex<StokesForgeApp>>,
    /// Offers a figure to the system clipboard, captured once by the root from
    /// its window (no `Frame` in a detached window's pass, #475).
    figure_offer: Option<Box<dyn figure_copy::FigureOffer>>,
    /// The root already tried to capture [`Self::figure_offer`].
    figure_offer_captured: bool,
    /// The server thread's status (#475), once attached by [`ServedApp`];
    /// `None`: no thread, the paint pass polls.
    server: Option<Arc<server::ServerStatus>>,
    /// The "background tasks stopped" warning has been said (once, #475).
    server_stop_told: bool,
    /// Native file picker in progress, on a separate thread (#192).
    file_picker: FilePicker,
    /// Opens a folder in the system's file manager (Preferences › Folders);
    /// replaced in the tests, which must not start a real program.
    folder_opener: fn(&std::path::Path) -> std::io::Result<()>,
    /// What the LibreOffice module jobs of Preferences run on (#577); replaced in
    /// the tests, whose default panics: a test never runs a real `unopkg`.
    office_system: std::sync::Arc<dyn stokesforge_app_state::state::office_module::OfficeSystem>,
    /// Last title sent to the window (S-R15): `Title` is resent only on change.
    window_title: String,
    /// The logo of an official build (#388), decoded once at start; `None`
    /// without it. The About window shows it as a texture.
    logo: Option<egui::IconData>,
    /// The texture of `logo`, created the first time About opens, never read
    /// per frame.
    about_logo_texture: Option<egui::TextureHandle>,
    /// The toolbars: layout, visibility and drag in progress
    /// (issue #60).
    toolbars: ToolbarState,
    /// The Object Manager / series window drag in progress, lent to both as a
    /// parameter (#698); the shell owns it, egui memory does not, and empties
    /// it at the start of each root pass when no row drag exists (#701).
    drag_live: Option<stokesforge_shared_pieces::object_dnd::Live>,
    om_detached: bool,
    om_collapsed: bool,
    /// Visibility and collapse are view states, outside history and the .stf format.
    pm_open: bool,
    pm_collapsed: bool,
    script_open: bool,
    script_detached: bool,
    active_detached: Option<Tab>,
    /// The content tabs currently open as floating windows, in the order in
    /// which they were last focused — the last element is the most recently
    /// focused (see the top doc of `window_stack.rs`, § Confined floating
    /// windows).
    /// Absent while maximized or detached into a separate OS window
    /// (same invariant as `detached_books` for this second case).
    floating_tabs: Vec<Tab>,
    /// Cascade rank assigned to each currently open floating window, at its
    /// creation — used to compute its default position
    /// (`StokesForgeApp::ui`); it no longer moves afterwards, including if the
    /// user moves the window (`egui` then remembers its position itself, via
    /// its `Id`). An entry disappears from this table at the same time as from
    /// `floating_tabs`.
    cascade_rank: HashMap<Tab, u32>,
    /// Next cascade rank to hand out — incremented at each new floating window
    /// created (not at a simple refocus), reset to zero every
    /// [`CASCADE_WRAP`](crate::app::window_placement::CASCADE_WRAP) so as not to drift out of the work area.
    next_cascade: u32,
    /// Tab to bring to the foreground at the next rendering — set by
    /// [`StokesForgeApp::open_tab`] when the reopened tab was already an
    /// existing floating window (see the top doc of `window_stack.rs`).
    focus_next: Option<Tab>,
    /// Detached tabs whose OS window [`StokesForgeApp::open_tab`] was asked to
    /// show (#797), served by [`StokesForgeApp::raise_detached_windows`].
    raise_detached: Vec<Tab>,
    /// A graph view (and its shape cache, phase R4) per **open** graph — that
    /// is, one that has had a tab at least once, the entry survives the
    /// closing of the tab. One cache per view is the rule
    /// (`stokesforge_render_egui::GraphView`); with several graphs displayable
    /// at once, a single view is no longer enough.
    graph_views: HashMap<NodeId, GraphView>,
    /// The cached drawings of the theme tiles and of the Apply Theme preview
    /// (#543), built at the first use and held once for the application: its
    /// text measurer and fonts are the ones of a graph window.
    theme_drawings: Option<stokesforge_shared_pieces::theme_picker::Drawings>,
    /// Tabs (`Graph` or `Book`, B5 — `retours-2026-09-23-bugs.md`)
    /// whose content alone is collapsed. This presentation state stays local
    /// to the application: it modifies neither the node, nor its saved
    /// geometry, nor the other windows.
    collapsed_tabs: HashSet<Tab>,
    /// Currently maximized tab, if there is one — see the top doc of
    /// `window_stack.rs`, § Maximizing a tab. Can no longer be the Project
    /// Manager since this task: it is no longer a tab, and a fixed panel
    /// always fully visible has nothing to gain from being "maximized".
    maximized_tab: Option<Tab>,
    /// The floating graphs whose Page Layout Mode was entered through
    /// [`StokesForgeApp::toggle_layout_mode`], each with the tab that was
    /// maximised before the mode (`layout_window.rs`).
    layout_entries: HashMap<NodeId, Option<Tab>>,
    /// Actions a leaving of the mode committed (a nudge in progress), sent with
    /// the next dispatch.
    layout_actions: Vec<Action>,
    /// Which window sent which stretch of the pass's action list: the index
    /// ranges of `actions`, noted at the drains and consumed by
    /// `dispatch_actions` to say a warning in the window it belongs to (#471).
    action_origins: Vec<(std::ops::Range<usize>, egui::ViewportId)>,
    /// The window that asked for the file picker now open, so that a failure
    /// that follows it (an export that cannot be written) is told there.
    picker_origin: Option<egui::ViewportId>,
    /// True when the Project Manager is detached into a separate OS window (see
    /// the top doc of `window_detach.rs`, § Detaching the Project Manager). In this state,
    /// [`StokesForgeApp::project_manager_panel`] is simply not painted.
    pm_detached: bool,
    /// True when the script console is collapsed to its title bar alone
    /// (issue #79). Collapsed at the first launch, then remembered with the
    /// other panels (#148, `panel_memory.rs`); launching a script expands it,
    /// so that the output is seen.
    script_collapsed: bool,
    /// Memory of the layout of the three panels between two launches (#148):
    /// live geometry of the detached windows, where they open, what was last
    /// handed to the preferences. The collapsed and detached flags above stay
    /// the single source; `panel_memory.rs` reads them and sends
    /// `Action::RememberPanelLayout` on every change.
    panel_memory: panel_memory::PanelMemory,
    /// What the main window last looked like (size, maximized) and what was
    /// handed to the preferences (#582, `main_window_memory.rs`).
    main_window_memory: main_window_memory::MainWindowMemory,
    /// The detached window of each panel, in [`PanelKind::ALL`] order (#475, L3):
    /// the flag of Reattach, whether it registers itself, its sender identity.
    /// Reached by the window's own pass under the application lock.
    panel_windows: [detached_panel::PanelWindow; 3],
    /// What the detached panels showed the last time any window looked (a root
    /// pass or a panel's own pass): a change wakes them.
    panels_seen: Option<detached_panel::PanelsView>,
    /// Content tabs (`Book`/`Graph`/`Matrix`/`Note`) currently
    /// detached into a separate OS window — see the top doc of
    /// `window_detach.rs`, § Generic detaching of content tabs. One entry per detached tab; absent from
    /// `floating_tabs` while it is (same invariant as `pm_detached`
    /// for the Project Manager, generalized to several simultaneous tabs).
    /// The workbooks detached into their own OS window (#475, L2): the view
    /// state of each, reached by the window's own pass under the application
    /// lock. Absent from `floating_tabs` while detached.
    detached_books: HashMap<NodeId, detached_book::DetachedBook>,
    /// The graphs detached into their own OS window (#475, L1): the view state
    /// of each, reached by the window's own pass under the application lock.
    /// Absent from `floating_tabs` and from `graph_views` while detached.
    detached_graphs: HashMap<NodeId, detached_graph::DetachedGraph>,
    /// Native Wayland: a detached window closes itself in its own pass (#475,
    /// L4). Read once by the root from its window handle; false under X11 and
    /// on Windows, where the root closes it (see `detached_graph.rs`).
    windows_close_themselves: bool,
    /// The windows of graphs that closed themselves and that the root removed
    /// from the list: each one needs one pass of its own to leave egui.
    released_windows: Vec<egui::ViewportId>,
    /// Position of each floating window, in logical coordinates of the
    /// workspace, moved by the house title bar and bounded by
    /// `clamp_to_workspace` and `bound_drag` — sole source of truth of the position.
    window_positions: HashMap<Tab, egui::Pos2>,
    /// Logical size of each floating window, modified by the house resize
    /// handles ([`floating_resize_handles`](crate::app::window_chrome::floating_resize_handles),
    /// 4 sides + 4 corners) — sole source of truth of the size, as
    /// `window_positions` is of the position.
    window_sizes: HashMap<Tab, egui::Vec2>,
    /// The figure each open graph window last painted (size and display
    /// scale), from which the window follows the figure when its size changes
    /// (#394). Window geometry: stays in the shell (invariant 2). Cleared with
    /// the windows when a project is opened, so that opening resizes nothing.
    figure_follow: HashMap<NodeId, window_placement::FigureFollow>,
    /// Was the pick mode on at the end of the last pass (#630)? The windows are
    /// woken when it changes, so that the frames appear and go.
    pick_was_on: bool,
    /// The refusals of the pick mode the windows were already woken for.
    pick_refusals_told: u64,
    /// Current scroll of the workspace (MDI area, no fixed size: its extent is
    /// [`workspace_extent`](crate::app::window_placement::workspace_extent)) — see its doc. `window_positions`/`window_sizes`
    /// above, and the geometry persisted in the project, are expressed
    /// in the logical coordinates of this space, not in screen pixels;
    /// [`StokesForgeApp::ui`](eframe::App::ui) applies this offset at painting. Transient, like the scroll position of an
    /// `egui::ScrollArea`: never persisted.
    workspace_scroll: egui::Vec2,
    /// Last geometry (with its state) sent to the actor, so as not to send it
    /// a request at every frame while a window stays
    /// still.
    saved_window_geometries: HashMap<NodeId, WindowGeometry>,
    /// Last known **floating** rectangle of each window, in
    /// workspace coordinates. It survives closing,
    /// maximizing and detaching (issue #16) and takes precedence over the snapshot,
    /// which `AppState::set_window_geometry` does not refresh: without it, a
    /// reopened window would take the geometry of the project load again.
    floating_rects: HashMap<NodeId, egui::Rect>,
    /// Current selection in the Project Manager tree (§6) — Ctrl/Cmd-click
    /// toggles membership; consumed by "Show"/"Hide".
    /// Independent of `selection.rs`, specific to the data grid.
    pm_selection: HashSet<project_manager::PmEntry>,
    /// Last active content observed to follow the simple selection (#146).
    pm_last_active_tab: Option<Tab>,
    /// File where to drop a capture of the window, if one is requested
    /// (verification mechanism, see [`StokesForgeApp::screenshot`]).
    screenshot: Option<std::path::PathBuf>,
    /// Frames remaining to let through before requesting the capture.
    screenshot_delay: u32,
    /// Auto-close delay, if requested (verification mechanism).
    autoquit: Option<Duration>,
    /// Instant of the first rendering, from which the auto-close delay is measured.
    first_frame: Option<Instant>,
    /// The window asked to close (cross, Alt+F4, Quit): to be posted to
    /// the state like `Action::Quit` (#229).
    close_requested: bool,
    /// The state released the closing: the next request is no longer held back.
    quit_confirmed: bool,
    /// Whether a dialog was open in the main window at the end of the previous
    /// root pass: the opening of one is announced once (#472).
    dialog_was_open: bool,
    /// The detached window whose action opened a dialog in this pass (#472).
    dialog_opener: Option<egui::ViewportId>,
    /// The free windows of the open extensions (#617): a list of their own,
    /// apart from the tabs (every tab is a node window saved in the `.stf`).
    extension_windows: extension_panel::Windows,
}

impl StokesForgeApp {
    /// Builds the application around a state.
    ///
    /// # Initial layout
    ///
    /// Neither the Project Manager nor the script console enter into this
    /// plan: they are fixed panels painted separately (see
    /// [`StokesForgeApp::project_manager_panel`] and [`StokesForgeApp::script_panel`]),
    /// not floating windows. If the project contains at least one
    /// workbook, its tab opens as a floating window, followed by the tab of
    /// the first graph if there is one — showing something without anyone
    /// having to click, like the former default behavior. Without any
    /// workbook or graph, no floating window opens (only the fixed
    /// panels and the menu bar are visible).
    ///
    /// # Auto-close
    ///
    /// If the environment variable `STOKESFORGE_APP_AUTOQUIT_MS` contains an
    /// integer, the window closes by itself after this delay in
    /// milliseconds, measured from the first rendering. **It is a verification
    /// mechanism, not a feature**: it makes it possible to prove from the
    /// command line that the window opens and really paints — which no
    /// `cargo` test can do — without a human having to click. An unreadable
    /// value is silently ignored: the bench must not refuse
    /// to start because of verification tooling.
    pub fn new(state: AppState) -> Self {
        Self::build(state, false)
    }

    /// Like [`Self::new`] for a project **read from a file** (#513): a file
    /// without saved window states opens no window, where an in-memory project
    /// (the demo, a test) opens its first workbook and first graph.
    pub fn new_from_file(state: AppState) -> Self {
        Self::build(state, true)
    }

    fn build(state: AppState, from_file: bool) -> Self {
        let autoquit = std::env::var(AUTOQUIT_ENV)
            .ok()
            .and_then(|raw| raw.trim().parse::<u64>().ok())
            .map(Duration::from_millis);

        let restored = window_detach::RestoredWindows::from_state(&state, from_file);
        // Without a workbook or graph to show, no floating window
        // opens — neither the script console nor the Project Manager has its
        // place here, they are fixed panels.

        let window_title = state.window_title();
        Self {
            state,
            pending_viewports: None,
            shared_self: std::sync::Weak::new(),
            figure_offer: None,
            figure_offer_captured: false,
            server: None,
            server_stop_told: false,
            file_picker: FilePicker::default(),
            folder_opener: open_folder_in_file_manager,
            office_system: default_office_system(),
            window_title,
            logo: None,
            about_logo_texture: None,
            toolbars: ToolbarState::default(),
            drag_live: None,
            om_detached: false,
            om_collapsed: false,
            pm_open: true,
            pm_collapsed: false,
            script_open: true,
            script_detached: false,
            active_detached: None,
            floating_tabs: restored.floating_tabs,
            cascade_rank: restored.cascade_rank,
            next_cascade: restored.next_cascade,
            focus_next: None,
            raise_detached: Vec::new(),
            graph_views: HashMap::new(),
            theme_drawings: None,
            collapsed_tabs: restored.collapsed_tabs,
            maximized_tab: restored.maximized_tab,
            layout_entries: HashMap::new(),
            layout_actions: Vec::new(),
            action_origins: Vec::new(),
            picker_origin: None,
            pm_detached: false,
            script_collapsed: true,
            panel_memory: panel_memory::PanelMemory::default(),
            main_window_memory: main_window_memory::MainWindowMemory::default(),
            panel_windows: Default::default(),
            panels_seen: None,
            detached_books: HashMap::new(),
            detached_graphs: HashMap::new(),
            windows_close_themselves: false,
            released_windows: Vec::new(),
            window_positions: HashMap::new(),
            window_sizes: HashMap::new(),
            figure_follow: HashMap::new(),
            pick_was_on: false,
            pick_refusals_told: 0,
            workspace_scroll: egui::Vec2::ZERO,
            saved_window_geometries: restored.saved_window_geometries,
            floating_rects: restored.floating_rects,
            pm_selection: HashSet::new(),
            pm_last_active_tab: None,
            autoquit,
            first_frame: None,
            close_requested: false,
            quit_confirmed: false,
            dialog_was_open: false,
            dialog_opener: None,
            extension_windows: extension_panel::Windows::default(),
            screenshot: std::env::var_os(SCREENSHOT_ENV).map(std::path::PathBuf::from),
            screenshot_delay: SCREENSHOT_SETTLE_FRAMES,
        }
    }

    /// Opens as windows the workbooks an import created (import into new
    /// workbooks), found by their ids and not by counting a folder's children.
    fn open_new_workbooks(&mut self, new_books: Vec<NodeId>) {
        for book in new_books {
            if self.state.tree().node(book).is_some_and(|node| {
                matches!(
                    node.kind(),
                    stokesforge_core::node::NodeKind::Workbook { .. }
                )
            }) {
                self.open_tab(Tab::Book(book));
            }
        }
    }

    /// Opens the import window on the active workbook (maximized, or in the
    /// foreground, or the only detached workbook) — File menu and Ctrl+".
    fn open_import_dialog(&mut self) {
        let active_book = self.active_book();
        self.state.open_import(active_book);
    }

    /// The active workbook: maximized, otherwise in the foreground, otherwise the only
    /// detached workbook.
    fn active_book(&self) -> Option<NodeId> {
        let mut detached_books = self.detached_books.keys().copied();
        let only_detached_book = detached_books
            .next()
            .filter(|_| detached_books.next().is_none());
        self.maximized_tab
            .or_else(|| self.floating_tabs.last().copied())
            .and_then(|tab| match tab {
                Tab::Book(book) => Some(book),
                _ => None,
            })
            .or(only_detached_book)
    }

    /// Is `tab` detached into its own OS window (a graph, or a workbook)?
    fn is_tab_detached(&self, tab: Tab) -> bool {
        match tab {
            Tab::Graph(graph) => self.detached_graphs.contains_key(&graph),
            Tab::Book(book) => self.detached_books.contains_key(&book),
            Tab::Matrix(_) | Tab::Note(_) | Tab::ScriptSettings(_) => false,
        }
    }

    /// Every content tab detached into its own OS window.
    fn detached_tab_list(&self) -> Vec<Tab> {
        self.detached_books
            .keys()
            .map(|book| Tab::Book(*book))
            .chain(self.detached_graphs.keys().map(|graph| Tab::Graph(*graph)))
            .collect()
    }

    /// Every OS window that is open right now besides the root: the detached
    /// content windows and the detached panels. The windows [`server::wake`]
    /// wakes, never a closed one.
    fn open_viewports(&self) -> Vec<egui::ViewportId> {
        self.detached_tab_list()
            .iter()
            .map(egui::ViewportId::from_hash_of)
            .chain(
                PanelKind::ALL
                    .into_iter()
                    .filter(|kind| self.panel_has_window(*kind))
                    .map(detached_panel::panel_viewport_id),
            )
            .collect()
    }

    /// Takes down the detached window of `tab`, if any, and tells the OS to
    /// close it. Returns whether there was one.
    fn remove_detached_window(&mut self, ctx: &egui::Context, tab: Tab) -> bool {
        let removed = match tab {
            Tab::Graph(graph) => self.release_graph_window(graph).is_some(),
            Tab::Book(book) => self.release_book_window(book).is_some(),
            Tab::Matrix(_) | Tab::Note(_) | Tab::ScriptSettings(_) => false,
        };
        if removed {
            ctx.send_viewport_cmd_to(
                egui::ViewportId::from_hash_of(tab),
                egui::ViewportCommand::Close,
            );
        }
        removed
    }

    /// [`Self::collect_shortcuts`], with Undo and Redo held back and returned: the
    /// caller appends them after the actions the frame's gestures produce. A
    /// Ctrl+Z pressed in the very frame a drag is released then undoes that
    /// drag, instead of the step before it (#398).
    fn collect_shortcuts_deferring_history(
        &mut self,
        ctx: &egui::Context,
        actions: &mut Vec<Action>,
    ) -> Vec<Action> {
        let start = actions.len();
        self.collect_shortcuts(ctx, actions);
        let (history, others): (Vec<Action>, Vec<Action>) = actions
            .split_off(start)
            .into_iter()
            .partition(|action| matches!(action, Action::Undo | Action::Redo));
        actions.extend(others);
        history
    }

    /// Consumes the shortcuts at the context level and turns them into actions.
    fn collect_shortcuts(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        if self.state.blocking_dialog() {
            return;
        }
        let mut save_as = false;
        let mut open = false;
        let mut import = false;
        let mut export = false;
        // The sheet gestures do not apply during an entry in a
        // field, nor during the editing of a tab name.
        let typing = keyboard_focus_outside_grid(ctx)
            || self.state.renaming_sheet().is_some()
            || project_manager::has_focus(ctx);
        let active_sheet = self.active_content_tab(ctx).and_then(|tab| match tab {
            Tab::Book(book) => self.state.selected_sheet_in(book),
            _ => None,
        });
        ctx.input_mut(|input| {
            if input.consume_shortcut(&SHORTCUT_NEW_PROJECT) && self.state.can_new_project() {
                actions.push(Action::NewProject {
                    pending_edits: false,
                });
            }
            // Ctrl+Shift+S must be tested before Ctrl+S: the extra
            // modifiers stay compatible with the latter.
            if input.consume_shortcut(&SHORTCUT_SAVE_AS) {
                save_as = true;
            } else if input.consume_shortcut(&SHORTCUT_SAVE) {
                actions.push(Action::Save);
            }
            if input.consume_shortcut(&SHORTCUT_OPEN)
                && self.state.replace_project_blocked().is_none()
            {
                open = true;
            }
            if input.consume_shortcut(&SHORTCUT_EXPORT_GRAPH) {
                export = true;
            }
            if input.consume_shortcut(&SHORTCUT_RUN_SCRIPT) {
                actions.push(Action::RunScript);
            }
            if !typing {
                if let Some(sheet) = active_sheet {
                    if input.consume_shortcut(&SHORTCUT_DUPLICATE_SHEET) {
                        actions.push(Action::DuplicateSheet(sheet));
                    }
                }
            }
            if input.consume_shortcut(&SHORTCUT_IMPORT)
                || input.consume_shortcut(&SHORTCUT_IMPORT_QWERTY)
            {
                import = true;
            }
        });
        if import && self.state.import_state().is_none() {
            self.open_import_dialog();
        }
        collect_undo_redo_shortcuts(ctx, actions);
        if save_as {
            self.choose_save_path(actions);
        }
        if open {
            self.choose_open_path(actions);
        }
        // The active graph, computed as for the menu bar: the
        // shortcut acts only where the "Graph" menu exists.
        let active_tab = self.active_content_tab(ctx);
        if let Some(graph) = active_graph(active_tab_kind(active_tab)).filter(|_| export) {
            self.request_graph_export(graph, actions);
        }
    }

    /// Asks for the file to open: the picker opens on a separate thread
    /// (#192), the answer comes back through [`StokesForgeApp::poll_file_picker`].
    /// The "edit this object" mode (#577), once per pass: the graph of the
    /// document as the window shows it (zoom, pan: only the zoom is published,
    /// the graph is read from the model at the send) frames the picture sent
    /// back, and a caller that asks to be brought to the front is obeyed.
    fn follow_edited_object(&mut self, ctx: &egui::Context) {
        self.serve_object_finish(ctx);
        if let Some(graph) = self.state.object_graph() {
            let zoom = self.read_graph_view(graph, |view| view.view().clone());
            self.state.set_object_framing(zoom);
        }
        if let Some(token) = self.state.take_object_raise() {
            // The caller's activation token (#577) is what lets a Wayland window come
            // forward: the patched winit uses it in the `Focus` that follows.
            #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
            if let Some(token) = token {
                winit::platform::startup_notify::hand_over_activation_token(token);
            }
            #[cfg(not(all(unix, not(target_os = "macos"), not(target_os = "android"))))]
            let _ = token;
            // A minimised window ignores `Focus` (winit's Windows backend does
            // nothing then): restore it first (#579).
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }
    }

    /// A `finish` of the caller (#577) asks the window to commit what is typed on
    /// a graph (a title, a note: it lives only in the window) before the changes
    /// are sent. Served by the first pass of any window, the root or a detached
    /// graph; the state goes on by itself if no window passes in time.
    pub(super) fn serve_object_finish(&mut self, ctx: &egui::Context) {
        self.state.note_object_window_pass();
        let typing = self.graph_text_editing(ctx);
        self.state.set_object_typing(typing);
        if self.state.take_object_finish_request() {
            self.commit_view_entries(ctx);
            self.state.object_finish_go();
        }
    }

    fn choose_open_path(&mut self, actions: &mut Vec<Action>) {
        actions.push(Action::PickFile(PickRequest::OpenProject));
    }

    /// Hands the application the logo read at start (#388).
    pub fn set_logo(&mut self, logo: Option<egui::IconData>) {
        self.logo = logo;
        self.about_logo_texture = None;
    }

    /// The texture of the logo for About: created at the first call while About
    /// is open, then reused. `None` for a build without logo.
    fn about_logo(&mut self, ctx: &egui::Context) -> Option<egui::TextureId> {
        if !self.state.about_open() {
            return None;
        }
        if self.about_logo_texture.is_none() {
            let image = crate::app_logo::texture_image(self.logo.as_ref()?);
            self.about_logo_texture =
                Some(ctx.load_texture("stokesforge-logo", image, egui::TextureOptions::LINEAR));
        }
        self.about_logo_texture
            .as_ref()
            .map(egui::TextureHandle::id)
    }

    /// Takes up the toolbar layout from the user's preferences. Separate from
    /// [`StokesForgeApp::new`] so that the tests do not read the machine's
    /// file.
    pub fn load_toolbar_layout(&mut self, preferences: &Preferences) {
        let layout = preferences
            .toolbars()
            .map_or_else(ToolbarLayout::default, ToolbarLayout::from_json);
        self.toolbars = ToolbarState::new(layout);
    }

    /// Saves the bar layout into `preferences.json`; a failure
    /// is told in the status bar as an orange (done, but not kept), the layout
    /// stays applied.
    fn save_toolbar_layout(&mut self) {
        let layout = self.toolbars.layout().to_json();
        if let Err(err) = Preferences::load().save_toolbars(layout) {
            self.state.warn(tr!(
                "status-toolbars-not-saved",
                detail = errors::io::error_message(&err)
            ));
        }
    }

    /// Applies the language right away (the texts are redrawn at the next
    /// frame) and saves it into `preferences.json`. A save
    /// that fails is told in the status bar; the language stays applied.
    fn choose_language(&mut self, language: i18n::Language) {
        i18n::set_language(language);
        if let Err(err) = Preferences::load().save_language(language.tag()) {
            self.state.warn(tr!(
                "status-language-not-saved",
                detail = errors::io::error_message(&err)
            ));
        }
    }

    /// Asks for the save destination; same circuit as for opening.
    fn choose_save_path(&mut self, actions: &mut Vec<Action>) {
        actions.push(Action::PickFile(PickRequest::SaveProjectAs {
            suggested: suggested_file_name(self.state.path()),
        }));
    }

    /// What every pass of the application may need before it acts, whichever
    /// window it paints (#475, step 2): the root runs it, and a detached window
    /// will run it too from L1 on, so that a Save As started there is answered
    /// in its own pass. Today only the file picker (its answer is applied
    /// where its request came from). Not in it: the busy-indicator repaints and
    /// the opening of the workbooks an import created (`poll_background_jobs`),
    /// the window title and status, the figure offer: they belong to the root.
    fn pass_prelude(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        self.poll_file_picker(ctx, actions);
    }

    /// Starts the requested pickers, then applies the answer of the one that
    /// has just finished (#192). Never blocks.
    fn poll_file_picker(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let start = actions.len();
        self.poll_file_picker_result(ctx, actions);
        // What the picker answers belongs to the window that asked for it.
        if actions.len() > start {
            if let Some(viewport) = self.picker_origin.take() {
                self.action_origins.push((start..actions.len(), viewport));
            }
        }
    }

    fn poll_file_picker_result(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        if self.file_picker.is_open() {
            // Safety net: the thread wakes the interface, this covers a lost wake-up.
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        let Some((request, picked)) = self.file_picker.poll() else {
            return;
        };
        let Some(paths) = picked else {
            // Without a chosen file, a gesture that was waiting for the save
            // (Save answer, #229) is abandoned.
            if matches!(request, PickRequest::SaveProjectAs { .. }) {
                actions.push(Action::ConfirmUnsaved(UnsavedChoice::Cancel));
            }
            return;
        };
        let first = paths.first().cloned();
        // Only file dialogs feed the "last folder" (not a drop, not a recent file).
        self.state.remember_picked_folder(&request, &paths);
        match request {
            PickRequest::OpenProject => {
                if let Some(path) = first {
                    actions.push(Action::OpenProject {
                        path: path.display().to_string(),
                        pending_edits: false,
                    });
                }
            }
            PickRequest::SaveProjectAs { .. } => {
                if let Some(path) = first {
                    actions.push(Action::SaveAs {
                        path: path.display().to_string(),
                    });
                }
            }
            PickRequest::ExportGraph { spec, data, .. } => {
                if let Some(path) = first {
                    actions.push(Action::ExportGraph { path, spec, data });
                }
            }
            PickRequest::ExportImportRecipe { .. } => {
                if let Some(path) = first {
                    self.state.export_import_recipe(&path);
                }
            }
            PickRequest::ImportImportRecipe => {
                if let Some(path) = first {
                    self.state.import_import_recipe(&path);
                }
            }
            PickRequest::AddImportFiles => self.state.add_import_paths(paths),
            PickRequest::ImportScriptSettings => {
                if let Some(path) = first {
                    actions.push(Action::ImportScriptSettings { path });
                }
            }
            PickRequest::ExportScriptSettings { settings, .. } => {
                if let Some(path) = first {
                    actions.push(Action::ExportScriptSettings { settings, path });
                }
            }
            PickRequest::ChooseDefaultFolder { kind } => {
                if let Some(path) = first {
                    self.state.apply_default_folder_pick(kind, &path);
                }
            }
            PickRequest::RunScriptFile => {
                if let Some(path) = first {
                    actions.push(Action::RunScriptFile { path });
                }
            }
            PickRequest::OpenExtensionFile => {
                if let Some(path) = first {
                    actions.push(Action::ExtensionOpen { path, sheet: None });
                }
            }
            PickRequest::ChoosePythonInterpreter { extension } => {
                if let Some(path) = first {
                    self.state.choose_extension_interpreter(&extension, &path);
                }
            }
        }
    }

    fn active_content_tab(&mut self, ctx: &egui::Context) -> Option<Tab> {
        if !ctx.input(|input| input.focused) {
            for (&book, window) in &self.detached_books {
                if window.focused {
                    self.active_detached = Some(Tab::Book(book));
                }
            }
            for (&graph, window) in &self.detached_graphs {
                if window.focused {
                    self.active_detached = Some(Tab::Graph(graph));
                }
            }
        }
        self.current_content_tab()
    }

    /// [`Self::current_content_tab`] for the stress checks.
    #[cfg(test)]
    fn current_content_tab_for_test(&self) -> Option<Tab> {
        self.current_content_tab()
    }

    /// The content tab in front, as the last root pass left it: what the
    /// detached panels follow (#475).
    fn current_content_tab(&self) -> Option<Tab> {
        self.active_detached
            .filter(|tab| self.is_tab_detached(*tab))
            .or(self.maximized_tab)
            .or_else(|| self.floating_tabs.last().copied())
    }

    /// The bars and the export also read the detached view targeted by the panel.
    fn read_graph_view<R>(&self, graph: NodeId, read: impl FnOnce(&GraphView) -> R) -> Option<R> {
        match self.detached_graphs.get(&graph) {
            Some(window) => Some(read(&window.view)),
            None => self.graph_views.get(&graph).map(read),
        }
    }

    fn request_graph_export(&mut self, graph: NodeId, actions: &mut Vec<Action>) {
        let tree = self.state.snapshot().tree.clone();
        self.with_graph_view(graph, |view| {
            request_graph_export(Some(view), &tree, graph, actions)
        });
    }

    /// A range written in the Axes page, or by a script, replaces the zoom of
    /// that axis only (#583), so it shows at once. Not a model change: the
    /// zoom stays out of the history. Same path for docked and detached views.
    fn drop_zoom_of_written_ranges(&mut self, window_writes: Vec<plot_settings::RangeWrite>) {
        let writes = window_writes
            .into_iter()
            .chain(self.state.take_script_range_writes())
            .collect::<Vec<_>>();
        for (graph, layer, side) in writes {
            self.with_graph_view(graph, |view| view.clear_axis_framing(layer, side));
        }
    }

    /// Same selection view for floating and detached graphs.
    fn with_graph_view<R>(
        &mut self,
        graph: NodeId,
        run: impl FnOnce(&mut GraphView) -> R,
    ) -> Option<R> {
        match self.detached_graphs.get_mut(&graph) {
            Some(window) => Some(run(&mut window.view)),
            None => Some(run(self.graph_views.entry(graph).or_default())),
        }
    }

    /// The curves chosen in the Series list are the graph's selection (#510),
    /// the whole set with the list's own anchor (#705).
    fn select_from_series_list(
        &mut self,
        (graph, target, others, anchor): (
            NodeId,
            stokesforge_app_state::object_manager::VisibilityTarget,
            Vec<stokesforge_app_state::object_manager::VisibilityTarget>,
            Option<stokesforge_app_state::object_manager::VisibilityTarget>,
        ),
    ) {
        let Some(spec) = stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)
        else {
            return;
        };
        self.with_graph_view(graph, |view| {
            select_manager_target(view, Some(target), &spec);
            let others: Vec<_> = others.into_iter().filter_map(object_ref_of).collect();
            if let (Some(lead), false) = (object_ref_of(target), others.is_empty()) {
                view.select_object_set(lead, &others, anchor.and_then(object_ref_of), &spec);
            }
        });
    }

    fn selected_series(&self, graph: NodeId) -> Option<stokesforge_plot::SeriesRef> {
        self.read_graph_view(graph, GraphView::selected_series)
            .flatten()
    }

    /// Drops a capture of the window into the file named by
    /// `STOKESFORGE_APP_SCREENSHOT`, then asks for no more.
    ///
    /// **Verification mechanism, not a feature** — exactly like the
    /// auto-close, and for a neighboring need that appeared with
    /// phase R4: on a rendering work package, "the window opens and does not
    /// crash" is no longer enough, one must be able to *look* at what it
    /// paints. The tests cover the geometry (`stokesforge-render-egui`), not
    /// the appearance; and a capture taken by the window itself is the
    /// only way to get at it under Wayland, where no external tool can
    /// photograph a given window.
    ///
    /// The format is **binary PPM** (`P6`), seven lines of code and no new
    /// dependency. Converting it to PNG is a matter of
    /// `magick capture.ppm capture.png`; bringing a PNG encoder into
    /// the bench for a verification tool would be paying dearly for a comfort.
    ///
    /// A write error is reported on the error output and nothing
    /// more: the bench must not stop because verification tooling
    /// failed.
    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else {
            return;
        };
        if self.screenshot_delay > 0 {
            self.screenshot_delay -= 1;
            ctx.request_repaint();
            return;
        }
        // A capture arrives at the frame *following* the request: as long as
        // nothing has been received, we ask again.
        let image = ctx.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        let Some(image) = image else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            ctx.request_repaint();
            return;
        };
        self.screenshot = None;

        let [width, height] = image.size;
        let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
        for pixel in &image.pixels {
            let [r, g, b, _] = pixel.to_srgba_unmultiplied();
            ppm.extend_from_slice(&[r, g, b]);
        }
        match std::fs::write(&path, ppm) {
            Ok(()) => eprintln!("[stokesforge-app] capture written: {}", path.display()),
            Err(err) => eprintln!(
                "[stokesforge-app] capture impossible in {}: {err}",
                path.display()
            ),
        }
    }

    /// Closes the window once the state has accepted Quit (#229).
    fn close_when_ready(&mut self, ctx: &egui::Context) {
        if self.state.take_quit_ready() {
            self.quit_confirmed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if self.state.quit_waits_for_autosave() {
            // Quit waits for the recovery copy being written (#475): the
            // thread wakes the window at the end of the write, and this look is
            // the fallback.
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    /// Closes the window if the auto-close delay has elapsed.
    fn autoquit(&mut self, ctx: &egui::Context) {
        let Some(delay) = self.autoquit else {
            return;
        };
        let start = *self.first_frame.get_or_insert_with(Instant::now);
        let elapsed = start.elapsed();
        if elapsed >= delay {
            // Verification tooling: asks for nothing (#229).
            self.quit_confirmed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            // Without an input event, egui does not redraw: it must be
            // asked to wake up, otherwise the deadline never arrives.
            ctx.request_repaint_after(delay - elapsed);
        }
    }
}

/// The system the LibreOffice module jobs run on (#577): the real computer.
#[cfg(not(test))]
fn default_office_system(
) -> std::sync::Arc<dyn stokesforge_app_state::state::office_module::OfficeSystem> {
    std::sync::Arc::new(stokesforge_app_state::state::office_module::RealOfficeSystem::default())
}

/// In the tests the default refuses everything: a test that reaches a job
/// installs its own fake (`office_system`).
#[cfg(test)]
fn default_office_system(
) -> std::sync::Arc<dyn stokesforge_app_state::state::office_module::OfficeSystem> {
    use std::path::{Path, PathBuf};
    use stokesforge_app_state::state::office_module::{OfficeCause, OfficeSystem, UnopkgOutput};
    struct Refuse;
    impl OfficeSystem for Refuse {
        fn find_unopkg(&self) -> Option<PathBuf> {
            panic!("a test ran the real LibreOffice module system")
        }
        fn office_running(&self) -> bool {
            panic!("a test ran the real LibreOffice module system")
        }
        fn run_unopkg(&self, _: &Path, _: &[String]) -> Result<UnopkgOutput, OfficeCause> {
            panic!("a test ran a real unopkg")
        }
        fn stage_package(&self, _: &[u8]) -> std::io::Result<PathBuf> {
            panic!("a test wrote a real package")
        }
        fn unstage_package(&self, _: &Path) {}
        fn program(&self) -> PathBuf {
            PathBuf::new()
        }
    }
    std::sync::Arc::new(Refuse)
}

/// Opens `folder` in the system's file manager, creating it first if it does not
/// exist yet (the configuration folder is only created by the first write). The
/// program is started and left alone; a thread waits for it so that it does not
/// stay a zombie.
fn open_folder_in_file_manager(folder: &std::path::Path) -> std::io::Result<()> {
    // A folder that is missing is created; a file that exists (the log of an
    // extension, #617) opens in its own program.
    if !folder.exists() {
        std::fs::create_dir_all(folder)?;
    }
    #[cfg(target_os = "windows")]
    let program = "explorer";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let program = "xdg-open";
    let mut child = std::process::Command::new(program)
        .arg(folder)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

impl eframe::App for StokesForgeApp {
    /// A window close (cross, Alt+F4, File › Quit) goes through the
    /// question "Discard Changes · Cancel · Save" (S-F3, #229): held back here
    /// (also with the window minimized, where only `logic` runs), it becomes
    /// `Action::Quit`, and the window closes when the state releases it.
    /// While a dialog is open (it blocks the main window), the cross only
    /// flashes the dialog, like a click outside it, as in most applications
    /// (#533): nothing can then quit in the middle of a dialog and its undo
    /// group.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.quit_confirmed && ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.close_requested = self.state.open_dialog().is_none();
            if !self.close_requested {
                dialogs::flash_open_modal(ctx);
            }
        }
        self.follow_edited_object(ctx);
        // The autosave (#317) is the server thread's (#475); `logic` polls it
        // only when no thread runs (a bench, a test, a thread that ended).
        self.poll_autosave_without_server(ctx);
    }

    /// The sizes and positions the detached panels reported since the last
    /// change of their state (#148).
    fn on_exit(&mut self) {
        self.flush_panel_layout();
        self.flush_main_window();
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        // `Context` is an `Arc`: the clone avoids the read borrow of the painted Ui.
        let ctx = ui.ctx().clone();
        // Before any window closes itself (a no-op after the first pass).
        viewport_ghosts::install(&ctx);
        self.sync_window_title_and_status(&ctx);
        self.prepare_panel_windows();
        let published_stamp = snapshot_stamp(self.state.snapshot());
        let mut actions = Vec::new();
        // These queues are applied only after the floating stack is painted.
        let mut open_requests = Vec::new();
        let mut detach_requests = Vec::new();
        let mut close_requests = Vec::new();
        let mut geometry_updates = Vec::new();
        let active_tab = self.active_content_tab(&ctx);
        self.follow_project_manager_active_tab(&ctx, active_tab);

        begin_file_drop(&ctx);
        stokesforge_shared_pieces::object_dnd::forget_abandoned(&ctx, &mut self.drag_live);
        self.poll_background_jobs(&ctx);
        window_band::publish_dialog(&ctx, self.state.open_dialog());
        // The pick mode (#630): Esc ends it before any other key reader.
        if let Some(action) = self.pick_pass_start(&ctx) {
            actions.push(action);
        }
        self.answer_refusals(&ctx);
        // One entry in the application: a press in the main window ends the
        // entry held by a detached workbook.
        self.commit_entry_held_elsewhere(&ctx, detached_book::PassOf::Root);
        self.pass_prelude(&ctx, &mut actions);
        if std::mem::take(&mut self.close_requested) {
            actions.push(Action::Quit {
                pending_edits: false,
            });
        }
        publish_saved_colors(&ctx, &self.state);
        extension_panel::publish(&ctx, &self.state);
        analysis_menu::publish_last_presets(&ctx, &self.state);
        theme_menu::publish(&ctx, &self.state);
        graph_targets::publish(&ctx, &self.floating_tabs, self.detached_tab_list().iter());
        let history = self.collect_shortcuts_deferring_history(&ctx, &mut actions);
        self.begin_layout_frame(&ctx, active_graph(active_tab_kind(active_tab)));
        // Ctrl+C on the active graph, before panels and contents read
        // the `Event::Copy` (#149).
        self.request_active_figure_copy(&ctx, active_tab, &mut actions);

        // The order of these calls determines the extent of the egui panels (#115).
        self.menu_bar(ui, &ctx, &mut actions, active_tab);
        self.show_toolbars(ui, &ctx, active_tab, &mut actions);
        self.status_bar(ui, &mut actions);
        // A Reattach the panel windows raised is carried out before the panels
        // are painted, so that the docked panel appears in the same pass.
        self.drain_detached_panel_flags(&ctx);
        self.script_panel(ui, &ctx, &mut actions);
        self.show_project_manager(ui, &mut open_requests, &mut close_requests, &mut actions);
        self.object_manager_panel(ui, active_tab, &mut actions);
        self.show_detached_panels(&ctx);
        self.show_detached_books(&ctx);
        self.drain_detached_book_flags(&ctx);
        self.show_detached_graphs(&ctx);
        self.drain_detached_graph_flags(&ctx);
        let workspace = self.show_workspace(
            ui,
            active_tab,
            &mut actions,
            &mut detach_requests,
            &mut close_requests,
            &mut geometry_updates,
        );
        // The free windows of the extensions (#617), above the workspace.
        let extension_graph = active_graph(active_tab_kind(active_tab));
        let extension_sheet = self
            .active_book()
            .and_then(|book| self.state.selected_sheet_in(book));
        self.show_extension_windows(
            &ctx,
            workspace,
            extension_graph,
            extension_sheet,
            &mut actions,
        );

        for (tab, rect) in geometry_updates {
            self.remember_window_geometry(tab, rect);
        }
        // Every dialog is painted here, by the root, whatever window the
        // gesture that opened it came from (#472).
        self.show_edit_dialogs(&ctx, &mut actions);
        if let Some(action) = finish_file_drop(&ctx) {
            actions.push(action);
        }
        for project in self.state.take_projects_to_open() {
            open_project_in_new_window(&project);
        }
        self.apply_window_requests(&ctx, open_requests, detach_requests, close_requests);
        self.blocking_confirmations(&ctx, &mut actions);
        self.refresh_monitors(|| frame.winit_window().map(|w| w.available_monitors().count()));
        if let Some(wayland) = detached_graph::native_wayland(frame) {
            self.windows_close_themselves = wayland;
        }
        self.sync_panel_layout(&mut actions);
        self.sync_main_window(&ctx, &mut actions);
        self.drain_layout_actions(&mut actions);
        actions.extend(history);
        self.dispatch_actions(&ctx, actions);
        // The windows are woken when the pick starts or ends (their frames).
        self.follow_pick_mode(&ctx);
        self.close_when_ready(&ctx);
        self.capture_figure_offer(frame);
        self.offer_figure();

        self.sync_window_views();
        page_layout::note_field_focus(&ctx);
        let changed = snapshot_stamp(self.state.snapshot()) != published_stamp;
        // What the detached panels show besides the model (selection, open
        // windows, cut nodes, the selection of the graph in front) moved since
        // they last looked: only they need to look again.
        let panels_now = self.panels_view();
        if panels_now != self.panels_seen {
            for kind in PanelKind::ALL
                .into_iter()
                .filter(|kind| self.panel_has_window(*kind))
            {
                ctx.request_repaint_of(detached_panel::panel_viewport_id(kind));
            }
        }
        self.panels_seen = panels_now;
        self.announce_opened_dialog(&ctx);
        if changed {
            // A command applied after publication wakes the viewports. The
            // detached windows get their snapshot and their wake-up now, not
            // from the next root pass (a covered root gets none on native
            // Wayland).
            ctx.request_repaint();
            // The windows read the shared state and only need to look again.
            server::wake(
                &ctx,
                true,
                &self.open_viewports(),
                Some(egui::ViewportId::ROOT),
            );
        }
        self.wake_released_windows(&ctx);
        pick_mode::paint_frame(&ctx, &self.state);
        self.screenshot(&ctx);
        self.autoquit(&ctx);
    }
}

impl StokesForgeApp {
    /// For the bench: the graph starts detached into its own window.
    #[doc(hidden)]
    pub fn bench_detach_graph(&mut self, graph: NodeId) {
        let tab = Tab::Graph(graph);
        if !self.floating_tabs.contains(&tab) {
            self.floating_tabs.push(tab);
        }
        self.detach_tab(tab);
    }

    /// For the bench: the graph starts as a floating window of the main one.
    #[doc(hidden)]
    pub fn bench_open_graph(&mut self, graph: NodeId) {
        let tab = Tab::Graph(graph);
        if !self.floating_tabs.contains(&tab) {
            self.floating_tabs.push(tab);
        }
    }

    /// For the bench: the workbook starts detached into its own window.
    #[doc(hidden)]
    pub fn bench_detach_book(&mut self, book: NodeId) {
        let tab = Tab::Book(book);
        if !self.floating_tabs.contains(&tab) {
            self.floating_tabs.push(tab);
        }
        self.detach_tab(tab);
    }

    /// For the bench: the viewport of the detached window of `book`.
    #[doc(hidden)]
    pub fn bench_book_viewport(book: NodeId) -> egui::ViewportId {
        detached_book::book_viewport(book)
    }

    /// For the bench: the Project Manager starts detached into its own window.
    #[doc(hidden)]
    pub fn bench_detach_project_manager(&mut self) {
        self.pm_open = true;
        self.detach_project_manager();
    }

    /// For the bench: the viewport of the detached Project Manager.
    #[doc(hidden)]
    pub fn bench_project_manager_viewport() -> egui::ViewportId {
        detached_panel::panel_viewport_id(PanelKind::Project)
    }

    /// For the bench: the viewport of the detached window of `graph`.
    #[doc(hidden)]
    pub fn bench_graph_viewport(graph: NodeId) -> egui::ViewportId {
        detached_graph::graph_viewport(graph)
    }

    /// Collects the finished jobs before the panels read the snapshot.
    fn poll_background_jobs(&mut self, ctx: &egui::Context) {
        // Probes a script finished on its detached thread **before** painting:
        // without a push notification from the actor, this is the only place
        // that refreshes the snapshot after a script (see the top doc of
        // `stokesforge_app_state::state`). Never blocks, even without a running script.
        self.tell_server_stopped();
        self.poll_jobs_without_server();
        // The work also continues when its console is hidden or collapsed.
        if self.state.script_running() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        // Formula recalculation that the command did not wait for (#239): we
        // take over again at its end; meanwhile, the next frame comes.
        if self.state.recalc_work().is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        // Background import: progress, and creation of the sheets at the end. The
        // created workbooks open as after an immediate import. With the server
        // thread the sheets are created by the thread (#475); this pass only
        // opens the windows of the workbooks it created.
        if self.state.import_progress().is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        for book in self.state.take_books_to_open() {
            self.open_tab(Tab::Book(book));
        }
        for settings in self.state.take_settings_to_open() {
            self.open_tab(Tab::ScriptSettings(settings));
        }
        if !self.server_running() && self.state.import_progress().is_some() {
            // Ids left by an earlier gesture were opened by it already.
            drop(self.state.take_created_books());
            if self.state.poll_import() {
                let created = self.state.take_created_books();
                self.open_new_workbooks(created);
            }
        }
        let imported = self.state.take_imported_paths();
        if !imported.is_empty() {
            remember_recent_imports(&imported);
        }
    }

    /// Paints the bars at the same rank between menus and status, without creating a sub-Ui.
    fn show_toolbars(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        active_tab: Option<Tab>,
        actions: &mut Vec<Action>,
    ) {
        let bar_env = BarEnv {
            root: Some(self.state.tree().root()),
            undo_label: self.state.undo_label(),
            redo_label: self.state.redo_label(),
            new_project_enabled: self.state.can_new_project(),
            replace_blocked: self.state.replace_project_blocked(),
            save_label: self.state.object_save_label(),
            save_blocked: self.state.script_running(),
            export_enabled: active_graph(active_tab_kind(active_tab)).is_some(),
            tools: self.tools_context(active_tab),
            text_format: self.format_target(ctx, active_tab),
            text_style: self.text_format_state(ctx, active_tab),
            object_format: self.object_format_state(active_tab),
            shortcuts: crate::toolbar::ShortcutTexts {
                new_project: ctx.format_shortcut(&SHORTCUT_NEW_PROJECT),
                open: ctx.format_shortcut(&SHORTCUT_OPEN),
                save: ctx.format_shortcut(&SHORTCUT_SAVE),
                save_as: ctx.format_shortcut(&SHORTCUT_SAVE_AS),
                import: SHORTCUT_IMPORT_TEXT.to_string(),
                export: ctx.format_shortcut(&SHORTCUT_EXPORT_GRAPH),
                undo: ctx.format_shortcut(&SHORTCUT_UNDO),
                redo: ctx.format_shortcut(&SHORTCUT_REDO_Y),
            },
        };
        let mut bar_requests = Vec::new();
        self.toolbars.show(ui, &bar_env, &mut bar_requests);
        for request in bar_requests {
            self.run_toolbar_request(ctx, request, active_tab, actions);
        }
        if self.toolbars.take_changed() {
            self.save_toolbar_layout();
        }
    }

    /// The docked Project Manager occupies a single step of the frame.
    fn show_project_manager(
        &mut self,
        ui: &mut egui::Ui,
        open_requests: &mut Vec<Tab>,
        close_requests: &mut Vec<Tab>,
        actions: &mut Vec<Action>,
    ) {
        // A detached panel is painted by its own window (`detached_panel.rs`).
        if !self.pm_open || self.pm_detached {
            return;
        }
        // Fixed panel, painted *before* the `CentralPanel` — see the top
        // doc of the module, § What stays here: this is what guarantees by
        // construction that it is never covered by it nor covers it,
        // like the menu bar (`egui::Panel::top`) painted
        // higher up.
        self.project_manager_panel(ui, open_requests, close_requests, actions);
    }

    /// Entries refused in a detached window (a typed value while a dialog is
    /// open in the main window): said through the same path as a refused
    /// action. Run by the root and by the passes of the windows that serve
    /// themselves, so that the band shows in the pass of the gesture.
    pub(super) fn answer_refusals(&mut self, ctx: &egui::Context) {
        for viewport in window_band::take_refusals(ctx) {
            if let Some(dialog) = self.state.open_dialog() {
                if self.viewport_is_open(viewport) {
                    self.refuse_in_window(ctx, viewport, dialog);
                }
            }
        }
    }

    /// Takes the actions a detached window or panel sent up. While a dialog is
    /// open in the main window they are thrown away and the window of the
    /// gesture says why (#471); otherwise they join the pass's list, with their
    /// origin noted so that what they say is told in that window.
    pub(super) fn accept_detached_actions(
        &mut self,
        ctx: &egui::Context,
        viewport: egui::ViewportId,
        incoming: Vec<Action>,
        actions: &mut Vec<Action>,
    ) {
        if incoming.is_empty() {
            return;
        }
        if let Some(dialog) = self.state.open_dialog() {
            self.refuse_in_window(ctx, viewport, dialog);
            return;
        }
        let start = actions.len();
        actions.extend(incoming);
        self.action_origins.push((start..actions.len(), viewport));
    }

    /// A gesture of `viewport` is refused because `dialog` is open in the main
    /// window: status bar and history of the main window, and the orange band
    /// of the window of the gesture.
    pub(super) fn refuse_in_window(
        &mut self,
        ctx: &egui::Context,
        viewport: egui::ViewportId,
        dialog: stokesforge_app_state::state::open_dialog::OpenDialog,
    ) {
        let text = self.state.refuse_outside_main(dialog);
        window_band::post(ctx, viewport, text, window_band::BandLevel::Warning);
    }

    /// Up-to-date window title (S-R15) and clearing of expired
    /// information (S-M5): a single redraw is scheduled, at the deadline, never a
    /// periodic wake-up at rest.
    fn sync_window_title_and_status(&mut self, ctx: &egui::Context) {
        let title = self.state.window_title();
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
        if let Some(remaining) = self.state.expire_status(std::time::Instant::now()) {
            ctx.request_repaint_after(remaining);
        }
    }

    /// Paints the dialogs after the CentralPanel, before the deferred application.
    fn show_edit_dialogs(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        // Import window (`Action::ImportFiles`, see the top doc of
        // [`import_window`]): a transient dialog, painted as long as
        // `self.state.import_state()` is `Some`, rather than one more floating
        // window — after the `CentralPanel` but before the draining of the
        // requests below, so that the `Action::ImportFiles` it
        // possibly pushes is dispatched this frame like any
        // other action.
        import_window(ctx, &mut self.state, actions);
        origin_import_window(ctx, &self.state, actions);
        origin_formulas_window(ctx, &self.state, actions);
        // The windows opened from the Theme tab of Graph Properties (#542) are
        // painted **before** it: Escape goes to the first modal painted, and it
        // must close only the one on top (the Apply Theme window, the name
        // windows, the confirmation), never Graph Properties under it.
        // The looks of graphs that differ from their theme, listed as variants
        // while a theme window or the Theme tab can show them (#635).
        if self.state.theme_window().is_some() || self.state.plot_settings().is_some() {
            self.state.sync_variants();
        }
        apply_theme_window::apply_theme_window(
            ctx,
            &mut self.state,
            &mut self.theme_drawings,
            actions,
        );
        save_theme_window::save_theme_window(ctx, &mut self.state, actions);
        export_graph_window::export_graph_window(ctx, &mut self.state, actions);
        rename_theme_window::rename_theme_window(ctx, &mut self.state, actions);
        confirmations::theme_delete_window(ctx, &self.state, actions);
        // Graph properties window: same family of transient
        // dialog as the import window, painted as long as
        // `self.state.plot_settings()` is `Some`.
        let window = plot_settings_window(
            ctx,
            &mut self.state,
            &mut self.theme_drawings,
            &mut self.drag_live,
        );
        self.drop_zoom_of_written_ranges(window.range_write);
        // A row chosen in the Series list selects it on the graph (#510).
        if let Some(selection) = window.list_selection {
            self.select_from_series_list(selection);
        }
        column_metadata_window(ctx, &self.state, actions);
        window_column_results::column_results_window(ctx, &self.state, actions);
        status_history_window(ctx, &self.state, actions);
        low_r2_list_window(ctx, &self.state, actions);
        keyboard_shortcuts_window(ctx, &self.state, actions);
        formula_functions_window(ctx, &self.state, actions);
        let about_logo = self.about_logo(ctx);
        about_window(ctx, &self.state, about_logo, actions);
        let language = preferences_window(ctx, &self.state, actions);
        if let Some(language) = language {
            self.choose_language(language);
        }
        analysis_window(ctx, &mut self.state, actions);
        pick_mode::show_hint(ctx, &self.state, actions);
        calculation_delete_window(ctx, &self.state, actions);
        analysis_replace_window(ctx, &self.state, actions);
        transpose_relink_window(ctx, &self.state, actions);
        follow_rows_window(ctx, &self.state, actions);
        stale_export_window(ctx, &self.state, actions);
        column_use_window(ctx, &self.state, actions);
        full_copy_window(ctx, &self.state, actions);
        recovery_window(ctx, &self.state, actions);
        document_graphs_window(ctx, &self.state, actions);
        dialogs::sync_dialogs(ctx, &self.state, actions);
    }

    /// Applies the stack changes only after the windows are painted.
    fn apply_window_requests(
        &mut self,
        ctx: &egui::Context,
        open_requests: Vec<Tab>,
        detach_requests: Vec<Tab>,
        close_requests: Vec<Tab>,
    ) {
        // The requested tabs (Project Manager, fixed or detached panel),
        // the detachments and closings requested by the header of a floating
        // window, and the actions collected by all the panels and
        // tabs are applied only once the frame is painted: mutating
        // `floating_tabs` in the middle of the traversal of the floating windows
        // would invalidate it.
        for tab in open_requests {
            self.open_tab(tab);
        }
        let detached_this_frame = !detach_requests.is_empty();
        for tab in detach_requests {
            self.detach_tab(tab);
        }
        if detached_this_frame {
            // `show_detached_books` already published the viewports of this
            // frame before the header asked for the detachment. Without a
            // second root frame, eframe may thus stay idle
            // without ever creating the deferred viewport and calling its callback.
            ctx.request_repaint();
        }
        // Same path as the cross: the floating or detached window closes.
        for tab in &close_requests {
            self.close_detached_tab(*tab);
        }
        self.close_floating_tabs(close_requests);
        self.raise_detached_windows(ctx);
    }

    /// Brings forward the detached windows a gesture asked to open (#797).
    /// Native Wayland ignores `Focus` without an activation token: the
    /// attention request is what the system shows there.
    fn raise_detached_windows(&mut self, ctx: &egui::Context) {
        for tab in std::mem::take(&mut self.raise_detached) {
            let viewport = egui::ViewportId::from_hash_of(tab);
            for command in [
                // A minimised window ignores `Focus`: restore it first (#579).
                egui::ViewportCommand::Minimized(false),
                egui::ViewportCommand::Focus,
                egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational),
            ] {
                ctx.send_viewport_cmd_to(viewport, command);
            }
        }
    }

    /// The open tabs, floating or detached (#327).
    fn open_tabs(&self) -> HashSet<Tab> {
        self.floating_tabs
            .iter()
            .copied()
            .chain(self.detached_tab_list())
            .collect()
    }

    /// A confirmation replaces all the actions already collected in this frame.
    fn blocking_confirmations(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        if self.state.blocking_dialog() {
            // Only the dialog can act on this frame: keyboard, drops and
            // requests of the detached viewports are also blocked.
            actions.clear();
            self.action_origins.clear();
        }
        confirmations::show(ctx, &self.state, actions);
    }

    /// A save, or a gesture that may replace the project, takes the entries
    /// open in the graph views too (#465, #466): the graph text editors
    /// (titles, legends, free texts, egui-side) of the floating and detached
    /// graphs, through the usual actions. The cell, header and note entries are
    /// the state's own, whatever window holds them (#475, L2): `AppState::save`
    /// commits them.
    fn commit_view_entries(&mut self, ctx: &egui::Context) {
        let mut actions = Vec::new();
        for (graph, view) in &mut self.graph_views {
            graph_text_edit::commit_open_text_editors(ctx, view, *graph, &mut actions);
        }
        for (graph, window) in &mut self.detached_graphs {
            graph_text_edit::commit_open_text_editors(ctx, &mut window.view, *graph, &mut actions);
        }
        for action in actions {
            self.state.dispatch(action);
        }
    }

    /// Is a text being typed on a graph, in the main window or a detached one?
    fn graph_text_editing(&self, ctx: &egui::Context) -> bool {
        let editing = |view: &GraphView| is_editing_text(ctx, view);
        self.graph_views.values().any(&editing)
            || self
                .detached_graphs
                .values()
                .any(|window| editing(&window.view))
    }

    /// The entries of the external views count in the question "Discard Changes ·
    /// Cancel · Save" of New Project, Open… and Quit (#229).
    fn prepare_new_project_action(&self, ctx: &egui::Context, action: Action) -> Action {
        if let Action::NewProject { pending_edits }
        | Action::OpenProject { pending_edits, .. }
        | Action::Quit { pending_edits } = action
        {
            // An entry in a detached viewport, or a graph text,
            // is not yet in the AppState snapshot. Signal it
            // to ask for confirmation even if the model is saved.
            let graph_editing = |view: &GraphView| is_editing_text(ctx, view);
            let pending_edits = pending_edits
                || self.graph_views.values().any(&graph_editing)
                || self
                    .detached_graphs
                    .values()
                    .any(|window| graph_editing(&window.view));
            match action {
                Action::OpenProject { path, .. } => Action::OpenProject {
                    path,
                    pending_edits,
                },
                Action::Quit { .. } => Action::Quit { pending_edits },
                _ => Action::NewProject { pending_edits },
            }
        } else {
            action
        }
    }

    /// A confirmation request also stops the remaining actions of the frame.
    fn dispatch_actions(&mut self, ctx: &egui::Context, actions: Vec<Action>) {
        let origins = std::mem::take(&mut self.action_origins);
        // An action that opens the Properties macro goes LAST of its pass (stable
        // order otherwise): a rename that commits through an action of the same
        // frame lands before the macro, never inside it (#533). The origin of
        // each action follows its original index.
        let mut ordered: Vec<(usize, Action)> = actions.into_iter().enumerate().collect();
        ordered.sort_by_key(|(_, action)| action.opens_plot_macro());
        for (index, action) in ordered {
            let origin = origins
                .iter()
                .find(|(range, _)| range.contains(&index))
                .map(|(_, viewport)| *viewport);
            let recorded = self.state.recorded_count();
            let was_open = self.state.open_dialog().is_some();
            let stop = self.dispatch_one(ctx, action, origin);
            if !was_open && origin.is_some() && self.state.open_dialog().is_some() {
                self.dialog_opener = origin;
            }
            // `dispatch` returns nothing (invariant 10): the counter of
            // recorded messages is the only witness that this action said
            // something. A warning or an error is told in the window the
            // action came from; information stays in the main status bar.
            if let Some(viewport) = origin {
                self.tell_window(ctx, viewport, recorded);
            }
            if stop {
                break;
            }
        }
        window_band::publish_dialog(ctx, self.state.open_dialog());
        pick_mode::publish(ctx, &self.state);
        self.wake_pick_flash(ctx);
        // An action may have asked to open a detached tab.
        self.raise_detached_windows(ctx);
    }

    /// A dialog that just opened always belongs to the main window (#472). When
    /// the person works in a detached window (their gesture opened it, or a
    /// message arrived on its own while they worked there), that window says so
    /// in its band, and the main window is asked to come forward: once, here,
    /// never on each pass. Wayland ignores `Focus`; the band and the system's
    /// attention request are then the way to find it.
    ///
    /// Sending a command to the root also wakes it, which is what makes it paint
    /// the dialog on its next pass.
    fn announce_opened_dialog(&mut self, ctx: &egui::Context) {
        let dialog = self.state.open_dialog();
        let opened = dialog.is_some() && !self.dialog_was_open;
        self.dialog_was_open = dialog.is_some();
        let opener = self.dialog_opener.take();
        let (true, Some(dialog)) = (opened, dialog) else {
            return;
        };
        let viewport = opener.or_else(|| self.focused_detached_viewport(ctx));
        let Some(viewport) = viewport.filter(|viewport| self.viewport_is_open(*viewport)) else {
            return;
        };
        window_band::post(
            ctx,
            viewport,
            stokesforge_app_state::state::open_dialog::opened_text(dialog),
            window_band::BandLevel::Warning,
        );
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
        ctx.send_viewport_cmd_to(
            egui::ViewportId::ROOT,
            egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational),
        );
    }

    /// The detached window or panel the person works in, if any.
    fn focused_detached_viewport(&self, ctx: &egui::Context) -> Option<egui::ViewportId> {
        let open_viewports = self.open_viewports();
        let mut focused = open_viewports.into_iter().filter(|viewport| {
            ctx.input(|input| {
                input
                    .raw
                    .viewports
                    .get(viewport)
                    .is_some_and(|info| info.focused == Some(true))
            })
        });
        focused.next()
    }

    /// Shows, in the band of `viewport`, the newest warning or error recorded
    /// since the counter read `recorded`. A window that closed meanwhile gets
    /// nothing: the message stays in the main status bar and its history.
    fn tell_window(&self, ctx: &egui::Context, viewport: egui::ViewportId, recorded: u64) {
        let newest = self
            .state
            .messages_since(recorded)
            .rfind(|message| message.level != StatusLevel::Info);
        if let Some(message) = newest {
            self.band_in(ctx, viewport, message);
        }
    }

    /// The band of `viewport` for one message, if that window is still open.
    fn band_in(
        &self,
        ctx: &egui::Context,
        viewport: egui::ViewportId,
        message: &stokesforge_app_state::state::StatusMessage,
    ) {
        if !self.viewport_is_open(viewport) {
            return;
        }
        let level = match message.level {
            StatusLevel::Info => return,
            StatusLevel::Warning => window_band::BandLevel::Warning,
            StatusLevel::Error => window_band::BandLevel::Error,
        };
        window_band::post(ctx, viewport, message.text.clone(), level);
    }

    /// Is `viewport` a detached window or panel that is still open?
    fn viewport_is_open(&self, viewport: egui::ViewportId) -> bool {
        self.detached_tab_list()
            .iter()
            .any(|tab| egui::ViewportId::from_hash_of(tab) == viewport)
            || (self.pm_detached && viewport == project_manager::viewport_id())
            || (self.om_detached && viewport == window_detach::object_manager_viewport())
            || (self.script_detached && viewport == window_detach::script_viewport())
    }

    /// One action of the pass. Returns whether the pass stops there.
    fn dispatch_one(
        &mut self,
        ctx: &egui::Context,
        action: Action,
        origin: Option<egui::ViewportId>,
    ) -> bool {
        // Without a destination, "Save" first asks where to write; the
        // picker's answer then pushes `Action::Save` (#192). The
        // Save answer to "Discard Changes · Cancel · Save" (#229) does
        // the same, once the state has noted the gesture to continue.
        // The editor of an object of a document has no path and needs none: Save
        // updates the document (#577).
        let no_picker = self.state.object_linked();
        let action = if matches!(action, Action::ConfirmUnsaved(UnsavedChoice::Save))
            && self.state.path().is_empty()
            && !no_picker
        {
            self.state.dispatch(action);
            Action::Save
        } else {
            action
        };
        let action = if matches!(action, Action::Save) && self.state.path().is_empty() && !no_picker
        {
            Action::PickFile(PickRequest::SaveProjectAs {
                suggested: suggested_file_name(self.state.path()),
            })
        } else {
            action
        };
        if let Action::PickFile(request) = action {
            let wake = ctx.clone();
            // Plain paths: the picker's thread looks them up on the disk.
            let candidates = self.state.folder_candidates(&request);
            self.picker_origin = origin;
            self.file_picker
                .start(request, candidates, move || wake.request_repaint());
            return false;
        }
        if let Action::OfficeModule(job) = action {
            self.state.start_office_job(job, self.office_system.clone());
            return false;
        }
        if let Action::OpenFolder(folder) = action {
            if let Err(error) = (self.folder_opener)(&folder) {
                self.state.report_folder_open_error(&error);
            }
            return false;
        }
        if matches!(
            action,
            Action::Save
                | Action::SaveAs { .. }
                | Action::NewProject { .. }
                | Action::OpenProject { .. }
                | Action::OpenDocumentGraph(_)
                | Action::OpenDocumentGraphs
                | Action::Quit { .. }
        ) {
            self.commit_view_entries(ctx);
        }
        let action = self.prepare_new_project_action(ctx, action);
        // The margins of the automatic framing (#529) change what every open
        // graph draws: the root and each detached window look again.
        let margins_changed = matches!(action, Action::SetAutoMargins(_));
        let stop = self.dispatch_action(ctx, action);
        // A dropped image with data (#576) opens like File ▸ Open, so that the
        // open entries and the unsaved work are protected the same way.
        if let Some(path) = self.state.take_figure_to_open() {
            let open = Action::OpenProject {
                path: path.display().to_string(),
                pending_edits: false,
            };
            return self.dispatch_one(ctx, open, origin);
        }
        if margins_changed {
            ctx.request_repaint();
            for viewport in self.open_viewports() {
                ctx.request_repaint_of(viewport);
            }
        }
        stop
    }

    /// Captures the presentation effects before the command, then applies them to its result.
    fn dispatch_action(&mut self, ctx: &egui::Context, action: Action) -> bool {
        // `Action::PlotColumns` must open the graph it creates
        // (work package "plot from a workbook"). `dispatch` never
        // returns the created identifier — same constraint as the import
        // (`AppState::import_files`) — so the parent folder is
        // computed **before** sending the command, and the graph is
        // found afterwards as the last child of that folder:
        // `Project::add_graph` inserts it there in last position, and
        // `AppState::dispatch` already refreshed `self.state`
        // (`AppState::refresh`) on return from this call.
        // A new window goes into the folder of the Project Manager selection (#425).
        self.state.set_project_manager_selection(
            self.pm_selection.iter().map(|entry| entry.node()).collect(),
        );
        let creation_folder = self.state.creation_folder();
        let plotted_from = if matches!(action, Action::AddGraph) {
            Some(creation_folder)
        } else if let Action::PlotColumns { sheet, .. } = &action {
            self.state
                .tree()
                .node(*sheet)
                .and_then(Node::parent)
                .and_then(|book| self.state.tree().node(book).and_then(Node::parent))
        } else {
            None
        };
        let creates_workbook = matches!(action, Action::AddWorkbook);
        let creates_graph = matches!(action, Action::AddGraph);
        let creates_note = matches!(action, Action::AddNote);
        // *Add Folder* (#326): same pattern as `plotted_from` — the new folder
        // is the last child of its parent, and its name is edited in place.
        let folder_parent = if let Action::AddFolder { parent } = &action {
            Some(*parent)
        } else {
            None
        };
        let pm_viewport = if self.pm_detached {
            project_manager::viewport_id()
        } else {
            egui::ViewportId::ROOT
        };
        // The Origin chooser creates its workbooks in one go, like an
        // immediate text import (#490): they open the same way.
        let opens_import_books = matches!(
            action,
            Action::ImportFiles {
                destination: ImportDestination::NewBookPerFile | ImportDestination::NewBookForAll,
                ..
            } | Action::ImportOrigin
        );
        drop(self.state.take_created_books());
        let revision_before = self.state.revision();
        let epoch_before = self.state.snapshot().epoch;
        // Save can continue a New Project or an Open… (#229).
        let replaces_project = matches!(
            action,
            Action::NewProject { .. }
                | Action::OpenProject { .. }
                | Action::Load
                | Action::Save
                | Action::SaveAs { .. }
                | Action::ConfirmUnsaved(_)
                | Action::RecoveryOpen { .. }
        );
        // A document gives its graphs to the project, which stays (#623): each
        // graph gets its window, with no change of project.
        let adds_graphs = matches!(
            action,
            Action::OpenProject { .. } | Action::OpenDocumentGraph(_) | Action::OpenDocumentGraphs
        );
        // The history and the gestures that change the rank of the series or the
        // composition of a group (#197, including its deletion: several
        // series leave at once) make the selection follow by content.
        // A drop, or a step move, selects the element it moved at its exact new
        // place (#705): replayed on the previous spec, not found by content.
        let moved_selection = self.moved_selection(&action);
        // Grouping selects the group it makes (#720). Its number is the one
        // `group_series` will take, known only before the dispatch.
        let grouped_selection = match &action {
            Action::GroupSeries { graph, panel, .. } => {
                stokesforge_core::compose::current_plot_spec(self.state.tree(), *graph)
                    .and_then(|spec| {
                        spec.panels.get(*panel).map(|p| {
                            stokesforge_plot::SeriesGroupRef::new(*panel, p.next_group_id())
                        })
                    })
                    .map(|group| (*graph, group))
            }
            _ => None,
        };
        let mut history_selections: Vec<_> = if matches!(
            action,
            Action::Undo
                | Action::Redo
                | Action::MoveSeries { .. }
                | Action::MoveSeriesBlock { .. }
                | Action::MoveSeriesGroup { .. }
                | Action::MoveGroupsBlock { .. }
                | Action::ReorderShapes { .. }
                | Action::PlaceSeries { .. }
                | Action::PlaceSeriesGroup { .. }
                | Action::ReorderObject { .. }
                | Action::UngroupSeries { .. }
                | Action::GroupSeries { .. }
                | Action::RemovePlotObject {
                    target: stokesforge_app_state::object_manager::VisibilityTarget::SeriesGroup(_),
                    ..
                }
        ) {
            let graphs = self
                .graph_views
                .keys()
                .copied()
                .chain(self.detached_graphs.keys().copied());
            graphs
                .filter_map(|graph| {
                    let target = self
                        .read_graph_view(graph, selected_manager_target)
                        .flatten()?;
                    // The other selected objects, of any kind (#705): they
                    // follow too.
                    let extras: Vec<_> = self
                        .read_graph_view(graph, |view| {
                            let lead = selected_manager_target(view);
                            object_manager_ui::selected_manager_set(view)
                                .into_iter()
                                .filter(|target| Some(*target) != lead)
                                .collect()
                        })
                        .unwrap_or_default();
                    let previous =
                        stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)?;
                    Some((graph, target, previous, extras))
                })
                .collect()
        } else {
            Vec::new()
        };
        // Layers added or deleted (#357): the views address layers by index
        // (framing, active layer, selection), so they follow the move.
        let layer_changes: Vec<LayerChange> = self.layer_changes_before(&action);
        let added_cell = match &action {
            Action::AddCell { graph, .. } | Action::AddCellAt { graph, .. } => Some(*graph),
            _ => None,
        };
        let selection_change = match &action {
            Action::RemovePlotObject {
                target: stokesforge_app_state::object_manager::VisibilityTarget::Panel(_),
                ..
            } => None,
            Action::RemovePlotObject { graph, target } => Some((*graph, *target)),
            Action::RemoveAnnotation { graph, target } => Some((
                *graph,
                stokesforge_app_state::object_manager::VisibilityTarget::Annotation(*target),
            )),
            Action::RemoveShape { graph, target } => Some((
                *graph,
                stokesforge_app_state::object_manager::VisibilityTarget::Shape(*target),
            )),
            _ => None,
        };
        // Several contents removed at once (#705): the selection was all of them.
        let removed_set = match &action {
            Action::RemoveSeriesSet { graph, .. } | Action::RemovePlotObjects { graph, .. } => {
                Some(*graph)
            }
            _ => None,
        };
        // Properties of a curve of a selection: the window lists the set (#705).
        let opened_on_curve = match &action {
            Action::OpenObjectProperties {
                graph,
                target: stokesforge_app_state::object_manager::VisibilityTarget::Series(lead),
            } => Some((*graph, *lead)),
            _ => None,
        };
        let opened_on_group = match &action {
            Action::OpenObjectProperties {
                graph,
                target: stokesforge_app_state::object_manager::VisibilityTarget::SeriesGroup(lead),
            } => Some((*graph, *lead)),
            _ => None,
        };
        self.state.dispatch(action);
        if let Some((graph, lead)) = opened_on_group {
            let others: Vec<u32> = self
                .read_graph_view(graph, GraphView::selected_object_set)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|object| match object {
                    stokesforge_render_egui::ObjectRef::Group(group)
                        if group.panel == lead.panel && group != lead =>
                    {
                        Some(group.group)
                    }
                    _ => None,
                })
                .collect();
            if !others.is_empty() {
                self.state.seed_group_selection(graph, lead.group, &others);
            }
        }
        if let Some((graph, lead)) = opened_on_curve {
            let others: Vec<usize> = self
                .read_graph_view(graph, GraphView::selected_series_set)
                .unwrap_or_default()
                .into_iter()
                .filter(|series| series.panel == lead.panel && *series != lead)
                .map(|series| series.index)
                .collect();
            if !others.is_empty() {
                self.state.seed_series_selection(graph, lead.index, &others);
            }
        }
        self.say_pending_face_warning(ctx);
        if let Some(text) = self.state.take_object_clipboard_text() {
            ctx.copy_text(text);
        }
        for (source, destination, duplicate) in self.state.take_copied_objects() {
            let source_open = self
                .floating_tabs
                .iter()
                .copied()
                .chain(self.detached_tab_list())
                .any(|tab| tab_node(tab) == source);
            if !duplicate || source_open {
                if let Some((id, kind)) = window_nodes(&self.state.project_tree())
                    .into_iter()
                    .find(|(id, _)| *id == destination)
                {
                    self.open_tab(tab_for_window(id, kind));
                }
            }
        }
        let removed: Vec<_> = self
            .floating_tabs
            .iter()
            .copied()
            .chain(self.detached_tab_list())
            .filter(|tab| {
                self.state.tree().node(tab_node(*tab)).is_none_or(
                    |node| matches!(node.kind(), stokesforge_core::NodeKind::Workbook { meta, .. } if meta.hidden),
                )
            })
            .collect();
        for tab in &removed {
            self.remove_detached_window(ctx, *tab);
            self.pm_selection
                .remove(&project_manager::PmEntry::Window(*tab));
            self.collapsed_tabs.remove(tab);
            self.graph_views.remove(&tab_node(*tab));
            if self.active_detached == Some(*tab) {
                self.active_detached = None;
            }
        }
        self.close_floating_tabs(removed);

        if self.state.revision() != revision_before {
            if let Some((graph, removed)) = selection_change {
                self.update_selection_after_action(graph, removed);
            }
            if let Some(graph) = removed_set {
                if let Some(spec) =
                    stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)
                {
                    // Texts, shapes and groups too: `select_annotation(None)`
                    // clears every kind of lead and every extra.
                    self.with_graph_view(graph, |view| view.select_annotation(None, &spec));
                }
            }
        }
        let mut moved_layers = Vec::new();
        if self.state.revision() != revision_before {
            moved_layers = self.follow_layer_changes(layer_changes);
            if let Some(graph) = added_cell {
                // The new cell is the last layer, and becomes the active one.
                if let Some(spec) =
                    stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)
                {
                    let last = spec.panels.len().saturating_sub(1);
                    self.with_graph_view(graph, |view| view.set_active_panel(last, &spec));
                }
            }
        }
        history_selections.retain(|(graph, _, _, _)| !moved_layers.contains(graph));
        // A step move of identical series changes no spec, yet the selection
        // must follow the series that moved (#705).
        let changed = self.state.revision() != revision_before;
        if changed || moved_selection.is_some() {
            for (graph, target, previous, extras) in history_selections {
                let moved_here = moved_selection
                    .as_ref()
                    .filter(|(moved_graph, _, _)| *moved_graph == graph);
                if !changed && moved_here.is_none() {
                    continue;
                }
                let Some(next) =
                    stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)
                else {
                    continue;
                };
                // A drop or a step move replays its order on every selected
                // element; the history finds them by content.
                let follow = |target| match moved_here {
                    Some((_, replay, _)) => replay.map(target),
                    None => stokesforge_app_state::object_manager::selection_after_history(
                        &previous,
                        &next,
                        Some(target),
                    ),
                };
                let mut set: Vec<_> = std::iter::once(target)
                    .chain(extras.iter().copied())
                    .filter_map(follow)
                    .collect();
                // A drop selects what it moved, as the lead (#705).
                if let Some((_, replay, true)) = moved_here {
                    set.retain(|t| *t != replay.moved);
                    set.insert(0, replay.moved);
                }
                let mut set = set.into_iter();
                let lead = set.next();
                let others: Vec<_> = set.filter_map(object_manager_ui::object_ref_of).collect();
                self.with_graph_view(graph, |view| {
                    select_manager_target(view, lead, &next);
                    if let Some(lead) = lead.and_then(object_manager_ui::object_ref_of) {
                        view.select_object_set(lead, &others, Some(lead), &next);
                    }
                });
            }
        }
        if let Some((graph, group)) = grouped_selection.filter(|_| changed) {
            if let Some(next) =
                stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)
            {
                let object = stokesforge_render_egui::ObjectRef::Group(group);
                self.with_graph_view(graph, |view| {
                    object_manager_ui::select_manager_target(
                        view,
                        Some(
                            stokesforge_app_state::object_manager::VisibilityTarget::SeriesGroup(
                                group,
                            ),
                        ),
                        &next,
                    );
                    view.select_object_set(object, &[], Some(object), &next);
                });
            }
        }
        if replaces_project && self.state.snapshot().epoch != epoch_before {
            self.forget_project_views(ctx);
            // The new project's windows come back as at startup (#513).
            self.restore_project_windows(true);
            // An image with data (#576) holds no window states: show its graph.
            for graph in self.state.take_opened_figure_graphs() {
                self.open_tab(Tab::Graph(graph));
            }
        }
        if adds_graphs {
            for graph in self.state.take_opened_figure_graphs() {
                self.open_tab(Tab::Graph(graph));
            }
        }
        if self.state.blocking_dialog() {
            ctx.request_repaint();
            return true;
        }
        if creates_workbook && self.state.revision() != revision_before {
            if let Some(book) = self
                .state
                .tree()
                .node(creation_folder)
                .and_then(|node| node.children().last().copied())
                .filter(|id| self.state.worksheets_of(*id).len() == 1)
            {
                self.open_tab(Tab::Book(book));
            }
        }
        if creates_note && self.state.revision() != revision_before {
            if let Some(note) = self
                .state
                .tree()
                .node(creation_folder)
                .and_then(|node| node.children().last().copied())
                .filter(|id| self.state.note_text(*id).is_some())
            {
                self.open_tab(Tab::Note(note));
            }
        }
        // The folder that received a new window shows it (#425).
        if (creates_workbook || creates_graph || creates_note)
            && creation_folder != self.state.tree().root()
            && self.state.revision() != revision_before
        {
            project_manager::reveal_folder(ctx, pm_viewport, creation_folder);
        }
        if let Some(parent) = folder_parent {
            if self.state.revision() != revision_before {
                if let Some(folder) = self
                    .state
                    .tree()
                    .node(parent)
                    .and_then(|node| node.children().last().copied())
                {
                    project_manager::begin_rename_of_new_folder(ctx, pm_viewport, folder, parent);
                }
            }
        }
        if opens_import_books {
            let created = self.state.take_created_books();
            self.open_new_workbooks(created);
        }
        if let Some(parent) = plotted_from {
            // `self.state.revision()` moved only if `AddGraph` was
            // actually sent (see `AppState::plot_columns`):
            // without this guard, a selection without Y (no-op on the model side)
            // would wrongly reopen the last child already present in
            // `parent`, which has nothing to do with this click.
            if self.state.revision() != revision_before {
                if let Some(graph) = self
                    .state
                    .tree()
                    .node(parent)
                    .and_then(|node| node.children().last().copied())
                {
                    self.open_tab(Tab::Graph(graph));
                }
            }
        }
        false
    }

    /// What a drop or a step move does to the order of a list (#705), replayed
    /// on the spec before the action is dispatched: the graph, the replay, and
    /// whether the moved element becomes the selection (a drop does, a step move
    /// only follows what was selected).
    fn moved_selection(
        &self,
        action: &Action,
    ) -> Option<(NodeId, stokesforge_app_state::object_drag::Replay, bool)> {
        use stokesforge_app_state::object_drag::{
            replay, replay_groups_step, replay_shapes_stack, replay_step, Drop,
        };
        let (graph, drop) = match action {
            Action::PlaceSeries {
                graph,
                source,
                also,
                group,
                position,
            } => (
                *graph,
                Drop::Series {
                    source: *source,
                    also: also.clone(),
                    group: *group,
                    position: *position,
                },
            ),
            Action::PlaceSeriesGroup {
                graph,
                group,
                also,
                position,
            } => (
                *graph,
                Drop::Group {
                    group: *group,
                    also: also.clone(),
                    position: *position,
                },
            ),
            Action::ReorderObject {
                graph,
                target,
                also,
                index,
            } => (
                *graph,
                Drop::Object {
                    target: *target,
                    also: also.clone(),
                    index: *index,
                },
            ),
            Action::MoveSeries { graph, series, up } => {
                let previous =
                    stokesforge_core::compose::current_plot_spec(self.state.tree(), *graph)?;
                let moved = replay_step(&previous, series.panel, series.index, &[], *up)?;
                return Some((*graph, moved, false));
            }
            Action::MoveSeriesBlock {
                graph,
                panel,
                sources,
                up,
            } => {
                let previous =
                    stokesforge_core::compose::current_plot_spec(self.state.tree(), *graph)?;
                // The lead is the view's, so the page and the Properties stay on it.
                let lead = self
                    .selected_series(*graph)
                    .filter(|lead| lead.panel == *panel && sources.contains(&lead.index))
                    .map(|lead| lead.index)
                    .or_else(|| sources.first().copied())?;
                let moved = replay_step(&previous, *panel, lead, sources, *up)?;
                return Some((*graph, moved, false));
            }
            Action::ReorderShapes {
                graph,
                targets,
                order,
            } => {
                let previous =
                    stokesforge_core::compose::current_plot_spec(self.state.tree(), *graph)?;
                let first = targets.first()?;
                let also: Vec<usize> = targets.iter().skip(1).map(|s| s.index).collect();
                let moved = replay_shapes_stack(
                    &previous,
                    first.panel,
                    first.index,
                    &also,
                    matches!(order, stokesforge_app_state::state::ShapeOrder::ToFront),
                )?;
                return Some((*graph, moved, false));
            }
            Action::MoveGroupsBlock {
                graph,
                panel,
                groups,
                up,
            } => {
                let previous =
                    stokesforge_core::compose::current_plot_spec(self.state.tree(), *graph)?;
                // The lead is the view's, so the page and the Properties stay on it.
                let lead = match self
                    .read_graph_view(*graph, selected_manager_target)
                    .flatten()
                {
                    Some(stokesforge_app_state::object_manager::VisibilityTarget::SeriesGroup(
                        lead,
                    )) if lead.panel == *panel && groups.contains(&lead.group) => lead.group,
                    _ => *groups.first()?,
                };
                let moved = replay_groups_step(&previous, *panel, lead, groups, *up)?;
                return Some((*graph, moved, false));
            }
            _ => return None,
        };
        let previous = stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)?;
        Some((graph, replay(&previous, drop)?, true))
    }

    /// What a layer-changing action may move, read before it runs (#357): the
    /// graph, its spec, the selection, and the exact move when the action knows
    /// it (a deletion); history leaves it to be found by comparing the specs.
    fn layer_changes_before(&self, action: &Action) -> Vec<LayerChange> {
        use stokesforge_app_state::object_manager::VisibilityTarget as T;
        let graphs: Vec<NodeId> = match action {
            Action::RemovePlotObject {
                graph,
                target: T::Panel(_),
            } => vec![*graph],
            Action::Undo | Action::Redo => self
                .graph_views
                .keys()
                .copied()
                .chain(self.detached_graphs.keys().copied())
                .collect(),
            _ => Vec::new(),
        };
        graphs
            .into_iter()
            .filter_map(|graph| {
                let spec = stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)?;
                let exact = match action {
                    Action::RemovePlotObject {
                        target: T::Panel(panel),
                        ..
                    } => Some(stokesforge_core::compose::remap_after_removal(
                        spec.panels.len(),
                        &stokesforge_core::compose::layers_removed_with(&spec, *panel),
                    )),
                    _ => None,
                };
                let selected = self
                    .read_graph_view(graph, selected_manager_target)
                    .flatten();
                Some(LayerChange {
                    graph,
                    previous: spec,
                    exact,
                    selected,
                })
            })
            .collect()
    }

    /// Applies the move of the layers to the views of the graphs that changed
    /// (#357); returns those graphs. The selection is kept when its layer is.
    fn follow_layer_changes(&mut self, changes: Vec<LayerChange>) -> Vec<NodeId> {
        let mut moved = Vec::new();
        for change in changes {
            let Some(next) =
                stokesforge_core::compose::current_plot_spec(self.state.tree(), change.graph)
            else {
                continue;
            };
            let map = change.exact.or_else(|| {
                (change.previous.panels.len() != next.panels.len())
                    .then(|| stokesforge_core::compose::remap_between(&change.previous, &next))
            });
            let Some(map) = map else {
                continue;
            };
            let selected = change.selected.and_then(|target| target.remap_panel(&map));
            self.with_graph_view(change.graph, |view| {
                view.remap_layers(&map);
                select_manager_target(view, selected, &next);
            });
            moved.push(change.graph);
        }
        moved
    }

    /// The deletion makes the selection follow only if the command acted.
    fn update_selection_after_action(
        &mut self,
        graph: NodeId,
        removed: stokesforge_app_state::object_manager::VisibilityTarget,
    ) {
        if let Some(spec) = stokesforge_core::compose::current_plot_spec(self.state.tree(), graph) {
            self.with_graph_view(graph, |view| {
                let next = stokesforge_app_state::object_manager::selection_after_remove(
                    selected_manager_target(view),
                    removed,
                );
                select_manager_target(view, next, &spec);
            });
        }
    }

    /// An identity replacement forgets the views that could target reused NodeIds.
    fn forget_project_views(&mut self, ctx: &egui::Context) {
        project_manager::forget_views(ctx);
        // NodeIds may be reused: forget all the
        // views and geometries of the old identity before painting.
        for tab in self.detached_tab_list() {
            ctx.send_viewport_cmd_to(
                egui::ViewportId::from_hash_of(tab),
                egui::ViewportCommand::Close,
            );
        }
        let books: Vec<NodeId> = self.detached_books.keys().copied().collect();
        for book in books {
            self.release_book_window(book);
        }
        let graphs: Vec<NodeId> = self.detached_graphs.keys().copied().collect();
        for graph in graphs {
            self.release_graph_window(graph);
        }
        self.floating_tabs.clear();
        self.cascade_rank.clear();
        self.next_cascade = 0;
        self.focus_next = None;
        self.graph_views.clear();
        self.active_detached = None;
        self.collapsed_tabs.clear();
        self.maximized_tab = None;
        self.layout_entries.clear();
        self.layout_actions.clear();
        self.window_positions.clear();
        self.window_sizes.clear();
        self.figure_follow.clear();
        self.workspace_scroll = egui::Vec2::ZERO;
        self.saved_window_geometries.clear();
        self.floating_rects.clear();
        self.pm_selection.clear();
        self.pm_last_active_tab = None;
        // In-place editors and deferred formats must not
        // outlive the window they targeted. Keep the
        // preferences and panel dimensions of the application.
        forget_text_editing(ctx);
        stokesforge_ui_memory::forget_scroll_areas(ctx);
        ctx.memory_mut(|memory| {
            if let Some(focused) = memory.focused() {
                memory.surrender_focus(focused);
            }
        });
        ctx.request_repaint();
    }
}

/// The file name suggested by default to the "Save As…" picker:
/// the name of the current path if it has one, otherwise the name of a new project.
fn suggested_file_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("{}.stf", stokesforge_session::NEW_PROJECT_NAME))
}

/// A graph whose layers an action may move (#357), see
/// [`StokesForgeApp::layer_changes_before`].
struct LayerChange {
    graph: NodeId,
    previous: stokesforge_plot::PlotSpec,
    /// New index of each previous layer, when the action knows it.
    exact: Option<Vec<Option<usize>>>,
    selected: Option<stokesforge_app_state::object_manager::VisibilityTarget>,
}

#[cfg(test)]
mod tests {
    //! The orchestration alone (#115, #123): the order of the panels, the
    //! publication scheduled after a detached command, the blocking
    //! confirmation of the new project, the global shortcuts, the restoration
    //! of the windows by [`StokesForgeApp::new`], and the measurement of a full
    //! frame. Detaching is tested in `window_detach.rs`, each
    //! surface in its module.
    use super::graph_window::tests::{plotted_graph, plotted_graph_written};
    use super::*;
    use stokesforge_app_state::state::RowAxis;
    use stokesforge_core::{Column, Project};
    use stokesforge_plot::{PanelSpec, PlotSpec, SeriesSpec};
    use stokesforge_session::Session;
    use stokesforge_widgets::theme;

    /// The Project Manager follows the window that is pressed from the
    /// press on, mouse held, and highlights its row in the frame requested
    /// by the press, without waiting for a mouse movement.
    #[test]
    fn project_manager_selection_follows_a_press_on_a_window() {
        use eframe::App as _;
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let book = window_stack::window_nodes(&state.project_tree())
            .into_iter()
            .find(|(_, kind)| *kind == stokesforge_app_state::state::WindowKind::Book)
            .map(|(id, _)| Tab::Book(id))
            .unwrap();
        let tab = Tab::Graph(graph);
        let mut app = StokesForgeApp::new(state);
        app.floating_tabs = vec![book, tab];
        app.window_positions.insert(tab, egui::pos2(0.0, 0.0));
        app.window_positions.insert(book, egui::pos2(640.0, 300.0));
        let ctx = egui::Context::default();
        ctx.set_fonts(stokesforge_render_egui::font_definitions());
        theme::install(&ctx);
        egui_extras::install_image_loaders(&ctx);
        let mut frame = eframe::Frame::_new_kittest();
        let mut now = 0.0;
        let mut run = |app: &mut StokesForgeApp, events: Vec<egui::Event>| {
            now += 0.05;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1400.0, 900.0),
                    )),
                    time: Some(now),
                    events,
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            );
            output.textures_delta.clear();
            output
        };
        for _ in 0..5 {
            run(&mut app, Vec::new());
        }
        assert_eq!(app.pm_selection, project_manager::tests::windows([tab]));
        let output = run(&mut app, Vec::new());
        let title = |output: &egui::FullOutput, wanted: &str, left: bool| {
            output.shapes.iter().find_map(|sh| match &sh.shape {
                egui::Shape::Text(t)
                    if t.galley.job.text == wanted && (t.pos.x < 300.0) == left =>
                {
                    Some(t.pos)
                }
                _ => None,
            })
        };
        let on_book =
            title(&output, "Book1", false).expect("workbook title") + egui::vec2(10.0, 30.0);
        run(&mut app, vec![egui::Event::PointerMoved(on_book)]);
        let mut output = run(
            &mut app,
            vec![egui::Event::PointerButton {
                pos: on_book,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        // Only the frames that the application requests take place, as under eframe.
        let mut extra = 0;
        while output.viewport_output[&egui::ViewportId::ROOT].repaint_delay
            == std::time::Duration::ZERO
            && extra < 10
        {
            output = run(&mut app, Vec::new());
            extra += 1;
        }
        assert_eq!(app.pm_selection, project_manager::tests::windows([book]));
        let row = title(&output, "Book1", true).expect("workbook row").y;
        let highlighted: Vec<f32> = stokesforge_ui_testkit::selected_row_marks(&output.shapes)
            .iter()
            .map(|mark| mark.center().y)
            .collect();
        assert!(
            matches!(highlighted.as_slice(), [y] if (y - row).abs() < 15.0),
            "only the workbook row is highlighted: {highlighted:?} / {row}"
        );
        session.shutdown().unwrap();
    }

    /// A click on a Project Manager row updates the row highlight and
    /// the window outline in the frame requested by the click,
    /// without waiting for a mouse movement.
    #[test]
    fn a_click_in_the_project_manager_repaints_without_moving_the_mouse() {
        use eframe::App as _;
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let book = window_stack::window_nodes(&state.project_tree())
            .into_iter()
            .find(|(_, kind)| *kind == stokesforge_app_state::state::WindowKind::Book)
            .map(|(id, _)| Tab::Book(id))
            .unwrap();
        let tab = Tab::Graph(graph);
        let mut app = StokesForgeApp::new(state);
        app.floating_tabs = vec![book, tab];
        app.window_positions.insert(tab, egui::pos2(0.0, 0.0));
        app.window_positions.insert(book, egui::pos2(640.0, 300.0));
        let ctx = egui::Context::default();
        ctx.set_fonts(stokesforge_render_egui::font_definitions());
        theme::install(&ctx);
        egui_extras::install_image_loaders(&ctx);
        let mut frame = eframe::Frame::_new_kittest();
        let mut now = 0.0;
        let mut run = |app: &mut StokesForgeApp, events: Vec<egui::Event>| {
            now += 0.05;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1400.0, 900.0),
                    )),
                    time: Some(now),
                    events,
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            );
            output.textures_delta.clear();
            output
        };
        for _ in 0..5 {
            run(&mut app, Vec::new());
        }
        let output = run(&mut app, Vec::new());
        let row = project_manager::tests::find_text_center(&output.shapes, "Book1");
        let button = |pressed| egui::Event::PointerButton {
            pos: row,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run(&mut app, vec![egui::Event::PointerMoved(row)]);
        run(&mut app, vec![button(true)]);
        let mut output = run(&mut app, vec![button(false)]);
        // Only the frames that the application requests take place, as under eframe.
        let mut extra = 0;
        while output.viewport_output[&egui::ViewportId::ROOT].repaint_delay
            == std::time::Duration::ZERO
            && extra < 10
        {
            output = run(&mut app, Vec::new());
            extra += 1;
        }
        // A single click only selects (#423): the active window stays the graph.
        assert_eq!(app.floating_tabs.last(), Some(&tab));
        assert_eq!(app.pm_selection, project_manager::tests::windows([book]));
        let highlighted: Vec<f32> = stokesforge_ui_testkit::selected_row_marks(&output.shapes)
            .iter()
            .map(|mark| mark.center().y)
            .collect();
        assert!(
            matches!(highlighted.as_slice(), [y] if (y - row.y).abs() < 15.0),
            "the workbook row is highlighted without mouse movement: {highlighted:?} / {}",
            row.y
        );
        session.shutdown().unwrap();
    }

    /// Trap 1 of #115: the order of the panels in `ui()` makes the
    /// layout. Menu bar at the top and status bar at the bottom, across the
    /// whole width; the script console, placed before the Project Manager, runs
    /// under it across the whole width; Project Manager on the left and Object
    /// Manager on the right stop above it.
    #[test]
    fn fixed_panels_are_placed_in_the_order_of_ui() {
        use eframe::App as _;
        use egui::containers::panel::PanelState;
        let (session, _graph) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        app.script_collapsed = false;
        app.state.set_object_manager_open_for_test(true);
        let ctx = egui::Context::default();
        ctx.set_fonts(stokesforge_render_egui::font_definitions());
        theme::install(&ctx);
        egui_extras::install_image_loaders(&ctx);
        let mut frame = eframe::Frame::_new_kittest();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
        for _ in 0..4 {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            )
            .textures_delta
            .clear();
        }
        let rect = |id: &str| {
            PanelState::load(&ctx, egui::Id::new(id))
                .unwrap_or_else(|| panic!("panel {id} missing"))
                .outer_rect
        };
        let near = |a: f32, b: f32| (a - b).abs() <= 1.0;
        let menu = rect("stokesforge_menu_bar");
        let status = rect("stokesforge_status");
        let script = rect("stokesforge_script");
        let pm = rect("stokesforge_pm");
        let om = rect("stokesforge_object_manager");
        for (name, panel) in [("menu", menu), ("status", status), ("console", script)] {
            assert!(
                near(panel.left(), screen.left()) && near(panel.right(), screen.right()),
                "{name} across the whole width: {panel:?}"
            );
        }
        assert!(near(menu.top(), screen.top()));
        assert!(near(status.bottom(), screen.bottom()));
        assert!(
            script.bottom() <= status.top() + 1.0,
            "console on the status bar"
        );
        assert!(
            near(pm.left(), screen.left()),
            "Project Manager on the left: {pm:?}"
        );
        assert!(
            near(om.right(), screen.right()),
            "Object Manager on the right: {om:?}"
        );
        for (name, panel) in [("Project Manager", pm), ("Object Manager", om)] {
            assert!(
                panel.bottom() <= script.top() + 1.0,
                "{name} above the console: {panel:?} / {script:?}"
            );
            assert!(panel.top() >= menu.bottom() - 1.0, "{name} under the menu");
        }
        assert!(pm.right() <= om.left(), "{pm:?} then {om:?}");
        session.shutdown().unwrap();
    }

    /// Stopping the dispatch also protects the actions already collected after Ctrl+N.
    #[test]
    fn the_confirmation_stops_the_following_actions_of_the_frame() {
        let (session, _) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let book = app.state.books()[0].0;
        let sheet = app.state.selected_sheet_in(book).unwrap();
        let column = app.state.visible_columns(sheet)[0].0;
        let context = egui::Context::default();
        let commit = || Action::CommitCell {
            column,
            row: 0,
            text: "42".into(),
        };
        let before = app.state.cell_text(column, 0);
        assert_ne!(before, "42", "witness: the entry does change the value");
        app.dispatch_actions(
            &context,
            vec![
                Action::NewProject {
                    pending_edits: true,
                },
                commit(),
            ],
        );
        assert!(app.state.unsaved_pending().is_some());
        assert_eq!(app.state.cell_text(column, 0), before);

        // Witness: once the confirmation is canceled, the same entry acts.
        app.dispatch_actions(
            &context,
            vec![Action::ConfirmUnsaved(UnsavedChoice::Cancel), commit()],
        );
        assert!(app.state.unsaved_pending().is_none());
        assert_eq!(app.state.cell_text(column, 0), "42");
        session.shutdown().unwrap();
    }

    /// #533: a rename that commits through an action of the same frame as the
    /// click on Properties (a fast tap) lands BEFORE the macro opens, so Cancel
    /// keeps the name. Witness: dispatch the actions in their collected order.
    #[test]
    fn a_rename_of_the_frame_lands_before_the_properties_macro() {
        use stokesforge_app_state::state::PlotSettingsTab;
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let book = app.state.books()[0].0;
        let context = egui::Context::default();
        app.dispatch_actions(
            &context,
            vec![
                Action::OpenPlotSettings {
                    graph,
                    tab: PlotSettingsTab::Graph,
                    axis: None,
                    section: None,
                },
                Action::RenameObjects(vec![(book, "Renamed".into())]),
            ],
        );
        assert!(app.state.plot_settings().is_some());
        app.state.cancel_plot_settings();
        assert_eq!(app.state.tree().node(book).unwrap().name(), "Renamed");
        session.shutdown().unwrap();
    }

    /// #166: dropping rows on a graph that already has an X opens the blocking
    /// axis dialog — "Create Axis" is the default choice (Enter),
    /// "Use Present Axis" the second button — and suspends the other
    /// actions of the frame; without a question, nothing is painted.
    #[test]
    fn dropping_rows_on_a_graph_with_x_opens_the_axis_dialog() {
        use eframe::App as _;
        use stokesforge_ui_testkit::painted;
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let book = app.state.books()[0].0;
        let sheet = app.state.selected_sheet_in(book).unwrap();
        let columns = app.state.visible_columns(sheet);
        app.state.dispatch(Action::SetColumnXPrime {
            column: columns[0].0,
            text: "3".into(),
        });
        let ctx = egui::Context::default();
        ctx.set_fonts(stokesforge_render_egui::font_definitions());
        theme::install(&ctx);
        egui_extras::install_image_loaders(&ctx);
        let mut frame = eframe::Frame::_new_kittest();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
        let mut paint = |app: &mut StokesForgeApp, events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            );
            output.textures_delta.clear();
            output
        };
        let before = app.state.plot_spec(graph).unwrap();
        paint(&mut app, Vec::new());
        assert!(!painted(
            &paint(&mut app, Vec::new()),
            &tr!("row-drop-title")
        ));

        app.dispatch_actions(
            &ctx,
            vec![Action::AddRowsToGraph {
                graph,
                panel: 0,
                sheet,
                rows: vec![0],
                axis: RowAxis::Ask,
            }],
        );
        assert_eq!(app.state.pending_row_drop(), Some((graph, 1)));
        assert_eq!(
            app.state.plot_spec(graph).unwrap(),
            before,
            "nothing before the answer"
        );
        paint(&mut app, Vec::new());
        let output = paint(&mut app, Vec::new());
        for (label, text) in [
            ("title", tr!("row-drop-title")),
            ("create axis", tr!("row-drop-new-axis")),
            ("present axis", tr!("row-drop-present-axis")),
        ] {
            assert!(painted(&output, &text), "{label} missing from the dialog");
        }

        // Enter = default button: "Create Axis".
        paint(
            &mut app,
            vec![stokesforge_ui_testkit::key(egui::Key::Enter)],
        );
        assert_eq!(app.state.pending_row_drop(), None);
        let spec = app.state.plot_spec(graph).unwrap();
        assert_eq!(spec.panels.len(), 2, "new layer with its own X axis");
        assert_eq!(spec.panels[1].series[0].row, Some(0));
        session.shutdown().unwrap();
    }

    /// #326: Add Folder opens the name of the new folder for editing in the
    /// panel on screen (fixed or detached); a failure opens nothing.
    #[test]
    fn add_folder_opens_the_new_folder_name_for_editing() {
        let (session, _) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let context = egui::Context::default();
        let root = app.state.tree().root();
        let fixed = egui::ViewportId::ROOT;
        let detached = project_manager::viewport_id();

        app.dispatch_actions(&context, vec![Action::AddFolder { parent: root }]);
        let folder = *app
            .state
            .tree()
            .node(root)
            .unwrap()
            .children()
            .last()
            .unwrap();
        assert_eq!(app.state.tree().node(folder).unwrap().name(), "Folder1");
        assert_eq!(project_manager::renaming_in(&context, fixed), vec![folder]);
        assert!(project_manager::renaming_in(&context, detached).is_empty());

        // Detached panel: it is the one that receives the editing.
        app.pm_detached = true;
        app.dispatch_actions(&context, vec![Action::AddFolder { parent: folder }]);
        let inner = *app
            .state
            .tree()
            .node(folder)
            .unwrap()
            .children()
            .last()
            .unwrap();
        assert_eq!(
            project_manager::renaming_in(&context, detached),
            vec![inner]
        );
        assert_eq!(
            project_manager::renaming_in(&context, fixed),
            vec![folder],
            "the fixed panel keeps its previous editing"
        );

        // Witness: a vanished parent opens no editing.
        let ghost = egui::Context::default();
        app.dispatch_actions(&ghost, vec![Action::DeleteObjects(vec![folder])]);
        app.dispatch_actions(&ghost, vec![Action::AddFolder { parent: folder }]);
        assert!(project_manager::renaming_in(&ghost, detached).is_empty());
        session.shutdown().unwrap();
    }

    #[test]
    fn delete_closes_the_views_and_undo_does_not_reopen_them() {
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let context = egui::Context::default();
        let book = app.state.books()[0].0;
        app.open_tab(Tab::Graph(graph));
        app.detach_tab(Tab::Graph(graph));
        assert!(app.is_tab_detached(Tab::Graph(graph)));
        app.dispatch_actions(&context, vec![Action::DeleteObjects(vec![graph])]);
        assert!(!app.is_tab_detached(Tab::Graph(graph)));
        assert!(!app.state.tree().contains(graph));
        app.dispatch_actions(&context, vec![Action::Undo]);
        assert!(app.state.tree().contains(graph));
        assert!(!app.floating_tabs.contains(&Tab::Graph(graph)));
        assert!(!app.is_tab_detached(Tab::Graph(graph)));
        app.open_tab(Tab::Book(book));
        assert!(app.floating_tabs.contains(&Tab::Book(book)), "witness");
        // An undoable deletion asks nothing (S-F3, #229).
        app.dispatch_actions(&context, vec![Action::DeleteObjects(vec![book])]);
        assert!(!app.state.tree().contains(book));
        assert!(!app.floating_tabs.contains(&Tab::Book(book)));
        app.dispatch_actions(&context, vec![Action::Undo]);
        assert!(app.state.tree().contains(book));
        assert!(!app.floating_tabs.contains(&Tab::Book(book)));
    }

    /// #197: A, [B C], D. Deleting or moving a group changes the rank of
    /// several series at once; the selection follows its content.
    fn graph_with_group() -> (Session, NodeId) {
        let (session, graph) = plotted_graph();
        let handle = session.handle();
        let snapshot = handle.snapshot().unwrap();
        let stokesforge_core::NodeKind::Graph { spec, .. } =
            snapshot.tree.node(graph).unwrap().kind()
        else {
            panic!("graph expected");
        };
        let mut spec = spec.clone();
        let panel = spec.panels.get_mut(0).unwrap();
        let model = panel.series[0].clone();
        panel.series = ["A", "B", "C", "D"]
            .iter()
            .enumerate()
            .map(|(rank, name)| {
                let mut s = model.clone();
                s.name = (*name).to_owned();
                s.group = (rank == 1 || rank == 2).then_some(1);
                s
            })
            .collect();
        handle
            .execute(stokesforge_commands::Command::SetPlotSpec { graph, spec })
            .unwrap();
        (session, graph)
    }

    fn selected_name(app: &StokesForgeApp, graph: NodeId) -> Option<String> {
        let rank = app.selected_series(graph)?;
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph)?;
        Some(spec.panels[rank.panel].series[rank.index].name.clone())
    }

    fn select(app: &mut StokesForgeApp, graph: NodeId, index: usize) {
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| {
            view.select_series(Some(stokesforge_plot::SeriesRef::new(0, index)), &spec);
        });
    }

    #[test]
    fn deleting_a_group_makes_the_selected_series_follow() {
        let context = egui::Context::default();
        let group = stokesforge_plot::SeriesGroupRef::new(0, 1);
        let remove = |graph| Action::RemovePlotObject {
            graph,
            target: stokesforge_app_state::object_manager::VisibilityTarget::SeriesGroup(group),
        };
        for (selected, expected) in [(3, Some("D")), (0, Some("A")), (1, None)] {
            let (session, graph) = graph_with_group();
            let state = AppState::new(session.handle(), String::new()).unwrap();
            let mut app = StokesForgeApp::new(state);
            select(&mut app, graph, selected);
            app.dispatch_actions(&context, vec![remove(graph)]);
            let spec =
                stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
            assert_eq!(spec.panels[0].series.len(), 2, "group and series deleted");
            assert_eq!(
                selected_name(&app, graph).as_deref(),
                expected,
                "series {selected} selected before the deletion"
            );
            session.shutdown().unwrap();
        }
    }

    #[test]
    fn moving_a_group_makes_the_selected_series_follow() {
        let context = egui::Context::default();
        let (session, graph) = graph_with_group();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        select(&mut app, graph, 2);
        app.dispatch_actions(
            &context,
            vec![Action::MoveSeriesGroup {
                graph,
                group: stokesforge_plot::SeriesGroupRef::new(0, 1),
                up: false,
            }],
        );
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        let names: Vec<&str> = spec.panels[0]
            .series
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(names, ["A", "D", "B", "C"], "witness: the group moved");
        assert_eq!(selected_name(&app, graph).as_deref(), Some("C"));
        session.shutdown().unwrap();
    }

    #[test]
    fn duplicating_a_workbook_keeps_its_open_or_closed_state() {
        let (session, _) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let context = egui::Context::default();
        let book = app.state.books()[0].0;
        app.close_floating_tabs(vec![Tab::Book(book)]);
        app.dispatch_actions(&context, vec![Action::DuplicateObjects(vec![book])]);
        let closed = app
            .state
            .books()
            .into_iter()
            .find(|(_, name)| name == "Book1 copy 1")
            .unwrap()
            .0;
        assert!(!app.floating_tabs.contains(&Tab::Book(closed)));
        app.open_tab(Tab::Book(book));
        app.dispatch_actions(&context, vec![Action::DuplicateObjects(vec![book])]);
        let opened = app
            .state
            .books()
            .into_iter()
            .find(|(_, name)| name == "Book1 copy 2")
            .unwrap()
            .0;
        assert!(app.floating_tabs.contains(&Tab::Book(opened)));
    }

    /// S-F3 (#229): closing the window (cross, Alt+F4, File › Quit) is held back
    /// and becomes `Action::Quit`; with unsaved work, the question
    /// "Discard Changes · Cancel · Save" opens and the window stays;
    /// Discard releases it, and the next request is no longer held back.
    /// While a dialog is open (Graph Properties here), the cross only flashes
    /// the dialog (#533). Witnesses: drop the `open_dialog` check in `logic`,
    /// or the call to `flash_open_modal`.
    #[test]
    fn closing_the_window_asks_before_losing_work() {
        use eframe::App as _;
        use stokesforge_app_state::state::PlotSettingsTab;
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let context = egui::Context::default();
        context.set_embed_viewports(false);
        theme::install(&context);
        egui_extras::install_image_loaders(&context);
        let mut frame = eframe::Frame::_new_kittest();
        let mut image = |app: &mut StokesForgeApp, close: bool| {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 700.0),
                )),
                ..Default::default()
            };
            if close {
                input
                    .viewports
                    .entry(egui::ViewportId::ROOT)
                    .or_default()
                    .events
                    .push(egui::ViewportEvent::Close);
            }
            let mut output = context.run_ui(input, |ui| {
                app.logic(ui.ctx(), &mut frame);
                app.ui(ui, &mut frame);
            });
            output.textures_delta.clear();
            output
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .map(|viewport| viewport.commands.clone())
                .unwrap_or_default()
        };
        app.dispatch_actions(
            &context,
            vec![Action::OpenPlotSettings {
                graph,
                tab: PlotSettingsTab::Graph,
                axis: None,
                section: None,
            }],
        );
        let commands = image(&mut app, true);
        assert!(commands.contains(&egui::ViewportCommand::CancelClose));
        assert!(!commands.contains(&egui::ViewportCommand::Close));
        assert!(app.state.unsaved_pending().is_none(), "no question");
        assert!(app.state.plot_settings().is_some(), "Properties stays open");
        assert!(
            dialogs::flash_start(&context, egui::Id::new("stokesforge_plot_settings")).is_some(),
            "the cross flashes the dialog, like a click outside it"
        );
        app.state.cancel_plot_settings();
        let commands = image(&mut app, true);
        assert!(commands.contains(&egui::ViewportCommand::CancelClose));
        assert!(!commands.contains(&egui::ViewportCommand::Close));
        assert_eq!(
            app.state.unsaved_pending(),
            Some(&stokesforge_app_state::state::UnsavedGesture::Quit)
        );
        app.dispatch_actions(
            &context,
            vec![Action::ConfirmUnsaved(UnsavedChoice::Discard)],
        );
        let commands = image(&mut app, false);
        assert!(
            commands.contains(&egui::ViewportCommand::Close),
            "Discard: the window closes"
        );
        let commands = image(&mut app, true);
        assert!(
            !commands.contains(&egui::ViewportCommand::CancelClose),
            "the released closing is no longer held back"
        );
        session.shutdown().unwrap();
    }

    #[test]
    fn the_painted_confirmation_empties_the_actions_of_the_frame() {
        let (session, _) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let context = egui::Context::default();
        theme::install(&context);
        egui_extras::install_image_loaders(&context);
        let mut actions = vec![Action::AddGraph];
        context
            .run_ui(egui::RawInput::default(), |ui| {
                app.blocking_confirmations(ui.ctx(), &mut actions);
            })
            .textures_delta
            .clear();
        assert_eq!(
            actions.len(),
            1,
            "without a confirmation, the action stays collected"
        );
        app.state.dispatch(Action::NewProject {
            pending_edits: true,
        });
        context
            .run_ui(egui::RawInput::default(), |ui| {
                app.blocking_confirmations(ui.ctx(), &mut actions);
            })
            .textures_delta
            .clear();
        assert!(actions.is_empty(), "only the dialog can act in this frame");
        session.shutdown().unwrap();
    }

    /// #493: the "No x' Values" warning paints over the open analysis window with
    /// "Cancel Analysis" and Close; Cancel Analysis dismisses it and cancels the
    /// analysis; with no analysis window (Recalculate) Close is alone. Witness:
    /// the old `AlertKind` match painted no such dialog.
    #[test]
    fn the_no_x_prime_warning_offers_to_cancel_the_analysis() {
        use stokesforge_analysis::model::Model;
        use stokesforge_app_state::analysis::Preset;

        let mut project = Project::new("P").unwrap();
        let book = project.add_workbook(project.root(), Some("Book")).unwrap();
        let sheet = project.tree().children(book).unwrap()[0];
        for name in ["S0", "S1"] {
            project
                .add_column(sheet, None, Some(name), Column::from_f64(&[1.0, 2.0, 3.0]))
                .unwrap();
        }
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        theme::install(&context);
        egui_extras::install_image_loaders(&context);
        app.state.dispatch(Action::OpenRowAnalysis {
            preset: Preset::Fit(Model::Linear),
            rows: vec![(sheet, 0)],
        });
        assert!(app.state.row_analysis_cancellable());

        let frame = |app: &mut StokesForgeApp, events: Vec<egui::Event>| {
            let mut actions = Vec::new();
            let mut output = context.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 700.0),
                    )),
                    ..egui::RawInput::default()
                },
                |ui| app.blocking_confirmations(ui.ctx(), &mut actions),
            );
            output.textures_delta.clear();
            (output, actions)
        };
        let center = |output: &egui::FullOutput, text: &str| -> Option<egui::Pos2> {
            output
                .shapes
                .iter()
                .find_map(|painted| match &painted.shape {
                    egui::Shape::Text(shape) if shape.galley.job.text == text => {
                        Some(shape.pos + shape.galley.rect.center().to_vec2())
                    }
                    _ => None,
                })
        };
        frame(&mut app, Vec::new());
        let (output, _) = frame(&mut app, Vec::new());
        let cancel = tr!("alert-no-x-prime-cancel");
        assert!(center(&output, &tr!("alert-no-x-prime-title")).is_some());
        assert!(center(&output, &tr!("dialog-close")).is_some());
        let position = center(&output, &cancel).expect("Cancel Analysis painted");
        let click = |pressed| egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut app, vec![egui::Event::PointerMoved(position)]);
        let mut pushed = Vec::new();
        for pressed in [true, false] {
            pushed.extend(frame(&mut app, vec![click(pressed)]).1);
        }
        assert_eq!(pushed, vec![Action::DismissAlert, Action::CloseAnalysis]);

        // Recalculate case: no analysis window, Close alone.
        app.state.dispatch(Action::DismissAlert);
        app.state.dispatch(Action::CloseAnalysis);
        assert!(!app.state.row_analysis_cancellable());
        session.shutdown().unwrap();
    }

    /// #493: the warning is raised in the same frame as the analysis window (a
    /// modal of the same order). It stays in front of it, otherwise it hides
    /// behind it and, being blocking, freezes every button. Witness: without
    /// `move_to_top` the analysis window layer stays above the warning.
    #[test]
    fn the_no_x_prime_warning_stays_in_front_of_the_analysis_window() {
        use stokesforge_analysis::model::Model;
        use stokesforge_app_state::analysis::Preset;

        let mut project = Project::new("P").unwrap();
        let book = project.add_workbook(project.root(), Some("Book")).unwrap();
        let sheet = project.tree().children(book).unwrap()[0];
        project
            .add_column(sheet, None, Some("S0"), Column::from_f64(&[1.0, 2.0, 3.0]))
            .unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        theme::install(&context);
        egui_extras::install_image_loaders(&context);
        app.state.dispatch(Action::OpenRowAnalysis {
            preset: Preset::Fit(Model::Linear),
            rows: vec![(sheet, 0)],
        });
        let analysis =
            egui::LayerId::new(egui::Order::Foreground, egui::Id::new("analysis_window"));
        let frame = |app: &mut StokesForgeApp, raise_analysis: bool| {
            let screen_rect = Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            ));
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect,
                    ..egui::RawInput::default()
                },
                |ui| {
                    egui::Area::new(analysis.id)
                        .order(egui::Order::Foreground)
                        .show(ui.ctx(), |ui| {
                            ui.label("analysis");
                        });
                    if raise_analysis {
                        ui.ctx().move_to_top(analysis);
                    }
                    app.blocking_confirmations(ui.ctx(), &mut Vec::new());
                },
            );
            output.textures_delta.clear();
        };
        frame(&mut app, false);
        // The user clicked the analysis window since: it is on top of the warning.
        frame(&mut app, true);
        frame(&mut app, false);
        let top = context.memory(|memory| memory.layer_ids().last());
        assert_eq!(
            top,
            Some(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("stokesforge_alert")
            )),
            "the warning is the top layer"
        );
        session.shutdown().unwrap();
    }

    /// #773: a deletion can make an automatic fit drop below R² 0.6, whose box
    /// opens in the same pass as the "transposed sheet affected" window, a modal
    /// of the same order. The box stays in front, so that it can be answered.
    /// Witness: without `move_to_top` the window stays above it.
    #[test]
    fn the_low_r2_box_stays_in_front_of_the_window_after_a_deletion() {
        use stokesforge_analysis::model::Model;
        use stokesforge_app_state::analysis::Preset;

        let mut project = Project::new("P").unwrap();
        let book = project.add_workbook(project.root(), Some("Book")).unwrap();
        let sheet = project.tree().children(book).unwrap()[0];
        // Row 2 reads 0, 1, 2, 3, 4: a perfect line. Without the first cell of
        // the second column it reads 0, 9, 2, 3, 4.
        for c in 0..5u32 {
            let third = if c == 1 { 9.0 } else { f64::from(c) };
            let mut column = Column::from_f64(&[0.0, f64::from(c), third, 0.0]);
            column.set_meta(stokesforge_core::ColumnMeta {
                x_prime: Some(f64::from(c)),
                ..Default::default()
            });
            project.add_column(sheet, None, None, column).unwrap();
        }
        let columns = project.tree().children(sheet).unwrap().to_vec();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        theme::install(&context);
        egui_extras::install_image_loaders(&context);
        app.state.dispatch(Action::OpenRowAnalysis {
            preset: Preset::Fit(Model::Linear),
            rows: vec![(sheet, 1)],
        });
        app.state.dispatch(Action::ApplyAnalysis);
        assert!(app.state.alert().is_none(), "a perfect fit");
        app.state.select_cell(sheet, columns[1], 0);
        app.state.dispatch(Action::DeleteSelectedCells { sheet });
        assert!(
            app.state
                .alert()
                .is_some_and(|a| a.kind == stokesforge_app_state::state::AlertKind::LowRSquared),
            "witness: the box is raised"
        );
        assert!(app.state.column_use_lines().is_some(), "witness: window");

        let window = egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("stokesforge_column_use"),
        );
        let frame = |app: &mut StokesForgeApp, raise_window: bool| {
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 700.0),
                    )),
                    ..egui::RawInput::default()
                },
                |ui| {
                    let mut actions = Vec::new();
                    app.show_edit_dialogs(ui.ctx(), &mut actions);
                    if raise_window {
                        ui.ctx().move_to_top(window);
                    }
                    app.blocking_confirmations(ui.ctx(), &mut actions);
                },
            );
            output.textures_delta.clear();
        };
        frame(&mut app, false);
        // The window is above the box, as when it was first shown after it.
        frame(&mut app, true);
        frame(&mut app, false);
        let top = context.memory(|memory| memory.layer_ids().last());
        assert_eq!(
            top,
            Some(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("stokesforge_alert")
            )),
            "the low R² box is the top layer"
        );
        session.shutdown().unwrap();
    }

    /// The first column of the detached workbook's first sheet, and its text at row 1.
    fn detached_first_cell(app: &mut StokesForgeApp, book: NodeId) -> (NodeId, String) {
        let sheet = app.state.selected_sheet_in(book).unwrap();
        let column = app.state.visible_columns(sheet)[0].0;
        (column, app.state.cell_text(column, 1))
    }

    /// D1 of #465/#466: the entry open in a detached window (the state's own,
    /// #475 L2) is taken by a save, Save As and the replacing gestures, like
    /// that of the main window.
    #[test]
    fn a_save_takes_the_entries_open_in_a_detached_window() {
        let dir = tempfile::tempdir().unwrap();
        for gesture in ["save", "save_as", "new"] {
            let (session, _) = plotted_graph();
            let state = AppState::new(session.handle(), String::new()).unwrap();
            let mut app = StokesForgeApp::new(state);
            let book = app.state.books()[0].0;
            app.detach_tab(Tab::Book(book));
            let (column, before) = detached_first_cell(&mut app, book);
            app.state.begin_edit(column, 1);
            app.state.editing_mut().unwrap().buffer = "77".to_string();
            assert_ne!(before, "77", "witness: the cell differs");
            let target = dir.path().join(format!("{gesture}.stf"));
            let action = match gesture {
                "save" => {
                    app.state.dispatch(Action::SaveAs {
                        path: target.display().to_string(),
                    });
                    Action::Save
                }
                "save_as" => Action::SaveAs {
                    path: target.display().to_string(),
                },
                _ => Action::NewProject {
                    pending_edits: false,
                },
            };
            // A separate frame from the typing: nothing else commits the entry.
            app.dispatch_actions(&egui::Context::default(), vec![action]);
            assert!(
                app.state.editing().is_none(),
                "{gesture}: the detached entry was taken"
            );
            assert_eq!(app.state.cell_text(column, 1), "77", "{gesture}");
            if gesture == "new" {
                assert!(app.state.unsaved_pending().is_some(), "{gesture}: asks");
            } else {
                app.state.dispatch(Action::OpenProject {
                    path: target.display().to_string(),
                    pending_edits: false,
                });
                assert_eq!(
                    app.state.cell_text(column, 1),
                    "77",
                    "{gesture}: the file holds the detached entry"
                );
            }
            session.shutdown().unwrap();
        }
    }

    /// #577: Ctrl+S in a detached window and Save in the main one do the same in
    /// the window that edits an object of a document: the update is prepared at
    /// once, with no file picker and no question.
    #[test]
    fn save_updates_the_document_from_a_detached_window_too() {
        use eframe::egui::{Event, Key, Modifiers};
        let (session, graph) = plotted_graph();
        let tree = session.handle().snapshot().unwrap().tree;
        let object = stokesforge_app_state::state::object_for_tests(&tree, graph);
        let mut state = AppState::new(session.handle(), String::new()).unwrap();
        state.open_object(&object, None).expect("readable");
        let mut app = StokesForgeApp::new(state);
        let shown = app.state.object_graph().unwrap();
        app.open_tab(Tab::Graph(shown));
        app.detach_tab(Tab::Graph(shown));
        let context = egui::Context::default();
        let mut actions = Vec::new();
        stokesforge_ui_testkit::frame_of(
            &context,
            egui::vec2(900.0, 700.0),
            vec![Event::Key {
                key: Key::S,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }],
            |ui| actions = shortcuts::read_detached_history_and_save(ui.ctx()),
        );
        assert_eq!(actions, vec![Action::Save]);
        app.dispatch_actions(&context, actions);
        assert!(!app.state.blocking_dialog(), "no question");
        let update = app.state.take_object_update().expect("an update");
        assert_eq!(update.number, 1);
        assert!(!app.file_picker.is_open(), "no picker");
        session.shutdown().unwrap();
    }

    /// The title a graph of an object update carries, read back the way a
    /// second window would open it.
    fn title_in_update(update: &stokesforge_app_state::state::ObjectUpdate) -> Option<String> {
        let session = Session::spawn(Project::new("Reader").unwrap(), None).unwrap();
        let mut state = AppState::new(session.handle(), String::new()).unwrap();
        state.open_object(&update.envelope, None).expect("readable");
        let graph = state.object_graph().unwrap();
        let spec = stokesforge_core::compose::current_plot_spec(state.tree(), graph).unwrap();
        let title = stokesforge_plot::TextTarget::Title.text(&spec);
        session.shutdown().unwrap();
        title
    }

    /// The window of an object of a document, a title typed on its graph and not
    /// committed (no Enter): the text lives only in the window (#577).
    fn object_app_with_a_typed_title(
        detached: bool,
    ) -> (Session, StokesForgeApp, egui::Context, NodeId) {
        let (session, graph) = plotted_graph();
        let tree = session.handle().snapshot().unwrap().tree;
        let object = stokesforge_app_state::state::object_for_tests(&tree, graph);
        let mut state = AppState::new(session.handle(), String::new()).unwrap();
        state.open_object(&object, None).expect("readable");
        let mut app = StokesForgeApp::new(state);
        let shown = app.state.object_graph().unwrap();
        app.open_tab(Tab::Graph(shown));
        if detached {
            app.detach_tab(Tab::Graph(shown));
        }
        let context = egui::Context::default();
        type_a_title(&mut app, &context, shown);
        (session, app, context, shown)
    }

    fn type_a_title(app: &mut StokesForgeApp, context: &egui::Context, graph: NodeId) {
        let original = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph)
            .and_then(|spec| stokesforge_plot::TextTarget::Title.text(&spec))
            .unwrap_or_default();
        let view = match app.detached_graphs.get_mut(&graph) {
            Some(window) => &mut window.view,
            None => app.graph_views.entry(graph).or_default(),
        };
        graph_text_edit::start_text_editor(
            context,
            view,
            graph_text_edit::TextEditTarget::Title(stokesforge_plot::TextTarget::Title),
            original,
            (egui::pos2(200.0, 200.0), egui::vec2(80.0, 20.0)),
        );
        graph_text_edit::type_in_text_editor(context, view, "Typed title");
    }

    /// #577: Ctrl+S and the close of the window send the title typed on the graph
    /// and not yet validated, then the window closes once the caller accepted.
    /// Witness: drop `commit_view_entries` from the Save / Quit dispatch.
    #[test]
    fn the_text_being_typed_goes_with_save_and_with_the_close() {
        for gesture in ["save", "close"] {
            let (session, mut app, context, _) = object_app_with_a_typed_title(false);
            let action = if gesture == "save" {
                Action::Save
            } else {
                Action::Quit {
                    pending_edits: false,
                }
            };
            app.dispatch_actions(&context, vec![action]);
            let update = app.state.take_object_update().expect(gesture);
            assert_eq!(
                title_in_update(&update).as_deref(),
                Some("Typed title"),
                "{gesture}"
            );
            if gesture == "close" {
                assert!(!app.state.take_quit_ready(), "waits for the caller");
                app.state.object_delivered(update.number);
                assert!(app.state.take_quit_ready());
            }
            session.shutdown().unwrap();
        }
    }

    /// #577: `finish` arrives with no window pass; the next pass of the window
    /// commits the text typed on the graph, then the update goes (docked or
    /// detached window alike). Witness: `object_finish` closing at once.
    #[test]
    fn finish_waits_for_the_window_to_commit_the_text_being_typed() {
        for detached in [false, true] {
            let (session, mut app, context, _) = object_app_with_a_typed_title(detached);
            app.serve_object_finish(&context); // the window has drawn once
            app.state.object_finish();
            assert!(
                app.state.take_object_update().is_none(),
                "waits for the window"
            );
            app.serve_object_finish(&context);
            let update = app.state.take_object_update().expect("sent after the pass");
            assert_eq!(
                title_in_update(&update).as_deref(),
                Some("Typed title"),
                "detached: {detached}"
            );
            session.shutdown().unwrap();
        }
    }

    /// #577: a detached graph window serves `finish` in its own pass, with no pass
    /// of the root. Witness: drop `serve_object_finish` from `detached_graph_pass`.
    #[test]
    fn a_detached_window_pass_alone_commits_the_text_for_finish() {
        use super::test_support::bench::{Bench, Pass};
        let (session, app, context, shown) = object_app_with_a_typed_title(true);
        let mut bench = Bench::from_app(session, app, shown);
        // The text lives in the context of the bench, not of the helper.
        type_a_title(&mut bench.app, &bench.ctx, shown);
        let _ = context;
        bench.start();
        bench.child(Pass::child()); // the window publishes that a text is being typed
        bench.app.state.object_finish();
        assert!(bench.app.state.take_object_update().is_none());
        bench.child(Pass::child());
        let update = bench
            .app
            .state
            .take_object_update()
            .expect("the window's own pass committed and sent");
        assert_eq!(title_in_update(&update).as_deref(), Some("Typed title"));
        bench.finish();
    }

    /// #583: a range written for one axis replaces that axis' zoom at once and
    /// leaves the other axis zoomed, docked and detached alike.
    #[test]
    fn a_written_range_drops_the_zoom_of_its_axis_only() {
        use stokesforge_plot::AxisSide;
        use stokesforge_render::view::Framing;
        for detached in [false, true] {
            let (session, graph) = plotted_graph();
            let state = AppState::new(session.handle(), String::new()).unwrap();
            let mut app = StokesForgeApp::new(state);
            app.open_tab(Tab::Graph(graph));
            if detached {
                app.detach_tab(Tab::Graph(graph));
            }
            let spec =
                stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
            app.with_graph_view(graph, |view| {
                view.set_framing(0, Framing::xy((2.0, 3.0), (-1.0, 1.0)))
            });
            app.drop_zoom_of_written_ranges(vec![(graph, 0, AxisSide::Bottom)]);
            let framed = app
                .with_graph_view(graph, |view| view.framed_spec(&spec))
                .unwrap();
            let panel = &framed.panels[0];
            assert_eq!(
                panel.bottom.auto_range, spec.panels[0].bottom.auto_range,
                "detached {detached}: the bottom zoom is gone"
            );
            assert_eq!(panel.bottom.range_min, spec.panels[0].bottom.range_min);
            assert_eq!(
                (panel.left.range_min, panel.left.range_max),
                (Some(-1.0), Some(1.0)),
                "detached {detached}: the left zoom stays"
            );
            session.shutdown().unwrap();
        }
    }

    /// The graph text editors (egui-side) open on a floating graph are taken by
    /// a save and by the replacing gestures; Undo is not a save.
    #[test]
    fn a_save_takes_the_graph_text_editor_open_on_a_graph() {
        let dir = tempfile::tempdir().unwrap();
        let title = |app: &StokesForgeApp, graph| {
            let spec =
                stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
            stokesforge_plot::TextTarget::Title.text(&spec)
        };
        for gesture in ["undo", "save_as", "new"] {
            let (session, graph) = plotted_graph();
            let state = AppState::new(session.handle(), String::new()).unwrap();
            let mut app = StokesForgeApp::new(state);
            let context = egui::Context::default();
            let before = title(&app, graph);
            let view = app.graph_views.entry(graph).or_default();
            graph_text_edit::start_text_editor(
                &context,
                view,
                graph_text_edit::TextEditTarget::Title(stokesforge_plot::TextTarget::Title),
                before.clone().unwrap_or_default(),
                (egui::pos2(200.0, 200.0), egui::vec2(80.0, 20.0)),
            );
            graph_text_edit::type_in_text_editor(&context, view, "Typed title");
            let view_id = view.id();
            let action = match gesture {
                "undo" => Action::Undo,
                "save_as" => Action::SaveAs {
                    path: dir.path().join("t.stf").display().to_string(),
                },
                _ => Action::NewProject {
                    pending_edits: false,
                },
            };
            app.dispatch_actions(&context, vec![action]);
            let saved = gesture != "undo";
            assert_eq!(
                title(&app, graph).as_deref() == Some("Typed title"),
                saved,
                "{gesture}"
            );
            assert_eq!(
                !graph_text_edit::text_editor_is_open_on(&context, view_id),
                saved,
                "{gesture}: editor closed only by a save"
            );
            session.shutdown().unwrap();
        }
    }

    /// Same for a graph in a detached window, whose view lives in its model.
    #[test]
    fn a_save_takes_the_graph_text_editor_open_in_a_detached_window() {
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        app.open_tab(Tab::Graph(graph));
        app.detach_tab(Tab::Graph(graph));
        let context = egui::Context::default();
        {
            let view = &mut app
                .detached_graphs
                .get_mut(&graph)
                .expect("detached graph view")
                .view;
            graph_text_edit::start_text_editor(
                &context,
                view,
                graph_text_edit::TextEditTarget::Title(stokesforge_plot::TextTarget::Title),
                String::new(),
                (egui::pos2(200.0, 200.0), egui::vec2(80.0, 20.0)),
            );
            graph_text_edit::type_in_text_editor(&context, view, "Typed title");
        }
        let dir = tempfile::tempdir().unwrap();
        app.dispatch_actions(
            &context,
            vec![Action::SaveAs {
                path: dir.path().join("t.stf").display().to_string(),
            }],
        );
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        assert_eq!(
            stokesforge_plot::TextTarget::Title.text(&spec).as_deref(),
            Some("Typed title")
        );
        session.shutdown().unwrap();
    }

    /// An autosave-like path, `Action::Undo` here, leaves a detached entry open.
    #[test]
    fn an_action_that_is_not_a_save_leaves_the_detached_entry_open() {
        let (session, _) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let book = app.state.books()[0].0;
        app.detach_tab(Tab::Book(book));
        let (column, before) = detached_first_cell(&mut app, book);
        app.state.begin_edit(column, 1);
        app.state.editing_mut().unwrap().buffer = "77".to_string();
        app.dispatch_actions(&egui::Context::default(), vec![Action::Undo]);
        assert_eq!(app.state.cell_text(column, 1), before);
        session.shutdown().unwrap();
    }

    #[test]
    fn dispatch_opens_a_graph_only_if_the_command_creates_one() {
        let (session, _) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let book = app.state.books()[0].0;
        let sheet = app.state.selected_sheet_in(book).unwrap();
        app.floating_tabs.clear();
        let context = egui::Context::default();
        let before = app.state.revision();
        app.dispatch_actions(
            &context,
            vec![Action::PlotColumns {
                sheet,
                columns: Vec::new(),
                plot_type: stokesforge_plot::PlotType::Line,
            }],
        );
        assert_eq!(app.state.revision(), before);
        assert!(
            app.floating_tabs.is_empty(),
            "no reopening of the last child"
        );

        app.dispatch_actions(&context, vec![Action::AddGraph]);
        assert!(app.state.revision() > before, "witness: effective creation");
        let graph = *app
            .state
            .tree()
            .node(app.state.tree().root())
            .unwrap()
            .children()
            .last()
            .unwrap();
        assert_eq!(app.floating_tabs, vec![Tab::Graph(graph)]);
        session.shutdown().unwrap();
    }

    /// #721: a new project forgets the in-place editors open in two views and the
    /// formats and font still waiting for a field; nothing of the previous project's
    /// typing survives. Witness: drop one of the four removals of
    /// `graph_text_edit::forget_text_editing` (each assertion below fails in turn).
    #[test]
    fn a_new_project_forgets_the_open_editors_and_the_pending_values() {
        use stokesforge_app_state::text_format::TextFormat;
        let (session, _graph) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let context = egui::Context::default();
        let views = [GraphView::new(), GraphView::new()];
        let title = graph_text_edit::TextEditTarget::Title(stokesforge_plot::TextTarget::Title);
        for view in &views {
            graph_text_edit::start_text_editor(
                &context,
                view,
                title,
                "Spectrum".to_owned(),
                (egui::pos2(200.0, 200.0), egui::vec2(80.0, 20.0)),
            );
        }
        let note = stokesforge_plot::AnnotationSpec::new("Peak", 1.0, 2.0);
        graph_text_edit::set_annotation_editor(
            &context,
            &views[0],
            graph_text_edit::AnnotationEditor {
                target: stokesforge_plot::AnnotationRef { panel: 0, index: 0 },
                draft: note,
                original: None,
                focus: false,
                anchor: None,
            },
        );
        graph_text_edit::post_pending_format(&context, TextFormat::Bold);
        graph_text_edit::post_pending_zone_font(&context, "Fira Sans".to_owned());
        assert!(views
            .iter()
            .all(|view| graph_text_edit::is_editing_text(&context, view)));

        app.forget_project_views(&context);

        for view in &views {
            assert!(graph_text_edit::text_editor(&context, view).is_none());
            assert!(graph_text_edit::annotation_editor(&context, view).is_none());
        }
        assert_eq!(graph_text_edit::peek_pending_format(&context), None);
        assert_eq!(graph_text_edit::peek_pending_zone_font(&context), None);
        session.shutdown().unwrap();
    }

    /// #719: replacing the project sends every scroll area back to its origin (the
    /// offset of the previous project's panels must not survive). Witness: remove the
    /// `forget_scroll_areas` call of `forget_project_views`, the area keeps its state.
    #[test]
    fn a_new_project_forgets_the_scroll_offsets() {
        let (session, _graph) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let context = egui::Context::default();
        let mut area = None;
        let mut pass = |context: &egui::Context| {
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(300.0, 200.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let output = egui::ScrollArea::vertical()
                        .id_salt("scrolled_area")
                        .vertical_scroll_offset(120.0)
                        .show(ui, |ui| ui.allocate_space(egui::vec2(100.0, 2000.0)));
                    area = Some(output.id);
                },
            );
            output.textures_delta.clear();
        };
        pass(&context);
        let id = area.unwrap();
        assert!(
            egui::scroll_area::State::load(&context, id).is_some(),
            "the area was scrolled, egui keeps its state"
        );

        app.forget_project_views(&context);

        assert!(
            egui::scroll_area::State::load(&context, id).is_none(),
            "no scroll state survives the replacement of the project"
        );
        session.shutdown().unwrap();
    }

    #[test]
    fn ctrl_n_confirms_and_forgets_the_views_of_the_previous_project() {
        use eframe::App as _;
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        // The detached workbook, the floating graph: both kinds of view
        // (OS window, root `GraphView`) exist before Ctrl+N.
        let book = app.state.books()[0].0;
        app.detach_tab(Tab::Book(book));
        let context = egui::Context::default();
        // The bare layout: no optional header row (the defaults new workbooks follow).
        app.state.dispatch(Action::SetWorkbookHeaderDefaults {
            metadata: false,
            x_prime: false,
        });
        app.state
            .dispatch(Action::SetWorkbookResultsRowDefault(false));
        context.set_embed_viewports(false);
        theme::install(&context);
        egui_extras::install_image_loaders(&context);
        let mut frame = eframe::Frame::_new_kittest();
        let mut paint = |app: &mut StokesForgeApp, events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 700.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| app.ui(ui, &mut frame));
            output.textures_delta.clear();
            output
        };
        paint(
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::N,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }],
        );
        // The dialog is now painted (visible at the second frame): we
        // look in it for Discard Changes.
        paint(&mut app, Vec::new());
        let output = paint(&mut app, Vec::new());
        let discard = stokesforge_ui_testkit::texts(&output.shapes)
            .into_iter()
            .find(|text| text.text == tr!("unsaved-discard"))
            .expect("Discard Changes painted")
            .center;
        assert_eq!(
            app.state.unsaved_pending(),
            Some(&stokesforge_app_state::state::UnsavedGesture::NewProject)
        );
        assert!(app.state.tree().node(graph).is_some());
        // Witnesses: without them, the emptiness assertions further down would
        // pass as well on tables that never held anything.
        assert!(
            app.graph_views.contains_key(&graph),
            "view of the floating graph"
        );
        assert!(app.floating_rects.contains_key(&graph));
        assert!(app.floating_tabs.contains(&Tab::Graph(graph)));
        assert!(app.detached_books.contains_key(&book));
        paint(&mut app, vec![egui::Event::PointerMoved(discard)]);
        let button = |pressed| egui::Event::PointerButton {
            pos: discard,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        paint(&mut app, vec![button(true)]);
        let output = paint(&mut app, vec![button(false)]);
        assert_eq!(app.state.tree().len(), 1);
        assert!(app.floating_tabs.is_empty());
        assert!(app.detached_books.is_empty());
        assert!(app.graph_views.is_empty());
        assert!(app.floating_rects.is_empty());
        assert!(
            output.viewport_output[&egui::ViewportId::from_hash_of(Tab::Book(book))]
                .commands
                .contains(&egui::ViewportCommand::Close)
        );
        session.shutdown().unwrap();
    }

    /// Issue #16: after saving and reloading, the windows
    /// come back in their state — maximized, collapsed, closed, and in their
    /// stacking order.
    #[test]
    fn window_state_survives_saving_and_reloading() {
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let book = app.state.books()[0].0;
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(400.0, 300.0));
        app.remember_window_geometry(Tab::Graph(graph), rect);
        app.remember_window_geometry(Tab::Book(book), rect);
        // The graph is under the workbook and collapsed; the workbook is maximized.
        app.floating_tabs = vec![Tab::Graph(graph), Tab::Book(book)];
        app.collapsed_tabs.insert(Tab::Graph(graph));
        app.maximized_tab = Some(Tab::Book(book));
        app.sync_window_views();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("windows.stf");
        session.handle().save(&path).unwrap();

        let reloaded = Session::spawn(Project::new("Empty").unwrap(), None).unwrap();
        reloaded.handle().load(&path).unwrap();
        let state = AppState::new(reloaded.handle(), "test.stf".to_string()).unwrap();
        let app = StokesForgeApp::new(state);
        assert_eq!(app.maximized_tab, Some(Tab::Book(book)));
        assert!(
            app.floating_tabs.contains(&Tab::Graph(graph)),
            "detached → floating"
        );
        assert_eq!(
            app.floating_tabs.last(),
            Some(&Tab::Book(book)),
            "the workbook, on top, stays on top"
        );
        assert!(app.collapsed_tabs.contains(&Tab::Graph(graph)));
        assert!(app.detached_books.is_empty(), "detaching is not remembered");
        assert_eq!(app.floating_rects[&graph], rect);
    }

    /// #513: a project with a maximised workbook over a collapsed graph, saved
    /// to a file; the app keeps running on it.
    struct SavedWindows {
        session: Session,
        app: StokesForgeApp,
        graph: NodeId,
        book: NodeId,
        rect: egui::Rect,
        path: String,
        _dir: tempfile::TempDir,
    }

    fn saved_windows(detach_book: bool) -> SavedWindows {
        let (session, graph) = plotted_graph_written();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let book = app.state.books()[0].0;
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(400.0, 300.0));
        app.remember_window_geometry(Tab::Graph(graph), rect);
        app.remember_window_geometry(Tab::Book(book), rect.translate(egui::vec2(7.0, 7.0)));
        app.floating_tabs = vec![Tab::Graph(graph), Tab::Book(book)];
        app.collapsed_tabs.insert(Tab::Graph(graph));
        if detach_book {
            app.detach_tab(Tab::Book(book));
        } else {
            app.maximized_tab = Some(Tab::Book(book));
        }
        app.sync_window_views();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("windows.stf");
        app.state.dispatch(Action::SaveAs {
            path: path.display().to_string(),
        });
        SavedWindows {
            session,
            app,
            graph,
            book,
            rect,
            path: path.display().to_string(),
            _dir: dir,
        }
    }

    impl SavedWindows {
        /// Closes every window of the running app, without telling the session.
        fn close_everything(&mut self) {
            self.app.floating_tabs.clear();
            self.app.collapsed_tabs.clear();
            self.app.maximized_tab = None;
            self.app.floating_rects.clear();
        }

        fn open(&mut self, ctx: &egui::Context) {
            let path = self.path.clone();
            self.app.dispatch_action(
                ctx,
                Action::OpenProject {
                    path,
                    pending_edits: false,
                },
            );
        }

        fn assert_restored(&self) {
            let (graph, book) = (self.graph, self.book);
            assert_eq!(
                self.app.floating_tabs,
                vec![Tab::Graph(graph), Tab::Book(book)]
            );
            assert_eq!(self.app.maximized_tab, Some(Tab::Book(book)));
            assert!(self.app.collapsed_tabs.contains(&Tab::Graph(graph)));
            assert!(!self.app.collapsed_tabs.contains(&Tab::Book(book)));
            assert_eq!(self.app.floating_rects[&graph], self.rect);
        }
    }

    /// #576: a dropped image with data replaces the project and shows its
    /// graph, with no path; unsaved work is asked about first. Witness: remove
    /// the `take_figure_to_open` or the `take_opened_figure_graphs` of
    /// `dispatch_one` / `dispatch_action`.
    #[test]
    fn a_dropped_image_with_data_opens_and_shows_its_graph() {
        let (session, graph) = plotted_graph();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("figure.svg");
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.state.dispatch(Action::ExportGraph {
            path: path.clone(),
            spec: Box::new(spec),
            data: Some(graph),
        });
        let root = app.state.tree().root();
        app.state.dispatch(Action::AddFolder { parent: root });
        let ctx = egui::Context::default();
        let dropped = Action::DropFiles {
            paths: vec![path],
            target_book: None,
        };
        app.dispatch_actions(&ctx, vec![dropped]);
        assert!(app.state.unsaved_pending().is_some(), "asked first");
        app.dispatch_actions(
            &ctx,
            vec![Action::ConfirmUnsaved(
                stokesforge_app_state::state::UnsavedChoice::Discard,
            )],
        );
        let opened = app.state.graphs()[0].0;
        assert_eq!(app.floating_tabs, vec![Tab::Graph(opened)]);
        assert_eq!(app.state.path(), "");
        session.shutdown().unwrap();
    }

    /// #513: File > Open in a running app restores the windows as startup
    /// does. Witness: remove `restore_project_windows` after the forget.
    #[test]
    fn opening_a_project_restores_its_windows() {
        let mut saved = saved_windows(false);
        saved.close_everything();
        let ctx = egui::Context::default();
        saved.open(&ctx);
        saved.assert_restored();
        saved.session.shutdown().unwrap();
    }

    /// #513: the same through the "Save?" confirmation. Witness: restore
    /// before `forget_project_views`.
    #[test]
    fn opening_a_project_over_unsaved_work_restores_its_windows_after_discard() {
        let mut saved = saved_windows(false);
        let root = saved.app.state.tree().root();
        let ctx = egui::Context::default();
        saved
            .app
            .dispatch_action(&ctx, Action::AddFolder { parent: root });
        saved.close_everything();
        saved.open(&ctx);
        assert!(saved.app.state.unsaved_pending().is_some());
        assert!(saved.app.floating_tabs.is_empty());
        saved.app.dispatch_action(
            &ctx,
            Action::ConfirmUnsaved(stokesforge_app_state::state::UnsavedChoice::Discard),
        );
        saved.assert_restored();
        saved.session.shutdown().unwrap();
    }

    /// #513: a window detached at save time comes back docked and open.
    /// Witness: keep the detaching on load.
    #[test]
    fn a_window_detached_at_save_time_comes_back_floating() {
        let mut saved = saved_windows(true);
        assert!(saved.app.detached_books.contains_key(&saved.book));
        let ctx = egui::Context::default();
        saved.open(&ctx);
        assert!(saved.app.detached_books.is_empty());
        assert!(saved.app.detached_graphs.is_empty());
        assert_eq!(
            saved.app.floating_tabs,
            vec![Tab::Graph(saved.graph), Tab::Book(saved.book)]
        );
        saved.session.shutdown().unwrap();
    }

    /// #513: a file saved without window states opens no window, on Open and
    /// at startup; an in-memory project still opens its first workbook and
    /// first graph. Witness: drop the `from_file` condition (the file then
    /// opens them), or delete the fallback (the in-memory project opens none).
    #[test]
    fn a_file_without_window_states_opens_no_window_but_an_in_memory_project_does() {
        let (session, graph) = plotted_graph();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.stf");
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let book = app.state.books()[0].0;
        assert_eq!(
            app.floating_tabs,
            vec![Tab::Book(book), Tab::Graph(graph)],
            "in memory: the first workbook and first graph"
        );
        app.state.dispatch(Action::SaveAs {
            path: path.display().to_string(),
        });
        let ctx = egui::Context::default();
        app.dispatch_action(
            &ctx,
            Action::OpenProject {
                path: path.display().to_string(),
                pending_edits: false,
            },
        );
        assert!(app.floating_tabs.is_empty(), "Open of a file");
        // Startup from the same file.
        let reloaded = Session::spawn(Project::new("Empty").unwrap(), None).unwrap();
        reloaded.handle().load(&path).unwrap();
        let state = AppState::new(reloaded.handle(), path.display().to_string()).unwrap();
        assert!(StokesForgeApp::new_from_file(state)
            .floating_tabs
            .is_empty());
        reloaded.shutdown().unwrap();
        session.shutdown().unwrap();
    }

    /// #513: painting after an Open does not turn the project dirty (the
    /// saved geometries match what is on screen). Witness: the helper leaves
    /// `saved_window_geometries` empty.
    #[test]
    fn painting_after_an_open_leaves_the_project_clean() {
        use eframe::App as _;
        let mut saved = saved_windows(false);
        saved.close_everything();
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        theme::install(&context);
        egui_extras::install_image_loaders(&context);
        saved.open(&context);
        let mut frame = eframe::Frame::_new_kittest();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 700.0),
                )),
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| saved.app.ui(ui, &mut frame));
            output.textures_delta.clear();
        }
        saved.app.dispatch_action(
            &context,
            Action::NewProject {
                pending_edits: false,
            },
        );
        assert!(saved.app.state.unsaved_pending().is_none());
        saved.session.shutdown().unwrap();
    }

    /// #513: Recover Projects > Open restores the copy's windows and forgets
    /// the old ones. Witness: drop `RecoveryOpen` from `replaces_project`.
    #[test]
    fn recovering_a_copy_restores_its_windows() {
        let saved = saved_windows(false);
        let recovery = saved._dir.path().join("recovery");
        let snapshot = saved.session.handle().snapshot().unwrap();
        let copy = stokesforge_app_state::recovery::write_copy(&recovery, "", &snapshot).unwrap();
        let session = Session::spawn(Project::new("Empty").unwrap(), None).unwrap();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        assert!(app.floating_tabs.is_empty(), "nothing to lose");
        app.state.set_recovery_dir(Some(recovery));
        app.state.scan_recovery();
        let ctx = egui::Context::default();
        app.dispatch_action(&ctx, Action::RecoveryOpen(copy));
        assert_eq!(app.maximized_tab, Some(Tab::Book(saved.book)));
        assert_eq!(
            app.floating_tabs,
            vec![Tab::Graph(saved.graph), Tab::Book(saved.book)]
        );
        session.shutdown().unwrap();
        saved.session.shutdown().unwrap();
    }

    /// Ctrl+" opens the import window, on an AZERTY keyboard (the 3 key
    /// without Shift) as on QWERTY (Shift+apostrophe), and not while it is
    /// already open.
    #[test]
    fn ctrl_quote_opens_the_import_wizard() {
        let (session, _graph) = plotted_graph();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        let press = |key: egui::Key, modifiers: egui::Modifiers| egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        for (key, modifiers) in [
            (egui::Key::Num3, egui::Modifiers::COMMAND),
            (
                egui::Key::Quote,
                egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
            ),
        ] {
            assert!(app.state.import_state().is_none());
            let mut actions = Vec::new();
            let mut output = context.run_ui(press(key, modifiers), |ui| {
                app.collect_shortcuts(ui.ctx(), &mut actions);
            });
            output.textures_delta.clear();
            assert!(app.state.import_state().is_some(), "{key:?}");
            // Witness: the already open wizard is not reopened afresh by
            // a second Ctrl+" — the file list in progress survives.
            let file = std::path::PathBuf::from("in-progress.csv");
            app.state
                .import_state_mut()
                .unwrap()
                .paths
                .push(file.clone());
            let mut output = context.run_ui(press(key, modifiers), |ui| {
                app.collect_shortcuts(ui.ctx(), &mut actions);
            });
            output.textures_delta.clear();
            assert_eq!(
                app.state.import_state().map(|import| import.paths.clone()),
                Some(vec![file]),
                "{key:?} must not reopen the wizard that is already open"
            );
            app.state.cancel_import();
        }
    }

    /// Measurement (not a check): time of a full frame — egui pass and
    /// tessellation — at rest then while moving a floating window by its
    /// title bar.
    /// `cargo test -p stokesforge-app --release --lib window_move -- --ignored --nocapture`
    #[test]
    #[ignore = "performance measurement, to be run by hand"]
    fn window_move_measurement() {
        use eframe::App as _;
        let mut project = Project::new("Measure").unwrap();
        let root = project.root();
        let book = project.add_workbook(root, Some("Book1")).unwrap();
        let sheet = project
            .tree()
            .child_by_name(book, "Sheet1")
            .unwrap()
            .unwrap();
        let xs: Vec<f64> = (0..=120).map(|i| 400.0 + i as f64 * 2.5).collect();
        let ys: Vec<f64> = xs
            .iter()
            .map(|x| 0.85 * (-((x - 520.0) / 38.0).powi(2)).exp() + 0.04)
            .collect();
        let x = project
            .add_column(sheet, None, Some("Lambda"), Column::from_f64(&xs))
            .unwrap();
        let y = project
            .add_column(sheet, None, Some("Absorbance"), Column::from_f64(&ys))
            .unwrap();
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new_xy(x, y));
        let graph = project
            .add_graph(
                root,
                Some("Graph1"),
                PlotSpec::empty("Spectrum").with_panels(panel),
            )
            .unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "measure.stf".to_string()).unwrap();
        let mut app = StokesForgeApp::new(state);
        app.open_tab(Tab::Book(book));
        app.open_tab(Tab::Graph(graph));

        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        egui_extras::install_image_loaders(&context);
        stokesforge_widgets::theme::install(&context);
        let mut frame = eframe::Frame::_new_kittest();
        let mut events: Vec<egui::Event> = Vec::new();
        let mut now = 0.0;
        let mut frame_ms = |events: Vec<egui::Event>| -> (f64, f64, egui::FullOutput) {
            now += 1.0 / 60.0;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1400.0, 900.0),
                )),
                time: Some(now),
                events,
                ..Default::default()
            };
            let t0 = std::time::Instant::now();
            let mut output = context.run_ui(input, |ui| app.ui(ui, &mut frame));
            let t1 = std::time::Instant::now();
            let primitives = context.tessellate(output.shapes.clone(), output.pixels_per_point);
            let t2 = std::time::Instant::now();
            std::hint::black_box(&primitives);
            output.textures_delta.clear();
            (
                (t1 - t0).as_secs_f64() * 1e3,
                (t2 - t1).as_secs_f64() * 1e3,
                output,
            )
        };
        let report = |label: &str, mut samples: Vec<(f64, f64)>| {
            samples.sort_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
            let n = samples.len() as f64;
            let ui_avg = samples.iter().map(|s| s.0).sum::<f64>() / n;
            let tess_avg = samples.iter().map(|s| s.1).sum::<f64>() / n;
            let (median, worst) = (samples[samples.len() / 2], samples[samples.len() - 1]);
            eprintln!(
                "{label:<28} ui avg {ui_avg:6.2} ms | tessellation avg {tess_avg:6.2} ms | \
                 median {:6.2} | worst {:6.2}",
                median.0 + median.1,
                worst.0 + worst.1
            );
        };

        // Warm-up (loading of textures, render caches).
        let mut last = frame_ms(Vec::new()).2;
        for _ in 0..10 {
            last = frame_ms(Vec::new()).2;
        }
        let idle: Vec<(f64, f64)> = (0..60)
            .map(|_| {
                let (a, b, _) = frame_ms(Vec::new());
                (a, b)
            })
            .collect();
        report("at rest", idle);

        // Moving the graph window (in the foreground) by its title.
        // The title of the window, not the Project Manager entry (on the left).
        let grab = last
            .shapes
            .iter()
            .filter_map(|painted| match &painted.shape {
                egui::Shape::Text(shape) if shape.galley.job.text == "Graph1" => {
                    Some(shape.pos + shape.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .find(|pos| pos.x > 300.0)
            .expect("window title painted");
        events.push(egui::Event::PointerMoved(grab));
        frame_ms(std::mem::take(&mut events));
        events.push(egui::Event::PointerButton {
            pos: grab,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        frame_ms(std::mem::take(&mut events));
        let mut pos = grab;
        let moving: Vec<(f64, f64)> = (0..60)
            .map(|i| {
                pos += egui::vec2(if i < 30 { 6.0 } else { -6.0 }, 2.0);
                let (a, b, _) = frame_ms(vec![egui::Event::PointerMoved(pos)]);
                (a, b)
            })
            .collect();
        report("graph window moving", moving);
        let after = frame_ms(Vec::new()).2;
        eprintln!(
            "shapes painted: {} ; title {grab:?} -> {:?}",
            after.shapes.len(),
            after
                .shapes
                .iter()
                .filter_map(|painted| match &painted.shape {
                    egui::Shape::Text(shape) if shape.galley.job.text == "Graph1" => {
                        Some(shape.pos + shape.galley.rect.center().to_vec2())
                    }
                    _ => None,
                })
                .find(|pos| pos.x > 300.0)
        );
        frame_ms(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }]);
    }

    #[test]
    fn embedded_data_stays_closed_at_startup_and_after_undo() {
        let mut project = stokesforge_core::Project::new("Test").unwrap();
        let root = project.root();
        let book = project.add_workbook(root, None).unwrap();
        project
            .set_window_meta(
                book,
                stokesforge_core::WindowMeta {
                    hidden: true,
                    ..Default::default()
                },
            )
            .unwrap();
        let sheet = project.tree().children(book).unwrap()[0];
        let column = project
            .add_column(sheet, None, None, stokesforge_core::Column::from_f64(&[1.]))
            .unwrap();
        let mut panel = stokesforge_plot::PanelSpec::default();
        panel.series.push(stokesforge_plot::SeriesSpec::new(column));
        let graph = project
            .add_graph(
                root,
                None,
                stokesforge_plot::PlotSpec::default()
                    .with_panels(stokesforge_plot::Panels::one(panel)),
            )
            .unwrap();
        let session = stokesforge_session::Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        assert_eq!(app.floating_tabs, vec![Tab::Graph(graph)]);
        let ctx = egui::Context::default();
        app.dispatch_action(&ctx, Action::ShowGraphData { graph });
        assert!(app.floating_tabs.contains(&Tab::Book(book)));
        app.dispatch_action(&ctx, Action::Undo);
        assert!(!app.floating_tabs.contains(&Tab::Book(book)));
        session.shutdown().unwrap();
    }
}
