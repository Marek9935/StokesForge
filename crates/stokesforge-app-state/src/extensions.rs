//! Extensions in the application state (#617): everything about an open
//! extension that does not draw.
//!
//! An extension is a Python file run in its own process
//! (`stokesforge-extensions`). Each one the user opens is an [`Instance`]:
//! its process (behind [`ExtensionProcess`], so the tests need no child
//! binary), its client of the session (own identity, no busy timeout while it
//! is open), the values of its widgets, its Data columns, where its panel is
//! ([`Place`]) and the link to its result columns. [`ExtensionsState`] holds
//! the instances and the previews; `AppState` owns one and routes the actions
//! and the polls (`state/extensions.rs`).
//!
//! The behaviour, in the order a user meets it:
//!
//! - **Drag** (a slider, a number, a list pick being moved): the value is set
//!   and a *preview* job is posted. The process computes the latest one only
//!   when it is free (single slot of the mailbox). Its answer becomes an entry
//!   of the [`PreviewSet`], on the source column before the first commit and on
//!   the result column after. Nothing is written.
//! - **Release / typed value / button / Update** (a *commit*): ONE job, ONE
//!   write through the session client, so ONE Ctrl+Z. The first time, the
//!   write creates the result column, hides the series of the source and plots
//!   a copy of each right after it (`follow_up_commands`, inside the same
//!   history entry); later commits overwrite the result column. A button may
//!   rescale the axes, a slider never.
//! - **Previews** reach the shell only through `AppState::data_previews()`,
//!   for drawing. They are never part of the snapshot, so export, save, the
//!   grid, the axes computed for a new graph and the freezing of ranges read
//!   the model.
//!   Where a preview goes: before the instance's first commit, on the curve
//!   on screen, which is the source, or the latest earlier result of this
//!   extension on a reopened project (the commit takes its place); after it,
//!   on the result column.
//! - **Rows** (#767): an extension never works on a row. Picking a row curve
//!   transposes the row first (`Command::TransposeRows`, the state does it, see
//!   [`Transposition`]) when the panel says `transpose_rows=True`, and the Data
//!   is then the new column, like any column. Otherwise nothing is sent and the
//!   panel says to transpose the row by hand.
//! - **Another curve**: unless the panel says `keep_results=False` (#767), a
//!   result belongs to the curve it was computed from: the next curve gets its
//!   own, and the curves already worked on stay in the list.
//! - **Ctrl+Z** changes the notes the extension keeps on its Data column; the
//!   sliders follow them (U9). Editing the Data column marks the panel *Data
//!   changed* and enables Update (U10).
//! - A result column retouched by hand is not overwritten without asking
//!   (T6b): the content of the column is compared, by fingerprint, with every
//!   content this instance wrote.
//! - A dead or mute process is a status, never an error (invariant 10).
//!
//! A write is submitted only when the one before it has been **seen by the
//! snapshot** (`snapshot.revision >= outcome.revision`): the result column's
//! version is read from the snapshot at submission, so a stale one would be
//! refused. The newest queued result replaces an older queued one of the same
//! curves (the last gesture wins); those of other curves are written in turn.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Map, Value};

use stokesforge_commands::{Command, PlotEditKind};
use stokesforge_core::{
    ExtensionNoteEntry, NodeId, NodeKind, NoteValue, PreviewEntry, PreviewSet, Tree,
};
use stokesforge_extensions::client::{
    build_write, Declaration, OutputTarget, WriteClient, WriteJob, WriteReport,
};
use stokesforge_extensions::host::{ColumnData, Event, Job, OutputData, Status, Wake};
use stokesforge_extensions::launch::LaunchError;
use stokesforge_extensions::message::Purpose;
use stokesforge_extensions::process::{ExtensionProcess, ProcessStarter, UvStarter};
use stokesforge_extensions::ui::{Control, DescribeError, InputDecl, UiDescription};
use stokesforge_plot::{PanelSpec, SeriesSpec};
use stokesforge_session::{ExtensionWrite, FollowUp, SessionHandle};

use crate::errors::extension as sentences;
use crate::extension_stats as stats;
use crate::tr;

/// How long a run may last before Stop is offered (S-P2: the same threshold as
/// the other tasks of the interface).
pub const STOP_AFTER: Duration = Duration::from_secs(3);

/// Identifier of an open extension, for the shell: stable while it is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ExtensionId(pub u64);

/// Where an extension's panel is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// A free window in the main window.
    Free,
    /// A band at the right of a graph window.
    Attached {
        /// The graph.
        graph: NodeId,
    },
}

/// The value of a widget.
#[derive(Debug, Clone, PartialEq)]
pub enum ExtensionValue {
    /// A slider or a number.
    Number(f64),
    /// The chosen option of a list.
    Text(String),
}

/// The answer to the question about a result column edited by hand (T6b).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverwriteAnswer {
    /// Write over the column.
    Overwrite,
    /// Leave it and write the result in a new column.
    NewColumn,
    /// Write nothing; the sliders go back to the last written values.
    Cancel,
}

/// A thing the user can do or not, and why not.
#[derive(Debug, Clone, PartialEq)]
pub struct Availability {
    /// Can it be done now?
    pub enabled: bool,
    /// Why not, in a sentence (S-F9), when it is disabled.
    pub reason: Option<String>,
}

impl Availability {
    fn yes() -> Self {
        Availability {
            enabled: true,
            reason: None,
        }
    }

    fn no(reason: String) -> Self {
        Availability {
            enabled: false,
            reason: Some(reason),
        }
    }
}

/// How serious the status line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    /// Plain: nothing to say but the state.
    Plain,
    /// Orange: needs the user's eyes (Data changed).
    Warning,
    /// Red: something failed.
    Error,
}

/// The status line of a panel (bottom right).
#[derive(Debug, Clone, PartialEq)]
pub struct StatusView {
    /// The text: "Ready", "Computing…", a sentence.
    pub text: String,
    /// Its colour.
    pub tone: StatusTone,
}

/// One control of a panel, with its current value.
#[derive(Debug, Clone, PartialEq)]
pub enum WidgetView {
    /// A button.
    Button {
        /// Id to pass back in `Action::ExtensionButton`.
        id: String,
        /// Its text.
        label: String,
        /// Can it be pressed now?
        availability: Availability,
    },
    /// A value in a range, drawn as a slider with its number field.
    Range {
        /// Id of the setting.
        id: String,
        /// Its text.
        label: String,
        /// Smallest value.
        min: f64,
        /// Largest value.
        max: f64,
        /// Step, if any.
        step: Option<f64>,
        /// Current value.
        value: f64,
    },
    /// A list.
    List {
        /// Id of the setting.
        id: String,
        /// Its text.
        label: String,
        /// The options.
        options: Vec<String>,
        /// The chosen one.
        value: String,
    },
    /// A number field.
    Number {
        /// Id of the setting.
        id: String,
        /// Its text.
        label: String,
        /// Smallest accepted value, if bounded.
        min: Option<f64>,
        /// Largest accepted value, if bounded.
        max: Option<f64>,
        /// Current value.
        value: f64,
    },
    /// A static label.
    Text {
        /// The text.
        text: String,
    },
}

/// A curve of the attached graph the Data list offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveRef {
    /// A curve plotted from a column.
    Column(NodeId),
    /// A curve plotted from a row of a worksheet. It is never the Data:
    /// choosing it asks for the row to be transposed (#767).
    Row {
        /// The worksheet.
        sheet: NodeId,
        /// The row, 0 = the first.
        row: usize,
    },
}

/// Rows an extension asked to have transposed (#767).
#[derive(Debug)]
pub(crate) struct Transposition {
    pub id: ExtensionId,
    /// (worksheet, row), in the order of the Data rows.
    pub rows: Vec<(NodeId, usize)>,
    /// The graph whose row curve was picked: its curves of these rows become
    /// the curves of the new columns.
    pub graph: Option<NodeId>,
}

/// A curve of the attached graph the Data can be switched to.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveView {
    /// What `Action::ExtensionChooseCurve` takes.
    pub curve: CurveRef,
    /// Its name.
    pub label: String,
    /// Is it the current Data?
    pub selected: bool,
}

/// One Data row.
#[derive(Debug, Clone, PartialEq)]
pub struct InputView {
    /// The row's label (the extension's own, "Data" when it declared none).
    pub label: String,
    /// The columns, such as `Book1 › Real`; empty when none is chosen.
    pub text: String,
}

/// What the shell draws of an extension's panel, whatever its place.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionView {
    /// The extension.
    pub id: ExtensionId,
    /// Window title: the panel's title, else the file's name.
    pub title: String,
    /// The extension file.
    pub file: PathBuf,
    /// Where the panel is.
    pub place: Place,
    /// The word "Data".
    pub data_label: String,
    /// The Data rows.
    pub inputs: Vec<InputView>,
    /// The curves of the attached graph (empty when the panel is free).
    pub curves: Vec<CurveView>,
    /// The controls, in order.
    pub widgets: Vec<WidgetView>,
    /// The status line.
    pub status: StatusView,
    /// Text of the Use Selection button.
    pub use_selection_label: String,
    /// Text of the Update button, and whether it can be used.
    pub update_label: String,
    /// Can Update be used?
    pub update: Availability,
    /// Text of the Stop button.
    pub stop_label: String,
    /// Is Stop offered (a run lasts for more than [`STOP_AFTER`])?
    pub can_stop: bool,
    /// Text of the Restart button.
    pub restart_label: String,
    /// Is Restart offered (the process ended or was stopped)?
    pub can_restart: bool,
    /// Text of the Detach button (the Attach text is
    /// [`ExtensionView::attach_label`]).
    pub detach_label: String,
    /// Text of the Attach to Graph button.
    pub attach_label: String,
    /// Text of the Open Log button, shown with a red status.
    pub open_log_label: String,
    /// The log file of the process, if it has one.
    pub log_path: Option<PathBuf>,
}

/// The state the drawing reads for the graph (never the model's own).
#[derive(Debug, Clone)]
pub struct DataPreview {
    /// Changes whenever what is drawn changes; goes into the figure memo.
    pub generation: u64,
    /// The tree to draw, `None` when no preview applies: draw the snapshot's.
    pub tree: Option<Arc<Tree>>,
}

/// The first-time question: "this file runs on your machine, open it?".
#[derive(Debug, Clone, PartialEq)]
pub struct TrustQuestion {
    /// The file.
    pub path: PathBuf,
    /// "It installs: <packages>", the dependencies the file's PEP 723 block
    /// declares, as written; `None` when it declares none (#641).
    pub installs: Option<String>,
    /// Window title.
    pub title: String,
    /// The sentence.
    pub message: String,
    /// Text of the Open button.
    pub open_label: String,
}

/// The question about a result column edited by hand (T6b).
#[derive(Debug, Clone, PartialEq)]
pub struct OverwriteQuestion {
    /// The extension.
    pub id: ExtensionId,
    /// Window title.
    pub title: String,
    /// The sentence.
    pub message: String,
    /// Text of Overwrite.
    pub overwrite_label: String,
    /// Text of New Column.
    pub new_column_label: String,
    /// Text of Cancel.
    pub cancel_label: String,
}

/// An entry of the Extensions menu.
#[derive(Debug, Clone, PartialEq)]
pub struct ListedExtension {
    /// Name shown: the file's stem.
    pub name: String,
    /// The file.
    pub path: PathBuf,
}

/// The model of the Extensions menu: the files, a separator, Open File…, Open
/// Extensions Folder.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionsMenu {
    /// Menu title.
    pub title: String,
    /// The extensions of the folder, by name.
    pub entries: Vec<ListedExtension>,
    /// The "No extensions" line, shown disabled with its reason, when
    /// `entries` is empty.
    pub empty: Option<(String, String)>,
    /// Text of Open File….
    pub open_file_label: String,
    /// Text of Open Extensions Folder.
    pub open_folder_label: String,
    /// The folder (`None` without a configuration folder: the entry is
    /// disabled).
    pub folder: Option<PathBuf>,
}

/// The `.py` files of `folder`, sorted by name; an unreadable folder lists
/// nothing (the menu then says "No extensions").
pub fn list_folder(folder: &Path) -> Vec<ListedExtension> {
    let Ok(read) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut listed: Vec<ListedExtension> = read
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("py"))
        })
        .filter_map(|path| {
            let name = path.file_stem()?.to_str()?.to_string();
            Some(ListedExtension { name, path })
        })
        .collect();
    listed.sort_by_key(|entry| entry.name.to_lowercase());
    listed
}

/// The key under which a file is remembered as confirmed: its canonical path
/// (the file as it is on the disk), else the path as given.
pub fn confirmation_key(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The real starter, resolved when an extension is opened (#638, a trial): the
/// extension runs in a Python installed and managed by StokesForge's own uv
/// (never a system Python), under `<data folder>/python/`, logs under the log
/// folder. The start returns at once; the environment is prepared on a thread.
pub struct DefaultStarter;

impl ProcessStarter for DefaultStarter {
    fn start(&self, file: &Path, wake: Wake) -> Result<Box<dyn ExtensionProcess>, LaunchError> {
        let missing = |what: &str| LaunchError::Spawn {
            program: PathBuf::from(what),
            source: std::io::Error::from(std::io::ErrorKind::NotFound),
        };
        let logs = stokesforge_import::config_dir::log_dir().ok_or_else(|| missing("logs"))?;
        let root = stokesforge_import::config_dir::python_dir().ok_or_else(|| missing("python"))?;
        UvStarter::discover(root, logs).start(file, wake)
    }

    fn start_with_interpreter(
        &self,
        file: &Path,
        interpreter: &Path,
        wake: Wake,
    ) -> Result<Box<dyn ExtensionProcess>, LaunchError> {
        let missing = |what: &str| LaunchError::Spawn {
            program: PathBuf::from(what),
            source: std::io::Error::from(std::io::ErrorKind::NotFound),
        };
        let logs = stokesforge_import::config_dir::log_dir().ok_or_else(|| missing("logs"))?;
        let root = stokesforge_import::config_dir::python_dir().ok_or_else(|| missing("python"))?;
        UvStarter::discover(root, logs).start_with_interpreter(file, interpreter, wake)
    }

    fn log_path(&self, file: &Path) -> Option<PathBuf> {
        let logs = stokesforge_import::config_dir::log_dir()?;
        Some(stokesforge_extensions::launch::log_path(&logs, file))
    }
}

/// A hash of the bits and the length of `values`: the identity of the content
/// of a column for T6b. Two columns with the same numbers (NaN bits included)
/// have the same fingerprint.
pub fn fingerprint(values: &[f64]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |word: u64| {
        for byte in word.to_le_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    };
    mix(values.len() as u64);
    for value in values {
        mix(value.to_bits());
    }
    hash
}

/// The widget values the notes of a column give (U9): a missing key takes its
/// default, an unknown key is ignored, a value out of its bounds (or of the
/// wrong kind, or not an option) takes the default too.
pub fn settings_from_entry(
    description: &UiDescription,
    entry: &ExtensionNoteEntry,
) -> Map<String, Value> {
    let mut settings = description.default_settings();
    for widget in &description.widgets {
        match (widget.control(), widget.id().and_then(|id| entry.get(id))) {
            (Control::Range { id, min, max, .. }, Some(NoteValue::Number(n)))
                if n.is_finite() && *n >= min && *n <= max =>
            {
                settings.insert(id.to_string(), Value::from(*n));
            }
            (Control::Number { id, min, max, .. }, Some(NoteValue::Number(n)))
                if n.is_finite() && min.is_none_or(|m| *n >= m) && max.is_none_or(|m| *n <= m) =>
            {
                settings.insert(id.to_string(), Value::from(*n));
            }
            (Control::Choice { id, options, .. }, Some(NoteValue::Text(text)))
                if options.contains(text) =>
            {
                settings.insert(id.to_string(), Value::from(text.clone()));
            }
            _ => {}
        }
    }
    settings
}

/// Clamps a value to what the widget `id` accepts; `None` if the widget does
/// not take this kind of value.
fn accepted(description: &UiDescription, id: &str, value: &ExtensionValue) -> Option<Value> {
    let widget = description.widgets.iter().find(|w| w.id() == Some(id))?;
    match (widget.control(), value) {
        (Control::Range { min, max, .. }, ExtensionValue::Number(n)) if n.is_finite() => {
            Some(Value::from(n.clamp(min, max)))
        }
        (Control::Number { min, max, .. }, ExtensionValue::Number(n)) if n.is_finite() => {
            let low = min.unwrap_or(f64::NEG_INFINITY);
            let high = max.unwrap_or(f64::INFINITY);
            Some(Value::from(n.clamp(low, high)))
        }
        (Control::Choice { options, .. }, ExtensionValue::Text(text)) if options.contains(text) => {
            Some(Value::from(text.clone()))
        }
        _ => None,
    }
}

/// How an output of a result relates to the curve it replaces, once the write
/// is decided: the source column and the result column (created by the write
/// or already there).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultRef {
    /// The result column already exists.
    Existing(NodeId),
    /// The result column is the `n`-th created by the write.
    Created(usize),
}

/// One curve replaced by one result column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replacement {
    /// The column the extension read (the curve's Y).
    pub source: NodeId,
    /// The column that stands for it.
    pub result: ResultRef,
    /// Result columns this extension wrote earlier for the same source and
    /// output (found by their notes, so a project that was saved and opened
    /// again still knows them). Where the source's curve is already hidden and
    /// one of these is shown, the new result takes its place (#618).
    pub earlier: Vec<NodeId>,
    /// The one result of a panel that keeps none per curve
    /// (`keep_results=False`), if it was written before.
    pub previous: Option<SingleResult>,
}

/// The single result of a panel, as the write before this one left it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SingleResult {
    /// The extension, whose notes say which curve the column stands for.
    pub extension: String,
    /// Its column.
    pub column: NodeId,
    /// The curve it was computed from.
    pub source: NodeId,
}

/// The commands of the follow-up of a write (#617), built from the tree as the
/// write left it:
///
/// - for a result column the write **creates**: in every layer that plots the
///   source, each visible series of the source is hidden and a copy of it (same
///   style, x and group) that plots the result is put right after it; in a
///   layer where no series of the source is visible, a visible series of an
///   `earlier` result is hidden and copied the same way (#618, a project
///   opened again after a save);
/// - with `rescale`: the axes of the layers that plot a result are put back on
///   Auto and frozen again (`frame_sizes::freeze_ranges`, with the user's
///   margins). Without it the ranges are never touched.
///
/// A single result that moves to another curve ([`Replacement::previous`])
/// gives up its place first: where it stands for another curve, that curve is
/// shown again and the result's series removed, and the new source is then
/// replaced as for a column the write creates, whichever column takes it.
///
/// A "row" series is never hidden nor copied: it draws a row, whatever column
/// anchors it ([`column_of`]).
///
/// `copy_hidden` lets a hidden series of the source serve as the template when
/// no visible one exists (New Column after the source was already hidden). One
/// `EditPlotSpec` per graph that changes.
pub fn follow_up_commands(
    tree: &Tree,
    replacements: &[Replacement],
    created: &[NodeId],
    rescale: Option<stokesforge_render::AutoMargins>,
    copy_hidden: bool,
) -> Vec<Command> {
    let resolve = |result: ResultRef| match result {
        ResultRef::Existing(id) => Some(id),
        ResultRef::Created(n) => created.get(n).copied(),
    };
    let mut commands = Vec::new();
    for graph in tree.walk_all() {
        let Some(NodeKind::Graph { spec, .. }) = tree.node(graph).map(|n| n.kind()) else {
            continue;
        };
        let mut edited = spec.clone();
        let mut changed = false;
        let mut layers_with_result = BTreeSet::new();
        for (layer, panel) in edited.panels.iter_mut().enumerate() {
            // Which replacements put a curve of the result in this layer: the
            // new columns, and a single result that moves here.
            let inserts: Vec<bool> = replacements
                .iter()
                .map(|r| {
                    let restored = r.previous.as_ref().is_some_and(|previous| {
                        let gave_up = give_up_place(tree, panel, previous, r.source);
                        changed |= gave_up;
                        gave_up
                    });
                    let moved = r
                        .previous
                        .as_ref()
                        .is_some_and(|previous| previous.source != r.source);
                    matches!(r.result, ResultRef::Created(_))
                        || ((restored || moved)
                            && resolve(r.result).is_some_and(|result| {
                                !panel
                                    .series
                                    .iter()
                                    .any(|series| column_of(series) == Some(result))
                            }))
                })
                .collect();
            // Decided before the loop edits the series: does this layer still
            // show the source itself?
            let source_shown: Vec<bool> = replacements
                .iter()
                .map(|r| {
                    panel
                        .series
                        .iter()
                        .any(|series| series.visible && column_of(series) == Some(r.source))
                })
                .collect();
            let mut at = 0;
            while at < panel.series.len() {
                for (n, replacement) in replacements.iter().enumerate() {
                    if !inserts[n] {
                        continue;
                    }
                    let Some(result) = resolve(replacement.result) else {
                        continue;
                    };
                    let series = &panel.series[at];
                    let Some(column) = column_of(series) else {
                        continue;
                    };
                    let from_source = column == replacement.source;
                    let from_earlier = !source_shown[n] && replacement.earlier.contains(&column);
                    if !(from_source || from_earlier) || !(series.visible || copy_hidden) {
                        continue;
                    }
                    let mut copy = series.clone();
                    copy.y = result;
                    copy.visible = true;
                    panel.series[at].visible = false;
                    panel.series.insert(at + 1, copy);
                    at += 1;
                    changed = true;
                    break;
                }
                at += 1;
            }
            let plots_result = panel.series.iter().any(|series| {
                replacements
                    .iter()
                    .filter_map(|r| resolve(r.result))
                    .any(|result| series.visible && column_of(series) == Some(result))
            });
            if plots_result {
                layers_with_result.insert(layer);
            }
        }
        if let Some(margins) = rescale {
            if !layers_with_result.is_empty() {
                for layer in &layers_with_result {
                    if let Some(panel) = edited.panels.get_mut(*layer) {
                        for axis in [
                            &mut panel.bottom,
                            &mut panel.left,
                            &mut panel.right,
                            &mut panel.top,
                        ] {
                            axis.auto_range = true;
                        }
                    }
                }
                crate::frame_sizes::freeze_ranges(tree, &mut edited, margins);
                changed |= edited != *spec;
            }
        }
        if changed {
            commands.push(Command::EditPlotSpec {
                graph,
                spec: edited,
                kind: PlotEditKind::Visibility,
            });
        }
    }
    commands
}

/// Takes the single result's series out of `panel` where it stands for a curve
/// other than `source`, and shows that curve again.
fn give_up_place(
    tree: &Tree,
    panel: &mut PanelSpec,
    previous: &SingleResult,
    source: NodeId,
) -> bool {
    let found = (0..panel.series.len()).find_map(|at| {
        if column_of(&panel.series[at]) != Some(previous.column) {
            return None;
        }
        let (source_at, stood) = stood_for(tree, &previous.extension, panel, at)?;
        (stood != source).then_some((source_at, at))
    });
    let Some((source_at, at)) = found else {
        return false;
    };
    panel.series[source_at].visible = true;
    panel.remove_series(at)
}

// ---------------------------------------------------------------------------
// Instances
// ---------------------------------------------------------------------------

/// A Data column as a run reads it: identity, version, values.
type DataColumn = (NodeId, u64, Arc<Vec<f64>>);

/// Which result column: the curve it belongs to (`None` when the panel keeps
/// one result for all curves, #767) and the output name.
type ResultKey = (Option<NodeId>, String);

/// What the process has told about its panel.
#[derive(Debug, Clone)]
enum Panel {
    /// No hello yet.
    Pending,
    /// A process with no panel of its own: a Data row and nothing else.
    Plain,
    /// The panel it declared.
    Declared(UiDescription),
    /// The description it declared is refused; the process is kept.
    Broken(DescribeError),
}

/// A gesture in progress: from the first drag to the release.
#[derive(Debug, Clone)]
struct Gesture {
    stamp: u64,
    epoch: u64,
    reads: Vec<(NodeId, u64)>,
}

/// What a posted preview needs when its answer comes back.
#[derive(Debug, Clone)]
struct PreviewCtx {
    stamp: u64,
    epoch: u64,
    /// Versions, at posting, of the data columns and of the result columns.
    versions: HashMap<NodeId, u64>,
    /// The marks of the latency measurement (`STOKESFORGE_EXTENSION_STATS`).
    timing: Option<stats::Timing>,
}

/// What a posted commit needs when its answer comes back.
#[derive(Debug, Clone)]
struct CommitCtx {
    stamp: u64,
    epoch: u64,
    reads: Vec<(NodeId, u64)>,
    data: Vec<NodeId>,
    values: Map<String, Value>,
    /// The commit comes from a button that rescales (the tool or the widget).
    button_rescale_allowed: bool,
    widget_rescale: bool,
}

/// A commit whose result arrived.
#[derive(Debug, Clone)]
struct Prepared {
    ctx: CommitCtx,
    outputs: Vec<OutputData>,
    notes: Option<Map<String, Value>>,
    rescale: bool,
}

/// What the instance's write pipeline is doing.
#[derive(Debug, Clone)]
enum Pipeline {
    /// Nothing in flight.
    Idle,
    /// A result waits for the answer to the question (T6b).
    Parked,
    /// A write was submitted; its report is awaited.
    Writing(Submitted),
    /// Applied; the snapshot has not caught up yet.
    Catching { revision: u64, stamp: u64 },
}

/// What a submitted write was, to learn from its report.
#[derive(Debug, Clone)]
struct Submitted {
    stamp: u64,
    data_reads: Vec<(NodeId, u64)>,
    /// Which result, fingerprint of what was written, from which curve, and
    /// where.
    outputs: Vec<(ResultKey, u64, NodeId, OutputTarget)>,
    /// The notes written (the extension's entry), to know when the sync is
    /// pointless; `None` when the write carried no notes.
    entry: Option<ExtensionNoteEntry>,
    values: Map<String, Value>,
}

/// What question is waiting.
#[derive(Debug, Clone)]
struct Question {
    id: ExtensionId,
    column_name: String,
}

struct Instance {
    id: ExtensionId,
    file: PathBuf,
    name: String,
    process: Box<dyn ExtensionProcess>,
    client: WriteClient,
    panel: Panel,
    /// The widget values (`{widget id: value}`).
    values: Map<String, Value>,
    /// The values of the last write (or the defaults): what Cancel and Stop
    /// give back.
    written: Map<String, Value>,
    place: Place,
    /// One entry per input.
    data: Vec<Option<NodeId>>,
    /// The columns the extension was opened on, kept until its panel is known:
    /// before the hello there is one Data row, so the others would be lost (#618).
    opened_on: Vec<NodeId>,
    /// The rows it was opened on, kept until the panel says whether it asks for
    /// them to be transposed (#767).
    opened_on_rows: Vec<(NodeId, usize)>,
    /// Versions of the Data columns at the last read (U10).
    seen: Vec<(NodeId, u64)>,
    stale: bool,
    /// The result columns it wrote, with the curve each was computed from.
    result: BTreeMap<ResultKey, (NodeId, NodeId)>,
    /// Every content this instance wrote to its result columns (T6b).
    fingerprints: HashSet<u64>,
    epoch: u64,
    gesture: Option<Gesture>,
    previews: BTreeMap<u64, PreviewCtx>,
    commits: BTreeMap<u64, CommitCtx>,
    /// The finished commits that wait for the pipeline, at most one per set
    /// of curves read, in the order they will be written.
    queued: VecDeque<Prepared>,
    parked: Option<Prepared>,
    pipeline: Pipeline,
    live_stamps: BTreeSet<u64>,
    last_notes: Option<ExtensionNoteEntry>,
    error: Option<String>,
    /// Why the rows picked were not taken: it stays until the next pick or
    /// gesture, whatever a write or a preview on its way says.
    refusal: Option<String>,
    ended_handled: bool,
}

impl Instance {
    fn description(&self) -> Option<&UiDescription> {
        match &self.panel {
            Panel::Declared(description) => Some(description),
            _ => None,
        }
    }

    fn inputs(&self) -> Vec<InputDecl> {
        match &self.panel {
            Panel::Declared(description) if !description.inputs.is_empty() => {
                description.inputs.clone()
            }
            _ => vec![InputDecl {
                id: "data".to_string(),
                label: tr!("extension-data-label"),
            }],
        }
    }

    fn defaults(&self) -> Map<String, Value> {
        self.description()
            .map(UiDescription::default_settings)
            .unwrap_or_default()
    }

    fn title(&self) -> String {
        match &self.panel {
            Panel::Declared(description) if !description.title.trim().is_empty() => {
                description.title.clone()
            }
            _ => self.name.clone(),
        }
    }

    fn keeps_results(&self) -> bool {
        self.description().is_none_or(|d| d.keep_results)
    }

    /// Is `column` a result column this instance wrote?
    fn is_own(&self, column: NodeId) -> bool {
        self.result.values().any(|(result, _)| *result == column)
    }

    /// The result of `output` computed from the column `source`.
    fn result_key(&self, source: NodeId, output: &str) -> ResultKey {
        (self.keeps_results().then_some(source), output.to_string())
    }

    fn running(&self) -> bool {
        !self.process.status().is_over()
    }

    fn tool(&self) -> Option<String> {
        self.process.tools().into_iter().next()
    }

    fn usable_panel(&self) -> bool {
        matches!(self.panel, Panel::Plain | Panel::Declared(_))
    }

    /// The Data columns with their versions and values, if every input has a
    /// numeric column.
    fn data_columns(&self, tree: &Tree) -> Option<Vec<DataColumn>> {
        if self.data.is_empty() {
            return None;
        }
        self.data
            .iter()
            .map(|slot| {
                let id = (*slot)?;
                let column = tree.node(id)?.as_column()?;
                Some((id, column.version(), column.numeric_view()?))
            })
            .collect()
    }

    fn can_run(&self, tree: &Tree) -> Result<(), String> {
        if let Panel::Broken(error) = &self.panel {
            return Err(sentences::describe_message(error));
        }
        if !self.running() {
            return Err(tr!("extension-reason-not-running"));
        }
        if matches!(self.panel, Panel::Pending) {
            return Err(tr!("extension-reason-starting"));
        }
        if self.tool().is_none() {
            return Err(tr!("error-extension-no-tool"));
        }
        if self.data_columns(tree).is_none() {
            return Err(tr!("extension-reason-no-data"));
        }
        Ok(())
    }

    fn json_values(&self) -> Value {
        Value::Object(self.values.clone())
    }

    fn drop_stamps(&mut self, previews: &mut PreviewSet) {
        for stamp in std::mem::take(&mut self.live_stamps) {
            previews.remove_stamp(stamp);
        }
    }

    /// Are these columns the Data shown? What comes back for another curve says
    /// nothing of its sliders nor its status.
    fn shows(&self, columns: impl IntoIterator<Item = NodeId>) -> bool {
        self.data.iter().flatten().copied().eq(columns)
    }

    /// The settings of the newest commit of the Data shown that is not written
    /// yet: posted, queued, waiting for the question, or being written.
    fn pending_values(&self) -> Option<&Map<String, Value>> {
        let of_shown = |ctx: &&CommitCtx| self.shows(ctx.data.iter().copied());
        self.commits
            .values()
            .rev()
            .find(of_shown)
            .or_else(|| self.queued.iter().rev().map(|p| &p.ctx).find(of_shown))
            .or_else(|| self.parked.iter().map(|p| &p.ctx).find(of_shown))
            .map(|ctx| &ctx.values)
            .or_else(|| match &self.pipeline {
                Pipeline::Writing(submitted)
                    if self.shows(submitted.data_reads.iter().map(|(column, _)| *column)) =>
                {
                    Some(&submitted.values)
                }
                _ => None,
            })
    }

    fn data_versions(&self, tree: &Tree) -> Vec<(NodeId, u64)> {
        self.data
            .iter()
            .filter_map(|slot| {
                let id = (*slot)?;
                Some((id, tree.node(id)?.as_column()?.version()))
            })
            .collect()
    }

    /// The results of this extension plotted on `graph`, as (result, curve it
    /// stands for, is it visible). Read from the notes and from the graph, so a
    /// reopened panel knows them too (#767).
    fn replaced_on(&self, tree: &Tree, graph: NodeId) -> Vec<(NodeId, NodeId, bool)> {
        let Some(NodeKind::Graph { spec, .. }) = tree.node(graph).map(|n| n.kind()) else {
            return Vec::new();
        };
        let mut replaced = Vec::new();
        for panel in spec.panels.iter() {
            for (at, series) in panel.series.iter().enumerate() {
                let Some((_, source)) = stood_for(tree, &self.name, panel, at) else {
                    continue;
                };
                if let Some(result) = column_of(series) {
                    replaced.push((result, source, series.visible));
                }
            }
        }
        replaced
    }

    /// The notes entry of this extension on the first Data column that has one.
    fn notes_on_data(&self, tree: &Tree) -> Option<ExtensionNoteEntry> {
        self.data
            .iter()
            .flatten()
            .find_map(|column| notes_about(tree, &self.name, *column).cloned())
            .map(|mut entry| {
                entry.remove(ONLY_READ);
                entry
            })
    }
}

/// What the state needs to read to run an extension, taken from the snapshot
/// and the preferences.
pub(crate) struct Ctx<'a> {
    pub tree: &'a Tree,
    pub epoch: u64,
    pub revision: u64,
    pub margins: stokesforge_render::AutoMargins,
}

/// What the instances ask the state to say or do once they are done.
#[derive(Debug, Default)]
pub(crate) struct Effects {
    pub fail: Vec<String>,
    pub warn: Vec<String>,
    pub notice: Vec<String>,
    /// The snapshot should be read again (a write was applied).
    pub refresh: bool,
    /// Rows to transpose, which the state does with a command (#767).
    pub transpose: Vec<Transposition>,
}

impl Effects {
    pub(crate) fn merge(&mut self, other: Effects) {
        self.fail.extend(other.fail);
        self.warn.extend(other.warn);
        self.notice.extend(other.notice);
        self.refresh |= other.refresh;
        self.transpose.extend(other.transpose);
    }
}

struct PreviewCache {
    key: Option<(u64, u64, u64)>,
    tree: Option<Arc<Tree>>,
    generation: u64,
}

/// The open extensions and what they draw.
pub(crate) struct ExtensionsState {
    instances: Vec<Instance>,
    next_id: u64,
    next_stamp: u64,
    previews: PreviewSet,
    preview_version: u64,
    pub(crate) starter: Arc<dyn ProcessStarter>,
    pub(crate) folder: Option<PathBuf>,
    pub(crate) pending_trust: Option<(PathBuf, Option<NodeId>)>,
    /// The questions waiting, first come first asked: the dialog shows the
    /// first one only, and each instance has at most one.
    questions: VecDeque<Question>,
    to_front: Option<ExtensionId>,
    changes: u64,
    cache: Mutex<PreviewCache>,
}

impl ExtensionsState {
    pub(crate) fn new() -> Self {
        ExtensionsState {
            instances: Vec::new(),
            next_id: 1,
            next_stamp: 1,
            previews: PreviewSet::new(),
            preview_version: 0,
            starter: Arc::new(DefaultStarter),
            folder: stokesforge_import::config_dir::extensions_dir(),
            pending_trust: None,
            questions: VecDeque::new(),
            to_front: None,
            changes: 0,
            cache: Mutex::new(PreviewCache {
                key: None,
                tree: None,
                generation: 0,
            }),
        }
    }

    fn touch(&mut self) {
        self.changes += 1;
    }

    /// A number that changes whenever what the windows show of the extensions
    /// may have changed.
    pub(crate) fn stamp(&self) -> u64 {
        self.changes
    }

    /// Does something run or wait (the server thread looks again soon)?
    pub(crate) fn working(&self) -> bool {
        self.instances.iter().any(|inst| {
            matches!(
                inst.process.status(),
                Status::Busy { .. } | Status::Preparing | Status::Starting
            ) || !matches!(inst.pipeline, Pipeline::Idle | Pipeline::Parked)
                || !inst.queued.is_empty()
                || !inst.commits.is_empty()
        })
    }

    pub(crate) fn ids(&self) -> Vec<ExtensionId> {
        self.instances.iter().map(|inst| inst.id).collect()
    }

    fn index(&self, id: ExtensionId) -> Option<usize> {
        self.instances.iter().position(|inst| inst.id == id)
    }

    pub(crate) fn take_to_front(&mut self) -> Option<ExtensionId> {
        self.to_front.take()
    }

    pub(crate) fn find_file(&self, file: &Path) -> Option<ExtensionId> {
        let key = confirmation_key(file);
        self.instances
            .iter()
            .find(|inst| confirmation_key(&inst.file) == key)
            .map(|inst| inst.id)
    }

    pub(crate) fn bring_to_front(&mut self, id: ExtensionId) {
        self.to_front = Some(id);
        self.touch();
    }

    fn bump_previews(&mut self) {
        self.preview_version += 1;
        self.touch();
    }

    fn stamp_for_gesture(&mut self) -> u64 {
        let stamp = self.next_stamp;
        self.next_stamp += 1;
        stamp
    }

    // -- opening and closing ------------------------------------------------

    /// Starts the process of `file` and registers the instance.
    pub(crate) fn open(
        &mut self,
        file: &Path,
        interpreter: Option<&Path>,
        ctx: &Ctx<'_>,
        handle: &SessionHandle,
        wake: Wake,
        columns: &[NodeId],
    ) -> Result<ExtensionId, String> {
        let process = self
            .start_process(file, interpreter, Arc::clone(&wake))
            .map_err(|error| sentences::launch_message(&error))?;
        let name = file
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("extension")
            .to_string();
        // No busy timeout while the extension is open: a release made while a
        // dialog holds the session waits for it (T5).
        let client = WriteClient::with_timing(
            Arc::new(handle.with_new_identity()),
            wake,
            Duration::from_millis(50),
            Duration::MAX,
        );
        let id = ExtensionId(self.next_id);
        self.next_id += 1;
        let mut instance = Instance {
            id,
            file: file.to_path_buf(),
            name,
            process,
            client,
            panel: Panel::Pending,
            values: Map::new(),
            written: Map::new(),
            place: Place::Free,
            data: Vec::new(),
            opened_on: columns.to_vec(),
            opened_on_rows: Vec::new(),
            seen: Vec::new(),
            stale: false,
            result: BTreeMap::new(),
            fingerprints: HashSet::new(),
            epoch: ctx.epoch,
            gesture: None,
            previews: BTreeMap::new(),
            commits: BTreeMap::new(),
            queued: VecDeque::new(),
            parked: None,
            pipeline: Pipeline::Idle,
            live_stamps: BTreeSet::new(),
            last_notes: None,
            error: None,
            refusal: None,
            ended_handled: false,
        };
        instance.data = vec![None; instance.inputs().len()];
        self.instances.push(instance);
        self.touch();
        if !columns.is_empty() {
            self.set_data(id, columns, ctx);
        }
        Ok(id)
    }

    pub(crate) fn close(&mut self, id: ExtensionId) -> Effects {
        let mut effects = Effects::default();
        let Some(at) = self.index(id) else {
            return effects;
        };
        let mut instance = self.instances.remove(at);
        let mid_commit = !instance.commits.is_empty()
            || !instance.queued.is_empty()
            || instance.parked.is_some()
            || matches!(instance.pipeline, Pipeline::Writing(_));
        if mid_commit {
            effects.warn.push(tr!(
                "status-extension-closed-mid-commit",
                name = instance.title()
            ));
        }
        instance.drop_stamps(&mut self.previews);
        instance.process.stop();
        self.questions.retain(|q| q.id != id);
        self.bump_previews();
        effects
    }

    // -- data and place -----------------------------------------------------

    /// Puts `columns` in the Data rows, in order (the first column in the first
    /// row…). A row with no column keeps what it had.
    pub(crate) fn set_data(&mut self, id: ExtensionId, columns: &[NodeId], ctx: &Ctx<'_>) {
        let Some(at) = self.index(id) else { return };
        let mut previews = std::mem::take(&mut self.previews);
        let instance = &mut self.instances[at];
        for (row, column) in columns.iter().enumerate().take(instance.data.len()) {
            instance.data[row] = Some(*column);
        }
        // A newer choice than the rows still waiting for the hello.
        instance.opened_on_rows.clear();
        Self::after_data_change(instance, ctx, &mut previews);
        self.previews = previews;
        self.bump_previews();
    }

    /// Rows the user selected for the Data rows (#767): see
    /// [`Self::take_rows`]. Before the hello they wait for the panel.
    pub(crate) fn set_rows(&mut self, id: ExtensionId, rows: Vec<(NodeId, usize)>) -> Effects {
        let mut effects = Effects::default();
        let Some(at) = self.index(id) else {
            return effects;
        };
        let instance = &mut self.instances[at];
        if matches!(instance.panel, Panel::Pending) {
            instance.opened_on_rows = rows;
        } else {
            Self::take_rows(instance, &rows, None, &mut effects);
            self.touch();
        }
        effects
    }

    /// Switches the first Data row to the curve `curve` of the attached graph.
    /// A row curve is not a Data: see [`Self::take_rows`].
    pub(crate) fn choose_curve(
        &mut self,
        id: ExtensionId,
        curve: CurveRef,
        ctx: &Ctx<'_>,
    ) -> Effects {
        let mut effects = Effects::default();
        let Some(at) = self.index(id) else {
            return effects;
        };
        if !Self::curves(&self.instances[at], ctx.tree)
            .iter()
            .any(|(c, _)| *c == curve)
        {
            return effects;
        }
        self.instances[at].refusal = None;
        match curve {
            CurveRef::Column(column) => self.choose_column(at, column, ctx),
            CurveRef::Row { sheet, row } => {
                let graph = Self::attached_graph(&self.instances[at]);
                Self::take_rows(
                    &mut self.instances[at],
                    &[(sheet, row)],
                    graph,
                    &mut effects,
                );
                self.touch();
            }
        }
        effects
    }

    /// Rows never go into the Data (#767): a panel that says `transpose_rows`
    /// asks for them to be transposed, one column per Data row; another one is
    /// sent nothing and says what to do.
    fn take_rows(
        instance: &mut Instance,
        rows: &[(NodeId, usize)],
        graph: Option<NodeId>,
        effects: &mut Effects,
    ) {
        let Some((_, first)) = rows.first() else {
            return;
        };
        if instance.description().is_some_and(|d| d.transpose_rows) {
            effects.transpose.push(Transposition {
                id: instance.id,
                rows: rows.iter().take(instance.data.len()).copied().collect(),
                graph,
            });
        } else {
            let text = tr!("extension-row-not-taken", number = (first + 1));
            instance.refusal = Some(text.clone());
            effects.fail.push(text);
        }
    }

    /// Why the rows asked for could not be transposed.
    pub(crate) fn refuse(&mut self, id: ExtensionId, reason: String) {
        if let Some(at) = self.index(id) {
            self.instances[at].refusal = Some(reason);
            self.touch();
        }
    }

    fn choose_column(&mut self, at: usize, column: NodeId, ctx: &Ctx<'_>) {
        let mut previews = std::mem::take(&mut self.previews);
        let instance = &mut self.instances[at];
        if let Some(first) = instance.data.first_mut() {
            *first = Some(column);
        }
        Self::after_data_change(instance, ctx, &mut previews);
        self.previews = previews;
        self.bump_previews();
    }

    fn after_data_change(instance: &mut Instance, ctx: &Ctx<'_>, previews: &mut PreviewSet) {
        instance.drop_stamps(previews);
        instance.gesture = None;
        instance.previews.clear();
        instance.error = None;
        instance.refusal = None;
        instance.stale = false;
        instance.seen = instance.data_versions(ctx.tree);
        // The settings come back from the notes of the new Data (U9), now: a
        // widget moved before the instance is idle again starts from them.
        instance.last_notes = None;
        Self::sync_notes(instance, ctx);
        // The notes of this curve are older than a commit still on its way.
        if let Some(values) = instance.pending_values().cloned() {
            instance.values = values;
        }
    }

    pub(crate) fn attach(&mut self, id: ExtensionId, graph: NodeId, ctx: &Ctx<'_>) {
        let Some(at) = self.index(id) else { return };
        if !matches!(
            ctx.tree.node(graph).map(|n| n.kind()),
            Some(NodeKind::Graph { .. })
        ) {
            return;
        }
        let current = self.instances[at].data.first().copied().flatten();
        self.instances[at].place = Place::Attached { graph };
        // The first row is the chosen curve; the other rows stay as they are.
        // Attaching keeps the current curve when the graph plots it, else takes
        // the first one the graph shows. A result of this extension is never
        // taken: the curve it stands for is, even hidden. Nothing is written.
        let instance = &self.instances[at];
        let shown = Self::plotted_columns(ctx.tree, graph);
        let replaced = instance.replaced_on(ctx.tree, graph);
        let source_of = |column: NodeId| {
            replaced
                .iter()
                .find(|(result, ..)| *result == column)
                .map_or(column, |(_, source, _)| *source)
        };
        let chosen = current
            .map(source_of)
            .filter(|c| shown.iter().any(|(column, _)| column == c))
            .or_else(|| {
                shown
                    .iter()
                    .filter(|(_, visible)| *visible)
                    .map(|(column, _)| source_of(*column))
                    .find(|column| !instance.is_own(*column))
            });
        if let Some(chosen) = chosen.filter(|c| Some(*c) != current) {
            self.choose_column(at, chosen, ctx);
        }
        self.touch();
    }

    pub(crate) fn detach(&mut self, id: ExtensionId) {
        if let Some(at) = self.index(id) {
            self.instances[at].place = Place::Free;
            self.touch();
        }
    }

    fn attached_graph(instance: &Instance) -> Option<NodeId> {
        match instance.place {
            Place::Attached { graph } => Some(graph),
            Place::Free => None,
        }
    }

    /// The column of each series of `graph` that draws one, in order, with the
    /// series' visibility.
    fn plotted_columns(tree: &Tree, graph: NodeId) -> Vec<(NodeId, bool)> {
        let Some(NodeKind::Graph { spec, .. }) = tree.node(graph).map(|n| n.kind()) else {
            return Vec::new();
        };
        spec.panels
            .iter()
            .flat_map(|panel| panel.series.iter())
            .filter_map(|series| Some((column_of(series)?, series.visible)))
            .collect()
    }

    /// The curves the attached graph offers: first the rows it shows, then the
    /// Y columns of its other series, but not the results of this extension,
    /// and, even when its series is hidden, the current Data, a curve a shown
    /// result stands for and, unless the panel keeps a single result, a curve
    /// this extension already worked on.
    fn curves(instance: &Instance, tree: &Tree) -> Vec<(CurveRef, String)> {
        let Some(graph) = Self::attached_graph(instance) else {
            return Vec::new();
        };
        let current = instance.data.first().copied().flatten();
        let Some(NodeKind::Graph { spec, .. }) = tree.node(graph).map(|n| n.kind()) else {
            return Vec::new();
        };
        let replaced = instance.replaced_on(tree, graph);
        let mut curves: Vec<(CurveRef, String)> = Vec::new();
        for (layer, series) in spec
            .panels
            .iter()
            .enumerate()
            .flat_map(|(index, panel)| panel.series.iter().map(move |series| (index, series)))
        {
            let curve = match column_of(series) {
                Some(column) => {
                    let offered = !instance.is_own(column)
                        && !replaced.iter().any(|(result, ..)| *result == column)
                        && (series.visible
                            || Some(column) == current
                            || replaced
                                .iter()
                                .any(|(_, source, visible)| *visible && *source == column)
                            || (instance.keeps_results()
                                && notes_about(tree, &instance.name, column).is_some()));
                    offered.then_some(CurveRef::Column(column))
                }
                None => series
                    .row
                    .filter(|_| series.visible)
                    .zip(tree.parent(series.y).ok().flatten())
                    .map(|(row, sheet)| CurveRef::Row { sheet, row }),
            };
            let Some(curve) = curve else { continue };
            if curves.iter().any(|(c, _)| *c == curve) {
                continue;
            }
            let label = crate::state::series_list_label(tree, series, spec.legend_text_of(layer));
            curves.push((curve, label));
        }
        curves.sort_by_key(|(curve, _)| matches!(curve, CurveRef::Column(_)));
        curves
    }

    // -- gestures -----------------------------------------------------------

    fn ensure_gesture(&mut self, at: usize, ctx: &Ctx<'_>) -> u64 {
        if let Some(gesture) = &self.instances[at].gesture {
            return gesture.stamp;
        }
        let stamp = self.stamp_for_gesture();
        let instance = &mut self.instances[at];
        instance.gesture = Some(Gesture {
            stamp,
            epoch: ctx.epoch,
            reads: instance.data_versions(ctx.tree),
        });
        instance.live_stamps.insert(stamp);
        stamp
    }

    /// A widget is being dragged: sets the value and posts a preview.
    pub(crate) fn drag(
        &mut self,
        id: ExtensionId,
        widget: &str,
        value: &ExtensionValue,
        ctx: &Ctx<'_>,
    ) {
        let event = stats::now();
        let Some(at) = self.index(id) else { return };
        if !self.set_value(at, widget, value) {
            return;
        }
        self.instances[at].refusal = None;
        self.ensure_gesture(at, ctx);
        self.post_preview(at, ctx, event);
        self.touch();
    }

    fn set_value(&mut self, at: usize, widget: &str, value: &ExtensionValue) -> bool {
        let instance = &mut self.instances[at];
        let Some(description) = instance.description() else {
            return false;
        };
        let Some(json) = accepted(description, widget, value) else {
            return false;
        };
        instance.values.insert(widget.to_string(), json);
        true
    }

    /// Esc during a drag: the values go back, nothing is written, the previews
    /// of the gesture go away.
    pub(crate) fn cancel_drag(&mut self, id: ExtensionId) {
        let Some(at) = self.index(id) else { return };
        let mut previews = std::mem::take(&mut self.previews);
        let instance = &mut self.instances[at];
        instance.values = instance.written.clone();
        if let Some(gesture) = instance.gesture.take() {
            instance.live_stamps.remove(&gesture.stamp);
            previews.remove_stamp(gesture.stamp);
        }
        self.previews = previews;
        self.bump_previews();
    }

    fn preview_versions(&self, at: usize, ctx: &Ctx<'_>) -> HashMap<NodeId, u64> {
        let instance = &self.instances[at];
        let mut versions: HashMap<NodeId, u64> =
            instance.data_versions(ctx.tree).into_iter().collect();
        for (column, _) in instance.result.values() {
            if let Some(node) = ctx.tree.node(*column).and_then(|n| n.as_column()) {
                versions.insert(*column, node.version());
            }
        }
        versions
    }

    fn job(&self, at: usize, ctx: &Ctx<'_>, purpose: Purpose, settings: Value) -> Option<Job> {
        let instance = &self.instances[at];
        let tool = instance.tool()?;
        let columns = instance
            .data_columns(ctx.tree)?
            .into_iter()
            .enumerate()
            .map(|(slot, (source, version, values))| ColumnData {
                slot: u32::try_from(slot).unwrap_or(u32::MAX),
                source,
                epoch: ctx.epoch,
                version,
                values,
            })
            .collect();
        Some(Job {
            tool,
            settings,
            columns,
            purpose,
        })
    }

    fn post_preview(&mut self, at: usize, ctx: &Ctx<'_>, event: Option<std::time::Instant>) {
        if self.instances[at].can_run(ctx.tree).is_err() {
            return;
        }
        let Some(stamp) = self.instances[at].gesture.as_ref().map(|g| g.stamp) else {
            return;
        };
        let Some(job) = self.job(at, ctx, Purpose::Preview, self.instances[at].json_values())
        else {
            return;
        };
        let versions = self.preview_versions(at, ctx);
        let instance = &mut self.instances[at];
        if let Ok(request) = instance.process.post(job) {
            instance.previews.insert(
                request,
                PreviewCtx {
                    stamp,
                    epoch: ctx.epoch,
                    versions,
                    timing: stats::posted(event),
                },
            );
        }
    }

    /// A commit: the release of a drag, a typed value, a list pick, a button or
    /// Update. `widget` is the id of the button pressed, if any.
    pub(crate) fn commit(
        &mut self,
        id: ExtensionId,
        value: Option<(&str, &ExtensionValue)>,
        button: Option<&str>,
        ctx: &Ctx<'_>,
    ) {
        let Some(at) = self.index(id) else { return };
        if let Some((widget, value)) = value {
            if !self.set_value(at, widget, value) {
                return;
            }
        }
        if self.instances[at].can_run(ctx.tree).is_err() {
            // Nothing will be written: a gesture left open would hold back
            // Ctrl+Z on the sliders and "Data changed".
            if self.instances[at].gesture.is_some() {
                self.cancel_drag(id);
            }
            return;
        }
        let (widget_rescale, is_button) = match button {
            Some(button) => {
                let rescale = self.instances[at].description().and_then(|d| {
                    d.widgets.iter().find_map(|w| match w.control() {
                        Control::Press { id, rescale, .. } if id == button => Some(rescale),
                        _ => None,
                    })
                });
                match rescale {
                    Some(rescale) => (rescale, true),
                    None => return,
                }
            }
            None => (false, false),
        };
        self.instances[at].refusal = None;
        let stamp = self.ensure_gesture(at, ctx);
        let gesture = self.instances[at].gesture.take();
        let reads = match gesture {
            Some(g) if g.epoch == ctx.epoch && g.reads.len() == self.instances[at].data.len() => {
                g.reads
            }
            _ => self.instances[at].data_versions(ctx.tree),
        };
        let mut settings = self.instances[at].values.clone();
        if let Some(button) = button {
            settings.insert(button.to_string(), Value::Bool(true));
        }
        let Some(job) = self.job(at, ctx, Purpose::Commit, Value::Object(settings)) else {
            return;
        };
        let instance = &mut self.instances[at];
        let commit = CommitCtx {
            stamp,
            epoch: ctx.epoch,
            reads,
            data: instance.data.iter().flatten().copied().collect(),
            values: instance.values.clone(),
            button_rescale_allowed: is_button,
            widget_rescale,
        };
        instance.error = None;
        if let Ok(request) = instance.process.post(job) {
            instance.commits.insert(request, commit);
        } else {
            instance.live_stamps.remove(&stamp);
            self.previews.remove_stamp(stamp);
        }
        self.bump_previews();
    }

    /// Update after "Data changed": a commit with the current values.
    pub(crate) fn update(&mut self, id: ExtensionId, ctx: &Ctx<'_>) {
        // A fresh gesture: the versions are those of now.
        if let Some(at) = self.index(id) {
            if let Some(gesture) = self.instances[at].gesture.take() {
                self.instances[at].live_stamps.remove(&gesture.stamp);
                self.previews.remove_stamp(gesture.stamp);
            }
        }
        self.commit(id, None, None, ctx);
    }

    // -- stop and restart ---------------------------------------------------

    fn clear_work(instance: &mut Instance, previews: &mut PreviewSet) {
        instance.drop_stamps(previews);
        instance.gesture = None;
        instance.previews.clear();
        instance.commits.clear();
        instance.queued.clear();
        instance.parked = None;
        if matches!(
            instance.pipeline,
            Pipeline::Parked | Pipeline::Catching { .. }
        ) {
            instance.pipeline = Pipeline::Idle;
        }
    }

    pub(crate) fn stop(&mut self, id: ExtensionId) {
        let Some(at) = self.index(id) else { return };
        let mut previews = std::mem::take(&mut self.previews);
        let instance = &mut self.instances[at];
        instance.process.stop();
        Self::clear_work(instance, &mut previews);
        instance.values = instance.written.clone();
        instance.ended_handled = true;
        self.previews = previews;
        self.questions.retain(|q| q.id != id);
        self.bump_previews();
    }

    /// Starts the process of `file`: in the interpreter the user picked, if
    /// any (#641), else in the default environment.
    fn start_process(
        &self,
        file: &Path,
        interpreter: Option<&Path>,
        wake: Wake,
    ) -> Result<Box<dyn ExtensionProcess>, LaunchError> {
        match interpreter {
            Some(python) => self.starter.start_with_interpreter(file, python, wake),
            None => self.starter.start(file, wake),
        }
    }

    pub(crate) fn restart(
        &mut self,
        id: ExtensionId,
        interpreter: Option<&Path>,
        wake: Wake,
    ) -> Effects {
        let mut effects = Effects::default();
        let Some(at) = self.index(id) else {
            return effects;
        };
        if self.instances[at].running() {
            return effects;
        }
        match self.start_process(&self.instances[at].file, interpreter, wake) {
            Ok(process) => {
                let mut previews = std::mem::take(&mut self.previews);
                let instance = &mut self.instances[at];
                Self::clear_work(instance, &mut previews);
                instance.process = process;
                instance.panel = Panel::Pending;
                instance.error = None;
                instance.refusal = None;
                instance.ended_handled = false;
                self.previews = previews;
            }
            Err(error) => effects.fail.push(sentences::launch_message(&error)),
        }
        self.bump_previews();
        effects
    }

    // -- the question (T6b) ---------------------------------------------------

    pub(crate) fn answer(&mut self, answer: OverwriteAnswer, ctx: &Ctx<'_>) -> Effects {
        let mut effects = Effects::default();
        let Some(question) = self.questions.pop_front() else {
            return effects;
        };
        let Some(at) = self.index(question.id) else {
            return effects;
        };
        let Some(prepared) = self.instances[at].parked.take() else {
            return effects;
        };
        self.instances[at].pipeline = Pipeline::Idle;
        match answer {
            OverwriteAnswer::Cancel => {
                let mut previews = std::mem::take(&mut self.previews);
                let instance = &mut self.instances[at];
                instance.live_stamps.remove(&prepared.ctx.stamp);
                previews.remove_stamp(prepared.ctx.stamp);
                if instance.shows(prepared.ctx.data.iter().copied()) {
                    instance.values = instance.written.clone();
                }
                self.previews = previews;
            }
            OverwriteAnswer::Overwrite => {
                effects.merge(self.submit(at, prepared, Some(Mode::Overwrite), ctx));
            }
            OverwriteAnswer::NewColumn => {
                effects.merge(self.submit(at, prepared, Some(Mode::NewColumn), ctx));
            }
        }
        self.bump_previews();
        effects
    }

    pub(crate) fn overwrite_question(&self) -> Option<OverwriteQuestion> {
        let question = self.questions.front()?;
        let at = self.index(question.id)?;
        Some(OverwriteQuestion {
            id: question.id,
            title: tr!("extension-overwrite-title"),
            message: tr!(
                "extension-overwrite-message",
                column = question.column_name.as_str(),
                name = self.instances[at].title()
            ),
            overwrite_label: tr!("extension-overwrite-overwrite"),
            new_column_label: tr!("extension-overwrite-new"),
            cancel_label: tr!("extension-overwrite-cancel"),
        })
    }

    // -- polling --------------------------------------------------------------

    /// First phase of a poll: what the processes and the clients report.
    pub(crate) fn drain(&mut self, ctx: &Ctx<'_>) -> Effects {
        let mut effects = Effects::default();
        for at in 0..self.instances.len() {
            self.drain_instance(at, ctx, &mut effects);
        }
        effects
    }

    fn drain_instance(&mut self, at: usize, ctx: &Ctx<'_>, effects: &mut Effects) {
        let mut previews = std::mem::take(&mut self.previews);
        let mut changed = false;
        let instance = &mut self.instances[at];

        // A new project: the Data is gone, the process stays.
        if instance.epoch != ctx.epoch {
            instance.epoch = ctx.epoch;
            Self::clear_work(instance, &mut previews);
            instance.pipeline = Pipeline::Idle;
            instance.data = vec![None; instance.inputs().len()];
            instance.opened_on.clear();
            instance.opened_on_rows.clear();
            instance.seen.clear();
            instance.stale = false;
            instance.result.clear();
            instance.fingerprints.clear();
            instance.last_notes = None;
            instance.place = Place::Free;
            instance.error = None;
            instance.refusal = None;
            let gone = instance.id;
            self.questions.retain(|q| q.id != gone);
            changed = true;
        }

        // The hello: the panel it declared. A process that ended without one
        // declared nothing: what it was opened on waits for Restart.
        if matches!(instance.panel, Panel::Pending)
            && !matches!(
                instance.process.status(),
                Status::Preparing | Status::Starting
            )
            && (instance.running() || instance.process.ui().is_some())
        {
            instance.panel = match instance.process.ui() {
                None => Panel::Plain,
                Some(Ok(description)) => Panel::Declared(description),
                Some(Err(error)) => Panel::Broken(error),
            };
            if instance.written.is_empty() {
                instance.values = instance.defaults();
                instance.written = instance.values.clone();
            }
            if instance.data.len() != instance.inputs().len() {
                let old = std::mem::take(&mut instance.data);
                instance.data = vec![None; instance.inputs().len()];
                for (slot, value) in instance.data.iter_mut().zip(old) {
                    *slot = value;
                }
            }
            let opened_on = std::mem::take(&mut instance.opened_on);
            if !opened_on.is_empty() {
                for (slot, column) in instance.data.iter_mut().zip(opened_on) {
                    slot.get_or_insert(column);
                }
                Self::after_data_change(instance, ctx, &mut previews);
            }
            let rows = std::mem::take(&mut instance.opened_on_rows);
            if let Panel::Broken(error) = &instance.panel {
                effects.fail.push(sentences::describe_message(error));
            } else {
                Self::take_rows(instance, &rows, None, effects);
            }
            changed = true;
        }

        // The process ended.
        if !instance.running() && !instance.ended_handled {
            instance.ended_handled = true;
            Self::clear_work(instance, &mut previews);
            changed = true;
        }

        // What the process answered.
        for event in instance.process.drain_events() {
            changed = true;
            Self::on_event(instance, event, ctx, &mut previews, effects);
        }

        // What the client reported about the write.
        for report in instance.client.drain_reports() {
            changed = true;
            Self::on_report(instance, report, ctx, &mut previews, effects);
        }
        self.previews = previews;
        if changed {
            self.bump_previews();
        }
    }

    fn on_event(
        instance: &mut Instance,
        event: Event,
        ctx: &Ctx<'_>,
        previews: &mut PreviewSet,
        effects: &mut Effects,
    ) {
        match event {
            Event::Finished {
                request_id,
                purpose: Purpose::Preview,
                outputs,
                ..
            } => {
                let ids: Vec<u64> = instance
                    .previews
                    .range(..=request_id)
                    .map(|(k, _)| *k)
                    .collect();
                let preview = instance.previews.get(&request_id).cloned();
                for stale in ids {
                    instance.previews.remove(&stale);
                }
                instance.error = None;
                let Some(preview) = preview else { return };
                if preview.epoch != ctx.epoch || !instance.live_stamps.contains(&preview.stamp) {
                    return;
                }
                Self::store_previews(instance, &preview, outputs, previews, ctx);
                stats::resulted(preview.timing);
            }
            Event::Finished {
                request_id,
                purpose: Purpose::Commit,
                outputs,
                notes,
                rescale,
            } => {
                let Some(commit) = instance.commits.remove(&request_id) else {
                    return;
                };
                if commit.epoch != ctx.epoch {
                    instance.live_stamps.remove(&commit.stamp);
                    previews.remove_stamp(commit.stamp);
                    return;
                }
                // The last gesture on a curve wins; a result of another one
                // still has to be written.
                let (replaced, kept): (VecDeque<_>, VecDeque<_>) =
                    std::mem::take(&mut instance.queued)
                        .into_iter()
                        .partition(|older| older.ctx.data == commit.data);
                instance.queued = kept;
                for older in replaced {
                    instance.live_stamps.remove(&older.ctx.stamp);
                    previews.remove_stamp(older.ctx.stamp);
                }
                instance.queued.push_back(Prepared {
                    ctx: commit,
                    outputs,
                    notes,
                    rescale,
                });
            }
            Event::Failed {
                request_id,
                purpose,
                kind,
                ..
            } => {
                let mut of_shown = true;
                match (purpose, request_id) {
                    (Some(Purpose::Commit), Some(request)) => {
                        if let Some(commit) = instance.commits.remove(&request) {
                            instance.live_stamps.remove(&commit.stamp);
                            previews.remove_stamp(commit.stamp);
                            of_shown = instance.shows(commit.data);
                        }
                    }
                    (Some(Purpose::Preview), Some(request)) => {
                        // Gone from the list: posted for a Data switched since.
                        of_shown = instance.previews.contains_key(&request);
                        let ids: Vec<u64> = instance
                            .previews
                            .range(..=request)
                            .map(|(k, _)| *k)
                            .collect();
                        for stale in ids {
                            instance.previews.remove(&stale);
                        }
                    }
                    _ => {}
                }
                let text = sentences::tool_message(&sentences::ToolFailureKind::parse(&kind));
                if of_shown {
                    instance.error = Some(text.clone());
                }
                effects.fail.push(text);
            }
        }
    }

    fn store_previews(
        instance: &Instance,
        preview: &PreviewCtx,
        outputs: Vec<OutputData>,
        previews: &mut PreviewSet,
        ctx: &Ctx<'_>,
    ) {
        for output in outputs {
            let Some(replaces) = output.replaces else {
                continue;
            };
            let inputs = instance.inputs();
            let Some(row) = inputs.iter().position(|input| input.id == replaces) else {
                continue;
            };
            let Some(source) = instance.data.get(row).copied().flatten() else {
                continue;
            };
            // A single result computed from another curve is not this one's, and
            // after an undo `from` may name a curve it no longer stands for.
            let linked = instance
                .result
                .get(&instance.result_key(source, &output.name))
                .filter(|(_, from)| *from == source)
                .map(|(column, _)| *column)
                .filter(|column| ctx.tree.node(*column).and_then(|n| n.as_column()).is_some())
                // A shown source leaves the result standing for no curve: the
                // release still overwrites it. Only another curve drops it,
                // as `give_up_place` does.
                .filter(|column| {
                    instance.keeps_results()
                        || !stands_for_a_curve(ctx.tree, &instance.name, *column, |curve| {
                            curve != source
                        })
                });
            // Before this instance's first commit, the curve on screen is the
            // source, or, on a project that already holds a result of this
            // extension (a reopened one), that result: the commit takes its
            // place, so the preview does too (#618).
            let earlier = || {
                earlier_results(ctx.tree, &instance.name, source, &output.name)
                    .last()
                    .copied()
            };
            let target = linked.or_else(earlier).unwrap_or(source);
            let base_version = match preview.versions.get(&target).copied() {
                Some(version) => version,
                // A result this job did not read: the version it has now.
                None => match ctx.tree.node(target).and_then(|n| n.as_column()) {
                    Some(column) => column.version(),
                    None => continue,
                },
            };
            previews.insert(
                target,
                PreviewEntry {
                    epoch: preview.epoch,
                    base_version,
                    values: Arc::new(output.values),
                    stamp: preview.stamp,
                },
            );
        }
    }

    fn on_report(
        instance: &mut Instance,
        report: WriteReport,
        ctx: &Ctx<'_>,
        previews: &mut PreviewSet,
        effects: &mut Effects,
    ) {
        let Pipeline::Writing(submitted) =
            std::mem::replace(&mut instance.pipeline, Pipeline::Idle)
        else {
            return;
        };
        // The Data was switched while the write was on its way: the report
        // says nothing of the curve now shown (its stamps, values and status).
        let same_data = instance.shows(submitted.data_reads.iter().map(|(column, _)| *column));
        match report {
            WriteReport::Applied(outcome) => {
                let mut created = outcome.created.iter();
                for (key, print, from, target) in &submitted.outputs {
                    instance.fingerprints.insert(*print);
                    match target {
                        OutputTarget::NewColumn { .. } => {
                            if let Some(column) = created.next() {
                                instance.result.insert(key.clone(), (*column, *from));
                            }
                        }
                        OutputTarget::Overwrite { column } => {
                            instance.result.insert(key.clone(), (*column, *from));
                        }
                    }
                }
                if same_data {
                    instance.written = submitted.values.clone();
                    instance.last_notes = submitted.entry.clone();
                    instance.seen = submitted.data_reads.clone();
                    instance.stale = false;
                    instance.error = None;
                }
                instance.pipeline = Pipeline::Catching {
                    revision: outcome.revision,
                    stamp: submitted.stamp,
                };
                effects.refresh = true;
            }
            WriteReport::Superseded => {
                instance.live_stamps.remove(&submitted.stamp);
                previews.remove_stamp(submitted.stamp);
            }
            WriteReport::Discarded => {
                instance.live_stamps.remove(&submitted.stamp);
                previews.remove_stamp(submitted.stamp);
            }
            WriteReport::Failed(error) => {
                instance.live_stamps.remove(&submitted.stamp);
                previews.remove_stamp(submitted.stamp);
                if matches!(
                    error,
                    stokesforge_session::ExtensionWriteError::StaleRead { .. }
                ) {
                    if same_data {
                        instance.values = instance.written.clone();
                        instance.stale = true;
                    }
                } else {
                    let text = sentences::error_message(&error);
                    if same_data {
                        instance.values = instance.written.clone();
                        instance.error = Some(text.clone());
                    }
                    effects.fail.push(text);
                }
            }
        }
        let _ = ctx;
    }

    /// Second phase of a poll: the snapshot is up to date; catch up, submit what
    /// waits, follow the notes (U9) and the Data's versions (U10).
    pub(crate) fn advance(&mut self, ctx: &Ctx<'_>) -> Effects {
        let mut effects = Effects::default();
        for at in 0..self.instances.len() {
            let mut changed = false;
            // The snapshot has seen the write: the previews of its gesture go.
            if let Pipeline::Catching { revision, stamp } = self.instances[at].pipeline {
                if ctx.revision >= revision {
                    self.instances[at].pipeline = Pipeline::Idle;
                    self.instances[at].live_stamps.remove(&stamp);
                    self.previews.remove_stamp(stamp);
                    changed = true;
                }
            }
            // A graph that is gone frees the panel.
            if let Place::Attached { graph } = self.instances[at].place {
                if !matches!(
                    ctx.tree.node(graph).map(|n| n.kind()),
                    Some(NodeKind::Graph { .. })
                ) {
                    self.instances[at].place = Place::Free;
                    changed = true;
                }
            }
            // The next write.
            if matches!(self.instances[at].pipeline, Pipeline::Idle) {
                if let Some(prepared) = self.instances[at].queued.pop_front() {
                    effects.merge(self.submit(at, prepared, None, ctx));
                    changed = true;
                }
            }
            let idle = matches!(self.instances[at].pipeline, Pipeline::Idle)
                && self.instances[at].gesture.is_none()
                && self.instances[at].commits.is_empty()
                && self.instances[at].queued.is_empty();
            if idle {
                changed |= Self::sync_notes(&mut self.instances[at], ctx);
                changed |= Self::check_stale(&mut self.instances[at], ctx);
            }
            if changed {
                self.bump_previews();
            }
        }
        effects
    }

    /// U9: the widget values follow the notes the extension keeps on its Data.
    fn sync_notes(instance: &mut Instance, ctx: &Ctx<'_>) -> bool {
        let entry = instance.notes_on_data(ctx.tree);
        if entry == instance.last_notes || instance.description().is_none() {
            return false;
        }
        instance.last_notes = entry.clone();
        let Some(description) = instance.description() else {
            return false;
        };
        let values = match &entry {
            Some(entry) => settings_from_entry(description, entry),
            None => description.default_settings(),
        };
        instance.values = values.clone();
        instance.written = values;
        true
    }

    /// U10: a Data column written by someone else. One that is gone (an undo
    /// took the transposition back) is no data, not a change: a redo brings it
    /// back as it was.
    fn check_stale(instance: &mut Instance, ctx: &Ctx<'_>) -> bool {
        let gone = instance.data.iter().flatten().any(|id| {
            ctx.tree
                .node(*id)
                .and_then(|node| node.as_column())
                .is_none()
        });
        if gone {
            return std::mem::take(&mut instance.stale);
        }
        if instance.stale || instance.seen.is_empty() {
            return false;
        }
        let current = instance.data_versions(ctx.tree);
        if current != instance.seen {
            instance.stale = true;
            return true;
        }
        false
    }

    // -- the write ------------------------------------------------------------

    fn submit(
        &mut self,
        at: usize,
        prepared: Prepared,
        mode: Option<Mode>,
        ctx: &Ctx<'_>,
    ) -> Effects {
        let mut effects = Effects::default();
        let instance_id = self.instances[at].id;
        let outcome = Self::plan(&self.instances[at], &prepared, mode, ctx);
        match outcome {
            Err(Refusal::Question { column_name }) => {
                self.questions.retain(|q| q.id != instance_id);
                self.questions.push_back(Question {
                    id: instance_id,
                    column_name,
                });
                self.instances[at].parked = Some(prepared);
                self.instances[at].pipeline = Pipeline::Parked;
            }
            Err(Refusal::Failed(text)) => {
                self.previews.remove_stamp(prepared.ctx.stamp);
                let instance = &mut self.instances[at];
                instance.live_stamps.remove(&prepared.ctx.stamp);
                if instance.shows(prepared.ctx.data.iter().copied()) {
                    instance.error = Some(text.clone());
                }
                effects.fail.push(text);
            }
            Ok(planned) => {
                let instance = &mut self.instances[at];
                if mode == Some(Mode::NewColumn) {
                    for (key, _, _, target) in &planned.submitted.outputs {
                        if matches!(target, OutputTarget::NewColumn { .. }) {
                            instance.result.remove(key);
                        }
                    }
                }
                instance.client.submit(WriteJob {
                    write: planned.write,
                    recompute: Box::new(|| None),
                });
                instance.pipeline = Pipeline::Writing(planned.submitted);
            }
        }
        effects
    }

    fn plan(
        instance: &Instance,
        prepared: &Prepared,
        mode: Option<Mode>,
        ctx: &Ctx<'_>,
    ) -> Result<Planned, Refusal> {
        let inputs = instance.inputs();
        let tree = ctx.tree;
        let mut targets: Vec<(String, OutputTarget)> = Vec::new();
        let mut replacements: Vec<Replacement> = Vec::new();
        let mut fingerprints: Vec<(ResultKey, u64, NodeId)> = Vec::new();
        let mut reads = prepared.ctx.reads.clone();
        let mut created = 0usize;
        let mut creates_any = false;
        for output in &prepared.outputs {
            let source_row = match &output.replaces {
                Some(replaces) => Some(
                    inputs
                        .iter()
                        .position(|input| input.id == *replaces)
                        .ok_or_else(|| Refusal::Failed(tr!("error-extension-unknown-input")))?,
                ),
                None => None,
            };
            let source = source_row
                .and_then(|row| prepared.ctx.data.get(row).copied())
                .or_else(|| prepared.ctx.data.first().copied())
                .ok_or_else(|| Refusal::Failed(tr!("extension-reason-no-data")))?;
            let key = instance.result_key(source, &output.name);
            let written = instance
                .result
                .get(&key)
                .copied()
                .filter(|(column, _)| tree.node(*column).and_then(|n| n.as_column()).is_some());
            // A column serves the curves of its own sheet: in another one it
            // would be shorter or longer, and drawn against the wrong x (#767).
            let existing = written
                .map(|(column, _)| column)
                .filter(|column| tree.parent(*column).ok() == tree.parent(source).ok())
                .filter(|_| mode != Some(Mode::NewColumn));
            let previous = written
                .filter(|_| !instance.keeps_results())
                .map(|(column, from)| SingleResult {
                    extension: instance.name.clone(),
                    column,
                    source: from,
                });
            let print = fingerprint(&output.values);
            fingerprints.push((key, print, source));
            match existing {
                Some(column) => {
                    let node = tree
                        .node(column)
                        .and_then(|n| n.as_column())
                        .ok_or_else(|| Refusal::Failed(tr!("error-extension-not-a-column")))?;
                    if mode.is_none() {
                        let current = node
                            .numeric_view()
                            .map(|values| fingerprint(&values))
                            .unwrap_or(0);
                        if !instance.fingerprints.contains(&current) {
                            return Err(Refusal::Question {
                                column_name: column_label(tree, column),
                            });
                        }
                    }
                    reads.push((column, node.version()));
                    targets.push((output.name.clone(), OutputTarget::Overwrite { column }));
                    if source_row.is_some() {
                        replacements.push(Replacement {
                            source,
                            result: ResultRef::Existing(column),
                            earlier: Vec::new(),
                            previous,
                        });
                    }
                }
                None => {
                    let sheet = tree
                        .parent(source)
                        .ok()
                        .flatten()
                        .ok_or_else(|| Refusal::Failed(tr!("error-extension-not-a-sheet")))?;
                    targets.push((output.name.clone(), OutputTarget::NewColumn { sheet }));
                    creates_any = true;
                    if source_row.is_some() {
                        let earlier = if mode == Some(Mode::NewColumn) {
                            Vec::new()
                        } else {
                            earlier_results(tree, &instance.name, source, &output.name)
                        };
                        replacements.push(Replacement {
                            source,
                            result: ResultRef::Created(created),
                            earlier,
                            previous,
                        });
                    }
                    created += 1;
                }
            }
        }
        // A slider never rescales; a button does when the tool or the widget
        // asks for it.
        let rescale = prepared.ctx.button_rescale_allowed
            && (prepared.rescale || prepared.ctx.widget_rescale);
        // The notes are what the tool declared, else the settings of the gesture.
        let notes: Map<String, Value> = prepared
            .notes
            .clone()
            .filter(|notes| !notes.is_empty())
            .unwrap_or_else(|| prepared.ctx.values.clone());
        // A single result may have to move, which only the tree as the write
        // leaves it says (an undo takes the plots back, not what was written).
        let may_move = replacements.iter().any(|r| r.previous.is_some());
        let follow_up = if replacements.is_empty() || !(creates_any || rescale || may_move) {
            None
        } else {
            let margins = ctx.margins;
            let copy_hidden = mode == Some(Mode::NewColumn);
            let replacements = replacements.clone();
            Some(FollowUp::new(move |tree, created| {
                follow_up_commands(
                    tree,
                    &replacements,
                    created,
                    rescale.then_some(margins),
                    copy_hidden,
                )
            }))
        };
        let declaration = Declaration {
            extension: instance.name.clone(),
            epoch: prepared.ctx.epoch,
            reads,
            targets: targets.clone(),
            follow_up,
        };
        let mut write: ExtensionWrite =
            build_write(&declaration, prepared.outputs.clone(), Some(&notes))
                .map_err(|error| Refusal::Failed(sentences::declare_message(&error)))?;
        let entry = write
            .new_columns
            .iter()
            .find_map(|c| c.notes.clone())
            .or_else(|| write.notes.first().map(|n| n.entry.clone()));
        mark_only_read(&mut write, tree);
        let outputs = targets
            .into_iter()
            .zip(fingerprints)
            .map(|((_, target), (key, print, from))| (key, print, from, target))
            .collect();
        Ok(Planned {
            write,
            submitted: Submitted {
                stamp: prepared.ctx.stamp,
                data_reads: prepared
                    .ctx
                    .reads
                    .iter()
                    .filter(|(id, _)| prepared.ctx.data.contains(id))
                    .copied()
                    .collect(),
                outputs,
                entry,
                values: prepared.ctx.values.clone(),
            },
        })
    }

    // -- reading --------------------------------------------------------------

    pub(crate) fn view(
        &self,
        id: ExtensionId,
        ctx: &Ctx<'_>,
        log: Option<PathBuf>,
    ) -> Option<ExtensionView> {
        let instance = &self.instances[self.index(id)?];
        let can_run = instance.can_run(ctx.tree);
        let inputs = instance
            .inputs()
            .iter()
            .enumerate()
            .map(|(row, input)| InputView {
                label: input.label.clone(),
                text: instance
                    .data
                    .get(row)
                    .copied()
                    .flatten()
                    .map(|column| data_text(ctx.tree, column))
                    .unwrap_or_default(),
            })
            .collect();
        let widgets = match instance.description() {
            Some(description) => description
                .widgets
                .iter()
                .map(|widget| widget_view(widget, &instance.values, &can_run))
                .collect(),
            None => Vec::new(),
        };
        let status = status_view(instance, &can_run);
        let busy_for = match instance.process.status() {
            Status::Busy { since } => Some(since.elapsed()),
            _ => None,
        };
        let update = if !instance.stale {
            Availability::no(tr!("extension-reason-no-change"))
        } else {
            match &can_run {
                Ok(()) => Availability::yes(),
                Err(reason) => Availability::no(reason.clone()),
            }
        };
        Some(ExtensionView {
            id,
            title: instance.title(),
            file: instance.file.clone(),
            place: instance.place,
            data_label: tr!("extension-data-label"),
            inputs,
            curves: Self::curves(instance, ctx.tree)
                .into_iter()
                .map(|(curve, label)| CurveView {
                    selected: instance
                        .data
                        .first()
                        .copied()
                        .flatten()
                        .map(CurveRef::Column)
                        == Some(curve),
                    curve,
                    label,
                })
                .collect(),
            widgets,
            status,
            use_selection_label: tr!("extension-use-selection"),
            update_label: tr!("extension-update"),
            update,
            stop_label: tr!("extension-stop"),
            can_stop: busy_for.is_some_and(|d| d >= STOP_AFTER),
            restart_label: tr!("extension-restart"),
            can_restart: !instance.running(),
            detach_label: tr!("extension-detach"),
            attach_label: tr!("extension-attach"),
            open_log_label: tr!("extension-open-log"),
            log_path: log,
        })
    }

    pub(crate) fn attach_availability(
        &self,
        id: ExtensionId,
        active_graph: Option<NodeId>,
    ) -> Availability {
        match (self.index(id), active_graph) {
            (None, _) => Availability::no(tr!("extension-reason-no-extension")),
            (_, None) => Availability::no(tr!("extension-attach-no-graph")),
            (Some(_), Some(_)) => Availability::yes(),
        }
    }

    /// The files of the open extensions (#641).
    pub(crate) fn open_files(&self) -> Vec<PathBuf> {
        self.instances
            .iter()
            .map(|inst| inst.file.clone())
            .collect()
    }

    pub(crate) fn place_of(&self, id: ExtensionId) -> Option<Place> {
        self.index(id).map(|at| self.instances[at].place)
    }

    pub(crate) fn file_of(&self, id: ExtensionId) -> Option<PathBuf> {
        self.index(id).map(|at| self.instances[at].file.clone())
    }

    /// What the graph draws in place of the snapshot's tree.
    pub(crate) fn data_previews(&self, tree: &Arc<Tree>, epoch: u64, revision: u64) -> DataPreview {
        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let key = (epoch, revision, self.preview_version);
        if cache.key != Some(key) {
            let shown = if self.previews.is_empty() {
                None
            } else {
                tree.previewed(&self.previews, epoch).map(Arc::new)
            };
            if shown.is_some() || cache.tree.is_some() {
                cache.generation += 1;
                stats::generation_ready(cache.generation);
            }
            cache.tree = shown;
            cache.key = Some(key);
        }
        DataPreview {
            generation: cache.generation,
            tree: cache.tree.clone(),
        }
    }

    pub(crate) fn trust_question(&self) -> Option<TrustQuestion> {
        let (path, _) = self.pending_trust.clone()?;
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("extension")
            .to_string();
        let packages = std::fs::read_to_string(&path)
            .map(|source| stokesforge_extensions::environment::declared_dependencies(&source))
            .unwrap_or_default();
        let installs = (!packages.is_empty())
            .then(|| tr!("extension-trust-installs", packages = packages.join(", ")));
        Some(TrustQuestion {
            installs,
            title: tr!("extension-trust-title"),
            message: tr!("extension-trust-message", name = name),
            open_label: tr!("extension-trust-open"),
            path,
        })
    }

    pub(crate) fn has_question(&self) -> bool {
        !self.questions.is_empty()
    }
}

/// How the write of a result goes when a result column already exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// The user said overwrite.
    Overwrite,
    /// The user said new column.
    NewColumn,
}

enum Refusal {
    Question { column_name: String },
    Failed(String),
}

struct Planned {
    write: ExtensionWrite,
    submitted: Submitted,
}

/// The column a series draws. The `y` of a "row" series only anchors it to
/// its sheet: it never draws that column (#767).
fn column_of(series: &SeriesSpec) -> Option<NodeId> {
    series.row.is_none().then_some(series.y)
}

/// The notes of the extension `name` about `column`.
fn notes_about<'a>(tree: &'a Tree, name: &str, column: NodeId) -> Option<&'a ExtensionNoteEntry> {
    tree.node(column)?
        .as_column()?
        .meta()
        .extension_notes
        .get(name)
}

/// The key, in the notes of a column, that says the extension only read it and
/// never wrote it: notes go on both, and only a result may stand for a curve. It
/// is not a setting.
const ONLY_READ: &str = "stokesforge:only-read";

/// Is `column` named `output` and does it carry the notes of a result of
/// `name`? A column the extension only read has notes too, marked [`ONLY_READ`].
fn is_named_result(tree: &Tree, name: &str, output: &str, column: NodeId) -> bool {
    notes_about(tree, name, column).is_some_and(|notes| !notes.contains_key(ONLY_READ))
        && tree
            .node(column)
            .and_then(|node| node.as_column())
            .is_some_and(|c| c.meta().long_name == output)
}

/// Marks the notes of `write` that go on columns the run only read. A column
/// that already has unmarked notes of the extension (a result it reads again,
/// or a project saved before the mark) stays as it is.
fn mark_only_read(write: &mut ExtensionWrite, tree: &Tree) {
    let name = write.extension.clone();
    for note in &mut write.notes {
        let written = write.overwrites.iter().any(|o| o.column == note.column);
        let new_to_it = notes_about(tree, &name, note.column)
            .is_none_or(|before| before.contains_key(ONLY_READ));
        if !written && new_to_it {
            note.entry
                .insert(ONLY_READ.to_string(), NoteValue::Number(1.0));
        }
    }
}

/// The curve that the series `at` of `panel`, a result of the extension
/// `name`, is plotted in the place of, and where its series is: before it in
/// the layer, hidden, with nothing but older hidden results between them (that
/// is what a replacement leaves), with the notes of a curve the extension read
/// and in the sheet its results go to.
fn stood_for(tree: &Tree, name: &str, panel: &PanelSpec, at: usize) -> Option<(usize, NodeId)> {
    let result = column_of(panel.series.get(at)?)?;
    let output = &tree.node(result)?.as_column()?.meta().long_name;
    if !is_named_result(tree, name, output, result) {
        return None;
    }
    let (source_at, source) = panel.series[..at]
        .iter()
        .enumerate()
        .rev()
        .take_while(|(_, before)| !before.visible)
        .filter_map(|(at, before)| Some((at, column_of(before)?)))
        .find(|(_, column)| !is_named_result(tree, name, output, *column))?;
    (notes_about(tree, name, source).is_some()
        && tree.parent(source).ok() == tree.parent(result).ok())
    .then_some((source_at, source))
}

/// The results a run of the extension `name` wrote from `source` for the output
/// `output` before: named so, and plotted somewhere in the place of `source`
/// (the name alone would take the result of another curve, #767).
fn earlier_results(tree: &Tree, name: &str, source: NodeId, output: &str) -> Vec<NodeId> {
    let Some(sheet) = tree.parent(source).ok().flatten() else {
        return Vec::new();
    };
    tree.children(sheet)
        .unwrap_or_default()
        .iter()
        .copied()
        .filter(|id| *id != source)
        .filter(|id| is_named_result(tree, name, output, *id))
        .filter(|result| stands_for(tree, name, source, *result))
        .collect()
}

/// Is a curve of `result` plotted in the place of a curve of `source`?
fn stands_for(tree: &Tree, name: &str, source: NodeId, result: NodeId) -> bool {
    stands_for_a_curve(tree, name, result, |curve| curve == source)
}

/// Is a curve of `result` plotted in the place of a curve `wanted` accepts?
fn stands_for_a_curve(
    tree: &Tree,
    name: &str,
    result: NodeId,
    wanted: impl Fn(NodeId) -> bool,
) -> bool {
    tree.walk_all().into_iter().any(|graph| {
        let Some(NodeKind::Graph { spec, .. }) = tree.node(graph).map(|n| n.kind()) else {
            return false;
        };
        spec.panels.iter().any(|panel| {
            panel.series.iter().enumerate().any(|(at, series)| {
                column_of(series) == Some(result)
                    && stood_for(tree, name, panel, at).is_some_and(|(_, column)| wanted(column))
            })
        })
    })
}

fn column_label(tree: &Tree, column: NodeId) -> String {
    let Some(node) = tree.node(column) else {
        return String::new();
    };
    match node.as_column() {
        Some(c) if !c.meta().long_name.is_empty() => c.meta().long_name.clone(),
        _ => node.name().to_string(),
    }
}

/// `Book1 › Real`.
fn data_text(tree: &Tree, column: NodeId) -> String {
    let book = tree
        .parent(column)
        .ok()
        .flatten()
        .and_then(|sheet| tree.parent(sheet).ok().flatten())
        .and_then(|book| tree.node(book))
        .map(|node| node.name().to_string());
    match book {
        Some(book) => format!("{book} › {}", column_label(tree, column)),
        None => column_label(tree, column),
    }
}

fn widget_view(
    widget: &stokesforge_extensions::ui::Widget,
    values: &Map<String, Value>,
    can_run: &Result<(), String>,
) -> WidgetView {
    let number = |id: &str, default: f64| values.get(id).and_then(Value::as_f64).unwrap_or(default);
    match widget.control() {
        Control::Press { id, label, .. } => WidgetView::Button {
            id: id.to_string(),
            label: label.to_string(),
            availability: match can_run {
                Ok(()) => Availability::yes(),
                Err(reason) => Availability::no(reason.clone()),
            },
        },
        Control::Range {
            id,
            label,
            min,
            max,
            step,
            default,
        } => WidgetView::Range {
            id: id.to_string(),
            label: label.to_string(),
            min,
            max,
            step,
            value: number(id, default),
        },
        Control::Choice {
            id,
            label,
            options,
            default,
        } => WidgetView::List {
            id: id.to_string(),
            label: label.to_string(),
            options: options.to_vec(),
            value: values
                .get(id)
                .and_then(Value::as_str)
                .unwrap_or(default)
                .to_string(),
        },
        Control::Number {
            id,
            label,
            default,
            min,
            max,
        } => WidgetView::Number {
            id: id.to_string(),
            label: label.to_string(),
            min,
            max,
            value: number(id, default),
        },
        Control::Note { text } => WidgetView::Text {
            text: text.to_string(),
        },
    }
}

fn status_view(instance: &Instance, can_run: &Result<(), String>) -> StatusView {
    let plain = |text: String| StatusView {
        text,
        tone: StatusTone::Plain,
    };
    let error = |text: String| StatusView {
        text,
        tone: StatusTone::Error,
    };
    if let Panel::Broken(describe) = &instance.panel {
        return error(sentences::describe_message(describe));
    }
    match instance.process.status() {
        Status::Crashed(_) => return error(tr!("extension-status-crashed")),
        Status::SetupFailed(failure) => return error(sentences::setup_failure_message(&failure)),
        Status::Stopped => return plain(tr!("extension-status-stopped")),
        Status::Preparing => return plain(tr!("extension-status-preparing")),
        Status::Starting => return plain(tr!("extension-status-starting")),
        Status::Ready | Status::Busy { .. } => {}
    }
    // The status is read live from the process, the panel only at the next
    // poll: a hello that came in between leaves the file's name and the
    // default Data row on screen, which is still starting, not ready (#691).
    if matches!(instance.panel, Panel::Pending) {
        return plain(tr!("extension-status-starting"));
    }
    if let Some(text) = instance.refusal.as_ref().or(instance.error.as_ref()) {
        return error(text.clone());
    }
    if instance.stale {
        return StatusView {
            text: tr!("extension-status-data-changed"),
            tone: StatusTone::Warning,
        };
    }
    let busy = matches!(instance.process.status(), Status::Busy { .. })
        || instance.process.pending() > 0
        || !instance.commits.is_empty()
        || !instance.queued.is_empty()
        || matches!(instance.pipeline, Pipeline::Writing(_) | Pipeline::Parked);
    if busy {
        return plain(tr!("extension-status-computing"));
    }
    if can_run.is_err() && instance.usable_panel() {
        return plain(tr!("extension-status-no-data"));
    }
    plain(tr!("extension-status-ready"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fingerprint_sees_every_bit_and_the_length() {
        let a = fingerprint(&[1.0, 2.0, 3.0]);
        assert_eq!(a, fingerprint(&[1.0, 2.0, 3.0]));
        assert_ne!(a, fingerprint(&[1.0, 2.0, 3.000_000_000_000_001]));
        assert_ne!(a, fingerprint(&[1.0, 2.0]));
        assert_ne!(fingerprint(&[0.0]), fingerprint(&[-0.0]));
        assert_eq!(fingerprint(&[f64::NAN]), fingerprint(&[f64::NAN]));
    }

    #[test]
    fn a_folder_lists_its_python_files_by_name() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["b.py", "A.py", "notes.txt", "c.PY"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        std::fs::create_dir(dir.path().join("sub.py")).unwrap();
        let names: Vec<String> = list_folder(dir.path())
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(names, ["A", "b", "c"]);
        assert!(list_folder(&dir.path().join("missing")).is_empty());
    }
}
