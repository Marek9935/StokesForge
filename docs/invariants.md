# Invariants

The rules we do not break. Each one is here because it crosses several
crates — so no module comment can enforce it alone.

The column that matters is the last one: **what holds it**. A rule held by the
compiler or by a test needs no one to think about it; a rule held by review
gets lost.

| # | Rule | What holds it |
|---|---|---|
| 1 | No model mutation outside a command, for the clients of a session | ownership: the actor holds the `&mut Project` of the session (construction, tests and the CLI go through the primitives of `core`); review for a mutating `pub` method added to `core` (no test) |
| 2 | No UI dependency under `stokesforge-session`, nor in the application state (`stokesforge-app-state`, #263) | `tests/no_ui_dependency.rs`, one allowlist per crate |
| 3 | `stokesforge-plot` knows no renderer | its only dependency is `stokesforge-id` |
| 4 | A single source of text measurement | `stokesforge-render/tests/measurement.rs` + the agreement test |
| 5 | A plot feature does not enter a single backend | `stokesforge-render` is generic over `DrawingBackend` |
| 6 | *Feathering* does not enter the cache key | `stokesforge-render-egui/tests/feathering.rs` |
| 7 | Identifiers never reused | the allocator lives outside the tree, in `Project` |
| 8 | Strict LIFO on the history stack | the structure of `History`, checked by `tests/history.rs` |
| 9 | No Python in the application process | an architecture test: no `pyo3` or `numpy` in the workspace resolution; the script crate's dependencies are an allowlist (invariant 2) |
| 10 | A data defect degrades, it does not crash | first-class states, not errors |
| 11 | A targeted recalculation gives exactly the full recalculation | the fingerprint contains every piece of data of the calculation; `b22` and `b23` (twin oracle) and `stokesforge-session/tests/recalc_targeted.rs` |
| 12 | A `.stf` file written by V1 can be read back up to V3, and an older version refuses a file of a newer format (number). Same for the graph payload a figure carries (#576), with its own envelope number | `version::decode_body` (one arm per version), the witness files (`stokesforge-persistence/tests/witness_files.rs`), `UnsupportedVersion`; `graph_payload::PAYLOAD_VERSION`, `tests/graph_payload.rs` and its witness figures, `GraphPayloadError::NewerVersion` |

---

## 1. No model mutation outside a command

`stokesforge-core::Project` is the only public facade for mutating the model,
and all its methods take `&mut self`. The actor of `stokesforge-session` holds
the `&mut Project` **of the session**: a client has only a frozen `Arc<Tree>`.

So the rule is not a convention to watch but a property of ownership. To
mutate, one must go through `SessionHandle::execute(Command)`, and therefore
through the history stack — and so be undoable.

Corollary: adding a mutating `pub` method to `stokesforge-core` without a
matching command in `stokesforge-commands` opens a non-undoable write path.
`stokesforge-arch-guard/tests/core_mutation.rs` holds it: it lists every
`pub fn …(&mut self` of `stokesforge-core/src` against a frozen, reviewed list,
exact both ways, so a new one fails until its command exists and it is listed.
Not seen: a free `pub fn f(tree: &mut Tree)` and a `pub(crate)` method (review).
`b21` measures the cost and identity on the write path, not this corollary.

A second load exception (#529): `Request::Load` may carry an opaque **normaliser**
(`SessionHandle::load_normalised`, a closure built by the application state, so the
session keeps no rendering dependency). It runs once, over the project just loaded,
**after** the recalculation of the formula columns (so the ranges it writes read
the values of the recalculation, invariant 11, not the cache of the file) and before
the reply, with the direct primitives of `core` and no history: the application
writes the automatic axis ranges of an older file (`frame_sizes::freeze_loaded_graphs`).
Plain `load` (robustness, session tests, the CLI) normalises nothing. `FORMAT_VERSION`
does not move.

One follow-up written by the actor stays inside the rule: the **binding of a kept
formula** (#433, Q3). A formula the field kept because a column or a sheet it
names did not exist is bound by the actor as soon as a gesture makes the name
resolve. The binding is a `SetColumnMeta` command, folded into the history
entry of that gesture (`History::absorb_into_last`, or a plain recorded command
inside an open macro): one undo takes the gesture and the binding, redo
replays the recorded entry, and a Stop undoes both. Nothing is written outside
a command. The one exception is the scan that follows a **file load**: the
history has just been cleared and nothing is installed yet, so it uses the
direct primitives of `core`, like `orient_graphs` (the same status as the
recalculation).

A third follow-up inside the rule (#616): the write of an extension's result is
**one request** (`SessionHandle::apply_extension_write`) that the actor turns
into one macro labelled `HistoryLabel::Extension` made of existing commands
(`AddColumn`, `SetCells`, `SetColumnMeta`), checked before the first write. The
notes of an extension about a column go through `SetColumnMeta` too: no
direct primitive. The plot, hide and rescale steps that go with a result (#617)
ride in the same entry as a `FollowUp` closure whose commands are restricted to
`EditPlotSpec` and `SetPlotSpec`; the values an extension **previews** while a
setting is dragged never enter the model: `Tree::previewed` builds a tree for
drawing only (`docs/rendering.md`).

**To read**: `stokesforge-core/src/project.rs` (head), `stokesforge-session/src/lib.rs`
(head).

## 2. No UI dependency under `stokesforge-session`

Rather than guess what "a UI dependency" is, each crate of the foundation
carries a `tests/no_ui_dependency.rs` that **lists the allowed dependencies**
and reads its own `Cargo.toml`. Every addition must be added to the list
explicitly: the decision becomes conscious instead of slipping in through a
`use`.

Crates guarded this way: `stokesforge-core`, `stokesforge-plot`, `stokesforge-commands`,
`stokesforge-persistence`, `stokesforge-session`, `stokesforge-script`, `stokesforge-import`,
`stokesforge-importer`, `stokesforge-clipboard`, `stokesforge-analysis`,
`stokesforge-extensions` (#616: the process of an extension; no UI, no Python, no `egui`) and
`stokesforge-app-state` (#263: the application state, its texts and its errors
put into sentences; neither `egui`, nor `eframe`, nor `winit`, nor `stokesforge-clipboard`
which pulls it in — the allowlist refuses them, and the compiler replaces the
text guard of #255). The
reading of the manifest is **shared** (`stokesforge-arch-guard`): normal,
build, conditional (`[target.…]`), optional and renamed dependencies
(`package = …`, judged on their real name); `dev-dependencies` are out of
scope (test tooling). Its negative witnesses live in this crate.

`stokesforge-render-svg` carries the same test
(`tests/no_ui_dependency.rs`): it must see neither `egui`, nor `eframe`, nor `winit` —
this is what makes **rendering testable without a graphical server**, and so in
continuous integration.

## 3. `stokesforge-plot` knows no renderer

A `PlotSpec` says *what to plot*, never *how*. Its only dependency is
`stokesforge-id`: no `plotters`, no `egui`, no `typst`, no `serde`
(persistence has its own transport types and does the conversion itself).

Concrete consequence, and this is the reason for the rule: the vocabulary of
the spec is its own. No `'o'`, no `linestyle='--'`, no
`PenStyle` — named enumerations, whose translation table lives in the
renderer. The equivalent layer of the Python version survived a complete change
of renderer without a line moving.

**To read**: `stokesforge-plot/src/lib.rs` and `src/style.rs` (heads).

## 4. A single source of text measurement

This is the **only place in the work package where a bug is silent**, and this
is what justifies the weight we put on it.

Everything that answers "how much room does this string take?" goes through
`stokesforge_render::text`, whichever backend asks the question. What is shared
is the `epaint::FontDefinitions` — not the `epaint::Fonts` instance, which is
neither `Clone` nor usable through `&self` anyway. The danger is not "two
instances", it is "two sets of fonts".

The precise trap to know: `plotters` is taken **without its fonts**
(`default-features = false`). A `DrawingBackend` that does not override
`draw_text` **panics** at the first tick; one that does not override
`estimate_text_size` measures the text by its **number of UTF-8 bytes** — "λ"
counts as 2, "111" measures like "WWW" — and signals nothing. The margins
reserved for labels would be wrong, so the plot area would differ from the one
on screen: the exported figure would not be the figure seen.

Two known blind spots, both handled: Plotters' `configure_series_labels` and
`MultiLineText` measure the text **themselves**, through
`FontData::estimate_layout`, hence through the naive heuristic — never through
`estimate_text_size`. This is the precise reason why the legend is
written by hand in `stokesforge_render::legend`.

Two engines measure, each for one role, never for the same text:
`epaint` (through `stokesforge_render::text`) for the ticks, Typst
(`stokesforge_render::formula`) for the titles, axis titles and the legend (issue
#32). The role is decided **once**, by the pipeline, in the text style
(`formula::rich_style`); both backends switch on `formula::is_rich`
in `estimate_text_size` **and** in `draw_text` — a measurement by one engine and
a drawing by the other would be the same silent defect. The only case where a
rich text is measured by `epaint` is its fallback when it does not compile
(invariant 10), and the fallback then applies to the measurement as well as to
the drawing.

Three tests hold the rule, and the third is the one without which the other two
would prove nothing:

- `stokesforge-render/tests/measurement.rs`: two measurers measure identically; the
  measurement does not depend on `pixels_per_point`; and it is **different**
  from the naive heuristic — the witness, without which two equally wrong
  paths would pass;
- `stokesforge-render-egui/tests/agreement.rs`: the same figure, screen against
  SVG, all primitives compared to the whole pixel, plus two families of
  witnesses;
- `stokesforge-render-egui/tests/shapes.rs`: the anchoring conventions specific
  to each backend, which the agreement test cannot compare directly.

**To read**: `stokesforge-render/src/text.rs` (head), then
`stokesforge-render-svg/src/backend.rs` (head) for the trap seen from the
export side.

## 5. A plot feature does not enter a single backend

The Plotters pipeline is written **once**, generic over
`DB: DrawingBackend` (`stokesforge_render::pipeline`). The two backends now
differ only in how they put pixels down.

A test can note a disagreement; it cannot prevent one from arising. If each
backend called its own `ChartBuilder`, the slightest divergence in margin,
font size or call order would become a disagreement to find afterwards.

A single exception lives today: `stokesforge-render-egui::feathering`. It
is not a breach — `TessellationOptions` is a setting of the egui stack,
downstream of the collection of `Shape`s, and an SVG triangulates nothing.
There is literally nothing to put on the other side.

## 6. *Feathering* does not enter the cache key

Cutting the anti-aliasing fringe changes the **tessellation**, not the `Shape`s —
and tessellation happens at every frame anyway. Adding a term to the key
`(revision, rect, pixels_per_point, view_generation)` would rebuild the whole
figure at every button press, that is, pay dearly at exactly the moment we
wanted to lighten (the lever is worth 78% of the tessellation cost, measured).

Compare with `view_generation`, which **must** be in it: a zoom changes the
plotted geometry, not only its finish.

Locked by `stokesforge-render-egui/tests/feathering.rs`.

## 7. Identifiers never reused

A `NodeId` is a monotonic counter, never reassigned over the whole life of a
project, **reload included**. The allocator lives in `Project`, **outside the
tree**, precisely so that an undo that restores an old tree
(`replace_tree`) does not move it back — otherwise two nodes could
carry the same identifier.

At the `u64::MAX` boundary, `IdAllocator::next` **refuses** (`checked_add`)
rather than overflowing or moving back. And `stokesforge_persistence::load` refuses from
the read any identifier beyond `MAX_NODE_ID` (10¹²): very far from
`u64::MAX`, but early enough that a forged file cannot lead to a project
unusable in memory.

## 8. Strict LIFO on the history stack

The history is hybrid: **structure** is kept by tree snapshots, **data** by
deltas ([`commands-and-history.md`](commands-and-history.md)).
From this asymmetry follows a non-negotiable constraint: restoring a whole tree
overwrites everything written after it, so a structural entry
can be undone only once all later entries have been undone.

The stack guarantees it by construction, and **inside a macro the entries are
undone strictly in reverse order of insertion**, whatever their
natures. This is what makes the hybrid hold.

A formula pass runs outside the stack, so a macro's entries replayed in a row
meet derived columns that no longer fit their deltas; a derived column is made
to fit and the next pass rewrites it, while ordinary columns stay exact
(#448).

## 9. No Python in the application process

Two rules:

1. the application and every crate it links contain **no CPython and no
   binding to it**: no `pyo3`, no `numpy`, no `python` feature, no
   `PYO3_CONFIG_FILE`. Whatever Python runs (the console, a script file, an
   extension) runs in a **separate process**, started by
   `stokesforge-extensions::launch`, on a Python that StokesForge's own uv
   installed (#638, #639);
2. the actor never talks to Python: `stokesforge-session` knows no Python
   type. A script's operation reaches it as an ordinary request made by the
   host side of `stokesforge-script`, which decodes the JSON of a `call` coming
   from the runner process; the answer goes back as a `reply`.

The hidden path these rules close: a Python object (or the GIL it needs)
reachable from the actor thread. The older form of this invariant (an embedded
interpreter, `Python::detach`, PyO3's `Ungil` marker holding it at compile time)
is gone with the embedded interpreter: with the process boundary there is no
GIL to deadlock on. What the boundary costs in exchange, and what a crash of
the runner does (the run's undo group is aborted), is in
[`python-and-scripting.md`](python-and-scripting.md).

The guard: an architecture test of `stokesforge-script`
(`stokesforge-arch-guard/tests/no_python_binding.rs`, which reads `Cargo.lock`) that fails if `pyo3` or
`numpy` appears in the workspace resolution, and the allowlist of
`stokesforge-script`'s dependencies of invariant 2 (`stokesforge-extensions`,
`serde`, `serde_json`, plus the model crates).

## 10. A data defect degrades, it does not crash

The same policy, applied everywhere a piece of data can be missing, unknown
or invalid. It is worth stating once because it comes back in
four similar forms:

| Situation | What happens |
|---|---|
| a series references a deleted column | `ResolvedSeries` still exists, `broken()` true, plotted in grey and annotated in the legend |
| an unknown enumeration variant in a `.stf` | captured as is in a `RawVariant`; the loss is bounded to this node (or this series), not to the file — **including under a sheet or a workbook**, which `accepts_child` accepts for this precise reason |
| a title, an axis title or a legend entry that does not compile in Typst | the raw text, `$…$` included, is displayed as is by `epaint` (the only case where a rich text is not composed by Typst); the graph does not disappear |
| a value outside the domain of an axis scale (`AxisTransform::accepts`, `ScaleDomain`): `Log`, `Ln`, `Log2` zero and negatives; `Reciprocal` 0; `OffsetReciprocal` -offset; `Probability`, `Probit`, `Logit` 0, 1 and everything outside (0, 1); `Linear` only the non-finite | not drawn, as a `NaN`; the framing ignores it; any Type picked in Graph Properties puts the axis back on Auto (#684, generalising #655 and #656; `pyst` `set_graph` leaves the ranges as the script gives them); the renderer **counts** it as hidden (`Prepared::hidden`, `DrawnPanel::hidden_points`, `DrawnPlot::hidden_points`, `stokesforge_render_svg::hidden_points`; #684) and a gesture that raises the count says so (orange status line `status-points-hidden`, note under Type in Graph Properties, a `UserWarning` from `pyst.plot` / `pyst.set_graph`); a `NaN`, an empty cell or a broken series is not counted; with no value or one value left in the domain the Auto framing is the scale's usual range (fractions 1 %..99 %, a decade or a power around the value, a reciprocal half to double the value) |
| a reference line (`AxisSpec::reference_lines`) at a value the axis scale cannot place, or outside the visible range, or non-finite | not drawn (never a panic, never outside the frame); the row stays in Graph Properties, greyed; the framing ignores it |
| data on the far side of the pole of a reciprocal axis (`AxisScale::is_one_sided`) | Auto frames the positive side (the negative one if it has the only data); the other side is clipped, not drawn through infinity; a typed range across the pole is refused; zoom and pan stop at the pole (`scale::confine`); it is counted as hidden like an out-of-domain value (#684), whatever the range, since a range lies on one side of the pole; a point beyond a range on the shown side is not counted |
| a non-finite `AxisSpec::scale_offset` (a damaged file) | read as 273.15 (`AxisTransform::new`) |
| an axis scale kind this version does not know (`.stf` `scale_kind`) | the axis takes the `scale` field (the nearest known scale), the graph stays intact |
| a missing value | `f64::NAN` (numeric, date-time), `None` (text, distinct from `Some("")`) or `MixedCell::Empty` (mixed, distinct from `Number(NaN)` and `Text("")`) |
| a text cell in a plotted column | a mixed column plots only its numeric cells, the others being `NaN` — never a refusal to plot the column |

The common thread: **a visible and localized defect, never a panic that comes
up**, and never a silently empty series. Renaming or moving a referenced column
breaks nothing at all, by the way — a reference is a `NodeId`,
not a name.

If a panic escapes the actor thread anyway, we do not promise to
avoid it but to **make it visible** (#310): `SessionHandle::actor_alive`
is false, the recalculation "in progress" is abandoned, a backup copy is
written and a blocking dialog announces it — never an indicator that spins
forever.

Corollary on the UI side: `AppState::dispatch` (`stokesforge-app-state`) **never** returns an error; every
error becomes a displayed status message.

## 11. A targeted recalculation gives exactly the full recalculation

Since #193, the actor rewrites a formula column only if a piece of data of its
calculation has changed; it knows this by comparing a **fingerprint** (the
stored formula — text fragments and column **identifiers**, #321 —, the version
of each column read or its absence from the sheet, length of the result,
own version, outcome) with that of its last calculation. What the rule protects is the only
possible failure of such an optimization, and it is silent: a
piece of data read by the calculation but absent from the fingerprint leaves a wrong value
displayed, without any error.

Two consequences that cross the crates:

- **every piece of data the calculation reads enters the fingerprint**
  (`stokesforge-session/src/recalc.rs`) — a formula function, a
  cross-sheet reference or an analysis that reads a new piece of data adds it
  there. The reference of a correction is read on a **frozen copy** of the
  hidden workbook of copies (#248), never on the original column: the copy
  is deduplicated by **content**, never by version number, which depends on the
  history and would distort the `b22` oracle. A formula reads a column **of
  the sheet it must be in** — its own, or the sheet of a remote reference
  (`Sheet3!B`, #403): membership in that sheet (`None` in the fingerprint: the
  column was deleted or moved elsewhere, or the sheet is gone) is read by the
  calculation, so it is in the fingerprint, with the remote column's version and
  the version of its paired X; the **displayed letters** and the displayed
  sheet and workbook names, which the calculation does not read, are not in it
  (they follow the tree). One order serves the **whole project**: a formula that
  reads a column of another sheet comes after the formula that writes it, and a
  loop across sheets is a cycle like a local one. A remote column read **row by
  row** (#556) also sets the length of the result, present ones only, and that
  length is in the fingerprint (`target_len`, read in the order loop after the
  columns it depends on); a remote column read by a column function does not;
- **every data write by a command draws a fresh version number**, even an
  identical one (`Project::next_column_version`, `stokesforge-core`): pasting
  the value a cell already holds, or changing a value and undoing it, gives the
  column a new number (typing it in the cell sends no command, `commit_cell`), so a transposed sheet over it reads "Out of date" like
  after any other edit. **The recalculation pass is the one exception (#439):**
  it draws a number for a formula column only if the type or the values it
  computes differ from what the column already holds (same type, same length,
  values equal bit for bit like `ColumnValues`: `NaN == NaN`, `0.0 != -0.0`,
  text exact); a column recomputed to the same content keeps its number
  (`write_formula_column`, `stokesforge-session/src/recalc.rs`). Analysis
  outputs already behaved so (`Project::write_column_data`). **Every insertion
  of a column that already carries a number moves the counter beyond it**
  (`Project::insert_node`). The comparison relies on "a number never designates
  two contents of the same column", unchanged: what changes is that a number
  that is **kept** means identical content, and a number that moved no longer
  proves that a column was **recomputed** — the witness of the economy of the
  targeted mode is the count of formula columns the passes evaluated
  (`Snapshot::formula_evaluations`, never in the history nor the `.stf`). A
  primitive of `core` that wrote without drawing a number, or an insertion that
  left the counter below (found in review: `AddColumn` of a column coming from
  a file or from a snapshot from before a load), would make a stale formula
  pass for up to date. A pass that wrote every formula column on every pass
  (the full oracle used to) made the links of transposed sheets read stale in
  that mode only, and the twins' histories differed (#439).

**The binder and the fingerprint (#433).** A kept formula is bound by
`Tree::pending_bindings` / `next_binding` after every recorded command, **before**
the reply and before the pass, in both modes. The rule: a candidate is a formula
that does not compile and holds a text fragment with a letter, `[` or a quote;
it binds only if the strict reading of the text it displays
(`Tree::formula_for_entry`) succeeds **as a whole** (`#REF+Z` waits), makes no
loop, and keeps every column the formula already held. Candidates are judged in
ascending `NodeId` order (never `Tree::iter`, a hash order: `b22` compares two
sessions), one at a time, the tree being asked again after each binding. The
fixed point is that `pending_bindings` is empty after every command, undo, redo
and load included: undo restores a state that was already scanned (strict LIFO,
invariant 8), redo replays the entry. The scan adds **no fingerprint data**:
it reads letters and names, the calculation never does, and what it writes is
the stored formula (identifiers), which is already in the fingerprint. A project
given to `Session::spawn` is not scanned: the first recorded command does it.

The full recalculation has not disappeared: it is the oracle (`FormulaRecalc::Full`),
against which `b22` compares the targeted one after each step of a randomly
drawn sequence. What to test when extending the mechanism:
[`tests.md`](tests.md), "Targeted recalculation (#193) — and what to test when relying on it".

**To read**: `stokesforge-session/src/recalc.rs` (head).

## 12. A V1 file can be read back up to V3

Two things cannot be fixed after a version is released: **what it writes** and
**what it does with a newer file**. The second point is held by
`UnsupportedVersion` (no degraded reading, message "update StokesForge"); the
first by the witness files: the file of the version is read back giving the
expected project, and saving gives back its bytes. Removing, renaming or
changing the meaning of a field **raises the version number** and adds a
migrating arm to `version::decode_body`; adding a `#[serde(default)]` field
stays additive and regenerates the witness. One exception, decided by the user
(form 785-1): the retired `Matrix` node (#785) is dropped at load and no longer
written, with no number raised, since older versions still read the new files
([`persistence.md`](persistence.md), "Retired kind: the matrix"). Full rule:
[`persistence.md`](persistence.md), "Version rule: every V1 file can be read back up to V3".

The **base** of a graph (#634) is an additive field of the same kind: no
value the software takes from a constant stays purely automatic in the file, a
version that changes a constant cannot move an old project. Full rule:
[`persistence.md`](persistence.md), "The base of a graph: additive field (#634)".

The **graph payload** a copied SVG figure carries (#576; a PNG of an older version is read too) is held to the
same two points: its envelope has its own number (a newer one is refused with
`GraphPayloadError::NewerVersion`), and the figures of
`tests/witnesses/graph-payload-v1/` must keep reading back. Full rule:
[`persistence.md`](persistence.md), "Graph payload (#576)".

The **OLE object** that wraps this payload for Word, PowerPoint and the like
(#610) adds frozen identifiers: the CLSID, ProgID, user type and the stream
names `\x01CompObj`, `\x01Ole`, `Native`. Objects already inside documents
must keep reading back (`tests/witnesses/ole-object-v1/`), by content only.
Full rule: [`persistence.md`](persistence.md), "OLE object (#610)".

**To read**: `stokesforge-persistence/src/version.rs`,
`stokesforge-persistence/tests/witness_files.rs`,
`stokesforge-persistence/src/graph_payload.rs`,
`stokesforge-persistence/src/ole_object.rs`.
