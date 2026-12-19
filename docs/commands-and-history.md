# Commands and history

`stokesforge-commands` is the **only** layer that mutates a `Project` outside
tests. This is the golden rule of the foundation (invariant 1), and this crate
is its mandatory point of passage.

## A command is a value

Not a stateful object: it holds no `Project`, no `Tree`, not even an `Arc`.
This is what lets it cross an inter-thread channel as is, from the UI to the
actor that holds the one `&mut Project`.

Everything needed to undo is computed **at application time**, by `History`,
never carried by the command.

Authoritative list: `stokesforge-commands/src/command.rs` (`Command`,
`Command::is_structural`). Summary:

| Command | Nature |
|---|---|
| `SetCells { column, start, values, expected_version }` | data |
| `SetCellsPromoting { column, start, values, expected_version }` | data |
| `AddColumn { sheet, index, name, column }` | structure |
| `DeleteColumn { column }` | structure |
| `Rename { id, name }` | structure |
| `Move { id, new_parent, index }` | structure |
| `SetColumnType { column, column_type }` | data |
| `InsertRows { sheet, … }` | data |
| `DeleteRows { sheet, … }` | data |
| `AddFolder { parent, name }` | structure |
| `AddWorkbook { parent, name }` | structure |
| `AddEmptyWorkbook { parent, name }` | structure |
| `AddWorksheet { book, name }` | structure |
| `DuplicateWorksheet { sheet, name }` | structure (the name "copy N" is composed by the application: an interface text) |
| `AddGraph { parent, name, spec }` | structure |
| `AddMatrix { parent, name }` | structure |
| `AddNote { parent, name, text }` | structure |
| `RemoveNode { id }` | structure |
| `SetWindowMeta { id, meta }` | data |
| `SetSheetRawMark { sheet, mark }` | data (#488: the mark of an untouched import on a sheet, `DataDelta::RawMark`; label `SetSheetRawMark`) |
| `SetNoteText { id, text }` | data |
| `AddScriptSettings { parent, name, text }` | structure (#548: a Script Settings object, raw TOML text, default name "SettingsN"; CRLF stored as LF, #571; label `AddScriptSettings`) |
| `SetScriptSettingsText { id, text }` | data (#548: `DataDelta::ScriptSettingsText`, `after` stored as LF and `before` the raw bytes so undo is exact, #571; label `SetScriptSettingsText`; refused on a node that is not a Script Settings) |
| `SetColumnMeta { column, meta }` | data |
| `SetPlotSpec { graph, spec }` | data |
| `EditPlotSpec { graph, spec, kind }` | data (same spec delta, with a `PlotEditKind` reason) |
| `SetSavedColors { colors }` | data |
| `SetProjectThemes { themes }` | data (#540: the graph themes saved in the project, as a whole list, `DataDelta::ProjectThemes`; label `SetProjectThemes`). Add, rename, overwrite and delete are each one replacement, hence one undo step. Refused with nothing written, and no history entry: an empty or over-long name (`MAX_THEME_NAME_CHARS`), a name taken twice with case and outer spaces ignored (`same_theme_name`), more than `MAX_THEMES`, an id used twice. The project gives every theme without an id a fresh one (invariant 7; the id is what a graph's `PlotSpec::theme` link names) and the delta records the `after` list **with** its ids (`Project::set_project_themes` returns `(before, after)`), so a redo replays the same ids and mints none (#635). Two stores (project, user) may hold the same name |
| `SetFolderOrder { folder, manual }` | data (#425: automatic or manual order of a folder, `DataDelta::FolderOrder`; label `SortFolder`) |

The empty graph of "File › Add Graph" (#73) reuses `AddGraph` with
`PlotSpec::empty("")`: one plot area, no series, the same undo and persistence
as a graph built from columns. "New Project" replaces the identity of the
project through the session, like `load`; it clears the history after
confirmation and is not an undoable command.

One creation command per node kind rather than a generic `AddNode` (see the
head doc of `command.rs`); `RemoveNode` stays generic, like `Project::remove`.
The four content-editing commands
(`SetWindowMeta`/`SetNoteText`/`SetColumnMeta`/`SetPlotSpec`) replace their
target **as a whole**, like `SetCells` — no per-subfield editing.

### The sheet of an untouched import renames itself (#488)

A new workbook per file holds one sheet, "Raw Data" (« Données brutes »), that
carries a mark (`NodeKind::Worksheet.raw: Option<RawSheetMark>`, the base of
the name to take later: "Sheet" / « Feuille », in the language of the import).
The first change to the **value** of an imported column renames it to the first
free `<base>N` from 1 (`Project::first_free_sheet_name`, not `next_child_name`).
The rule lives in the session actor (`actor.rs`, `RawWatch`), not in a command:
before each `Execute` it lists, for each marked sheet (`Tree::raw_sheets`, a walk
of workbooks and sheets only, never a column), the imported columns with their
`version()`, x' and formula, as owned data (no `Arc<Tree>` kept, D3). After the
command, if one of them changed or is gone, `absorb_into_last(Rename)` folds the
rename into the entry of the command, **before** `bind_kept_formulas` (a kept
formula waiting for `[Book]Sheet1` binds in the same gesture) and before the
recalculation pass, which never counts: a column's version covers type and
values, so headers, role, display format, order, hidden state and a calculated
column beside are not changes. Inside an open user macro the rename is a plain
`execute` in the macro (invariant 8), so `abort_macro` and an interrupted Stop
give "Raw Data" back; inside an `Import` macro nothing is
watched. `Project::rename` clears the mark, so a sheet renamed by hand is never
renamed again, and the undo of that rename (a tree snapshot, `Rename` is
structural) puts the mark back with the name. A duplicated or pasted sheet loses
the mark; a pasted whole workbook keeps it. `SetSheetRawMark` is sent by
`apply_import` after the `AddColumn`s, inside the `Import` macro.

### Two cell writes, strict and tolerant

`SetCells` refuses a block that does not match the column type
(`CoreError::TypeMismatch`), which is what a caller who knows what it writes
wants — the Python bridge, a script. `SetCellsPromoting` **widens the column**
to `ColumnType::Mixed` instead of refusing: it is the command of grid input,
where typing "n/a" in a column of measurements must produce a text cell, not
an error
([`data-model.md`](data-model.md)).

The choice of path is made at **application time**, never at the call:

| Situation | Delta | Cost |
|---|---|---|
| the block already fits the type | `Cells` | that of `SetCells`, identical |
| the column is already mixed, the block does not fit | `Cells` | same: only the block is converted |
| the column is not mixed and the block does not fit it | `ColumnType` | one column snapshot, like `SetColumnType`, which it contains |

The third path happens only **once per column**: the next tolerant input finds
a column that is already mixed and falls back on the second path. And the
conversion and the write fit in the **same** history entry, so a single
`Ctrl+Z` brings back the type *and* the previous value.

`expected_version` is the optimistic condition: `None` checks nothing (the
behavior of the UI, which has no such discipline); `Some(v)` requires that
`Column::version` still equals exactly `v` **at the time of applying**, never
before — otherwise the command is refused
(`CoreError::ConcurrentModification`) without touching the model or the
history. This is what `stokesforge-script` fills in to close the TOCTOU between
the snapshot a script has read and the command it sends.

This counter also serves the targeted recalculation of formula columns (#193,
[`session.md`](session.md)): the actor recalculates a formula only if the
version of one of its sources has changed. So every data write to a column —
command, undo, redo — must receive a fresh number from the single counter of
the project (`Project::next_column_version`), a column inserted with a number
(`AddColumn`, paste) moves this counter beyond it (`Project::insert_node`), and
a tree restore must bring back only (version, content) pairs that really
coexisted (`restamp_regressed_versions`). A command that wrote cells any other
way would make a stale formula pass for up to date (invariant 11).

## The history is hybrid, and that is a cost decision

Structure and data do not have the same price.

| Nature | What is kept | Why |
|---|---|---|
| **structure** (tree, names, order, add/remove) | two `Arc<Tree>`, `before` and `after` | the tree is persistent: both versions share everything that did not move, keeping both costs one pointer |
| **data** (column content) | a **delta**: old *and* new values of the written cells only | a snapshot would keep the whole column buffer — 8 MB for a million points — at every keystroke |

Two pleasant consequences on the structure side: the `before` tree keeps the
removed nodes, so there is nothing to free explicitly; and a restored node
comes back under its **original identifier**, since `replace_tree` does not
move the allocator back.

### Folding a follow-up into the gesture: `absorb_into_last` (#433)

`History::absorb_into_last(project, command)` applies a command and folds its
entry **into the top entry** of the stack, which keeps its label: the entry
becomes an `Entry::Macro` holding the gesture's entries then the follow-up, so
the label rule of `Entry::Macro` is no longer "always `HistoryLabel::Macro`":
it is the group's label from `end_macro`, or the label of the gesture that was
absorbed into. The actor uses it for the automatic binding of a kept formula
(a column added, a sheet renamed... makes a name resolve): one undo reverts the
gesture and the binding, in reverse order (invariant 8). The footprint is the
union of both, and the byte accounting is rebuilt (`resync_pinned`, the same
fallback as closing a macro). With an open macro or an empty stack it is
`execute_recorded`; `Ok(false)` leaves the top entry as it was; an error too.

### What the hybrid imposes: strict LIFO

Restoring a whole tree overwrites everything written after it. A structural
entry can therefore be undone only once all later entries have been undone —
guaranteed by construction, and **inside a macro the entries are undone
strictly in reverse order of insertion**, whatever their natures. This is what
makes the hybrid hold (invariant 8).

## Two limits, the most constraining wins

A limit counted in **entries** (`DEFAULT_LIMIT` = 100) does not see the pattern
that `tests/memory_pinning.rs` measures: by alternating a structure operation
and a write on the same large column, each structural entry pins a full
version of the buffer that the next write replaces. A hundred renames weigh
nothing; a single workbook deletion weighs hundreds of megabytes.

Hence `byte_limit` (`DEFAULT_BYTE_LIMIT` = 512 MiB), which directly bounds the
payload bytes that the history **alone** keeps alive
(`History::retained_bytes`, always exact through incremental tracking).

Three eviction rules to know, all deliberate:

- **the last remaining entry is never evicted**, even if it alone exceeds the
  limit — otherwise the limit produces exactly the nuisance it tries to avoid:
  nothing left to undo right after the heavy operation;
- eviction **never** touches the redo stack, which is cleared only by the next
  push. A long `redo` branch can therefore keep the total above the cap until
  the next mutation;
- `set_limit`/`set_byte_limit` refuse (`StackNotEmpty`) if a stack is not
  empty: deciding what to evict in the middle of a history does not belong to
  the stack.

## History labels: data, not a sentence

Each entry carries a `HistoryLabel` (`stokesforge-commands/src/label.rs`): an
enumeration — the action and its parameters (`InsertRows { count }`,
`Rename { from, to }`, `SetCells { column: Option<ColumnRef> }`…), plus
`Macro(MacroKind)` for a group, and `Extension { name }` for the write of an extension's result (#616: a macro opened with `History::begin_macro_labelled`, the name is data, shown as is). `Command::label(&Tree)` computes it on the
tree **from before** (the name of a removed node no longer exists afterwards)
and cannot fail: a node not found gives `None`, which the sentence renders in
a generic form. A column is designated by its position (`ColumnRef`, grid
letter), never by its node name.

The crate puts **nothing** into a sentence and does not depend on Fluent:

| Where | Role |
|---|---|
| `stokesforge-commands` | renders the data; `Display` in **English** for logs and the CLI |
| `stokesforge-app-state/src/history_text.rs` | `history_text`: the variant as a sentence, through `tr!` and the `history-*` keys of the `en` catalog, Fluent plurals; exhaustive `match` |
| `stokesforge-app-state/tests/history_text.rs` | the `en` catalog and `Display` say the same thing, variant by variant |

`begin_macro` takes a `MacroKind`, a **closed** enumeration (paste, clear the
selection, graph properties, refresh, import, create a workbook or a sheet, run
a script, delete or move columns): a group is a value that can be compared
(`undo_label ==
Some(HistoryLabel::Macro(MacroKind::Import))`), not a text to reread. A new
group adds a `MacroKind` variant, its `history-macro-*` key and its `Display`
line. The history is not written to the `.stf`
([`persistence.md`](persistence.md)).

### A data command that moves rows rewrites the row references (#307)

`DataDelta::InsertRows` and `DeleteRows` carry `plots: Vec<(NodeId, PlotSpec,
PlotSpec)>` (graph, spec before, spec after): the "row" series
(`row = Some(r)`) whose `y` anchor is in the sheet follow the shift. The
specs are collected before the data mutation, rewritten afterwards by
`Project::set_plot_spec` (invariant 1), and captured at application time
(invariant 8): `revert` puts back the before, `reapply` the after, with no
recomputed inverse and no `Entry::Macro` (the label "Delete N rows" stays). A
broken anchor is ignored; a row inside the deleted range stays as it is (D1
open).

## Macros

`begin_macro` / `end_macro` / `abort_macro` group commands into a single undoable
entry. Nesting is allowed up to `MAX_MACRO_DEPTH` (1000) — a deeper macro is
refused rather than overflowing the call stack.

Note: a macro never prevents the `Project` from being mutated; it **only defers
the history entry**. This is why `save` is refused during an open macro, and
why a macro still open when the actor stops is **aborted, not committed**
([`session.md`](session.md)).

Derived columns (#448). The formula pass of the actor runs outside the stack,
after every command, so replaying a macro's deltas in a row (abort, undo of the
closed macro, redo) meets columns the pass rewrote in between: a block of
another type, a row position past the new end. For a **derived** column (a
formula column, or the output of a calculation) `History` makes it fit on such a
misfit only (retype to the block's type, pad to `at`, or clamp `at` to the
length), through the `Project` primitives that draw a fresh version, so the next
pass rewrites the column. A column that fits takes the exact path, unchanged;
an ordinary column stays exact and the replay still fails on a misfit.
On a misfit of the output of a calculation whose "Recalculate automatically"
box is off, the calculation is marked out of date (`Staleness::Manual`, outside
the history; a `Failed` mark is kept), since nothing reruns it; an automatic
calculation gets no mark.
`abort_macro` always finishes: it reverts every entry, closes the macro, gives
back the redo stack saved at `begin_macro`, and only then returns the first
error. `undo`/`redo` of a closed macro still stop at the first error and leave
the entry where it is. After any such error the actor bumps the revision and
runs the formula pass, since the tree changed (a refusal that touched nothing,
such as `NotInMacro` or `MacroOpen`, does not).

What the identity of the client changes during an open macro — who can run,
close, abort — belongs to the actor and is read in the table of
`stokesforge-session/src/lib.rs`.

## Errors

Model errors come up **as they are** (`CommandError::Core`, transparent): a
command that fails fails for a reason of the core, not for a reason invented
here. The other variants describe only the refusals specific to the stack: open
macro, no macro, non-empty stack, foreign macro, macro too deep.

## What to know before modifying

- Adding a command also means deciding its **nature** (`is_structural`):
  getting it wrong breaks the LIFO invariant without raising anything.
- `tests/no_ui_dependency.rs` lists the allowed dependencies of the crate.
- `tests/undo_random.rs` draws random sequences; `tests/history.rs` holds
  the named cases; `tests/memory_pinning.rs` measures memory pinning.
  On the robustness side: `b5` (macros), `b12` (commands accepted with no
  effect), `b18` (what stays possible while a macro is open), `b21`
  (cost and identity on the write path).

`History::execute_recorded` is `execute` that tells whether an entry has been
stored (`false` for a command accepted but with no effect, rule B5): the actor
uses it so that Stop (#239) undoes only the command it has just executed. It
is not deduced from `len()` before/after (eviction, macro).

**To read**: `stokesforge-commands/src/lib.rs` and `src/history.rs` (heads).

The Object Manager (#81–85) reuses the delta of `SetPlotSpec` through
`Command::EditPlotSpec { graph, spec, kind }`: a replacement as a whole,
with the `PlotEditKind` reason in `HistoryLabel::EditPlotSpec`. Visibility,
renaming, ordering and removal have their `history-plot-*` keys, with no
sentence carried by the actor. The menu and the tree emit the same `Action`.
A stale target, an unchanged rank or an identical value sends no command.
Frame sizes (#394) are part of that spec: Add Layer Beside / Below and Delete
carry their column or row frame in the same `EditPlotSpec` (`AddCell`,
`RemoveCell`: one step, the frames restored by Undo), and `Action::SetFrameSize`
sends one `EditPlotSpec` with `PlotEditKind::ResizeCell` ("Resize Plot Area"). A
legacy graph (no stored frame) is given the frames it is drawn with **in that
same command**, never in a separate step and never at load: any
`SetPlotSpec` / `EditPlotSpec` / `AddGraph` that goes through `AppState::execute`
(or `bridge::set_graph_spec` for `pyst`) carries them, so Undo returns to the
legacy file as it was. The same door freezes the automatic axis ranges (#529): `AppState::freeze_auto_ranges` (`pyst`: `bridge::freeze_ranges`) writes the range drawn now, with the user's margins, into every Auto axis that has data (`stokesforge_render_svg::freeze_auto_ranges`), in the very command of the gesture and so in the same history step; it reads the snapshot, so it does nothing while a recalculation runs (a formula column would give stale values, invariant 11) and the axis freezes at the next command. **Two steps on an add (#529, L5)**: a series added to an existing graph (`AddSeriesToGraph`, `AddRowsToGraph` and its `ConfirmRowDrop`, an analysis result plotted on its graph) that takes the data beyond a written range is followed by a **second** `EditPlotSpec` (`PlotEditKind::WidenRanges`, « Widen Axis Ranges », `AppState::widen_after_add`, `stokesforge_app_state::widen`): only the exceeded side moves, to the automatic bound with the margins; the first Ctrl+Z gives the old ranges back and keeps the series, the second removes it. It is never inside the add's own command and never inside a macro: the analysis macro is closed first, otherwise the widening would join its entry. Nothing exceeded, no step and no message; `pyst` never widens. A new cell (`AddCell`) is framed fresh, so it has nothing to widen. **Load (#529, L4)**: `Request::Load` takes an opaque normaliser built by `AppState::load` (`frame_sizes::freeze_loaded_graphs`) that writes the Auto ranges of the loaded project once, with no history (invariants § 1); the project counts as modified only when a graph was written. The mouse gestures of #394, #405 and #398 (cell boundary, figure edge, layer move) are gone (#426): `Action::SetFrameSizes`, `SetFigureOffsets`, `SetFreeFrame` and `PlotEditKind::PlaceFigure` no longer exist.
`Action::SetGridFrames` (#426) = the whole grid's frame sizes in ONE `EditPlotSpec` (`ResizeCell`, or `ResizeFigure` when the page changes; `Action::FitLayoutToPage` is `FitLayout`).
`Action::SetFreeLayout` (#426) = several frames of a free graph and its page in ONE `EditPlotSpec`: `ResizeLayer` when a frame size changes, else `MoveLayer`, **even when the page grows** (a gesture keeps its own label, #512); the typed Figure size is `Action::SetFreeFigure`, the same step labelled `PlotEditKind::ResizeFigure` ("Resize Figure") when the page size changes; nothing sent on the grid, for a missing layer or when nothing changes; one Undo gives back every frame and the page.
"Figure size",
Left and Top typed in Graph Properties are part of the window's draft and macro.
`AppState::execute` also compares the layouts before and after a `SetPlotSpec` /
`EditPlotSpec` of a Fixed figure and puts `status-figure-grew` in the status bar
when the image grew past the reserve (F1/F2). The Graph Properties size fields edit the draft of the
window, hence the window's single `GraphProperties` macro. In free placement (#398) switching placement (`frame_sizes::set_placement_in_draft`) and the Left / Top / Width / Height fields are part of that draft too, `Action::BringLayerToFront` / `SendLayerToBack` / `SetLayerBackground` (#398) are each one `EditPlotSpec` (`PlotEditKind::BringLayerToFront`, `SendLayerToBack`, `LayerBackground`; nothing sent on the grid or when nothing changes), and Add Layer Beside writes the new layer's frame (`frame_sizes::place_beside`) inside the same `EditPlotSpec(AddCell)`, `Action::ArrangeLayers` (#398, Layout menu) is one `EditPlotSpec` of kind `AlignLayers`, `MatchLayerSize` or `DistributeLayers` (nothing sent on the grid, when nothing moves or for a distribution of fewer than three cells) and `Action::SetLayerPlacement` one of kind `LayerPlacement` (the menu counterpart of the Graph Properties field); a Free spec is never given grid frames (`frame_sizes::is_legacy` is false in Free).
Opening the panel, choosing a content or opening its properties belongs to
the view state; validated changes are undoable.

## Copying objects (#105–106)

`NodeCopy::capture` freezes a subtree without keeping the project or its
allocator. `Command::InsertCopy` recreates it through `Project::insert_copy`,
with new identifiers allocated in the destination. Every kind is copyable by
default: the copy keeps its content and rebuilds its children, with no
allowlist. A failure restores the tree; the identifier counter never moves
back. `DuplicateWorksheet` reuses this atomic primitive and puts the sheet
right after the original, including when unknown kinds are kept in it.

Multiple gestures are grouped by `MacroKind::{PasteObjects,
DuplicateObjects, DeleteObjects, RenameObjects, MoveObjects}` (Project
Manager; a drop between two rows is a `MoveObjects` group made of `SetFolderOrder { manual: true }` then the `Move`s that give the displayed order, #425); moving several columns of a sheet has its own,
`MacroKind::MoveColumns` (#319: a series of `Command::Move` computed by
`stokesforge-app-state::column_move::plan`, index counted **after removal**, a
single `execute` with no macro for one column); an intermediate failure aborts
the whole group. These labels stay data and are not recorded in the `.stf`.

Adding the graphs of an Office document to the project is the group
`MacroKind::AddDocumentGraphs` (#623): one `Command::InsertCopies` per chosen row
(rows cannot share a call, their decoded identifiers collide), then
`Command::SetProjectThemes` and `Command::SetSavedColors` when the rows bring
new entries, so one Undo removes the objects, the themes and the colours
together. A failure aborts the group and leaves the project as it was.

Applying a graph theme to N graphs is the group `MacroKind::ApplyTheme` (#538):
`Action::ApplyTheme` computes, for each graph, the spec the theme gives
(`stokesforge_app_state::theme_apply::themed_spec`), keeps the graphs whose spec
really changes and sends one `Command::SetPlotSpec` per graph inside the group,
so one Undo restores them all. Nothing changes, nothing is pushed (no empty
group). `SetPlotSpec` already fixes the frames of a legacy graph and freezes the
automatic ranges when it executes (`with_fixed_frames`): the theme code does not
redo it. The group is closed in the same call, so it never stays open next to
the Graph Properties macro (`begin_macro` refuses and the error is shown).

What is inside the copy reads the copy (#391): after the node loop,
`insert_copy` renumbers the series of copied graphs (x, y, errors), the formulas
(#321, #403), the calculations (`NodeCopy::calculations`: output columns inside
the subtree, fresh identifier, series, auxiliary and outputs renumbered) and the
transposed sheets (`NodeCopy::transposes`: sheet and source both inside) through
the same map of new identifiers. The renumbering comes **after** the loop,
because a graph may come before the workbook it plots (prefix order). A
reference to a node outside the copy keeps the original in a local copy, for a
graph series and for a remote formula reference; a formula column that reads a
column outside the copy depends on where it lands (#433): pasted into the sheet
it was copied from, in the same project, it reads the same columns (`A+B` stays
`A+B`, no identifier allocated); pasted into another sheet, or from another
project, the reference becomes `#REF`. A folder is therefore copyable like any other node: the Project Manager no longer
refuses it, and one `MacroKind` entry covers the gesture.

The rule covers the whole gesture, not only one subtree (#391, S1). The roots
selected together are captured by `NodeCopy::capture_all` (one `NodeCopy` per
root, but one set of "inside" nodes: a graph never embeds a column of another
root, and a calculation or transposed sheet whose ends sit in different roots
travels with the root that holds its first output or its sheet), and inserted by
`Command::InsertCopies { items: Vec<CopyInsertion> }` / `Project::insert_copies`
with **one** old-to-new identifier map: a copied graph plots the copied
workbook, a formula reads the copied sheet, a calculation links the copies,
whichever root holds each end and whatever the order of the roots. `InsertCopy`
stays for one root and wraps the same function. The hidden workbooks of an
external paste are inserted after all the roots, so that they never take the
name of a pasted root. The app-state sends one command inside the macro (one
history entry, undo and redo whole); the clipboard record keeps its per-root
fields and the reader rebuilds all the roots in one project before capturing
them again.

For cross-project graphs (#107), the copy also carries the frozen
dependencies; `NodeCopy::into_external` enables their insertion in
`InsertCopy`. Hidden workbooks and graphs are created atomically in the same
structural entry, with the references replaced. Columns inside the copied
subtree are never embedded (the graph reads the pasted workbook); a formula or a
calculation that reads outside the copy becomes `#REF`, respectively plain
columns (an external paste is never the "same sheet" case, even when the
identifiers match). Within the same project, the dependencies are not inserted. Revealing
the workbook reuses `SetWindowMeta`, hence its delta and its undo. The system
clipboard carries the calculations and transposed sheets of the copy in two
`#[serde(default)]` fields of `ClipboardRecord` (the `.stf` format is unchanged,
invariant 12).

## Analysis calculations (#181)

`AddCalculation`, `UpdateCalculation` and `RemoveCalculation` are
**structural** commands (tree snapshot): a calculation creates, rewrites or
deletes output columns at the same time as its record, and the undo must give
everything back in one block — one history entry per gesture, like a macro,
without opening one. Labels: `HistoryLabel::AddCalculation(kind)`,
`UpdateCalculation(kind)`, `RemoveCalculation { kind, with_columns }` (the
operation family is data, `OperationKind`).

- **New workbook destination (#631).** `CalculationDraft::destination` names a
  sheet: the output columns are **appended at its end** instead of being
  inserted after the source Y. The application makes that sheet in the group
  `MacroKind::AnalysisToWorkbook` (state `state/analysis_workbook.rs`):
  `AddWorkbook` in the folder of the source workbook, then one `AddColumn` +
  `SetColumnMeta` per copied column (the X, and the inputs ticked: formula
  columns that read their source, `[Book]Sheet!Col`, so they follow it), then
  `AddCalculation`. A failure at any step aborts the group: no workbook is left
  behind. The group nests in `AnalysisToGraph` and `AnalyzeRows`. An
  `UpdateCalculation` keeps writing where the calculation already writes
  (`Tree::calculation_destination`): a new output added by Edit lands after the
  existing outputs. No `.stf` change: an output is a column identifier.
- `RemoveCalculation { with_columns: false }` "detaches": the columns stay,
  ordinary and editable again.
- A column produced by a calculation is **read-only** for the commands on cells,
  on type and on cell deletion (`CoreError::CalculatedColumnReadOnly`,
  `check_writable_cells` and `check_not_calculated`). Only the name, the unit
  and the other metadata (apart from the formula) remain allowed; a
  recalculation whose output would still refuse the result marks the
  calculation `Failed(OutputUnwritable)`.
- The automatic recalculation (`Project::refresh_calculation`, session side)
  does not go through the history: it is a derived update, like the
  recalculation of formulas.

## Linked transposed sheets (#253)

`TransposeRows { source, rows }` creates or completes the linked transposed
sheet (sheet, x' column, "Row N" columns, link) and
`RecalculateTranspose { sheet }` rewrites its linked columns from the source.
Both are **structural**
(tree snapshot: nodes appear, the link is carried by the tree) and atomic — a
refusal (text column, partial x'; no x' at all is the index mode, #493, not a
refusal) restores the tree and pushes nothing.
`SetTransposeAuto { sheet, auto }` (#463) checks or unchecks the box
"Recalculate automatically": structural, one entry, refused when checking
while the source calculates from the sheet (nothing pushed). Likewise
`RecalculateTranspose`, and `TransposeRows` on an existing sheet, are refused
with the same error while the box is checked and the source calculates from the
sheet (#484, `Tree::transpose_loop_refusal`; nothing pushed, an open
`AnalyzeRows` group is aborted by the caller). Following itself
is **not** a command: the session pass writes the linked columns outside the
history, like an analysis pass, so one Ctrl+Z undoes a source edit and the
sheet follows the restored source. A linked column of a followed sheet is
*derived* for a macro replay (`is_derived`, #448): a delta that no longer fits
it is made to fit and the next pass rewrites it.
Labels: `HistoryLabel::TransposeRows`, `RecalculateTranspose`,
`SetTransposeAuto`; group `MacroKind::AnalyzeRows`.

- **A single undoable group**: the analysis gesture on a row opens the
  `AnalyzeRows` group (`state/transpose.rs`), executes `TransposeRows`, then
  opens the analysis window, which is modal: Apply closes the group with the
  calculation, Cancel aborts it and the sheet never existed. A single Ctrl+Z
  undoes sheet, columns, link and calculation.
- A stale and untouched sheet is first brought up to date when it is completed;
  a modified sheet is never overwritten except by `RecalculateTranspose` (the
  interface asks for confirmation first).
- Every write of values goes through `Project::restore_column` / `add_column`:
  a fresh version per column (« Pièges connus » of `CLAUDE.md`).

## Removing a formula (#236)

Clearing the Formula field of a column **also deletes its values**: a
`MacroKind::RemoveFormula` macro (`SetColumnMeta` + `DeleteCells` of the whole
column), a single history entry, which Ctrl+Z gives back at once. All paths
(cleared input, Backspace, paste, several columns) go through
`AppState::set_meta_dropping_formula_data`. The right-click offers "Remove
Formula, Keep Data" (`Action::RemoveFormulaKeepData`), the same macro without
the deletion of values.

## Replacing a correction (#212)

`ReplaceAnalysisData { draft, expected_versions }` replaces in place the Y of a
baseline or of a correction by reference, and adds an immutable
`CorrectionRecord` trace. A structural snapshot keeps values and trace
together: a single Undo removes the gesture, Redo restores it. No calculation
link is kept; the columns stay editable and their graphs follow their new
values. The versions of all the inputs read are required before writing. A
column with a formula or a calculated column is refused.

`RestoreOriginalData { trace }` (#248, structural) gives back to the replaced
columns their original, kept in the hidden workbook of copies: it overwrites
the input made since, and an Undo reverts it. **Always the raw data** (#308): a
column corrected several times keeps the copy of the very first replacement
(`first_original_of`), shared by all its traces; restoring any one of them
gives back this raw data and takes the column out of **all** the traces (a
trace with no remaining column disappears). The copies (frozen reference of a
correction, originals) live in **a single hidden workbook per project**
(`stokesforge-core/src/analysis_store.rs`); a copy is removed with the last
analysis or trace that cites it. All these writes are inside the command that
causes them: undoing brings back the tree, copies included.

The length of Y stays identical. The rows whose X or Y is not finite keep their
original cell; a NaN produced on a valid row (division by zero, reference out
of range) stays visible. Several series sharing Y must produce identical
values: otherwise nothing is written. Each replacement keeps its own trace
(hence its Results row), including after an ordinary input; all share the raw
data of the column. Deleting all its sources removes the trace; undoing their
deletion restores it.
