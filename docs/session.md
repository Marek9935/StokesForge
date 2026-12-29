# Session — the actor and concurrency

`stokesforge-session` makes concrete the decision that holds the whole
foundation together: **the `Project` lives on its own thread**.

The actor holds the `&mut Project` **of the session**. A client has only a frozen
`Arc<Tree>` and can mutate only through `SessionHandle::execute(Command)`.
"No mutation outside a command" is therefore an ownership property **for the
clients of a session**, not a compiler guarantee for all the code. The public
primitives of `stokesforge-core` also serve to *build* a project before
`Session::spawn`, in tests, and in the CLI (which handles a `Project` with a
`History`, without a session). Outside the history **by choice**: the
recalculation of formula columns (`Project::set_length`/`set_values` in the
actor, see below), window geometry and state, view framing.

## The protocol

A **FIFO** request channel (`std::sync::mpsc`, deterministic order). Each
request gets **one** response, on a single-use channel that the client creates
for that request.

The UI and the script thread are two **symmetric** clients: they send requests
and receive immutable snapshots. The UI keeps the last `Snapshot` it received
and paints from it **without a lock**. It knows its snapshot is stale by
comparing the `revision` — a monotonic counter — never by comparing trees with
each other.

```rust
Session::spawn(project, history_limit) -> Session   // starts the thread
session.handle()                       -> SessionHandle  // cloneable, to give to the clients
session.shutdown()                     -> Project        // hands the project back
```

`SessionHandle`: `execute`, `undo`, `redo`, `begin_macro`, `end_macro`,
`abort_macro`, `snapshot`, `save`, `load`, `new_project`.

## What a snapshot carries

```rust
Snapshot { tree: Arc<Tree>, revision, history: HistoryState, epoch }
```

Cloning it is cheap: two `Arc`s and a handful of fields. **The tree is never
copied, only shared.**

The snapshot also carries, outside the tree, `window_geometries` and
`column_widths` (#325, width of sheet columns by `NodeId`), with
`geometry_revision`, the counter shared by these two tables. Setting a width
advances neither `revision` nor the history. Only the geometry table is purged
on mutation. The width table **is not** (Ctrl+Z gives back the deleted column
with its width, invariant 7); saving filters out the dead keys.
`Load` and `NewProject` replace or empty both.
`Request::ResetColumnWidths { columns }` (#330, `SessionHandle::reset_column_widths`)
**removes the keys** of the columns (the default is an application constant,
the session writes nothing). `geometry_revision` advances only if a key was
really removed; neither `revision` nor the history moves.

`HistoryState` gives the UI what it needs for its menus — `can_undo`,
`can_redo`, the two labels, `in_macro` — without exposing the stack.

`epoch` is distinct from `revision` and answers a question that `revision`
cannot settle: **is it still the same project?** It is a counter local to the
actor, never persisted, incremented when a `Load` or `NewProject` succeeds.
Both **also** increment `revision`: it stays monotonic over the whole life of
the session. What it does not say is that the project was replaced; `epoch`,
for its part, has changed. `stokesforge-script` uses it to detect that a handle
designates a `NodeId` of a project that is no longer the one that produced
it — even before looking up that `NodeId` in the tree, where by coincidence it
could designate another object.

## `save`, `load` and `new_project`

`save` and `load` go through `stokesforge-persistence`
([`persistence.md`](persistence.md)).

- `save` writes the current project **without touching** the revision or the
  history;
- `load` **replaces** the current project and **resets the history**
  (`undo`/`redo` become empty again). An old snapshot then has no relation to
  the current tree, including its node identifiers, which restart from the
  value persisted in the file.

`new_project` replaces the project with an empty `Project1`, with no undoable
entry. Like `load`, it empties the history and the geometries, and advances the
revision, the epoch and the geometry revision. The confirmation belongs to the
application, not to the actor.

All three are refused while a macro is open. On failure, neither the project
nor the history is modified.

## An open macro, and the identity of the sender

Each `SessionHandle` carries a stable identity (`ClientId`, private to the
crate). Two `.clone()`s of the same handle remain **the same** sender — a script
that clones its handle for a thread stays "itself". Two **independent** calls to
`Session::handle()` are two **distinct** senders, even in the same process.
`SessionHandle::with_new_identity()` gives a handle to the same session with a
**new** identity. This is what the detached windows and the script engine use, so
that their writes are refused (`ForeignMacro`) while a macro is open by the
interface — instead of being absorbed into it and then undone with it (issue #21).
A detached window shares the application's single `AppState` (#475, L2): it owns
a handle with its own identity (`AppState::new_session_identity`) and the shell
puts it into the state for the length of the window's paint only
(`AppState::replace_session_identity`, paired with a guard that gives the
previous one back, even on a panic); the actions a window returns are dispatched
with the main identity.

This identity exists for a precise reason: without it, one client's work leaked
into another's macro, and an `abort_macro` could silently undo someone else's
already approved work.

| Request | During an open macro |
|---|---|
| `Execute` | **refused** (`ForeignMacro`) if the sender is not the owner; otherwise absorbed into the macro |
| `ExtensionWrite` (#616) | refused for **anyone** (`ExtensionWriteError::Busy`): it opens a macro of its own, which cannot nest in another's, and an owner's own macro is not a place for an extension's result either |
| `Undo` / `Redo` | refused for **anyone** (`MacroOpen`) — undoing during a macro, one's own or another's, would leave an inconsistent state |
| `BeginMacro` | **refused** if a macro is already open by an *other* sender; the same sender can nest its own |
| `EndMacro` | **refused** if the sender is not the owner (`NotInMacro` stays reserved for the case where no macro is open) |
| `AbortMacro` | **refused** if the sender is not the owner |
| `Save` / `Load` / `NewProject` | refused for anyone — writing the intermediate state of a macro that someone could still abort stays forbidden to all |
| `Snapshot` | always served: pure read |
| `Shutdown` | undoes (rather than commits) any macro still open, level by level |

An entry that is still open (cell, header, note, a rename, a graph text editor)
never joins the Properties macro (#533, an application rule on top of the
sender identity): opening Properties (or a shape edit) first commits every open
entry as its own undo step, a refused value staying open; while the macro is
open nothing commits an entry (`commit_open_entries` does nothing); the root
pass dispatches the actions that open the macro last, so a rename pushed in the
same frame lands before it; and the cross of the main window only flashes the
open dialog (`AppState::open_dialog`, checked in `logic`), as in most
applications, so nothing quits in the middle of the macro. Cancel of Properties
therefore never rolls back what the user typed.

The last point deserves detail: a macro never prevents `Project` from being
mutated — it only **defers the history entry**. Without a guard, a `Shutdown`
returned the project with these mutations **silently committed**, without them
ever having become an undoable entry. A macro left open at shutdown is therefore
now undone.

The full table, with what it fixes and why, is at the top of
`stokesforge-session/src/lib.rs`.

## Two invariants held by construction

1. **The actor never touches Python.** This crate depends on no Python crate,
   and `tests/no_ui_dependency.rs` forces a conscious decision for any new
   dependency. This is the third pillar of invariant 9: without it, the mutual
   blocking between the GIL and the actor would be structural.
2. **No non-`Send` object crosses the channel.** Requests and responses are
   pure Rust, `Send + 'static` — checked by a compile-time assertion
   (`assert_send`).

## A third client: the server thread (#475)

Besides the interface thread and the script thread, the application's server thread
(`stokesforge-app/src/app/server.rs`) holds a clone of the interface's `SessionHandle`. It calls `save` for the
autosave (the interface's own sender: `save` only reads, creates no history entry), `snapshot` and
`recalc_running` when it collects a recalculation, `actor_alive`. It executes commands only to apply
a finished import: one `Import` macro of ordinary undoable commands, one history entry, with the
application lock released, on a handle with `with_new_identity()` like a script's (#21). While that
macro is open, a write of the interface is refused with `MacroOpen` and shown by the usual
refusal path (the same message and status band as a write during a script), so it never joins the
Import entry and Ctrl+Z of the import leaves later edits alone. `AppState::can_new_project` and a
second import refuse meanwhile, and the autosave waits (its `save` reads `MacroOpen` as "busy"). Its
requests wait for the actor like the interface's: a long recalculation delays them, and it
holds no lock on the application state while it waits for the autosave write. The detached windows are not session clients of their own: each one locks the application in its own pass and uses the interface's handle (the detached workbook and the panels under their own sender identity, #21).

## The principle that governs refusals

Everything a client knows about the project is a **potentially stale** copy.
So: every assumption must travel in the request and be checked by the actor
**at the moment of applying it**, never before.

This is the same principle as `Command::SetCells { expected_version }`
([`commands-and-history.md`](commands-and-history.md)): check nothing on
the client side, check everything on the actor side.

## Recalculation of formula columns (#193)

After each successful `Execute`, `Undo`, `Redo`, `AbortMacro` and after each
`Load`, the actor goes over the formula columns (`src/recalc.rs`). It
**rewrites** only those for which some data of the computation has changed since
their last computation. For each one it keeps a *fingerprint* — the stored
formula (text and column identifiers, #321), the version of each column read
from the sheet it must be in (or its absence: deleted, moved to another sheet,
or its sheet gone), the length of the result (the longest column read row by row, own or remote),
the version of the column itself, the outcome (computed, unreadable, caught in a cycle) — and compares it with the
current state. An unrelated
command (a curve color, a folder) therefore rewrites no column; modifying A
rewrites only what reads A, then, through the version of what has just been
rewritten, what reads that in turn. A column that is recomputed to the **same**
type and values (bit for bit) is not written at all, so it keeps its version
(#439): the version says "same content", the count of formula columns evaluated
(`Snapshot::formula_evaluations`) says "recomputed".

**Across sheets and workbooks (#403).** A formula may read a column of another
sheet or workbook (`max(Sheet3!B)`, `at([Book2]Sheet5!B, 340)`): the pass
orders the formula columns of the **whole project** in one dependency order (a
sheet is no longer processed alone), and the fingerprint holds the remote
column, its paired X and their membership in the sheet they must be in. The
formula stores the sheet identifier of a remote column; the workbook is read
from the tree, so moving the sheet changes the displayed prefix, not the
values. A loop across sheets is a `FormulaError::Cycle` (cells empty, never a
hang): `pyst` refuses it at input (`Tree::formula_for_entry`), the
interface field and a paste keep it uncomputed and frames the Formula cell
(`Tree::formula_keeping`, #433), as does a file that already holds one. An
unreadable or blocked formula leaves **empty** cells (no `---`, which stays for a
failed calculation): the frame says why. A remote
column read by a column function (`max(Sheet3!B)`, `at(Sheet3!B, 340)`) does
not lengthen the result; a remote column **read row by row** (`Sheet3!B - 1`,
`Sheet3!B`, `max(Sheet3!B, C)`, #556) does, like an own column (below).

**Result length (#194, #556).** A formula column has the length of the longest of the
columns it reads **row by row**, in its own sheet or in another (`Formula::row_wise_remotes`
names the remote ones: those reached anywhere in the expression, the arguments of a column
function included, but never the column a column function reads nor its X); beyond the length
of a shorter column, the row is an empty cell (`---`). A remote column of a followed transposed
sheet may widen the result, with no cap. When
it reads no column — constant, unreadable formula, caught in a cycle — it takes
the length of the longest **ordinary** column (without a formula) of the sheet,
never that of another formula column. A formula that names no column of its own
sheet (a constant, or whole-column functions of other sheets only) has at least
one row, so a sheet holding only such formulas is not empty (#433); a formula
that names a column of its own sheet, even one gone to `#REF`, gets no floor.
An unreadable formula or one caught in a cycle keeps the ordinary length. A formula therefore does not grow with a
column it does not read, nor with another formula, and becomes short again when
the growth of its source is undone.

| | |
|---|---|
| where the memo lives | in the actor, next to the `Project` (`Recalculator`): neither history nor `.stf` |
| followed transposed sheets (#463) | the pass has a follow step (`run_follows`) between the formulas and the calculations, inside the same rounds: a checked sheet catches up with its source by content, outside the history; `follow_hold` keeps a sheet that was out of date in the file as it is until its source really changes |
| what empties it | `Load` (the values of a file are not taken on trust, except that analysis calculations are trusted on the first pass after it, #316; a transposed link over a formula column stays up to date because the pass keeps the version of a column recomputed to the same content, #439) and `NewProject` |
| the economy witness | `Snapshot::formula_evaluations`: monotonic count of the formula columns the passes computed (one per column the pass decided to compute, a `NaN` block of a cycle or unreadable formula included; none for a clean one). The versions cannot play that part since #439 |
| what it rests on | the versions doctrine: a number never designates two contents of the same column (type + values, not the metadata) |
| the oracle | `FormulaRecalc::Full`, the full recalculation from before #193, through `Session::spawn_with_recalc` — never in production |
| what holds it | `tests/recalc_targeted.rs` (one named case per component, with witness) and `stokesforge-robustness` `b22` and `b23` (two twin sessions, same trees at each step; `b23` draws the structural gestures) |

### Binding a kept formula (#433)

A formula the field kept because a column or a sheet it names was missing is
bound by the actor when a gesture makes that name resolve (a column added or
moved in, a sheet or workbook renamed, a duplicate deleted, a paste...). In the
`Execute` branch, once `execute_recorded` returned `recorded == true`, **before**
the reply and before the pass, `bind_kept_formulas` asks
`Tree::next_binding` and writes each binding with `History::absorb_into_last`:
the binding is part of the gesture's history entry, so Stop undoes both (and
`BoundReport::retract` takes the report back), undo unbinds, redo replays.
`Undo`, `Redo` and `AbortMacro` never bind (the state they restore was scanned).
A `Load` scans the loaded tree with the direct primitives, before
`run_after_load` (the history is cleared, nothing is undoable). The snapshot
carries `bound: Arc<BoundReport>` (`count`, monotonic; `recent`, the last 32
columns): the application says which column the formula now reads once per
count it has not seen (`status-formula-now-reads`). Rule and fixed point:
[`invariants.md`](invariants.md), §1 and §11. A client on an older snapshot can
overwrite a binding with a `SetColumnMeta`; the next command binds again.

### Interruptible recalculation (#239)

`SessionHandle::execute_interruptible` answers as soon as the command is
applied, then recalculates the formulas in a way that can be stopped; `execute`
stays blocking from end to end (scripts, CLI, tests). Only `AppState::execute`
uses it.

| Piece | Role |
|---|---|
| `gauge.rs` (`RecalcGauge`) | the only shared state **outside the FIFO channel**: number of the running recalculation, Stop flag, "done" condition. During a recalculation the actor no longer reads its requests: a Stop or a snapshot sent through the channel would wait for the end |
| `SessionHandle::actor_alive` (#310) | is the actor thread still running? A `Drop` guard in `actor::run` calls `RecalcGauge::abandon` when the loop exits, **panic included**: `running` goes back to `None` (no more everlasting recalculation indicator), the waits are woken, `actor_alive` becomes false. The model, for its part, is lost with the thread: the application writes a backup copy of the last snapshot (`stokesforge-app-state::recovery`) and announces the death with a blocking dialog (`AlertKind::SessionLost`). Autosave (#317) also goes through the actor: `SessionHandle::save` to the process's recovery location, with no history entry and no revision change, refused during a macro (the application then skips the deadline) |
| `SessionHandle::recalc_running`, `wait_recalc`, `stop_recalc(id)`, `take_recalc_end` | read and write the gauge, without the actor, so never blocking |
| `Recalculator::run_interruptible` | checks for the stop between two sheets, two columns, two computations, two rounds — never in the middle of a column. An interrupted pass leaves a consistent state: the columns written are in the memo, the others will be seen as stale |
| Stop | `history.undo` (like Ctrl+Z: the command stays redoable) then a normal full recalculation; `RecalcEnd::Stopped`. Only if the command stored an entry (`History::execute_recorded`): a command with no effect stores none, so Stop then undoes **nothing** (never the previous action) and the recalculation completes (`Done`). In a macro the undo is refused: the command stays, the recalculation completes (`Done`) |

The number prevents a late Stop from stopping the next recalculation. The
revision returned by `execute_interruptible` is the one from before
recalculation; **the end of the recalculation adds one** (the formulas change
under the same revision, and a rendering cache indexed by revision would stay
stale). The other requests (`undo`, `save`, `snapshot`…) always wait for the end
of the recalculation: on the interface side, `AppState::refresh` skips the
snapshot while a recalculation is running. `Execute` and the extension's write are the interruptible requests;
`Undo`, `Redo`, `Load` recalculate in one block.

The rule not to break: **any data that enters the computation of a formula
enters its fingerprint**. A computation that read one more piece of data
without adding it there would display a wrong value without an error. A hidden
input counts: `at(B, 340)`, `integral(B)` and the range forms read the X column
paired with `B` by the rule of the plot (#402), which the text does not name.
The formula's **inputs** are the columns it names plus those X
(`compose::paired_x_columns`): one set for the dependency order, the fingerprint
(`Outcome::Evaluated::paired_x`: identifier and version of the X), the loops
through a calculation and the evaluation. The tests
to write when the mechanism is extended (new formula function, cross-sheet
reference #186, recalculated analyses #184):
[`tests.md`](tests.md), "Targeted recalculation".

## An extension's write (#616)

`SessionHandle::apply_extension_write(ExtensionWrite)` (`src/extension_write.rs`)
is the one request through which an extension's declared result reaches the
model. The extension read columns at the start of its gesture; what it assumed
travels in the request and is checked by the actor at the moment of applying,
**before any write**, so a refusal changes neither the model, nor the history,
nor a version. In this order: `Busy` (any macro open, whoever owns it), `StaleEpoch`
(the project was replaced), `StaleRead` (a column read changed, or is gone; then
a row read no longer holds the values it held, `column` naming its worksheet),
`Unseen` (a written or annotated column was not among the reads), `NotASheet`
(a target that is not a sheet, or a sheet of the hidden workbook of analysis
copies), `NotWritable` (formula, analysis output, mixed column, not a column),
`Shortening` (fewer rows than the column has; longer extends it), `NonFinite`
(a NaN or infinite note number). The first one met is the one returned.

**Rows (#767).** `ExtensionWrite::rows` (`ExtensionRow`: worksheet, row,
values read, optional notes) are checked by **value** (`read_row`), so an edit of
another row refuses nothing. The macro starts with one `TransposeRows` per
worksheet (the linked sheet is created or reused, and refreshed when stale and
unedited). The "Row N" column must then hold the values read, else
`StaleRead` aborts the macro (a column edited by hand is kept by the
transposition: an extension reads it as any other column). A new column targets that sheet with `NewColumnSheet::RowsOf`, and a
row's notes go on its "Row N" column. Its refusals (text, missing x', a loop with
a followed sheet) abort the macro. One undo takes the sheet with the result.

The write itself is one macro labelled `HistoryLabel::Extension { name }` made of
existing commands only (invariant 1): `TransposeRows`, `AddColumn` (the declared name goes to the
long name, the short name is the automatic letter, role Y, the notes ride inside
its `Column`), `SetCells` with `expected_version`, `SetColumnMeta` for the notes
of an existing column. The renaming of an untouched import sheet and the binding
of kept formulas fold into the same entry. A request with nothing to write is
accepted and leaves no entry and no recalculation.

The reply leaves as soon as the entry is closed (like `execute_interruptible`);
the formulas are then recalculated **once**, with the gauge, so the interface
can show the indicator and Stop. Stop undoes the **whole** entry, notes
included. A panic while applying aborts the macro and answers `Panicked`; a panic
in the recalculation keeps the entry, recomputes everything from scratch and
frees the gauge; the actor survives both. The notes of an extension about a
column (`ColumnMeta::extension_notes`) draw no version and enter no fingerprint.

**Follow-up (#617).** `ExtensionWrite::follow_up` is an optional `FollowUp`: an
`Arc` closure `Fn(&Tree, &[NodeId] created) -> Vec<Command>`, built by the
application state (never from a Python object). It runs on the actor, inside the
macro, **after** the columns are written (so it sees them and their
identifiers) and before the rename and the binding of kept formulas. Its
commands (plot the result, hide the source, rescale) land in the **same history
entry**: one Ctrl+Z undoes data and graphs together. Only `EditPlotSpec` and
`SetPlotSpec` are accepted, else `ExtensionWriteError::FollowUpRefused` and the
macro is aborted; a command that fails aborts everything too, and a panic of the
closure is `Panicked` (it runs inside the same `catch_unwind`). The session
keeps no rendering dependency: freezing an axis is computed by the caller when
it builds the closure. Two follow-ups are equal only if they are the same
closure (`Arc::ptr_eq`), so a write stays `Clone` for the client's retries. A
write with nothing to write (no operation) skips the follow-up.

Known limit: a `SetColumnMeta` built from an older snapshot (Properties, `pyst`)
replaces the whole meta, notes included, and can wipe notes written since.
After a Ctrl+Z the data entries draw fresh versions, so a write prepared before
may meet a false `StaleRead`: the client retries (at most twice).

On the interface side (T9), `AppState::refresh` skips the snapshot while **any**
recalculation runs, and `poll_recalc` adopts one that another client started
(and collects the end of one that began and ended between two polls), so a
foreign recalculation never freezes the interface.

## What to know before modifying

- Adding a request means deciding its row in the table above. A mutating
  request that is not listed there is a hole.
- `tests/session.rs` carries the named cases; on the robustness side, `b6`
  (concurrency between clients), `b18` (what stays possible while a macro is
  open) and `b22`, `b23` (targeted recalculation against full recalculation).
- A request that replaces the project must empty the recalculation memo
  (`Recalculator::forget`), like `Load` and `NewProject`.

**To read**: `stokesforge-session/src/lib.rs` (the top, and its table), `src/actor.rs`,
`src/recalc.rs`, `src/gauge.rs`, `src/snapshot.rs`.

The caller is the client of `stokesforge-extensions` (`client.rs`), which holds a
handle made by `SessionHandle::with_new_identity` and applies the retry rules: it
stamps the request with the epoch and the column versions **of the gesture start**
and never re-stamps it, so a commit that comes back after a `Load` meets
`StaleEpoch` and leaves the new project untouched; `Busy` waits and retries with
only the latest result kept; `StaleRead` recomputes with fresh data, at most
twice, then reports the error. `tests/session.rs` of that crate runs it against a
real session.
